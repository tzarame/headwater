//! Those who have died, and bodies that the map itself puts there: the simulation moves their parts.
//! `docs/behaviour/map-physics.md`, 3.8 and 1.4.
//!
//! What it leaves open is decided here:
//! - The pose of death is not shown for a moment before somebody falls. The parts get the speed that
//!   leads there: so nobody stands still for that long.
//! - A door passes through a part as soon as it has pressed itself too deep into it.
//! - How long a step may take is not looked at: the same steps have to give the same result. The number
//!   of those who move is what limits it.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, TICK, Who, between};
use headwater_world::acting::Show;
use headwater_world::keep;
use headwater_world::limp::{Limp as Seen, Ragdoll};

use crate::Game;
use crate::bodies::{Bodies, Handle, JointHandle, Tie};
use crate::damage::{Blow, harm};
use crate::decisions::*;
use crate::grenades::Charge;
use crate::object::{Id, Keys, Kind};
use crate::signals::steps;

/// Sides from which a blow can come, and the tables with the poses of death for them. Each has seven
/// frames.
const POSES: [&str; 4] = [
    "deathpose_front",
    "deathpose_left",
    "deathpose_back",
    "deathpose_right",
];
const FRAMES: f64 = 7.0;
/// The frame for each part of the body, by its number in [`headwater_world::limp::Part::group`].
const FRAME_OF_GROUP: [usize; 8] = [0, 1, 0, 2, 3, 4, 5, 6];

/// No part of somebody whom a bolt has pinned is nearer to the wall than this: about half as thick as one.
const PINNED_BEFORE: f64 = 4.0;
/// About as thick as a part.
const THICK: Body = Body {
    width: 4.0,
    height: 4.0,
};
const POINT: Body = Body {
    width: 0.1,
    height: 0.1,
};

/// Parts of a body that lies still in the way of nobody.
pub struct Limp {
    pub(crate) parts: Vec<Handle>,
    joints: Vec<Bend>,
    /// See [`Seen::bones`].
    bones: Vec<(usize, DAffine3)>,
    /// Where the parts are, and where they were one step earlier.
    places: Vec<DAffine3>,
    before: Vec<DAffine3>,
    born: u64,
    /// The steps in which it began to move and in which it was not calm for the last time. `None` while
    /// it sleeps.
    awake: Option<[u64; 2]>,
}
keep!(struct Limp { joints, bones, places, before, born, awake } new { parts: Vec::new() });

struct Bend {
    joint: JointHandle,
    limits: [[f64; 2]; 3],
    /// Those within which it was when it was made.
    wide: [[f64; 2]; 3],
}
keep!(struct Bend { limits, wide } new { joint: JointHandle::invalid() });

/// `phys_ragdollmagnet`.
pub struct Magnet {
    is_on: bool,
    force: f64,
    radius: f64,
    /// The other end of the line that pulls, from its own place.
    end: DVec3,
    /// Only whoever has this name, if there is one.
    target: String,
}
keep!(struct Magnet { is_on, force, radius, end, target });

impl Magnet {
    pub fn new(entity: &Entity, place: DAffine3) -> Self {
        let is_line = entity.flags() & 2 != 0;
        let end = entity.numbers::<3>("axis").filter(|_| is_line);
        let end = end.map(|end| {
            place
                .inverse()
                .transform_point3(DVec3::from(end.map(f64::from)))
        });
        Self {
            is_on: !entity.is_on("StartDisabled"),
            force: entity.number("force").unwrap_or_default(),
            radius: entity.number("radius").unwrap_or_default(),
            end: end.unwrap_or_default(),
            target: entity.name("target"),
        }
    }

    pub fn tell(&mut self, input: &str) -> bool {
        crate::logic::switch(&mut self.is_on, input)
    }

    /// The speed that it gives somebody of this mass whose middle is there.
    fn pull(&self, place: DAffine3, middle: DVec3, mass: f64) -> DVec3 {
        let [from, to] = [DVec3::ZERO, self.end].map(|end| place.transform_point3(end));
        let line = to - from;
        let share = (middle - from).dot(line) / line.length_squared().max(1e-9);
        let way = from + line * share.clamp(0.0, 1.0) - middle;
        if !self.is_on || way.length() > self.radius {
            return DVec3::ZERO;
        }
        let speed = MAGNET_SHARE * self.force / mass;
        way.normalize_or_zero() * speed.clamp(-FASTEST_BY_MAGNET, FASTEST_BY_MAGNET)
    }
}

