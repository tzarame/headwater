//! Light for models: from the samples in the leaves of the map, and straight from its lamps. Also
//! what changes in the light of everything when lamps are switched.
//! Rules: `docs/formats/bsp-v20.md`, section 12.

use std::cell::Cell;

use glam::Vec3;
use headwater_formats::bsp::{self, AmbientSample, Bounds, Brush, Child, LampKind, Leaf, Map};

use crate::geometry::{Geometry, corners};
use crate::light::{self, Area, Changing, Styles};
use crate::materials::{Kind, kind_from_flags};
use crate::sky::{SOLID, leaf_at};

/// Light that falls on surfaces that look to +x, -x, +y, -y, +z and -z, where 1 leaves a texture as
/// it is painted.
pub type Cube = [[f32; 3]; 6];

/// For maps without any light for models.
const GREY: Light = Light {
    cube: [[0.5; 3]; 6],
    lamps: [None; MOST_LAMPS],
    more: [None; MORE_LAMPS],
};

/// How many lamps light a model exactly. Weaker ones join its cube, as in the game. With four the
/// pictures are no nearer to those of the game.
const MOST_LAMPS: usize = 2;

/// With rays that many others keep a place of their own, for their shadows. OUR CHOICE: each one costs a
/// ray for each pixel.
const MORE_LAMPS: usize = 2;
/// And only if they are so strong beside the strongest one: nobody sees the shadow of a weaker lamp.
const LEAST_OF_MORE: f32 = 0.1;
/// With rays a lamp counts if it reaches any of these places around the one where the light is taken, in
/// units. Rays tell then which part of the thing it does not reach. OUR CHOICE: about half of a person.
const AROUND: [Vec3; 4] = [
    Vec3::new(16.0, 16.0, 25.0),
    Vec3::new(-16.0, -16.0, 25.0),
    Vec3::new(16.0, -16.0, -20.0),
    Vec3::new(-16.0, 16.0, -20.0),
];
/// Only for so many of the strongest: a map can have hundreds, and each way costs work.
const MOST_AROUND: usize = 6;

/// Weaker lamps are left out before anything is known about shadows. The unit is that of [`Cube`].
const LEAST_LIGHT: f32 = 0.001;

/// Solid pieces of a ray that are shorter than this do not stop it, in units: lamps and models
/// touch walls.
const TOLERANCE: f32 = 0.05;
/// The same for brushes in leaves that are not solid.
const BRUSH_TOLERANCE: f32 = 0.5;

/// How far from a face of the sky a ray may end to have met it, in units.
const SKY_TOLERANCE: f32 = 0.5;

/// Longer than any way through a map.
const FAR: f32 = 100_000.0;

/// How much a damaged map can keep the engine busy while it is loaded and in each frame, in steps
/// through its tree and its lists. Maps of the game need a hundredth of it.
const MOST_WORK: usize = 400_000_000;
const MOST_WORK_OF_FRAME: usize = 4_000_000;

/// A lamp the way `model.frag` takes it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Lamp {
    pub place: [f32; 3],
    /// [`SUN`], [`POINT`] or [`CONE`].
    pub kind: f32,
    pub color: [f32; 3],
    pub exponent: f32,
    pub direction: [f32; 3],
    pub inner: f32,
    pub falloff: [f32; 3],
    pub outer: f32,
}

pub const SUN: f32 = 0.0;
pub const POINT: f32 = 1.0;
/// Weaker to the sides and dark behind.
pub const CONE: f32 = 2.0;
/// A piece of a surface: dark behind its plane, and to models as bright on all sides before it. Only the
/// walls have it weaker to the sides (`docs/formats/bsp-v20.md`, 12.3).
pub const SURFACE: f32 = 3.0;

impl Lamp {
    /// `None` for light that the samples in the leaves hold already.
    fn new(lamp: &bsp::Lamp, styles: &Styles) -> Option<Self> {
        let cone = Self {
            place: lamp.place,
            kind: CONE,
            color: lamp.power.map(|power| power * styles.of(lamp.style)),
            // How a spot without one fades is unknown, evenly is a choice of the engine.
            exponent: if lamp.exponent > 0.0 {
                lamp.exponent
            } else {
                1.0
            },
            direction: lamp.direction,
            inner: lamp.inner,
            falloff: lamp.falloff,
            outer: lamp.outer,
        };
        match lamp.kind {
            LampKind::Sky | LampKind::Surface { is_weak: true } => None,
            LampKind::Surface { is_weak: false } => Some(Self {
                kind: SURFACE,
                falloff: [0.0, 0.0, 1.0],
                ..cone
            }),
            LampKind::Point => Some(Self {
                kind: POINT,
                ..cone
            }),
            LampKind::Spot => Some(cone),
            LampKind::Sun => Some(Self { kind: SUN, ..cone }),
        }
    }

