//! Panes that break cell by cell, `func_breakable_surf`: `docs/behaviour/map-physics.md`, 2.11. Which cells
//! are left, what of the pane is solid and how it is drawn.
//!
//! The pictures of the game for the teeth around a hole are masks, and nothing tells how strong the glass
//! is painted through them. So only their outlines count here, and the pane keeps its own material.

use glam::{DAffine3, DVec3, Vec3};
use headwater_files::Game;
use headwater_formats::vtf::Vtf;

use crate::effects::{Strip, Strips};
use crate::geometry::Vertex;
use crate::keep;

pub const CLASS: &str = "func_breakable_surf";
/// What flies out of a hole. It has no body of its own.
pub const PIECE: &str = "models/brokenglass_piece.mdl";
/// How many kinds of it there are.
pub const PIECE_KINDS: usize = 3;

/// A cell is about so wide and high, in units: as large as that piece.
const CELL: f64 = 16.0;
/// Along a side. The largest pane of the game has 16.
const MOST_CELLS: f64 = 64.0;

/// Pictures of teeth: three kinds, and each of them for four sorts of neighbours.
const KINDS: usize = 3;
const SORTS: [&str; 4] = ["a", "b", "c", "d"];
/// An outline has so many straight parts.
const PARTS: usize = 16;
const LARGEST_PICTURE: u64 = 1 << 20;

/// A pane and the cells that are gone.
#[derive(Clone, Debug, PartialEq)]
pub struct Pane {
    /// A corner, the whole way along both sides from there, and through the glass. In the space of the
    /// brush.
    corner: DVec3,
    sides: [DVec3; 2],
    depth: DVec3,
    count: [usize; 2],
    /// Row by row.
    gone: Vec<bool>,
}
keep!(struct Pane { corner, sides, depth, count, gone });

impl Pane {
    /// `None` if the brush is no box.
    pub fn new(corners: &[DVec3]) -> Option<Self> {
        let mut corner = *corners.first()?;
        let ways = corners.iter().map(|other| *other - corner);
        let mut ways: Vec<_> = ways.filter(|way| way.length() > 1e-3).collect();
        ways.sort_by(|a, b| a.length().total_cmp(&b.length()));
        let is_square = |a: DVec3, b: DVec3| a.normalize().dot(b.normalize()).abs() < 1e-3;
        // The nearest corner is that on the other side of the glass.
        let depth = *ways.first()?;
        let mut along = ways.iter().filter(|way| is_square(**way, depth));
        let one = *along.next()?;
        let other = *along.find(|way| is_square(**way, one))?;
        let height = |way: DVec3| way.normalize().z.abs();
        let sides = if height(other) >= height(one) {
            [one, other]
        } else {
            [other, one]
        };
        // Up, and to the same side whichever corner is the first one.
        let sides = sides.map(|side| {
            let is_back = side.z < -1e-3 || side.z < 1e-3 && side.x + side.y < 0.0;
            corner += if is_back { side } else { DVec3::ZERO };
            if is_back { -side } else { side }
        });
        let count =
            sides.map(|side| (side.length() / CELL).round().clamp(1.0, MOST_CELLS) as usize);
        Some(Self {
            corner,
            sides,
            depth,
            count,
            gone: vec![false; count[0] * count[1]],
        })
    }

    pub fn is_whole(&self) -> bool {
        !self.gone.contains(&true)
    }

    pub fn is_gone(&self) -> bool {
        !self.gone.contains(&false)
    }

    /// Whether the numbers fit together. Those of a save can be any.
    pub fn is_sound(&self) -> bool {
        let is_usual = |count: &usize| (1..=MOST_CELLS as usize).contains(count);
        self.count.iter().all(is_usual) && self.gone.len() == self.count[0] * self.count[1]
    }

    /// The way through the glass, with a length of 1.
    pub fn through(&self) -> DVec3 {
        self.depth.normalize_or_zero()
    }

    /// The point at these shares of both sides.
    pub fn at(&self, shares: [f64; 2]) -> DVec3 {
        self.corner + self.sides[0] * shares[0] + self.sides[1] * shares[1]
    }

