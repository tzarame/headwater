//! Models that never move and hide the lamps behind them, a column or a cupboard. Their bodies are no help: that of
//! a fence is a whole wall, and everybody sees lamps through it. So only triangles count that let nothing
//! through. The same for the terrain, which the tree of the map does not know. `docs/formats/materials.md`, 10.11.

use std::collections::HashMap;
use std::ops::Range;

use glam::{Mat3, Vec3};
use headwater_formats::bsp::Map;

use crate::geometry::Geometry;
use crate::materials::Kind;
use crate::sky::{SOLID, leaf_at};

/// What is as near to a lamp as this carries it, or is a part of it.
pub const CARRIER: f32 = 24.0;
/// No lamp stands deeper in a wall than this, in units: OUR CHOICE.
const DEEPEST: u32 = 64;

struct Place {
    center: Vec3,
    /// Of a ball around the center.
    radius: f32,
    turn: Mat3,
    origin: Vec3,
    /// From here on it is not seen and hides nothing.
    gone: f32,
    /// It carries lamps that are as near to it as this.
    carries: f32,
    corners: Range<usize>,
}

#[derive(Default)]
pub struct Screens {
    /// Three for each triangle, in the space of their models.
    corners: Vec<Vec3>,
    places: Vec<Place>,
}

impl Screens {
    pub fn new(map: &Map, geometry: &Geometry) -> Self {
        let mut result = Self::default();
        let ground = geometry.surfaces.iter().filter(|surface| {
            let is_ground = map.faces[surface.face].displacement.is_some();
            is_ground && surface.layer == 0 && surface.kind == Kind::Opaque
        });
        for surface in ground {
            let first = result.corners.len();
            let numbers = geometry.indices[surface.indices.clone()].iter();
            let places = numbers.map(|n| Vec3::from(geometry.vertices[*n as usize].position));
            result.corners.extend(places);
            let corners = first..result.corners.len();
            let far = result.corners[corners.clone()].iter();
            let far = far.map(|corner| corner.distance(surface.center));
            result.places.push(Place {
                center: surface.center,
                radius: far.fold(0.0, f32::max),
                turn: Mat3::IDENTITY,
                origin: Vec3::ZERO,
                gone: f32::INFINITY,
                // It is a wall of the map and no body of a lamp.
                carries: 0.0,
                corners,
            });
        }
        let props = &geometry.props;
        // Several skins and lights share triangles.
        let mut known: HashMap<(usize, usize), Range<usize>> = HashMap::new();
        let surfaces = props.surfaces.iter().filter(|surface| {
            surface.kind == Kind::Opaque && !surface.is_distant && !surface.is_moving
        });
        for surface in surfaces.filter(|surface| !surface.instances.is_empty()) {
            let key = (surface.first_vertex, surface.indices.start);
            let corners = known.entry(key).or_insert_with(|| {
                let first = result.corners.len();
                let numbers = props.indices[surface.indices.clone()].iter();
                let places = numbers.map(|number| {
                    Vec3::from(props.vertices[surface.first_vertex + *number as usize].position)
                });
                result.corners.extend(places);
                first..result.corners.len()
            });
            for own in &props.instances[surface.instances.clone()] {
                let local = own.turn.transpose() * (own.center - own.origin);
                let far = result.corners[corners.clone()].iter();
                let far = far.map(|corner| corner.distance_squared(local));
                result.places.push(Place {
                    center: own.center,
                    radius: far.fold(0.0, f32::max).sqrt(),
                    turn: own.turn,
                    origin: own.origin,
                    gone: own.fade.map_or(f32::INFINITY, |[_, far]| far),
                    carries: CARRIER,
                    corners: corners.clone(),
                });
            }
        }
        result
    }

    /// Whether one of them is between the eyes and a lamp, and not as near to that as `near`.
    pub fn hide(&self, eyes: Vec3, lamp: Vec3, near: f32) -> bool {
        let way = lamp - eyes;
        let length = way.length();
        self.places.iter().any(|place| {
            let end = 1.0 - place.carries.max(near) / length;
            if end.is_nan() || end <= 0.0 {
                return false;
            }
            // Most are nowhere near.
            let nearest = (place.center - eyes).dot(way) / (length * length);
            let nearest = eyes + way * nearest.clamp(0.0, end);
            if nearest.distance_squared(place.center) > place.radius * place.radius
                || place.origin.distance(eyes) >= place.gone
            {
                return false;
            }
            let back = place.turn.transpose();
            let (from, way) = (back * (eyes - place.origin), back * way);
            let triangles = self.corners[place.corners.clone()].as_chunks::<3>().0;
            triangles
                .iter()
                .any(|corners| meets(from, way, corners).is_some_and(|share| share < end))
        })
    }
}

/// Where a lamp shines from as these eyes see it: some stand in a wall, and that one does not hide them.
pub fn out_of_wall(map: &Map, eyes: Vec3, lamp: Vec3) -> Vec3 {
    let is_solid = |point: Vec3| map.leaves[leaf_at(map, point)].contents & SOLID != 0;
    if !is_solid(lamp) {
        return lamp;
    }
    let ahead = (eyes - lamp).normalize_or_zero();
    let mut steps = (1..=DEEPEST).map(|far| lamp + ahead * far as f32);
    steps.find(|point| !is_solid(*point)).unwrap_or(lamp)
}

/// Which share of the way is left behind where it goes through a triangle, from whichever side.
fn meets(from: Vec3, way: Vec3, [a, b, c]: &[Vec3; 3]) -> Option<f32> {
    let (along, beside) = (*b - *a, *c - *a);
    let across = way.cross(beside);
    let size = along.dot(across);
    if size == 0.0 {
        return None;
    }
    let to = from - *a;
    let u = to.dot(across) / size;
    let around = to.cross(along);
    let v = way.dot(around) / size;
    let share = beside.dot(around) / size;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && share > 0.0).then_some(share)
}