/// Where a blow pushes somebody whose middle is there, and how hard, in kilograms times units a second.
pub fn push_of(blow: &Blow, middle: DVec3) -> DVec3 {
    let Some(from) = blow.from else {
        return DVec3::ZERO;
    };
    let way = (blow.at.unwrap_or(middle) - from).normalize_or_zero();
    let push = way * blow.weight() * PUSH_OF_DEATH;
    match blow.kind {
        kind if kind & harm::BLAST != 0 => push + DVec3::Z * push.length() * LIFT_OF_BLAST,
        kind if kind & (harm::BULLET | harm::CLUB | harm::CLAWS) != 0 => push,
        _ => DVec3::ZERO,
    }
}

/// How fast something goes and turns that gets from one place to another within this time.
fn speeds(from: DAffine3, to: DAffine3, seconds: f64) -> [DVec3; 2] {
    let turn = |place: DAffine3| place.to_scale_rotation_translation().1;
    let spin = turn(to) * turn(from).inverse();
    let spin = if spin.w < 0.0 { -spin } else { spin };
    [
        (to.translation - from.translation) / seconds,
        spin.to_scaled_axis() / seconds,
    ]
}

impl Limp {
    fn new(parts: Vec<Handle>, bones: Vec<(usize, DAffine3)>, now: u64) -> Self {
        Self {
            parts,
            joints: Vec::new(),
            bones,
            places: Vec::new(),
            before: Vec::new(),
            born: now,
            awake: Some([now; 2]),
        }
    }

    /// The joints that are still there, by their numbers.
    pub fn ties(&self, bodies: &Bodies) -> impl Iterator<Item = (usize, Tie)> {
        let joints = self.joints.iter().enumerate();
        joints.filter_map(|(n, bend)| Some((n, bodies.tie(bend.joint)?)))
    }

    /// The parts of somebody who has fallen before the save. Their places come later.
    pub fn make_parts(
        &mut self,
        id: Id,
        ragdoll: &Ragdoll,
        bodies: &mut Bodies,
    ) -> Result<(), String> {
        let is_whole = ragdoll.parts.len() == self.places.len();
        if !is_whole || self.before.len() != self.places.len() {
            return Err("a body has other parts".to_owned());
        }
        let parts = ragdoll.parts.iter().zip(&self.places).enumerate();
        let parts = parts.map(|(n, (part, place))| bodies.add_limb(id, n, part, *place));
        self.parts = parts.collect();
        Ok(())
    }

    pub fn set_joint(&mut self, number: usize, joint: JointHandle) -> Result<(), String> {
        let bend = self
            .joints
            .get_mut(number)
            .ok_or("a body has other joints")?;
        bend.joint = joint;
        Ok(())
    }

    /// Where it is seen this part of the way from the step before to the last one.
    pub fn seen(&self, share: f64) -> Seen<'_> {
        let parts = self.before.iter().zip(&self.places);
        Seen {
            parts: parts.map(|(a, b)| between(*a, *b, share)).collect(),
            bones: &self.bones,
        }
    }
}

impl Game {
    /// How many have fallen and are still there, and how many of them move.
    pub fn fallen(&self) -> [usize; 2] {
        let moves = |limp: &&Limp| !limp.parts.iter().all(|part| self.bodies.is_asleep(*part));
        [self.limps.len(), self.limps.values().filter(moves).count()]
    }