    /// The place of a point on the pane, or of the nearest one, as shares of both sides.
    pub fn place_of(&self, point: DVec3) -> [f64; 2] {
        let way = point - self.corner;
        self.sides
            .map(|side| (way.dot(side) / side.length_squared()).clamp(0.0, 1.0))
    }

    fn has(&self, [x, y]: [usize; 2]) -> bool {
        let is_there = x < self.count[0] && y < self.count[1];
        is_there && self.gone.get(y * self.count[0] + x) == Some(&false)
    }

    fn cells(&self) -> impl Iterator<Item = [usize; 2]> + use<> {
        let [wide, high] = self.count;
        (0..high).flat_map(move |y| (0..wide).map(move |x| [x, y]))
    }

    /// The four cells beside one. Those outside of the pane have numbers that no cell has.
    fn beside([x, y]: [usize; 2]) -> [[usize; 2]; 4] {
        [
            [x, y.wrapping_sub(1)],
            [x.wrapping_add(1), y],
            [x, y.wrapping_add(1)],
            [x.wrapping_sub(1), y],
        ]
    }

    /// Knocks out the cell at a point and all with their middle no farther from there than `radius`, and
    /// whatever holds on to nothing then. Returns the middles of all that are gone now.
    pub fn knock(&mut self, point: DVec3, radius: f64) -> Vec<DVec3> {
        let count = self.count.map(|count| count as f64);
        let shares = self.place_of(point);
        let hit = [0, 1].map(|n| ((shares[n] * count[n]) as usize).min(self.count[n] - 1));
        let point = self.at(shares);
        let middle = |pane: &Self, [x, y]: [usize; 2]| {
            pane.at([(x as f64 + 0.5) / count[0], (y as f64 + 0.5) / count[1]])
        };
        let mut found = Vec::new();
        for cell in self
            .cells()
            .filter(|cell| self.has(*cell))
            .collect::<Vec<_>>()
        {
            let own = middle(self, cell);
            if cell == hit || own.distance(point) <= radius {
                self.gone[cell[1] * self.count[0] + cell[0]] = true;
                found.push(own);
            }
        }
        if !found.is_empty() {
            let held = self.held();
            for cell in self
                .cells()
                .filter(|cell| self.has(*cell))
                .collect::<Vec<_>>()
            {
                let number = cell[1] * self.count[0] + cell[0];
                if !held[number] {
                    self.gone[number] = true;
                    found.push(middle(self, cell));
                }
            }
        }
        found
    }

    /// Which cells the frame holds, by others or itself.
    fn held(&self) -> Vec<bool> {
        let [wide, high] = self.count;
        let is_at_frame =
            |[x, y]: &[usize; 2]| *x == 0 || *y == 0 || x + 1 == wide || y + 1 == high;
        let mut held = vec![false; wide * high];
        let mut open: Vec<_> = self.cells().filter(is_at_frame).collect();
        while let Some(cell) = open.pop() {
            if self.has(cell) && !std::mem::replace(&mut held[cell[1] * wide + cell[0]], true) {
                open.extend(Self::beside(cell));
            }
        }
        held
    }

    /// Cells that are left and lie side by side: the first one, and how many.
    fn runs(&self) -> Vec<([usize; 2], usize)> {
        let mut runs: Vec<([usize; 2], usize)> = Vec::new();
        for cell in self.cells().filter(|cell| self.has(*cell)) {
            match runs.last_mut() {
                Some(([x, y], count)) if [*x + *count, *y] == cell => *count += 1,
                _ => runs.push((cell, 1)),
            }
        }
        runs
    }

    /// The corners of a cell, or of some side by side: below at the start, below at the end, and above them
    /// the other way round.
    fn corners(&self, [x, y]: [usize; 2], length: usize) -> [DVec3; 4] {
        let count = self.count.map(|count| count as f64);
        let at = |x: usize, y: usize| self.at([x as f64 / count[0], y as f64 / count[1]]);
        [
            at(x, y),
            at(x + length, y),
            at(x + length, y + 1),
            at(x, y + 1),
        ]
    }