    /// The direction to the lamp, and its light on a surface at `point` that faces it, without
    /// shadows. The same as `light_of` in `model.frag`, but a point behind a [`SURFACE`] has its light
    /// too: parts of the model there can be before it.
    pub fn light(&self, point: Vec3) -> (Vec3, Vec3) {
        let (color, direction) = (Vec3::from(self.color), Vec3::from(self.direction));
        if self.kind == SUN {
            return (-direction, color);
        }
        let way = Vec3::from(self.place) - point;
        let distance = way.length().max(1.0);
        let toward = way / distance;
        let fall = Vec3::from(self.falloff).dot(Vec3::new(1.0, distance, distance * distance));
        if fall <= 0.0 {
            return (toward, Vec3::ZERO);
        }
        let mut share = 1.0 / fall;
        if self.kind == CONE {
            let facing = -toward.dot(direction);
            share *= if facing <= self.outer {
                0.0
            } else if facing >= self.inner {
                facing.max(0.0)
            } else {
                let edge = (facing - self.outer) / (self.inner - self.outer);
                facing.max(0.0) * edge.powf(self.exponent)
            };
        }
        (toward, color * share)
    }

    /// Whether it is a [`SURFACE`] that has this point behind it.
    fn has_behind(&self, point: Vec3) -> bool {
        let way = point - Vec3::from(self.place);
        self.kind == SURFACE && way.dot(self.direction.into()) <= 0.0
    }
}

/// The light at one place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Light {
    pub cube: Cube,
    /// Numbers in [`Lighting::lamps`] of those that reach the place and shine there the most.
    pub lamps: [Option<usize>; MOST_LAMPS],
    /// The next ones, if [`Lighting::has_rays`]. Otherwise they are in the cube.
    pub more: [Option<usize>; MORE_LAMPS],
}

/// What is different in the picture after lamps were switched.
#[derive(Debug, Default)]
pub struct Switched {
    /// Of [`Geometry::light`].
    pub areas: Vec<Area>,
    /// All of them, with the light that they give now.
    pub lamps: Vec<Lamp>,
    /// Numbers in [`Props::instances`](crate::props::Props::instances) and their light.
    pub instances: Vec<(usize, Light)>,
}

/// A model that never moves, so the same lamps reach it all the time.
struct Still<'a> {
    /// In [`Props::instances`](crate::props::Props::instances).
    number: usize,
    /// Where its light is taken from.
    leaf: &'a Leaf,
    point: Vec3,
    /// All that reach it when they shine as bright as they can. Without them each switch would
    /// have to look for walls again.
    lamps: Vec<usize>,
}

/// Tells the light at any place of a map.
pub struct Lighting<'a> {
    pub(crate) map: &'a Map,
    /// Faces that show the sky: normal and corners.
    sky: Vec<(Vec3, Vec<Vec3>)>,
    styles: Styles,
    /// Those that are not in the samples, with the light that they give now.
    pub lamps: Vec<Lamp>,
    /// For each of these its record in the map.
    pub(crate) records: Vec<&'a bsp::Lamp>,
    /// What does not move but changes when lamps are switched.
    still: Vec<Still<'a>>,
    faces: Vec<Changing>,
    switched: Option<Switched>,
    /// See [`MOST_WORK`].
    work_left: Cell<usize>,
    /// Whether rays look for the shadows of lamps in each pixel.
    pub(crate) has_rays: bool,
}

impl<'a> Lighting<'a> {
    /// As it is when the map starts.
    pub(crate) fn new(map: &'a Map) -> Self {
        let world = map.faces[map.models[0].faces.clone()].iter();
        let sky = world.filter(|face| {
            let info = face.texture_info.map(|info| &map.texture_infos[info]);
            let kind = info.and_then(|info| kind_from_flags(info.flags));
            matches!(kind, Some(Kind::Sky { .. })) && !face.polygon.is_empty()
        });
        let sky = sky.map(|face| (map.planes[face.plane].normal.into(), corners(map, face)));
        let styles = Styles::at_start(map);
        let lamps = map.lamps.iter();
        let lamps = lamps.filter_map(|record| Some((Lamp::new(record, &styles)?, record)));
        let (lamps, records) = lamps.unzip();
        Self {
            map,
            sky: sky.collect(),
            styles,
            lamps,
            records,
            still: Vec::new(),
            faces: Vec::new(),
            switched: None,
            work_left: Cell::new(MOST_WORK),
            has_rays: false,
        }
    }

