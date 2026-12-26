//! Stickers for which the map names only a point and a material: `infodecal`. What they lie on is
//! found here. Rules: `docs/formats/bsp-v20.md`, 17.1.

use glam::{Vec2, Vec3};
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::{Warnings, vmt};

use crate::geometry::{Geometry, Surface};
use crate::materials::{CHECKERBOARD, Kind, Materials};
use crate::overlays::{Place, Sticker, split};

const SURF_NODECALS: u32 = 0x2000;

/// A surface gets the sticker if its plane is nearer to the point than this.
const REACH: f32 = 4.0;

/// Beyond this a surface is no wall any more but a floor or a ceiling, by the z of its normal. A
/// choice of the engine: the pictures of the game show nothing between 0.24 and 0.83.
const FLOOR: f32 = 0.75;

/// No side of a sticker is longer.
const LARGEST: f32 = 4096.0;
/// Pieces of one sticker. The game needs 48.
const MOST_PIECES: usize = 256;
/// Stickers of one map, so that a damaged one does not take for ever. The game needs 281.
const MOST_STICKERS: usize = 4096;

/// The material of a sticker, `None` for all other entities.
pub(crate) fn material(entity: &Entity) -> Option<Vec<u8>> {
    let is_decal = entity.class().eq_ignore_ascii_case(b"infodecal");
    let name = entity.get("texture").filter(|_| is_decal)?;
    (!name.is_empty()).then(|| name.to_owned())
}

/// A surface that can get stickers.
pub(crate) struct Side {
    pub place: Place,
    pub bounds: [Vec3; 2],
    /// Normal and distance, `None` for a displacement.
    plane: Option<(Vec3, f32)>,
}

fn corners<'a>(geometry: &'a Geometry, surface: &Surface) -> impl Iterator<Item = [Vec3; 3]> + 'a {
    let indices = &geometry.indices[surface.indices.clone()];
    let corner = |n: u32| Vec3::from(geometry.vertices[n as usize].position);
    let triangles = indices.as_chunks::<3>().0.iter();
    triangles.map(move |triangle| triangle.map(corner))
}

/// Zero without an area. Triangles are clockwise.
fn normal([a, b, c]: [Vec3; 3]) -> Vec3 {
    (c - a).cross(b - a).normalize_or_zero()
}

pub(crate) fn sides(geometry: &Geometry, map: &Map) -> Vec<Side> {
    let mut sides = Vec::new();
    for (is_distant, list) in [(false, &geometry.surfaces), (true, &geometry.distant)] {
        for (number, surface) in list.iter().enumerate() {
            let face = &map.faces[surface.face];
            let info = face.texture_info.map(|info| map.texture_infos[info].flags);
            let is_refused = info.is_some_and(|flags| flags & SURF_NODECALS != 0);
            if is_refused || surface.kind == Kind::Water {
                continue;
            }
            let all = corners(geometry, surface);
            let plane = if face.displacement.is_some() {
                None
            } else {
                let mut planes = all.map(|triangle| (normal(triangle), triangle[0]));
                let plane = planes.find(|(normal, _)| *normal != Vec3::ZERO);
                let Some((normal, corner)) = plane else {
                    continue;
                };
                Some((normal, normal.dot(corner)))
            };
            let all = corners(geometry, surface).flatten();
            let nothing = [Vec3::INFINITY, Vec3::NEG_INFINITY];
            let bounds = all.fold(nothing, |[min, max], p| [min.min(p), max.max(p)]);
            sides.push(Side {
                place: (is_distant, number),
                bounds,
                plane,
            });
        }
    }
    sides
}