    /// What of it is solid.
    pub fn pieces(&self) -> Vec<Vec<DVec3>> {
        let runs = self.runs().into_iter();
        runs.map(|(cell, length)| {
            let near = self.corners(cell, length);
            [near, near.map(|corner| corner + self.depth)].concat()
        })
        .collect()
    }

    /// The outlines of all that is left: rectangles, and the teeth in the empty cells beside them.
    fn outlines(&self, teeth: &Teeth) -> Vec<[DVec3; 4]> {
        let runs = self.runs().into_iter();
        let mut all: Vec<_> = runs
            .map(|(cell, length)| self.corners(cell, length))
            .collect();
        for cell in self.cells().filter(|cell| !self.has(*cell)) {
            let corners = self.corners(cell, 1);
            let beside = Self::beside(cell);
            for side in (0..4).filter(|side| self.has(beside[*side])) {
                // Seen with the glass below, the teeth point up: from `start` to `end`, and `up`.
                let [start, end, above] = [0, 1, 3].map(|n| corners[(side + n) % 4]);
                let up = above - start;
                // Whether the edge goes on there in the same line.
                let goes_on = |towards: usize| {
                    let next = beside[(side + towards) % 4];
                    let is_inside = next[0] < self.count[0] && next[1] < self.count[1];
                    is_inside && !self.has(next) && self.has(Self::beside(next)[side])
                };
                let sort = match [goes_on(3), goes_on(1)] {
                    [false, false] => 0,
                    [true, true] => 1,
                    [true, false] => 2,
                    [false, true] => 3,
                };
                let kind = (cell[0] * 7 + cell[1] * 13 + side * 5) % KINDS;
                let heights = &teeth.0[kind][sort];
                for part in 0..PARTS {
                    let [left, right] = [part, part + 1].map(|n| {
                        let foot = start + (end - start) * n as f64 / PARTS as f64;
                        (foot, foot + up * f64::from(heights[n]))
                    });
                    if heights[part] > 0.0 || heights[part + 1] > 0.0 {
                        all.push([left.0, right.0, right.1, left.1]);
                    }
                }
            }
        }
        all
    }

    /// Adds what is left of one side of it. `face` is a triangle of that side as the map has it, seen from
    /// where it goes clockwise, and `material` is its material. `place` leads from the space of the brush.
    pub(crate) fn draw(
        &self,
        strips: &mut Strips,
        teeth: &Teeth,
        (face, material): ([Vertex; 3], usize),
        place: DAffine3,
    ) {
        let [a, b, c] = face.map(|corner| Vec3::from(corner.position));
        let (one, other, normal) = (b - a, c - a, Vec3::from(face[0].normal));
        let across = one.cross(other);
        let size = across.length_squared();
        let through = place.transform_vector3(self.depth).as_vec3();
        if size < 1e-6 || through.normalize_or_zero().dot(normal).abs() < 0.9 {
            return;
        }
        // Everything of a flat face changes evenly.
        let corner = |point: DVec3| {
            let point = place.transform_point3(point).as_vec3();
            let point = point - normal * (point - a).dot(normal);
            let way = point - a;
            let shares = [way.cross(other), one.cross(way)].map(|own| own.dot(across) / size);
            let mix = |own: fn(&Vertex) -> [f32; 2]| {
                let [first, second, third] = [&face[0], &face[1], &face[2]].map(own);
                [0, 1].map(|n| {
                    first[n]
                        + (second[n] - first[n]) * shares[0]
                        + (third[n] - first[n]) * shares[1]
                })
            };
            Vertex {
                position: point.into(),
                uv: mix(|own| own.uv),
                normal_uv: mix(|own| own.normal_uv),
                light: mix(|own| own.light),
                ..face[0]
            }
        };
        for outline in self.outlines(teeth) {
            let [a, b, c, d] = outline.map(corner);
            for triangle in [[a, b, c], [a, c, d]] {
                let [first, second, third] = triangle.map(|own| Vec3::from(own.position));
                let is_seen = (third - first).cross(second - first).dot(normal) > 0.0;
                let [first, second, third] = triangle;
                strips.vertices.extend(if is_seen {
                    [first, second, third]
                } else {
                    [first, third, second]
                });
            }
        }
        let center = place.transform_point3(self.at([0.5; 2])).as_vec3();
        strips.close(Strip {
            is_added: false,
            sticker: Some(true),
            ..Strip::new(material, center)
        });
    }
}