    /// Somebody who dies falls out of the movement of this moment, with this speed. `false` if the model
    /// cannot do that.
    pub(crate) fn fall(&mut self, id: Id, velocity: DVec3, blow: &Blow, push: DVec3) -> bool {
        let object = &self.objects[&id];
        let Some(body) = self.timing.bodies.get(&object.entity) else {
            return false;
        };
        let Some(ragdoll) = body.ragdoll.clone() else {
            return false;
        };
        if !self.has_room_to_fall() {
            return false;
        }
        let object = &self.objects[&id];
        let body = &self.timing.bodies[&object.entity];
        let place = object.place;
        let [before, now] = [0.0, 1.0].map(|moment| {
            let seconds = self.time(moment) - crate::seconds(object.born);
            body.bones(place, seconds, self.stance(id, moment).as_ref())
        });
        let part_of = |bones: &[DAffine3]| -> Vec<_> {
            let parts = ragdoll.parts.iter();
            parts.map(|part| bones[part.bone]).collect()
        };
        let places = part_of(&now);
        let hit = blow.at.unwrap_or(places[0].translation);
        let far = |place: &DAffine3| place.translation.distance_squared(hit);
        let numbers = 0..places.len();
        let struck = numbers.min_by(|a, b| far(&places[*a]).total_cmp(&far(&places[*b])));
        let struck = struck.unwrap_or(0);

        // Towards the pose of death.
        let away = blow.from.map(|from| place.inverse().transform_point3(from));
        let side = away.map_or(0.0, |way| way.y.atan2(way.x).to_degrees());
        let side = (side / 90.0).round().rem_euclid(4.0) as usize;
        let group = ragdoll.parts[struck].group as usize;
        let frame = FRAME_OF_GROUP.get(group).copied().unwrap_or(0);
        let mut stance = self.stance(id, 1.0).unwrap_or_default();
        stance.layers.push(Show {
            name: POSES[side],
            time: frame as f64 / (FRAMES - 1.0),
            share: TO_DEATH_POSE,
        });
        let seconds = self.time(1.0) - crate::seconds(object.born);
        let goal = part_of(&body.bones(place, seconds, Some(&stance)));

        let bones = body.carried(&ragdoll, &now);
        let before = part_of(&before);
        let middle = places[0].translation;
        let places = self.out_of_walls(middle, places);
        let mut limp = self.make_limp(id, &ragdoll, &places, bones);
        let masses: Vec<_> = limp
            .parts
            .iter()
            .map(|part| self.bodies.mass(*part))
            .collect();
        let mass = masses.iter().sum::<f64>();
        let own = self.objects[&id].name.clone();
        let pulls = self.magnets.iter().filter_map(|magnet| {
            let object = &self.objects[magnet];
            let Kind::Magnet(magnet) = &object.kind else {
                return None;
            };
            let is_meant = magnet.target.is_empty() || magnet.target == own;
            is_meant.then(|| magnet.pull(object.place, middle, mass))
        });
        let along = velocity + pulls.sum::<DVec3>() + push / 2.0 / mass;
        for (n, part) in limp.parts.iter().enumerate() {
            let [mut own, mut spin] = speeds(before[n], places[n], TICK.as_secs_f64());
            let to_pose = speeds(places[n], goal[n], DEATH_POSE_TIME);
            let [fastest, most_spin] = FASTEST_IN_MOVEMENT;
            spin = (spin + to_pose[1]).clamp_length_max(most_spin);
            own = (own + to_pose[0]).clamp_length_max(fastest);
            let mut velocity = along + own;
            if n == struck {
                velocity += push / 2.0 / masses[n];
            }
            // That is the speed of the bone, and it turns around its middle.
            velocity += spin.cross(self.bodies.middle(*part) - places[n].translation);
            let velocity = velocity.clamp_length_max(FASTEST_LIMB);
            self.bodies.set_velocity(*part, velocity, spin);
        }
        limp.awake = Some([self.now; 2]);
        self.limps.insert(id, limp);
        true
    }

