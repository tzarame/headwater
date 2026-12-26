//! Which lamps shine straight on the walls, and where each sample of the baked light lies. With that rays
//! find how much of a lamp the baked light has there, and can put their own shadows in place of the coarse
//! ones. See 3.4 in `openspec/changes/ray-tracing`.
//!
//! shortcut: only the walls of the map itself and lamps that never change. Doors move, and the ground keeps
//! its samples in another way: add them if the owner wants this for all maps.

use glam::{Mat3, Vec3};
use headwater_formats::bsp::{Face, Map, TextureInfo};

use crate::geometry::corners;
use crate::light::{Atlas, BORDER, colors};
use crate::lighting::{Lighting, SUN, SURFACE};

/// So many lamps of a face get shadows of their own. OUR CHOICE: each one costs a ray for each pixel.
pub const MOST_LAMPS: usize = 4;
/// Those that give less of the light everywhere on a face stay as the baked light has them. OUR CHOICE.
const LEAST_SHARE: f32 = 0.05;
/// A lamp that would be so many times brighter than all light of a place has not reached it: a model is in
/// the way, which the walls of the map do not tell. OUR CHOICE.
const TOO_BRIGHT: f32 = 1.5;
/// Where the baked light is black a share has no meaning, but the card counts with it.
const MOST_SHARE: f32 = 1e6;
/// So many samples along each side of a face tell which lamps count.
const TRIED: usize = 4;

/// A sample of the baked light. The way the card takes it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Luxel {
    /// On the face, even where the sample itself lies beside it.
    pub place: [f32; 3],
    /// Number in [`Direct::lamps`].
    pub face: u32,
    /// As long as half of the square is wide for which the sample stands.
    pub normal: [f32; 3],
    /// Where it lies in the [`Atlas`]: the column, and the row times 65536.
    pub spot: u32,
    /// How much of all light there each lamp gives, if nothing is in the way. Above 1 it has not arrived.
    pub shares: [f32; MOST_LAMPS],
}

#[derive(Debug, Default)]
pub struct Direct {
    /// For each face on which any shines: numbers in [`Props::lamps`](crate::props::Props::lamps), the
    /// strongest first.
    pub lamps: Vec<[Option<usize>; MOST_LAMPS]>,
    /// All samples of these faces, also those of the border around each.
    pub luxels: Vec<Luxel>,
}

/// Where the samples of a flat face lie.
struct Grid {
    to_place: Mat3,
    /// What to take from a sample before that: shifts along s and t, and how far the face is.
    shift: Vec3,
    corners: Vec<Vec3>,
    normal: Vec3,
    half_width: f32,
}

impl Grid {
    /// `None` for a face without a size, or whose light does not lie flat on it.
    fn new(map: &Map, face: &Face, info: &TextureInfo, start: [i32; 2]) -> Option<Self> {
        let corners = corners(map, face);
        let normal = Vec3::from(map.planes[face.plane].normal);
        let [s, t] = info.lightmap;
        let ways = Mat3::from_cols(Vec3::from_slice(&s), Vec3::from_slice(&t), normal);
        let is_flat = ways.determinant().abs() > 1e-6;
        (is_flat && corners.len() > 2).then(|| Self {
            to_place: ways.transpose().inverse(),
            shift: Vec3::new(
                start[0] as f32 - s[3],
                start[1] as f32 - t[3],
                normal.dot(corners[0]),
            ),
            corners,
            normal,
            half_width: 1.0 / (ways.x_axis.length() + ways.y_axis.length()),
        })
    }

    /// The nearest place of the face.
    fn place(&self, [column, row]: [usize; 2]) -> Vec3 {
        let sample = Vec3::new(column as f32, row as f32, 0.0);
        let place = self.to_place * (sample + self.shift);
        let next = self.corners.iter().cycle().skip(1);
        let edges = || self.corners.iter().zip(next.clone());
        let side = |(a, b): (&Vec3, &Vec3)| (*b - *a).cross(place - *a).dot(self.normal);
        let (mut any_left, mut any_right) = (false, false);
        for side in edges().map(side) {
            any_left |= side > 0.0;
            any_right |= side < 0.0;
        }
        if !(any_left && any_right) {
            return place;
        }
        let nearest = edges().map(|(a, b)| {
            let edge = *b - *a;
            let share = (place - *a).dot(edge) / edge.length_squared().max(1e-6);
            *a + edge * share.clamp(0.0, 1.0)
        });
        let far = |own: &Vec3| own.distance_squared(place);
        let nearest = nearest.min_by(|a, b| far(a).total_cmp(&far(b)));
        nearest.unwrap_or(place)
    }
}

