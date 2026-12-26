//! Stickers on walls and floors: signs, posters, dirt. Each is cut out of the surfaces that it lies
//! on, so it has their shape and their light. The map names these surfaces for some stickers, those
//! of the others are found in `decals`.
//! Rules: `docs/formats/bsp-v20.md`, section 17.

use std::collections::HashMap;
use std::ops::Range;

use glam::{Vec2, Vec3};
use headwater_formats::Warnings;
use headwater_formats::bsp::{Map, Overlay};
use headwater_formats::vmt::Transform;

use crate::decals;
use crate::geometry::{Geometry, Surface, Vertex, transform};
use crate::materials::{Kind, Materials};

/// How far a sticker floats above its surface, in units. Too little to be seen, but more than all
/// rounding errors of the depth, so that the two never flicker.
const LIFT: f32 = 0.1;

/// A surface that is steeper than this against the plane of a sticker gets nothing of it. The value
/// is the cosine of the angle between their normals.
const STEEPEST: f32 = 0.01;

/// Numbers in the map larger than this are damaged.
const MOST: f32 = 1e6;

/// A sticker with its place, not cut out yet.
pub(crate) struct Sticker {
    pub halves: Vec<Half>,
    pub normal: Vec3,
    /// Number in [`Materials::materials`].
    pub material: usize,
    pub kind: Kind,
    /// What it lies on.
    pub places: Vec<Place>,
    /// The entity that has to be there for it to be seen, if it is not that of the surface.
    pub owner: Option<usize>,
}

/// A surface: whether it is among those of the 3D sky, and its number in that list.
pub(crate) type Place = (bool, usize);

impl Geometry {
    fn list(&mut self, is_distant: bool) -> &mut Vec<Surface> {
        if is_distant {
            &mut self.distant
        } else {
            &mut self.surfaces
        }
    }
}

/// Adds the stickers of the map to the surfaces that are there. Their light must be in its place.
pub fn add(geometry: &mut Geometry, map: &Map, materials: &Materials, warnings: &mut Warnings) {
    let mut stickers = find(geometry, map, materials, warnings);
    stickers.extend(decals::find(geometry, map, materials, warnings));
    // Only stickers on the same surface can cover each other. So those on others share a layer, and
    // can be drawn with one command.
    let mut layers: HashMap<Place, usize> = HashMap::new();
    for sticker in &stickers {
        for &(is_distant, number) in &sticker.places {
            let below = geometry.list(is_distant)[number].clone();
            let first_index = geometry.indices.len();
            let change = materials.materials[sticker.material].transform;
            for piece in sticker.pieces(geometry, below.indices.clone(), change) {
                let first = geometry.vertices.len() as u32;
                for next in 2..piece.len() as u32 {
                    geometry
                        .indices
                        .extend([first, first + next - 1, first + next]);
                }
                geometry.vertices.extend(piece);
            }
            let indices = first_index..geometry.indices.len();
            if indices.is_empty() {
                continue;
            }
            let layer = layers.entry((is_distant, number)).or_default();
            *layer += 1;
            let layer = *layer;
            let corners = geometry.indices[indices.clone()].iter();
            let corners = corners.map(|n| Vec3::from(geometry.vertices[*n as usize].position));
            let center = corners.sum::<Vec3>() / indices.len() as f32;
            let is_on_glass = matches!(below.kind, Kind::Transparent { .. });
            geometry.list(is_distant).push(Surface {
                entity: sticker.owner.or(below.entity),
                material: sticker.material,
                kind: sticker.kind,
                indices,
                // Then it comes right after the glass.
                center: if is_on_glass { below.center } else { center },
                layer,
                is_on_glass,
                ..below
            });
        }
    }
}