    /// From now on [`Self::switch`] also tells what changes in this geometry of the same map.
    pub(crate) fn watch(&mut self, geometry: &Geometry) {
        // It also limits how much is kept. Maps of the game need 3 million.
        self.work_left.set(MOST_WORK / 10);
        let instances = geometry.props.instances.iter().enumerate();
        let still = instances.filter_map(|(number, instance)| {
            let (leaf, point) = self.place(instance.lit_at?)?;
            self.work(self.lamps.len())?;
            let is_reaching = |&number: &usize| {
                let color = self.records[number].power;
                let brightest = Lamp {
                    color,
                    ..self.lamps[number]
                };
                brightest.light(point).1.max_element() >= LEAST_LIGHT && self.reaches(number, point)
            };
            let all = 0..self.lamps.len();
            let mut changing = all.clone().filter(|n| self.records[*n].style != 0);
            changing.any(|number| is_reaching(&number)).then(|| Still {
                number,
                leaf,
                point,
                lamps: all.filter(is_reaching).collect(),
            })
        });
        self.still = still.collect();
        self.faces = geometry.light.changing.clone();
    }

    /// Tells how bright the lamps of some styles are now: the style, whether it is on, and its
    /// pattern. Returns whether anything is different.
    pub(crate) fn switch<'t>(
        &mut self,
        lamps: impl IntoIterator<Item = (u8, (bool, &'t str))>,
    ) -> bool {
        let mut now = self.styles.clone();
        for (style, (is_on, pattern)) in lamps {
            now.set(style, is_on, pattern);
        }
        if now == self.styles {
            return false;
        }
        let before = std::mem::replace(&mut self.styles, now);
        let areas = self.faces.iter();
        let areas = areas.filter_map(|face| face.area(self.map, &before, &self.styles));
        let areas: Vec<_> = areas.collect();
        for (lamp, record) in self.lamps.iter_mut().zip(&self.records) {
            lamp.color = record
                .power
                .map(|power| power * self.styles.of(record.style));
        }
        let is_changed = |lamp: &usize| {
            let style = self.records[*lamp].style;
            before.of(style) != self.styles.of(style)
        };
        let changed = self.still.iter();
        let changed = changed.filter(|still| still.lamps.iter().any(is_changed));
        let instances = changed.map(|still| {
            let lamps = self.strongest(still.lamps.iter().copied(), still.point);
            let light = self.sum(still.leaf, still.point, lamps.into_iter());
            (still.number, light)
        });
        let instances: Vec<_> = instances.collect();
        // The last one may not have been fetched yet.
        let switched = self.switched.get_or_insert_default();
        switched.areas.extend(areas);
        switched.instances.extend(instances);
        switched.lamps.clone_from(&self.lamps);
        true
    }

    /// How bright lamps of a style are now.
    pub(crate) fn bright(&self, style: i32) -> f32 {
        self.styles.of(style)
    }

    /// What [`Self::switch`] has changed since the last call.
    pub(crate) fn take_switched(&mut self) -> Option<Switched> {
        self.switched.take()
    }

    /// Limits the work until the next call.
    pub(crate) fn start_frame(&self) {
        self.work_left.set(MOST_WORK_OF_FRAME);
    }

    /// `None` if there is no work left, see [`MOST_WORK`].
    fn work(&self, amount: usize) -> Option<()> {
        let left = self.work_left.get().checked_sub(amount);
        self.work_left.set(left.unwrap_or(0));
        left.map(|_| ())
    }

    /// Whether the last light can lack lamps because there was no work left.
    pub(crate) fn is_tired(&self) -> bool {
        self.work_left.get() == 0
    }

    /// The light at a point of the map, `None` where there is none, inside of something solid.
    pub(crate) fn here(&self, point: Vec3) -> Option<Light> {
        let here = &self.map.leaves[leaf_at(self.map, point)];
        (!here.ambient_samples.is_empty()).then(|| self.light(here, point))
    }

    /// The light at a point of the map, or in the nearest leaf that has any.
    pub(crate) fn at(&self, point: Vec3) -> Light {
        let place = self.place(point);
        place.map_or(GREY, |(leaf, point)| self.light(leaf, point))
    }

    /// The nearest leaf that has light, and the point in it.
    fn place(&self, point: Vec3) -> Option<(&'a Leaf, Vec3)> {
        let here = &self.map.leaves[leaf_at(self.map, point)];
        if here.ambient_samples.is_empty() {
            self.nearest(point)
        } else {
            Some((here, point))
        }
    }

    fn light(&self, leaf: &Leaf, point: Vec3) -> Light {
        let is_rested = self.work(self.lamps.len()).is_some();
        let all = if is_rested { 0..self.lamps.len() } else { 0..0 };
        let lamps = self.strongest(all, point).into_iter().enumerate();
        let lamps = lamps.filter(|(rank, lamp)| {
            let has_around = self.has_rays && *rank < MOST_AROUND;
            let mut around = AROUND.iter().filter(|_| has_around);
            self.reaches(lamp.1, point) || around.any(|way| self.reaches(lamp.1, point + *way))
        });
        self.sum(leaf, point, lamps.map(|(_, lamp)| lamp))
    }

    /// Those of some lamps that count at a point if no wall is between: how strong, the number, the
    /// direction to it and its light.
    fn strongest(
        &self,
        lamps: impl Iterator<Item = usize>,
        point: Vec3,
    ) -> Vec<(f32, usize, Vec3, Vec3)> {
        let lamps = lamps.filter_map(|number| {
            let (toward, color) = self.lamps[number].light(point);
            let strength = color.max_element();
            (strength >= LEAST_LIGHT).then_some((strength, number, toward, color))
        });
        let mut lamps: Vec<_> = lamps.collect();
        lamps.sort_by(|a, b| b.0.total_cmp(&a.0));
        lamps
    }

    /// Whether no wall is between a lamp and a point.
    /// One ray for the whole model is a HYPOTHESIS.
    pub(crate) fn reaches(&self, lamp: usize, point: Vec3) -> bool {
        let record = self.records[lamp];
        let place = Vec3::from(record.place);
        let end = match record.kind {
            LampKind::Sun => return self.is_sky_toward(point, Vec3::from(record.direction)),
            // It lies in its surface.
            LampKind::Surface { .. } => place + Vec3::from(record.direction),
            _ => place,
        };
        self.first_solid(point, end).is_none()
    }

    /// Whether the walls of the map let one see a point, or at least come this near to it.
    pub(crate) fn is_clear(&self, eyes: Vec3, point: Vec3, near: f32) -> bool {
        let hit = self.first_solid(eyes, point);
        hit.is_none_or(|place| place.distance(point) <= near)
    }

    /// The light in a leaf together with that of the lamps that reach the point, the strongest
    /// first.
    fn sum(
        &self,
        leaf: &Leaf,
        point: Vec3,
        lamps: impl Iterator<Item = (f32, usize, Vec3, Vec3)>,
    ) -> Light {
        let mut light = Light {
            cube: self.mix(leaf, point),
            ..Light::default()
        };
        let mut strongest = 0.0_f32;
        for (rank, (strength, number, toward, color)) in lamps.enumerate() {
            strongest = strongest.max(strength);
            let has_more = self.has_rays && strength > LEAST_OF_MORE * strongest;
            let more = light.more.iter_mut().filter(|_| has_more);
            if let Some(place) = light.lamps.iter_mut().chain(more).nth(rank) {
                *place = Some(number);
                continue;
            }
            if self.lamps[number].has_behind(point) {
                continue;
            }
            for (axis, sides) in light.cube.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let side = &mut sides[usize::from(toward[axis] < 0.0)];
                *side = (Vec3::from(*side) + color * toward[axis].abs()).into();
            }
        }
        light
    }