    /// Lets a half of somebody fall out of the movement of this moment, with this speed. `half` is its body,
    /// which lies at the same place. `false` if one of the models cannot do that.
    pub(crate) fn fall_as(&mut self, half: Id, whole: Id, velocity: DVec3) -> bool {
        let object = &self.objects[&whole];
        let bodies = [whole, half].map(|id| self.timing.bodies.get(&self.objects[&id].entity));
        let [Some(from), Some(own)] = bodies else {
            return false;
        };
        let Some(ragdoll) = own.ragdoll.clone() else {
            return false;
        };
        let moments = [0.0, 1.0].map(|moment| {
            let seconds = self.time(moment) - crate::seconds(object.born);
            let stance = self.stance(whole, moment);
            own.like(from, &from.bones(object.place, seconds, stance.as_ref()))
        });
        let [Some(before), Some(now)] = moments else {
            return false;
        };
        let bones = own.carried(&ragdoll, &now);
        let part_of = |bones: &[DAffine3]| -> Vec<_> {
            let parts = ragdoll.parts.iter();
            parts.map(|part| bones[part.bone]).collect()
        };
        let (before, places) = (part_of(&before), part_of(&now));
        let places = self.out_of_walls(places[0].translation, places);
        self.take_limp_away(half);
        let limp = self.make_limp(half, &ragdoll, &places, bones);
        for (n, part) in limp.parts.iter().enumerate() {
            let [own, spin] = speeds(before[n], places[n], TICK.as_secs_f64());
            let [fastest, most_spin] = FASTEST_IN_MOVEMENT;
            let speed = velocity + own.clamp_length_max(fastest);
            let speed = speed.clamp_length_max(FASTEST_LIMB);
            self.bodies
                .set_velocity(*part, speed, spin.clamp_length_max(most_spin));
        }
        self.limps.insert(half, limp);
        true
    }

    /// Those who move, the slowest first, with the speed of their fastest part. Who has just begun to
    /// fall comes last.
    fn moving_limps(&self) -> Vec<(f64, Id)> {
        let moving = self.limps.iter().filter(|(_, limp)| limp.awake.is_some());
        let moving = moving.map(|(id, limp)| {
            let speeds = limp
                .parts
                .iter()
                .map(|part| self.bodies.velocity(*part).length());
            let is_new = self.now < limp.born + steps(LIMP_RESTS_AFTER);
            let speed = speeds.fold(0.0, f64::max);
            (if is_new { f64::INFINITY } else { speed }, *id)
        });
        let mut moving: Vec<_> = moving.collect();
        moving.sort_by(|a, b| a.0.total_cmp(&b.0));
        moving
    }

    fn stop_limp(&mut self, id: Id) {
        if let Some(mut limp) = self.limps.remove(&id) {
            self.put_to_sleep(&mut limp);
            self.limps.insert(id, limp);
        }
    }

    /// Whether one more may fall in parts. One who lies already has to stop for that, but nobody stops
    /// in the air.
    pub(crate) fn has_room_to_fall(&mut self) -> bool {
        let moving = self.moving_limps();
        if moving.len() < MOST_LIMP {
            return true;
        }
        let (speed, slowest) = moving[0];
        let lies = speed < LIMP_LIES;
        if lies {
            self.stop_limp(slowest);
        }
        lies
    }

    /// Lets a body fall that the map puts there, if it is one that can.
    pub(crate) fn lay_down(&mut self, id: Id) {
        let object = &self.objects[&id];
        let entity = &self.entities[object.entity];
        let Some(body) = self.timing.bodies.get(&object.entity) else {
            return;
        };
        let Some(ragdoll) = body.ragdoll.clone() else {
            return;
        };
        // Cars and carts are walls for the player, people never are.
        if entity.flags() & SMALL == 0 && !ragdoll.is_somebody {
            return;
        }
        let places = body.bones(object.place, 0.0, None);
        let bones = body.carried(&ragdoll, &places);
        let parts = ragdoll.parts.iter().map(|part| places[part.bone]);
        let parts: Vec<_> = parts.collect();
        let limp = self.make_limp(id, &ragdoll, &parts, bones);
        self.limps.insert(id, limp);
        self.set_solid(id, false);
        let whole = self.objects.get_mut(&id);
        let whole = whole.and_then(|object| object.body.take());
        whole.into_iter().for_each(|body| self.bodies.remove(body));
    }

    /// After the time before anybody sees the map all of them lie still.
    pub(crate) fn settle_limps(&mut self) {
        let mut limps = std::mem::take(&mut self.limps);
        for limp in limps.values_mut() {
            let places: Vec<_> = limp
                .parts
                .iter()
                .map(|part| self.bodies.place(*part))
                .collect();
            let far = places[0].translation.distance(limp.places[0].translation);
            if places.iter().all(|place| place.is_finite()) && far < SETTLES_WITHIN {
                limp.places = places;
                self.put_to_sleep(limp);
            } else {
                self.switch_off(limp);
            }
            limp.before.clone_from(&limp.places);
        }
        self.limps = limps;
    }

