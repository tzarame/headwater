//! Swimming (`docs/behaviour/movement.md`, section 13). Nobody has measured it: all numbers and rules
//! are choices of that document, and they are kept with the others in [`crate::Numbers`].

use glam::{DVec2, DVec3};
use headwater_world::keep;
use headwater_world::placement::rotation;

use crate::collision::{Body, Collision};
use crate::ladder::Climb;
use crate::player::{Controls, GAP, Player};

/// Water around the feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Water {
    /// The height of its surface, also if there is a ceiling below that. Infinite if it is far away.
    pub surface: f64,
    /// How it carries along whoever swims in it.
    pub flow: DVec3,
}
keep!(struct Water { surface, flow });

/// Who looks down more steeply than this dives, in degrees. Others stay at the surface.
const DIVES: f32 = 15.0;
/// So near to where the eyes are above water one is at the surface, in units.
const AT_SURFACE: f64 = 2.0;
/// How many heights of an edge are tried.
const EDGES: u32 = 8;
/// So far one goes back, at most, to get around a lip that reaches over the water, in units.
const LIPS: [f64; 3] = [0.0, 8.0, 16.0];

impl Player {
    pub fn is_swimming(&self) -> bool {
        self.swims
    }

    /// How far the feet are below the surface, 0 without water.
    pub(crate) fn depth(&self) -> f64 {
        self.water
            .map_or(0.0, |water| water.surface - self.feet().z)
    }

    /// Water that is deeper than somebody who stands can walk in carries. It does so until there is a
    /// floor on which one can stand.
    pub(crate) fn find_water(&mut self, world: &Collision) {
        let depth = self.depth();
        let too_deep = self.numbers.wading_depth;
        self.swims = depth > too_deep
            || self.swims && depth > 0.0 && {
                let down = DVec3::NEG_Z * (too_deep - depth);
                let floor = world.sweep(self.body(), self.feet(), down);
                floor.is_none_or(|hit| !self.is_floor(hit.normal))
            };
    }

    pub(crate) fn swim(&mut self, controls: &Controls, time: f64, world: &Collision) {
        let Some(water) = self.water else {
            return;
        };
        self.leave_floor_with_speed();
        let numbers = self.numbers;
        let [forward, left] = controls.walk;
        // As high as this the eyes are just above the water.
        let left_to_top = water.surface - numbers.crouched_eyes + numbers.dry_eyes - self.feet().z;
        let is_at_surface = left_to_top < AT_SURFACE;
        // Whoever comes from a place to stand is a little deeper at first.
        let entry = numbers.wading_depth - numbers.crouched_eyes + numbers.dry_eyes;
        let is_held =
            left_to_top < entry + AT_SURFACE && controls.look[0] <= DIVES && controls.up >= 0.0;
        let pitch = controls.look[0].min(if is_held { 0.0 } else { f32::INFINITY });
        let ahead = DVec2::from_angle(f64::from(controls.look[1]).to_radians());
        if is_at_surface
            && forward > 0.0
            && controls.up > 0.0
            && let Some((below, there)) = self.edge(ahead, water.surface, world)
        {
            let back = below - self.feet();
            let way = there - below;
            let length = back.length() + way.truncate().length() + way.z.abs();
            self.climbs = Some(Climb::PullsUp(below, there, length / numbers.edge_time));
            self.leave_floor();
            return;
        }

        let wanted = rotation([pitch, controls.look[1], 0.0]) * glam::Vec3::new(forward, left, 0.0);
        let wanted = wanted.as_dvec3() + DVec3::Z * f64::from(controls.up);
        let (wanted, rate) = if wanted == DVec3::ZERO {
            (DVec3::NEG_Z * numbers.sinking_speed, numbers.stopping)
        } else {
            let mut wanted = wanted.clamp_length_max(1.0) * numbers.swimming_speed;
            if is_held {
                wanted.z = numbers.swimming_speed;
            }
            (wanted, numbers.speeding_up)
        };
        let mut velocity = self.velocity();
        velocity += (wanted - velocity) * (1.0 - (-rate * time).exp());
        if left_to_top < -AT_SURFACE {
            // The water has gone down, or a fast swimmer has come out of it.
            velocity.z = self.velocity().z.min(0.0) - numbers.gravity * time;
        } else {
            velocity.z = velocity.z.min(left_to_top / time - water.flow.z);
        }
        self.glide(velocity, water.flow, time, world);
    }

    /// One step out of the water: to the place `below`, up and then ahead, for there can be a walkway
    /// above the head.
    pub(crate) fn pull_up(&mut self, below: DVec3, there: DVec3, step: f64, world: &Collision) {
        let mut feet = self.feet();
        let height = there.z + 2.0 * GAP - feet.z;
        let rises = height > GAP;
        let aside = (if rises { below } else { there } - feet).with_z(0.0);
        let way = if rises && aside.length() < GAP {
            DVec3::Z * height.min(step)
        } else {
            aside.clamp_length_max(step)
        };
        let (share, _) = self.advance(world, &mut feet, way);
        self.move_to(feet);
        if share == 0.0 || !rises && aside.length() <= step {
            self.climbs = None;
        }
    }

    /// Where somebody at the surface gets out of the water: onto the lowest edge ahead that has room
    /// for somebody who crouches. The first place is where one goes up.
    fn edge(&self, ahead: DVec2, surface: f64, world: &Collision) -> Option<(DVec3, DVec3)> {
        let ahead = ahead.extend(0.0);
        let numbers = self.numbers;
        let start = self.feet();
        // Something thin finds the edge even below a low ceiling. There need not be a wall below it: the
        // walkways of `d1_canals_03` hang above the water.
        let probe = Body {
            height: 1.0,
            ..self.body()
        };
        let highest = surface + numbers.highest_edge;
        let rise = highest - start.z;
        // Far enough to stand on it, wherever the wall is.
        let onto = ahead * (numbers.edge_reach + 8.0);
        let floors = (1..=EDGES).filter_map(|n| {
            let height = DVec3::Z * (rise * f64::from(n) / f64::from(EDGES) + 2.0 * GAP);
            let from = start + height;
            let reached = world.sweep(probe, from, onto);
            let share = reached.map_or(1.0, |hit| hit.share - GAP / onto.length());
            let above = from + onto * share.max(0.0);
            let hit = world.sweep(probe, above, -height)?;
            let is_usable = world.is_free(probe, from) && self.is_floor(hit.normal);
            is_usable.then_some(above - height * hit.share + DVec3::Z * GAP)
        });
        let mut ways = floors.flat_map(|floor| LIPS.map(|back| (start - ahead * back, floor)));
        ways.find(|(below, floor)| {
            // The body gets there the same way: up and then ahead.
            let mut feet = start;
            self.advance(world, &mut feet, *below - start);
            self.advance(world, &mut feet, DVec3::Z * (floor.z - start.z));
            let aside = (*floor - feet).with_z(0.0);
            self.advance(world, &mut feet, aside);
            floor.z > surface - numbers.wading_depth && feet.distance(*floor) < 0.5
        })
    }
}