/// The stickers in the order in which they cover each other.
pub(crate) fn find(
    geometry: &Geometry,
    map: &Map,
    materials: &Materials,
    warnings: &mut Warnings,
) -> Vec<Sticker> {
    // Maps without such stickers do not need them.
    let mut all = None;
    let mut stickers = Vec::new();
    let mut count = 0;
    for (number, entity) in map.entities.iter().enumerate() {
        if !entity.class().eq_ignore_ascii_case(b"infodecal") {
            continue;
        }
        count += 1;
        if count > MOST_STICKERS {
            warnings.add("stickers beyond what one map may have", || {
                number.to_string()
            });
            continue;
        }
        let point = entity.numbers::<3>("origin").map(Vec3::from);
        let (Some(name), Some(point)) = (material(entity), point) else {
            warnings.add("stickers without a place or a material", || {
                number.to_string()
            });
            continue;
        };
        // What is missing was reported with the materials.
        let Some(material) = materials.named(&name) else {
            continue;
        };
        let look = &materials.materials[material];
        let base = look.base.filter(|base| *base != CHECKERBOARD);
        let (Some(base), false) = (base, matches!(look.kind, Kind::NotDrawn | Kind::Sky { .. }))
        else {
            continue;
        };
        let source = look.source.as_ref();
        let scale = source.and_then(|vmt| vmt.value("$decalscale", vmt::number).ok()?);
        let scale = scale.filter(|scale| *scale > 0.0).unwrap_or(1.0);
        let texture = materials.textures[base].level(0);
        let size = Vec2::new(texture.width as f32, texture.height as f32) * scale;
        if size.max_element() > LARGEST {
            warnings.add("stickers that are too large", || number.to_string());
            continue;
        }
        // One with a name waits for its signal.
        let is_named = entity
            .get("targetname")
            .is_some_and(|name| !name.is_empty());
        let reach = Vec3::splat(size.length() / 2.0 + REACH);
        let mut pieces = 0;
        for side in all.get_or_insert_with(|| sides(geometry, map)).iter() {
            let [min, max] = side.bounds;
            let is_near = (min - reach).cmple(point).all() && (max + reach).cmpge(point).all();
            if !is_near || pieces == MOST_PIECES {
                continue;
            }
            let Some((normal, middle)) = side.below(geometry, point) else {
                continue;
            };
            pieces += 1;
            let up = upwards(normal);
            let [right, up] = [up.cross(normal), up];
            let half = size / 2.0;
            stickers.push(Sticker {
                halves: split(
                    middle,
                    [right, up],
                    [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]]
                        .map(|corner| Vec2::from(corner) * half),
                    [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]].map(Vec2::from),
                ),
                normal,
                material,
                kind: look.kind,
                places: vec![side.place],
                // shortcut: such a one stays where it is if it lies on something that moves. No
                // map of Half-Life 2 has one there.
                owner: is_named.then_some(number),
            });
        }
    }
    // Those that change what is below come last.
    stickers.sort_by_key(|sticker| matches!(sticker.kind, Kind::Modulated { .. }));
    stickers
}

/// Where the upper edge of the picture is.
fn upwards(normal: Vec3) -> Vec3 {
    let up = if normal.z > FLOOR {
        Vec3::Y
    } else if normal.z < -FLOOR {
        Vec3::NEG_Y
    } else {
        Vec3::Z
    };
    up.reject_from_normalized(normal).normalize()
}

impl Side {
    /// The normal below a point and the place there, `None` if the surface is too far away.
    pub fn below(&self, geometry: &Geometry, point: Vec3) -> Option<(Vec3, Vec3)> {
        if let Some((normal, distance)) = self.plane {
            let height = normal.dot(point) - distance;
            return (height.abs() < REACH).then(|| (normal, point - normal * height));
        }
        let (is_distant, number) = self.place;
        let list = if is_distant {
            &geometry.distant
        } else {
            &geometry.surfaces
        };
        let nearest = corners(geometry, &list[number])
            .map(|triangle| (nearest(triangle, point), normal(triangle)))
            .filter(|(_, normal)| *normal != Vec3::ZERO)
            .min_by(|(a, _), (b, _)| {
                let distance = |place: &Vec3| place.distance_squared(point);
                distance(a).total_cmp(&distance(b))
            });
        let (place, normal) = nearest.filter(|(place, _)| place.distance(point) < REACH)?;
        Some((normal, point - normal * normal.dot(point - place)))
    }
}

/// The point of a triangle that is nearest to another one.
fn nearest(triangle: [Vec3; 3], point: Vec3) -> Vec3 {
    let normal = normal(triangle);
    let flat = point - normal * normal.dot(point - triangle[0]);
    let edges = [0, 1, 2].map(|n| [triangle[n], triangle[(n + 1) % 3]]);
    let is_inside = edges
        .iter()
        .all(|[a, b]| (*b - *a).cross(flat - *a).dot(normal) <= 0.0);
    if is_inside {
        return flat;
    }
    let on_edges = edges.map(|[a, b]| {
        let way = b - a;
        let share = (point - a).dot(way) / way.length_squared().max(f32::MIN_POSITIVE);
        a + way * share.clamp(0.0, 1.0)
    });
    let distance = |place: &Vec3| place.distance_squared(point);
    let nearest = on_edges
        .into_iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)));
    nearest.expect("a triangle has edges")
}