/// How high the glass stands along the edge of a hole, as shares of a cell.
#[derive(Clone, Debug, Default)]
pub struct Teeth([[[f32; PARTS + 1]; SORTS.len()]; KINDS]);

impl Teeth {
    /// Without a picture the edge is straight.
    pub(crate) fn load(game: &Game, warnings: &mut Vec<String>) -> Self {
        let mut teeth = Self::default();
        for (kind, sorts) in teeth.0.iter_mut().enumerate() {
            for (sort, heights) in SORTS.iter().zip(sorts) {
                let number = kind + 1;
                let name = format!("materials/models/brokenglass/glassbroken_0{number}{sort}.vtf");
                let picture = game.load(&name, LARGEST_PICTURE).and_then(|data| {
                    let vtf = Vtf::read(data).map_err(|error| error.to_string())?;
                    let image = vtf.image(vtf.levels.start, 0, 0, 0);
                    let image = image.ok_or("it has no picture")?;
                    Ok((image.width as usize, image.to_rgba()?))
                });
                match picture {
                    Ok((width, pixels)) => *heights = outline(width, &pixels),
                    Err(reason) => warnings.push(format!("{name}: {reason}")),
                }
            }
        }
        teeth
    }
}

/// How high above the lower edge of a picture its highest pixel is that covers anything.
fn outline(width: usize, pixels: &[u8]) -> [f32; PARTS + 1] {
    let rows: Vec<_> = pixels.chunks_exact(4 * width.max(1)).collect();
    std::array::from_fn(|part| {
        let column = part * width.saturating_sub(1) / PARTS;
        let first = rows.iter().position(|row| row[4 * column + 3] > 127);
        first.map_or(0.0, |first| (rows.len() - first) as f32 / rows.len() as f32)
    })
}

#[cfg(test)]
mod tests {
    use glam::{DQuat, dvec3};

    use super::*;