    /// Whoever is partly in a wall gets out of it on the side of the own middle.
    fn out_of_walls(&mut self, middle: DVec3, mut places: Vec<DAffine3>) -> Vec<DAffine3> {
        let down = DVec3::Z * THICK.height / 2.0;
        let before = self.world.set_who(Who::Thing);
        for place in &mut places {
            let way = place.translation - middle;
            if let Some(hit) = self.world.sweep(THICK, middle - down, way) {
                place.translation = middle + way * hit.share;
            }
        }
        self.world.set_who(before);
        places
    }

    fn make_limp(
        &mut self,
        id: Id,
        ragdoll: &Ragdoll,
        places: &[DAffine3],
        bones: Vec<(usize, DAffine3)>,
    ) -> Limp {
        let parts = ragdoll.parts.iter().enumerate();
        let parts = parts.map(|(n, part)| self.bodies.add_limb(id, n, part, places[n]));
        let mut limp = Limp::new(parts.collect(), bones, self.now);
        for tie in &ragdoll.ties {
            let bend = tie.bend(places).to_array();
            let wide = [0, 1, 2].map(|axis| {
                let [min, max] = tie.limits[axis];
                [min.min(bend[axis]), max.max(bend[axis])]
            });
            let ends = [tie.parent, tie.child].map(|part| limp.parts[part]);
            limp.joints.push(Bend {
                joint: self.bodies.join_limbs(ends, tie.rest, wide),
                limits: tie.limits,
                wide,
            });
        }
        limp.places = places.to_vec();
        limp.before = places.to_vec();
        limp
    }

    /// All of a body that has just been laid down gets this speed.
    pub(crate) fn throw_limp(&mut self, id: Id, velocity: DVec3) {
        for part in self.limps.get(&id).iter().flat_map(|limp| &limp.parts) {
            self.bodies.set_velocity(*part, velocity, DVec3::ZERO);
        }
    }

    /// Somebody who has just died is carried from one place to another one on a wall or a floor, and hangs there
    /// with the part that is nearest to it. `normal` leads away from that. Returns whether he does.
    pub(crate) fn pin_limp(&mut self, id: Id, from: DVec3, wall: DVec3, normal: DVec3) -> bool {
        let Some(mut limp) = self.limps.remove(&id) else {
            return false;
        };
        for (part, place) in limp.parts.iter().zip(&mut limp.places) {
            place.translation += wall - from;
            // Nothing of him ends behind it.
            let before = (place.translation - wall).dot(normal);
            place.translation += normal * (PINNED_BEFORE - before).max(0.0);
            self.bodies.put(*part, *place);
        }
        limp.before.clone_from(&limp.places);
        let far = |place: &DAffine3| place.translation.distance(wall);
        let places = limp.places.iter().enumerate();
        let nearest = places.min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
        if let Some((nearest, _)) = nearest {
            let free = [[-std::f64::consts::PI, std::f64::consts::PI]; 3];
            limp.joints.push(Bend {
                joint: self.bodies.pin(limp.parts[nearest], wall),
                limits: free,
                wide: free,
            });
        }
        self.limps.insert(id, limp);
        true
    }

    fn put_to_sleep(&mut self, limp: &mut Limp) {
        limp.parts.iter().for_each(|part| self.bodies.sleep(*part));
        limp.awake = None;
    }

    /// Leaves a body for good where it was last, because it cannot go on from there.
    fn switch_off(&mut self, limp: &mut Limp) {
        let parts = limp.parts.iter();
        parts.for_each(|part| self.bodies.switch_off(*part));
        limp.awake = None;
    }

    /// One step of all who have fallen, after that of the simulation.
    pub(crate) fn follow_limps(&mut self) {
        let mut limps = std::mem::take(&mut self.limps);
        let before = self.world.set_who(Who::Thing);
        for (id, limp) in &mut limps {
            self.follow_limp(*id, limp);
        }
        self.world.set_who(before);
        self.limps = limps;
        // More of them can have been woken by things that fell on them.
        let moving = self.moving_limps();
        for (_, id) in moving.iter().rev().skip(MOST_LIMP) {
            self.stop_limp(*id);
        }
    }