impl Direct {
    /// Takes one to four seconds for a map of the game.
    /// shortcut: on one thread, share the faces out if this stays.
    pub fn new(map: &Map, atlas: &Atlas) -> Self {
        let lighting = Lighting::new(map);
        let steady: Vec<_> = lighting.steady().collect();
        let mut direct = Self::default();
        let world = map.models[0].faces.clone();
        for (number, start) in &atlas.places {
            let face = &map.faces[*number];
            let is_wall = world.contains(number) && face.displacement.is_none();
            let info = face.texture_info.map(|info| &map.texture_infos[info]);
            let Some((light, info)) = face.light.as_ref().zip(info).filter(|_| is_wall) else {
                continue;
            };
            let Some(grid) = Grid::new(map, face, info, light.start) else {
                continue;
            };
            let baked = |[column, row]: [usize; 2]| {
                let row = (start[1] + row) * atlas.size[0];
                let color = colors(atlas.samples[row + start[0] + column]);
                color.iter().sum::<f32>() / 255.0
            };
            // The most that a lamp gives of the light of any place there. Not of the whole face: a large one beside a
            // small one would leave out a lamp that both have at their common edge, and a step would be seen.
            let mut shares: Vec<_> = steady.iter().map(|lamp| (0.0_f32, *lamp)).collect();
            let tried = |side: usize| {
                let steps = TRIED.min(light.size[side]);
                let last = light.size[side] - 1;
                (0..steps).map(move |step| step * last / (steps - 1).max(1))
            };
            for spot in tried(1).flat_map(|row| tried(0).map(move |column| [column, row])) {
                let (place, here) = (grid.place(spot), baked(spot));
                for (share, lamp) in &mut shares {
                    let own = from_lamp(&lighting, *lamp, place, grid.normal);
                    let counts = own > LEAST_SHARE * here && own < TOO_BRIGHT * here;
                    if counts && lighting.reaches(*lamp, place + grid.normal) {
                        *share = share.max(own / here);
                    }
                }
            }
            shares.retain(|(share, _)| *share > LEAST_SHARE);
            if shares.is_empty() {
                continue;
            }
            shares.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut lamps = [None; MOST_LAMPS];
            for (place, (_, lamp)) in lamps.iter_mut().zip(shares) {
                *place = Some(lamp);
            }
            let face = direct.lamps.len() as u32;
            direct.lamps.push(lamps);
            // The border repeats the samples at the edge.
            let [width, height] = light.size;
            for row in 0..height + 2 * BORDER {
                for column in 0..width + 2 * BORDER {
                    let inside = |own: usize, side: usize| own.saturating_sub(BORDER).min(side - 1);
                    let sample = [inside(column, width), inside(row, height)];
                    let place = grid.place(sample);
                    let all = baked(sample).max(f32::MIN_POSITIVE);
                    let share = |lamp| {
                        (from_lamp(&lighting, lamp, place, grid.normal) / all).min(MOST_SHARE)
                    };
                    let [x, y] = [start[0] + column - BORDER, start[1] + row - BORDER];
                    direct.luxels.push(Luxel {
                        place: place.into(),
                        face,
                        normal: (grid.normal * grid.half_width).into(),
                        spot: (x | y << 16) as u32,
                        shares: lamps.map(|lamp| lamp.map_or(0.0, share)),
                    });
                }
            }
        }
        direct
    }
}

/// All colors of what a lamp gives a wall, if nothing is in the way. `docs/formats/bsp-v20.md`, 12.1.
fn from_lamp(lighting: &Lighting, lamp: usize, place: Vec3, normal: Vec3) -> f32 {
    let lamp = &lighting.lamps[lamp];
    let (toward, color) = lamp.light(place);
    let behind = if lamp.kind == SURFACE {
        -toward.dot(lamp.direction.into())
    } else {
        1.0
    };
    color.element_sum() * toward.dot(normal).max(0.0) * behind.max(0.0)
}

impl Lighting<'_> {
    /// Lamps that never change, without the sun.
    fn steady(&self) -> impl Iterator<Item = usize> {
        let all = self.lamps.iter().zip(&self.records).enumerate();
        let all = all.filter(|(_, (lamp, record))| lamp.kind != SUN && record.style == 0);
        all.map(|(number, _)| number)
    }
}