    /// A box from the origin, turned around z.
    fn pane(size: DVec3, degrees: f64) -> Pane {
        let turn = DQuat::from_rotation_z(degrees.to_radians());
        let corner = |n: usize| {
            let share = |axis: usize| (n >> axis & 1) as f64;
            turn * (size * dvec3(share(0), share(1), share(2)))
        };
        Pane::new(&(0..8).map(corner).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn a_pane_has_cells_of_the_size_of_a_piece_whichever_way_it_stands() {
        for degrees in [0.0, 30.0, 90.0, 200.0] {
            for size in [dvec3(1.0, 64.0, 128.0), dvec3(64.0, 0.5, 128.0)] {
                let pane = pane(size, degrees);
                assert_eq!(pane.count, [4, 8], "{size} {degrees}");
                assert!((pane.sides[1] - dvec3(0.0, 0.0, 128.0)).length() < 1e-9);
                let turn = DQuat::from_rotation_z(degrees.to_radians());
                let middle = turn * (size / 2.0) - pane.depth / 2.0;
                let own = pane.at([0.5; 2]);
                assert!(own.distance(middle).min(own.distance(middle + pane.depth)) < 1e-9);
            }
        }
        assert_eq!(pane(dvec3(1.0, 2.0, 3.0), 0.0).count, [1, 1]);
        assert_eq!(pane(dvec3(1.0, 90_000.0, 20.0), 0.0).count, [64, 1]);
        assert_eq!(Pane::new(&[]), None);
        assert_eq!(Pane::new(&[DVec3::ZERO; 8]), None);
    }

    #[test]
    fn what_holds_on_to_nothing_falls_out() {
        let mut pane = pane(dvec3(1.0, 80.0, 80.0), 0.0);
        let at = |x: f64, y: f64| dvec3(0.0, x * 16.0 + 8.0, y * 16.0 + 8.0);
        assert_eq!(pane.knock(at(2.0, 1.0), 0.0), [at(2.0, 1.0)]);
        // There is nothing any more.
        assert!(pane.knock(at(2.0, 1.0), 0.0).is_empty());
        assert_eq!(pane.knock(at(1.0, 2.0), 0.0).len(), 1);
        assert_eq!(pane.knock(at(3.0, 2.0), 0.0).len(), 1);
        // The last cell around the middle takes that along.
        assert_eq!(pane.knock(at(2.0, 3.0), 0.0), [at(2.0, 3.0), at(2.0, 2.0)]);
        // Rows of what is left: 5, 2 and 2, 1 and 1, 2 and 2, 5.
        assert_eq!(pane.pieces().len(), 8);
        assert!(pane.pieces().iter().all(|piece| piece.len() == 8));
        assert!(!pane.is_whole() && !pane.is_gone() && pane.is_sound());
        assert_eq!(pane.knock(at(-9.0, 99.0), f64::INFINITY).len(), 20);
        assert!(pane.is_gone() && pane.pieces().is_empty());
    }

    /// Everything within the radius, by the middles of the cells.
    #[test]
    fn a_blow_knocks_out_a_circle() {
        let mut pane = pane(dvec3(1.0, 160.0, 160.0), 0.0);
        let found = pane.knock(dvec3(0.0, 80.0, 80.0), 35.0);
        assert_eq!(found.len(), 16);
        assert!(
            found
                .iter()
                .all(|cell| cell.distance(dvec3(0.0, 80.0, 80.0)) <= 35.0)
        );
    }

    #[test]
    fn teeth_stand_along_the_edges_and_close_up_with_their_neighbours() {
        let mut pane = pane(dvec3(1.0, 64.0, 48.0), 0.0);
        // Two cells beside each other, in the middle.
        pane.knock(dvec3(0.0, 24.0, 24.0), 0.0);
        pane.knock(dvec3(0.0, 40.0, 24.0), 0.0);
        // Each sort is as high as its number tells.
        let mut teeth = Teeth::default();
        for kind in &mut teeth.0 {
            for (sort, heights) in kind.iter_mut().enumerate() {
                *heights = [(sort + 1) as f32 / 16.0; PARTS + 1];
            }
        }
        let all = pane.outlines(&teeth);
        // Two whole rows, and the ends of the one between them.
        assert_eq!(all[..4].len(), 4);
        let teeth = &all[4..];
        assert_eq!(teeth.len(), 6 * PARTS);
        let count = |up: DVec3| {
            let height = |outline: &&[DVec3; 4]| (outline[3] - outline[0]).distance(up) < 1e-9;
            teeth.iter().filter(height).count()
        };
        // On the lower edge the left cell goes on to its right (d) and the right one to its left (c). On the
        // upper one the glass is above, so it is the other way round.
        for up in [dvec3(0.0, 0.0, 4.0), dvec3(0.0, 0.0, 3.0)] {
            assert_eq!(count(up), PARTS);
            assert_eq!(count(-up), PARTS);
        }
        // Those at the ends stand alone (a).
        for up in [dvec3(0.0, 1.0, 0.0), dvec3(0.0, -1.0, 0.0)] {
            assert_eq!(count(up), PARTS);
        }
    }

    #[test]
    fn an_outline_is_where_a_picture_begins_to_cover() {
        // Two pixels wide and four high: the left column is half full, the right one empty.
        let clear = [255, 255, 255, 0];
        let glass = [255; 4];
        let pixels = [clear, clear, clear, clear, glass, clear, glass, clear].concat();
        let heights = outline(2, &pixels);
        assert_eq!((heights[0], heights[PARTS]), (0.5, 0.0));
    }

    /// A save can say anything.
    #[test]
    fn numbers_that_do_not_fit_are_seen() {
        let good = pane(dvec3(1.0, 64.0, 64.0), 0.0);
        assert!(good.is_sound());
        for count in [[0, 4], [4, 5], [usize::MAX, 1]] {
            let bad = Pane {
                count,
                ..good.clone()
            };
            assert!(!bad.is_sound(), "{count:?}");
        }
    }
}