/// The stickers with a list of faces, in their order.
fn find(
    geometry: &Geometry,
    map: &Map,
    materials: &Materials,
    warnings: &mut Warnings,
) -> Vec<Sticker> {
    let mut places = HashMap::new();
    for (is_distant, list) in [(false, &geometry.surfaces), (true, &geometry.distant)] {
        let numbers = list.iter().enumerate();
        places.extend(numbers.map(|(n, surface)| (surface.face, (is_distant, n))));
    }

    // A higher order comes later, and so does what the map names later. Both are a GUESS: the
    // description only says that there is an order.
    let mut overlays: Vec<_> = map.overlays.iter().collect();
    overlays.sort_by_key(|overlay| overlay.render_order);
    let mut stickers = Vec::new();
    for overlay in overlays {
        let Some(info) = overlay.texture_info.map(|n| &map.texture_infos[n]) else {
            continue;
        };
        let (_, kind) = materials.of_surface(info);
        if matches!(kind, Kind::NotDrawn | Kind::Sky { .. }) {
            continue;
        }
        match halves(overlay) {
            Ok(halves) => stickers.push(Sticker {
                halves,
                normal: overlay.normal.into(),
                material: materials.number(info),
                kind,
                // Not all of them are shown.
                places: overlay
                    .faces
                    .iter()
                    .filter_map(|face| places.get(face).copied())
                    .collect(),
                owner: None,
            }),
            Err(reason) => warnings.add("stickers that cannot be placed", || {
                format!("{}: {reason}", overlay.id)
            }),
        }
    }
    stickers
}

impl Sticker {
    /// The polygons that lie on these triangles. `change` is that of the coordinates of the texture.
    pub fn pieces(
        &self,
        geometry: &Geometry,
        below: Range<usize>,
        change: Option<Transform>,
    ) -> Vec<Vec<Vertex>> {
        let mut pieces = Vec::new();
        for triangle in geometry.indices[below].as_chunks::<3>().0 {
            let corners = triangle.map(|corner| geometry.vertices[corner as usize]);
            let [a, b, c] = corners.map(|corner| Vec3::from(corner.position));
            if (c - a).cross(b - a).normalize_or_zero().dot(self.normal) < STEEPEST {
                continue;
            }
            for half in &self.halves {
                let piece = half.cut_out(&corners).into_iter().map(|corner| {
                    let position = Vec3::from(corner.position);
                    let uv = half.uv(position);
                    let uv = change.map_or(uv, |change| transform(change, uv));
                    Vertex {
                        position: (position + self.normal * LIFT).into(),
                        uv: uv.into(),
                        normal_uv: uv.into(),
                        // Its own directions are not those of the light.
                        light_step: 0.0,
                        blend: 0.0,
                        ..corner
                    }
                });
                pieces.push(piece.collect());
            }
        }
        pieces
    }
}

/// One of the two triangles that make up a sticker. That the texture is stretched over each of them
/// evenly is a GUESS. It matters only for stickers that are no parallelograms.
pub(crate) struct Half {
    origin: Vec3,
    axes: [Vec3; 2],
    /// In the plane of the sticker. The first and the last lie on the line between the halves.
    corners: [Vec2; 3],
    uvs: [Vec2; 3],
    /// Lines around it: a point on each, its direction, and the side the triangle lies on.
    borders: [(Vec2, Vec2, f32); 3],
}

/// Fails if the numbers of the overlay make no sense. A half without an area is left out.
fn halves(overlay: &Overlay) -> Result<Vec<Half>, String> {
    let is_usable = |value: &f32| value.abs() <= MOST;
    let all = [overlay.u, overlay.v];
    if !(overlay.corners.as_flattened().iter())
        .chain(all.as_flattened())
        .all(is_usable)
    {
        return Err("its corners are too far away".to_owned());
    }
    let [first, second, third, fourth] = overlay.corners.map(|corner| corner[2]);
    let u = Vec3::new(first, second, third);
    let normal = Vec3::from(overlay.normal);
    let is_unit = |axis: Vec3| (axis.length() - 1.0).abs() < 0.01;
    if !is_unit(u) || !is_unit(normal) || u.dot(normal).abs() > 0.01 {
        return Err("its axes are not at right angles".to_owned());
    }
    let is_turned = fourth == 1.0;
    let v = normal.cross(u) * if is_turned { -1.0 } else { 1.0 };

    let corners = overlay.corners.map(|[x, y, _]| Vec2::new(x, y));
    let ([u0, u1], [v0, v1]) = (overlay.u, overlay.v);
    let uvs = [[u0, v0], [u0, v1], [u1, v1], [u1, v0]].map(Vec2::from);
    Ok(split(overlay.origin.into(), [u, v], corners, uvs))
}