    fn follow_limp(&mut self, id: Id, limp: &mut Limp) {
        limp.before.clone_from(&limp.places);
        if limp.parts.iter().all(|part| self.bodies.is_asleep(*part)) {
            limp.awake = None;
            return;
        }
        let [began, mut stirred] = limp.awake.unwrap_or([self.now; 2]);
        let places: Vec<_> = limp
            .parts
            .iter()
            .map(|part| self.bodies.place(*part))
            .collect();
        let is_broken = !places.iter().all(|place| place.is_finite());
        // The middle never goes through a wall, but it may get out of one.
        let [from, to] = [&limp.places, &places].map(|places| places[0].translation);
        if is_broken || !self.world.is_open(from, to) && self.world.is_free(POINT, from) {
            if is_broken {
                self.note_once(id, "lies still, its place is no number");
            }
            self.switch_off(limp);
            return;
        }
        limp.places = places;
        let place = limp.places[0].translation;
        if place.z < self.limits[0].z {
            self.put_to_sleep(limp);
            return;
        }
        if let Some(object) = self.objects.get_mut(&id) {
            object.place.translation = place;
            object.before = object.place;
        }

        let age = crate::seconds(self.now - limp.born);
        if age <= STIFF_FOR + TICK.as_secs_f64() {
            let share = (age / BENDS_BACK).min(1.0);
            let stiff = if age < STIFF_FOR { STIFF_AT_FIRST } else { 1.0 };
            for Bend {
                joint,
                limits,
                wide,
            } in &limp.joints
            {
                let limits = [0, 1, 2].map(|axis| {
                    [0, 1]
                        .map(|end| wide[axis][end] + (limits[axis][end] - wide[axis][end]) * share)
                });
                self.bodies.bend(*joint, limits, JOINTS_CALM * stiff);
            }
        }
        for part in &limp.parts {
            let middle = self.bodies.middle(*part);
            let is_wet = self.is_wet(middle);
            self.bodies.follow_limb(*part, is_wet);
            if self.bodies.velocity(*part).length() > LIMP_IS_CALM {
                stirred = self.now;
            }
        }
        limp.awake = Some([began, stirred]);
        if self.now > began + steps(LIMP_MOVES_FOR) {
            // It trembles, and would wake up again at once.
            self.switch_off(limp);
        } else if self.now > stirred + steps(LIMP_RESTS_AFTER) {
            self.put_to_sleep(limp);
        }
    }

    /// An explosion moves those who lie near.
    pub(crate) fn blast_limps(&mut self, place: DVec3, charge: Charge) {
        let near = self.limps.iter().map(|(id, limp)| {
            let middle = limp.places[0].translation;
            (middle.distance(place), middle, *id)
        });
        let mut near: Vec<_> = near.filter(|(far, ..)| *far <= BLAST_WAKES).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.retain(|(_, middle, _)| self.world.is_open(place, *middle));
        let mut left = MOST_LIMP.saturating_sub(self.moving_limps().len());
        for (far, middle, id) in near {
            let limp = &self.limps[&id];
            if limp.awake.is_none() {
                if left == 0 {
                    continue;
                }
                left -= 1;
            }
            let blow = Blow {
                amount: charge.amount * (1.0 - far / charge.radius).max(0.0),
                kind: harm::BLAST,
                from: Some(place),
                at: None,
                by: charge.by,
            };
            let masses = limp.parts.iter().map(|part| self.bodies.mass(*part));
            let speed = push_of(&blow, middle) / masses.sum::<f64>();
            for part in &limp.parts {
                let speed = self.bodies.velocity(*part) + speed;
                let speed = speed.clamp_length_max(FASTEST_LIMB);
                self.bodies.set_velocity(*part, speed, DVec3::ZERO);
            }
        }
    }

    pub(crate) fn take_limp_away(&mut self, id: Id) {
        let limp = self.limps.remove(&id);
        for part in limp.into_iter().flat_map(|limp| limp.parts) {
            self.bodies.remove(part);
        }
    }
}

/// Bit of `spawnflags` of `prop_ragdoll`.
const SMALL: u32 = 4;