    /// `None` if no leaf has light.
    fn nearest(&self, point: Vec3) -> Option<(&'a Leaf, Vec3)> {
        self.work(self.map.leaves.len())?;
        // Those without a cluster belong to doors and the like, and some lie around everything.
        let leaves = self.map.leaves.iter();
        let leaves = leaves.filter(|leaf| leaf.cluster.is_some());
        let lit = leaves.filter(|leaf| !leaf.ambient_samples.is_empty());
        let nearest = lit.min_by(|a, b| {
            let distance = |leaf: &Leaf| {
                leaf.bounds.map_or(f32::MAX, |bounds| {
                    let [min, max] = box_of(bounds);
                    point.distance_squared(point.clamp(min, max))
                })
            };
            distance(a).total_cmp(&distance(b))
        })?;
        let [min, max] = nearest.bounds.map_or([point; 2], box_of);
        let border = point.clamp(min, max);
        let is_solid = self.map.leaves[leaf_at(self.map, border)].contents & SOLID != 0;
        // The box around the leaf can reach into walls.
        let point = if is_solid { min.midpoint(max) } else { border };
        Some((nearest, point))
    }

    /// Whether the way against `direction` meets the sky before anything else.
    fn is_sky_toward(&self, point: Vec3, direction: Vec3) -> bool {
        let hit = self.first_solid(point, point - direction * FAR);
        hit.is_some_and(|place| {
            // A solid leaf can hold a wall and the sky behind it, so only faces tell.
            self.sky.iter().any(|(normal, corners)| {
                let next = corners.iter().cycle().skip(1);
                let mut edges = corners.iter().zip(next);
                normal.dot(place - corners[0]).abs() < SKY_TOLERANCE
                    && edges.all(|(a, b)| {
                        // Clockwise, when seen from the front.
                        let outwards = normal.cross(b - a).normalize_or_zero();
                        outwards.dot(place - a) < SKY_TOLERANCE
                    })
            })
        })
    }