/// The two triangles between four corners in the plane of a sticker.
pub(crate) fn split(
    origin: Vec3,
    axes: [Vec3; 2],
    corners: [Vec2; 4],
    uvs: [Vec2; 4],
) -> Vec<Half> {
    let border = |from: usize, to: usize, inside: usize| {
        let direction = (corners[to] - corners[from]).normalize_or_zero();
        let side = direction.perp_dot(corners[inside] - corners[from]);
        (corners[from], direction, side)
    };
    let half = |other: usize| Half {
        origin,
        axes,
        corners: [0, other, 2].map(|n| corners[n]),
        uvs: [0, other, 2].map(|n| uvs[n]),
        // The line that both share is the same for both, or there would be gaps along it.
        borders: [
            border(0, 2, other),
            border(0, other, 2),
            border(2, other, 0),
        ],
    };
    let mut halves = vec![half(1), half(3)];
    halves.retain(|half| half.borders.iter().all(|(_, _, side)| *side != 0.0));
    halves
}

impl Half {
    fn place(&self, position: Vec3) -> Vec2 {
        Vec2::from(self.axes.map(|axis| axis.dot(position - self.origin)))
    }

    /// The part of a triangle that lies inside, seen along the normal. Empty if there is none.
    fn cut_out(&self, triangle: &[Vertex; 3]) -> Vec<Vertex> {
        let mut points = triangle.to_vec();
        for (start, direction, side) in self.borders {
            let inside = |point: &Vertex| {
                let place = self.place(point.position.into());
                direction.perp_dot(place - start) * side.signum()
            };
            let mut rest = Vec::new();
            for (n, a) in points.iter().enumerate() {
                let b = &points[(n + 1) % points.len()];
                let (at_a, at_b) = (inside(a), inside(b));
                if at_a >= 0.0 {
                    rest.push(*a);
                }
                if at_a * at_b < 0.0 {
                    // In the same order for both triangles that share this edge: then the result is
                    // the same to the last bit, and there is no gap between them.
                    rest.push(if a.position < b.position {
                        mix(a, b, at_a / (at_a - at_b))
                    } else {
                        mix(b, a, at_b / (at_b - at_a))
                    });
                }
            }
            points = rest;
        }
        points
    }

    fn uv(&self, position: Vec3) -> Vec2 {
        let [a, b, c] = self.corners;
        let [to_b, to_c, to_point] = [b, c, self.place(position)].map(|point| point - a);
        let area = to_b.perp_dot(to_c);
        let [of_b, of_c] = [to_point.perp_dot(to_c), to_b.perp_dot(to_point)].map(|s| s / area);
        let [a, b, c] = self.uvs;
        a + (b - a) * of_b + (c - a) * of_c
    }
}

/// A point on the edge between two others. Everything about it changes evenly along the edge.
fn mix(a: &Vertex, b: &Vertex, share: f32) -> Vertex {
    fn between<const N: usize>(a: [f32; N], b: [f32; N], share: f32) -> [f32; N] {
        std::array::from_fn(|n| a[n] + (b[n] - a[n]) * share)
    }
    Vertex {
        position: between(a.position, b.position, share),
        normal: between(a.normal, b.normal, share),
        light: between(a.light, b.light, share),
        ..*a
    }
}