    /// A place where the way between two points enters something solid: the first solid leaf, or a
    /// brush in a leaf before it. Many walls are only such brushes. Models, displacements and
    /// entities do not count.
    fn first_solid(&self, start: Vec3, end: Vec3) -> Option<Vec3> {
        let map = self.map;
        // Parts of the way, the nearest last.
        let mut waiting = vec![(map.models[0].root, start, end)];
        while let Some((mut child, from, mut to)) = waiting.pop() {
            let leaf = loop {
                let node = match child {
                    Child::Leaf(leaf) => break leaf,
                    Child::Node(node) => &map.nodes[node],
                };
                if self.work(1).is_none() {
                    // As if a wall stood right here.
                    return Some(from);
                }
                let plane = &map.planes[node.plane];
                let [a, b] = [from, to].map(|p| Vec3::from(plane.normal).dot(p) - plane.distance);
                let near = usize::from(a <= 0.0);
                if (a > 0.0) != (b > 0.0) {
                    let middle = from.lerp(to, a / (a - b));
                    waiting.push((node.children[1 - near], middle, to));
                    to = middle;
                }
                child = node.children[near];
            };
            let leaf = &map.leaves[leaf];
            if leaf.contents & SOLID != 0 {
                if from.distance(to) > TOLERANCE {
                    return Some(from);
                }
                continue;
            }
            for &brush in &map.leaf_brushes[leaf.brushes.clone()] {
                let brush = &map.brushes[usize::from(brush)];
                if self.work(brush.sides.len()).is_none() {
                    return Some(from);
                }
                if let Some(place) = self.enter(brush, start, end) {
                    return Some(place);
                }
            }
        }
        None
    }

    /// Where the way between two points enters a solid brush. `None` if it starts inside: models
    /// lie half in the ground.
    fn enter(&self, brush: &Brush, start: Vec3, end: Vec3) -> Option<Vec3> {
        if brush.contents & SOLID == 0 {
            return None;
        }
        let (mut first, mut last) = (0.0_f32, 1.0_f32);
        let mut is_outside = false;
        for side in &self.map.brush_sides[brush.sides.clone()] {
            let plane = &self.map.planes[side.plane];
            let [a, b] = [start, end].map(|p| Vec3::from(plane.normal).dot(p) - plane.distance);
            if a > 0.0 {
                is_outside = true;
                if b >= 0.0 {
                    return None;
                }
                first = first.max(a / (a - b));
            } else if b > 0.0 {
                last = last.min(a / (a - b));
            }
        }
        let is_long = (last - first) * start.distance(end) > BRUSH_TOLERANCE;
        (is_outside && is_long).then(|| start.lerp(end, first))
    }

    /// The samples of a leaf, the nearer ones more. `docs/formats/bsp-v20.md`, 12.3.
    fn mix(&self, leaf: &Leaf, point: Vec3) -> Cube {
        /// In units of the map. Without it the light would jump next to a sample.
        const SOFTNESS: f32 = 32.0;
        let samples = &self.map.ambient_samples[leaf.ambient_samples.clone()];
        let bounds = leaf.bounds.map(box_of);
        let weight = |sample: &AmbientSample| {
            bounds.map_or(1.0, |[min, max]| {
                let share = Vec3::from(sample.position.map(f32::from)) / 255.0;
                let place = min + (max - min) * share;
                1.0 / (point.distance_squared(place) + SOFTNESS * SOFTNESS)
            })
        };
        let all: f32 = samples.iter().map(weight).sum();
        let mut sum = Cube::default();
        for sample in samples {
            let share = weight(sample) / all;
            for (side, color) in sum.iter_mut().zip(sample.cube) {
                let color = light::colors(color);
                *side = [0, 1, 2].map(|n| side[n] + color[n] * share);
            }
        }
        sum
    }
}

fn box_of(bounds: Bounds) -> [Vec3; 2] {
    bounds.map(|corner| Vec3::from(corner.map(f32::from)))
}
