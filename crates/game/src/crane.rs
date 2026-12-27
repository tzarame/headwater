//! The cranes of the coast: `docs/behaviour/vehicles.md`, 15.10. Somebody turns one, moves its boom out and in,
//! and lets down a magnet that takes what is below it. On `d2_coast_01` that is not the player.
//!
//! The crane itself is moved by the logic. Its magnet is a loose thing on a rope: how it swings, what stops
//! it and what it breaks comes from the simulation. Getting in and out is that of `boat`.

use glam::{DAffine3, DVec3};
use headwater_movement::TICK;
use headwater_world::keep;
use headwater_world::ropes;
use headwater_world::vehicles::{BOOM_IS_OUT, Boom, Vehicle};

use crate::boat::{Wheel, wrapped};
use crate::bodies::{Handle, JointHandle, Link, NO_CORNERS};
use crate::decisions::{
    BOOM_GOES, CABLE_GIVES, CABLE_GOES, CRANE_STARTS_IN, CRANE_TURNS, CREAKS_EVERY,
    DRIVER_LOSES_PATIENCE, DRIVER_STARTS_IN, GRAVITY, LONGEST_CABLE, MAGNET_CALMS, MAGNET_IS_CALM,
    SETS_DOWN_FROM, WINCH_PULLS,
};
use crate::object::{Id, Keys, Kind};
use crate::signals::steps;
use crate::{Event, Game};

/// Whoever drives a crane by signals. Nobody sees this one.
pub(crate) const DRIVER: &str = "npc_cranedriver";
/// Of a magnet: only cars stick to it.
const TAKES_ONLY_CARS: u32 = 16;
/// The cable is as short as at rest if no more than this is missing.
const IS_UP: f64 = 0.5;
/// So near is there, in degrees and in parts of [`BOOM_IS_OUT`].
const THERE: [f64; 2] = [0.5, 0.01];

/// What is heard of it once.
pub(crate) const SOUNDS: [&str; 6] = [STARTS, STOPS_BOOM, RELEASES, REELS_IN, SWITCHES, CREAKS];
const STARTS: &str = "Crane_engine_start";
const STOPS_BOOM: &str = "Crane_extend_stop";
const RELEASES: &str = "Crane_magnet_release";
const REELS_IN: &str = "Crane_magnet_reelin";
const SWITCHES: &str = "Crane_magnet_toggle";
const CREAKS: &str = "Crane_magnet_creak";
pub(crate) const KEYS: &str = "Valve_Hint_CraneKeys";

/// What goes on and on in a crane that somebody drives, for the ears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Winch {
    /// For how many seconds its engine has run.
    pub runs: f64,
    /// It is made to turn, or it still turns.
    pub is_turned: bool,
    pub turns: bool,
    pub moves_boom: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Crane {
    /// How it stands in the map, once it has begun.
    stands: Option<DAffine3>,
    /// How far it has turned since then to the left, in degrees, and how far its boom is out: one step before
    /// and now. Then how fast both change.
    arms: [[f64; 2]; 2],
    speeds: [f64; 2],
    /// How long its cable is now, and how long while nobody lets it down.
    cable: f64,
    rest: f64,
    moves: Cable,
    /// What sticks to its magnet.
    load: Option<Id>,
    /// The first key is down, and has been since the step before.
    pub(crate) key: [bool; 2],
    errand: Option<Errand>,
    /// For how many steps its engine has run, and whether somebody wants it to turn.
    runs: Option<u64>,
    is_turned: bool,
    /// It does not creak again before this step.
    creaks: u64,
    /// How often somebody has got in.
    pub(crate) sittings: u32,
}
keep!(struct Crane {
    stands, arms, speeds, cable, rest, moves, load, key, errand, runs, is_turned, creaks, sittings
});

#[derive(Clone, Copy, PartialEq)]
enum Cable {
    /// Until it is as short as at rest.
    Rises,
    Falls,
    Stays,
}
keep!(
    enum Cable {
        Rises,
        Falls,
        Stays,
    }
);

/// What a signal has asked its driver for.
#[derive(Clone, Copy)]
struct Errand {
    driver: Id,
    /// This thing has to be fetched. `None`: the load has to go to this place.
    fetches: Option<Id>,
    to: DVec3,
    /// From this step on the driver goes on even if the magnet does not hang still above the goal.
    late: u64,
    /// It waits there until this step and lets go then.
    waits: Option<u64>,
}
keep!(struct Errand { driver, fetches, to, late, waits });

impl Crane {
    pub(crate) fn new() -> Self {
        Self {
            stands: None,
            arms: [[0.0; 2]; 2],
            speeds: [0.0; 2],
            cable: 0.0,
            rest: 0.0,
            moves: Cable::Rises,
            load: None,
            key: [false; 2],
            errand: None,
            runs: None,
            is_turned: false,
            creaks: 0,
            sittings: 0,
        }
    }

    fn moves_boom(&self) -> bool {
        self.speeds[1] != 0.0
    }

    /// How far its boom is out, `share` of the way from the step before to the last one.
    pub(crate) fn out(&self, share: f64) -> f64 {
        let [before, now] = self.arms.map(|arms| arms[1]);
        before + (now - before) * share
    }
}

/// The speed at which something that can change it so fast still stops where it has to.
fn toward(left: f64, fastest: f64, change: f64) -> f64 {
    left.signum() * (2.0 * change * left.abs()).sqrt().min(fastest)
}

impl Game {
    /// Whether it hangs on the magnet of a crane now.
    pub(crate) fn hangs_on_magnet(&self, id: Id) -> bool {
        let mut cranes = self.boats.values().filter_map(|boat| boat.crane.as_ref());
        cranes.any(|crane| crane.load == Some(id))
    }

    pub(crate) fn is_crane(&self, id: Id) -> bool {
        (self.boats.get(&id)).is_some_and(|boat| boat.crane.is_some())
    }

    /// `ForcePickup` and `ForceDrop`: what to fetch and where to bring it.
    pub(crate) fn tell_crane_driver(&mut self, driver: Id, input: &str, parameter: &str) -> bool {
        let entity = &self.entities[self.objects[&driver].entity];
        let crane = self.find(&entity.name("vehicle"));
        let crane = crane.into_iter().find(|id| self.is_crane(*id));
        let goal = self.find(parameter).first().copied();
        let (Some(crane), Some(goal)) = (crane, goal) else {
            return true;
        };
        let to = self.objects[&goal].place.translation;
        let boat = self.boats.get_mut(&crane);
        if let Some(crane) = boat.and_then(|boat| boat.crane.as_mut()) {
            crane.errand = Some(Errand {
                driver,
                fetches: (input == "forcepickup").then_some(goal),
                to,
                late: self.now + steps(DRIVER_LOSES_PATIENCE),
                waits: None,
            });
        }
        true
    }

    /// One step of a crane, whoever sits in it.
    pub(crate) fn drive_crane(
        &mut self,
        id: Id,
        crane: &mut Crane,
        (vehicle, boom): (&Vehicle, &Boom),
        wheel: Option<Wheel>,
    ) {
        let was = *crane;
        let magnet = self.magnet_of(id);
        if let Some((_, body, top)) = magnet
            && !self.hooks.contains_key(&id)
        {
            self.hang_magnet(id, crane, boom, (body, top));
        }
        let stands = *crane.stands.get_or_insert(self.objects[&id].place);
        let time = self.bodies.pace();

        let fastest = [CRANE_TURNS, BOOM_GOES];
        let mut starts_in = CRANE_STARTS_IN;
        let Wheel { gas, turn, .. } = wheel.unwrap_or_default();
        let mut wants = [-turn * CRANE_TURNS, gas * BOOM_GOES];
        let mut left = [0.0; 2];
        if let Some(errand) = crane.errand {
            starts_in = DRIVER_STARTS_IN;
            let to = errand.fetches.filter(|id| self.objects.contains_key(id));
            let to = to.map_or(errand.to, |id| {
                let [min, max] = self.box_of(id);
                min.midpoint(max)
            });
            let to = stands.inverse().transform_point3(to);
            let turn = (-to.x).atan2(to.y).to_degrees();
            left = [
                wrapped(turn - crane.arms[1][0]),
                boom.out_for(to.truncate().length()) - crane.arms[1][1],
            ];
            for n in 0..2 {
                wants[n] = toward(left[n], fastest[n], fastest[n] / starts_in);
            }
        }
        let before = crane.arms[1];
        let mut now = before;
        for n in 0..2 {
            let change = fastest[n] / starts_in * time;
            crane.speeds[n] += (wants[n] - crane.speeds[n]).clamp(-change, change);
            now[n] += crane.speeds[n] * time;
        }
        if !(0.0..=BOOM_IS_OUT).contains(&now[1]) {
            now[1] = now[1].clamp(0.0, BOOM_IS_OUT);
            crane.speeds[1] = 0.0;
        }
        crane.arms = [before, now];
        crane.is_turned = wants[0] != 0.0;
        crane.runs =
            (wheel.is_some() || crane.errand.is_some()).then(|| crane.runs.map_or(0, |n| n + 1));
        if now[0] != before[0] {
            // Whoever stands on it is not taken along: only its driver gets up there.
            let place = stands * DAffine3::from_rotation_z(now[0].to_radians());
            let family = self.family(id, place);
            for (mover, place) in self.movers(&family) {
                self.world.put(mover, place);
            }
            self.take_places(&family);
        }

        let [is_down, was_down] = crane.key;
        crane.key = [false, is_down];
        let is_pressed = is_down && !was_down;
        let end = boom.end(now[1]);
        if let Some((magnet, body, _)) = magnet {
            let is_there = left.iter().zip(THERE).all(|(left, near)| left.abs() < near);
            let is_calm =
                is_there && self.bodies.velocity(body).truncate().length() < MAGNET_IS_CALM;
            if crane.errand.is_some() {
                self.run_errand(crane, magnet, is_calm);
            } else if is_pressed && crane.load.is_some() {
                self.drop_load(crane, magnet);
            } else if is_pressed {
                crane.moves = Cable::Falls;
            }
            self.move_cable(id, crane, (magnet, body), end);
            if crane.moves != Cable::Falls {
                let tip = |[turn, out]: [f64; 2]| {
                    let place = stands * DAffine3::from_rotation_z(turn.to_radians());
                    place.transform_point3(boom.end(out))
                };
                self.calm_magnet(crane, body, (tip(now) - tip(before)) / time);
            }
        }
        self.sound_crane(id, crane, wheel.is_some(), was);
        let object = &self.objects[&id];
        let (entity, place) = (object.entity, object.place);
        for (cable, from) in ropes::cables(entity).iter().zip([end, vehicle.mast]) {
            for cable in self.find(cable) {
                let from = place.transform_point3(from);
                self.put(cable, DAffine3::from_translation(from));
            }
        }
    }

    /// What is heard of the change since the step before.
    fn sound_crane(&mut self, id: Id, crane: &mut Crane, has_driver: bool, was: Crane) {
        let plays =
            |game: &mut Self, id: Id, name: &str| game.tell(id, Event::Plays(name.to_owned()));
        if has_driver && crane.runs == Some(0) {
            plays(self, id, STARTS);
        }
        if was.moves_boom() && !crane.moves_boom() {
            plays(self, id, STOPS_BOOM);
        }
        let Some((magnet, ..)) = self.magnet_of(id) else {
            return;
        };
        if was.moves != crane.moves {
            match crane.moves {
                Cable::Falls => plays(self, magnet, RELEASES),
                Cable::Rises => plays(self, magnet, REELS_IN),
                Cable::Stays => {}
            }
        }
        if was.load.is_some() != crane.load.is_some() {
            plays(self, magnet, SWITCHES);
        }
        let moves = crane.speeds != [0.0; 2] || was.cable != crane.cable;
        if crane.load.is_some() && moves && self.now >= crane.creaks {
            plays(self, magnet, CREAKS);
            let pause = self.between(CREAKS_EVERY);
            crane.creaks = self.now + steps(pause);
        }
    }

    /// The cranes that somebody drives now.
    pub fn winches(&self) -> impl Iterator<Item = (Id, Winch)> {
        self.boats.iter().filter_map(|(id, boat)| {
            let crane = boat.crane.as_ref()?;
            let winch = Winch {
                runs: crane.runs? as f64 * TICK.as_secs_f64(),
                is_turned: crane.is_turned,
                turns: crane.speeds[0] != 0.0,
                moves_boom: crane.moves_boom(),
            };
            Some((*id, winch))
        })
    }

    /// The magnet that a crane names, its body, and where the cable holds it: at the top of its shape.
    fn magnet_of(&self, id: Id) -> Option<(Id, Handle, DVec3)> {
        let entity = &self.entities[self.objects[&id].entity];
        let magnet = *self.find(&entity.name("magnetname")).first()?;
        let object = self.objects.get(&magnet)?;
        let body = object.body.filter(|_| self.things.contains(&magnet))?;
        let corners = || self.shapes[&object.entity].pieces.iter().flatten().copied();
        let min = corners().reduce(DVec3::min)?;
        let max = corners().reduce(DVec3::max)?;
        Some((magnet, body, min.midpoint(max).with_z(max.z)))
    }

    /// The boom stands so that its end is above the magnet, and the cable is as long as the map has it.
    fn hang_magnet(
        &mut self,
        id: Id,
        crane: &mut Crane,
        boom: &Boom,
        (body, top): (Handle, DVec3),
    ) {
        let place = self.objects[&id].place;
        let top = self.bodies.place(body).transform_point3(top);
        if crane.stands.is_none() {
            let far = place.inverse().transform_point3(top).truncate().length();
            crane.arms = [[0.0, boom.out_for(far)]; 2];
        }
        let end = place.transform_point3(boom.end(crane.arms[1][1]));
        crane.rest = end.distance(top);
        crane.cable = crane.rest;
        let object = self.objects.get_mut(&id).expect("it is a boat");
        let own =
            *(object.body).get_or_insert_with(|| self.bodies.add_fixed(id, &[], NO_CORNERS, place));
        let link = Link::Rope {
            other: top,
            length: crane.cable,
        };
        let at = DAffine3::from_translation(end);
        let rope = self.bodies.join([Some(own), Some(body)], at, &link, false);
        self.hooks.insert(id, rope);
    }

    fn move_cable(&mut self, id: Id, crane: &mut Crane, (magnet, body): (Id, Handle), end: DVec3) {
        let is_held = |hook: &JointHandle| self.bodies.load(*hook).is_some();
        if !self.hooks.get(&magnet).is_some_and(is_held) {
            // It has been taken off, or it is gone.
            self.hooks.remove(&magnet);
            crane.load = None;
        }
        let rope = self.hooks[&id];
        let Some(stretch) = self.bodies.stretch(rope) else {
            // The magnet is another one now.
            self.hooks.remove(&id);
            return;
        };
        let way = CABLE_GOES * self.bodies.pace();
        let mut winds = None;
        match crane.moves {
            Cable::Stays => {}
            Cable::Rises => {
                let left = stretch - crane.rest;
                crane.cable = crane.cable.min(stretch).max(crane.rest);
                if left > IS_UP {
                    // It gets slower on the last bit, or the magnet would fly on over that.
                    let speed = toward(left, CABLE_GOES, GRAVITY / 2.0);
                    let load = crane.load.and_then(|load| self.objects.get(&load)?.body);
                    let mass = [Some(body), load].into_iter().flatten();
                    let mass: f64 = mass.map(|body| self.bodies.mass(body)).sum();
                    winds = Some([speed, mass * GRAVITY * WINCH_PULLS]);
                }
            }
            Cable::Falls => {
                crane.cable = (crane.cable + way).min(stretch + CABLE_GIVES);
                let touched = self.bodies.touching(body);
                let is_empty = crane.load.is_none();
                if is_empty && !self.bodies.is_free(body) {
                    let load = match crane.errand.and_then(|errand| errand.fetches) {
                        // On the car of `d2_coast_01` stands a weight that nobody sees.
                        Some(goal) => {
                            let mut touched = touched.into_iter();
                            let is_met = touched.any(|own| own == goal || self.are_tied(own, goal));
                            // In the end it takes it through whatever lies on it.
                            let is_late = crane.errand.is_some_and(|own| self.now >= own.late);
                            let is_met = is_met || is_late;
                            Some(goal).filter(|goal| is_met && self.sticks(magnet, *goal))
                        }
                        None => touched.into_iter().find(|own| self.sticks(magnet, *own)),
                    };
                    if let Some(load) = load {
                        self.take_load(crane, (magnet, body), load);
                    }
                    crane.moves = Cable::Rises;
                } else if crane.cable >= crane.rest + LONGEST_CABLE {
                    crane.moves = Cable::Rises;
                }
            }
        }
        self.bodies.hang(rope, end, crane.cable, winds);
    }

    /// It loses speed against the end of the boom, which moves with this one, and so does its load: each from its
    /// own. When both turn around each other, what slows down one of them would drive the other one.
    fn calm_magnet(&mut self, crane: &Crane, body: Handle, goes: DVec3) {
        if self.bodies.is_asleep(body) {
            return;
        }
        let load = crane.load.and_then(|load| self.objects.get(&load)?.body);
        let share = MAGNET_CALMS * self.bodies.pace();
        for body in [Some(body), load].into_iter().flatten() {
            let (along, around) = (self.bodies.velocity(body), self.bodies.spin(body));
            let change = (goes - along).with_z(0.0) * share;
            self.bodies.set_velocity(body, along + change, around);
        }
    }

    fn sticks(&self, magnet: Id, other: Id) -> bool {
        let Some(object) = self.objects.get(&other) else {
            return false;
        };
        let entity = &self.entities[self.objects[&magnet].entity];
        let is_choosy = entity.flags() & TAKES_ONLY_CARS != 0;
        let is_loose = matches!(&object.kind, Kind::Thing(thing) if !thing.is_frozen);
        let is_metal = self.magnetic.contains(&object.entity) && !is_choosy;
        is_loose && (self.is_buggy(other) || is_metal)
    }

    /// Whether a joint of the map holds these two together.
    fn are_tied(&self, one: Id, other: Id) -> bool {
        self.joints.iter().any(|joint| {
            let Kind::Joint(joint) = &self.objects[joint].kind else {
                return false;
            };
            let ends = joint.ends.each_ref();
            let ends = ends.map(|name| self.find(name).first().copied());
            ends == [Some(one), Some(other)] || ends == [Some(other), Some(one)]
        })
    }

    fn take_load(&mut self, crane: &mut Crane, (magnet, body): (Id, Handle), load: Id) {
        let Some(other) = self.objects[&load].body else {
            return;
        };
        let hook = self.bodies.seize([body, other]);
        self.hooks.insert(magnet, hook);
        crane.load = Some(load);
        self.fire(magnet, "OnAttach", "", load);
    }

    fn drop_load(&mut self, crane: &mut Crane, magnet: Id) {
        if let Some(hook) = self.hooks.remove(&magnet) {
            self.bodies.unjoin(hook);
        }
        crane.load = None;
        crane.moves = Cable::Rises;
    }

    /// The driver goes on with what a signal has asked for. `is_there`: the magnet hangs still above the goal.
    fn run_errand(&mut self, crane: &mut Crane, magnet: Id, is_there: bool) {
        let Some(mut errand) = crane.errand else {
            return;
        };
        let driver = errand.driver;
        let is_there = is_there || self.now >= errand.late;
        // The cable has had the time to go all the way down and up again since then.
        let gives_up = self.now >= errand.late + steps(2.0 * LONGEST_CABLE / CABLE_GOES);
        if errand.fetches.is_some() {
            if crane.load.is_some() || gives_up {
                // The way back up is over.
                if crane.cable <= crane.rest + CABLE_GIVES || gives_up {
                    crane.errand = None;
                    self.fire(driver, "OnPickedUpObject", "", driver);
                }
            } else if is_there && crane.moves == Cable::Rises && crane.cable <= crane.rest + IS_UP {
                crane.moves = Cable::Falls;
            }
            return;
        }
        if let Some(until) = errand.waits {
            if self.now >= until {
                crane.errand = None;
                self.drop_load(crane, magnet);
                self.fire(driver, "OnDroppedObject", "", driver);
            }
            return;
        }
        // Once he lets it down he looks only at the height.
        if !is_there && crane.moves != Cable::Falls {
            return;
        }
        let load = crane.load.unwrap_or(magnet);
        let [min, max] = self.box_of(load);
        let height = min.midpoint(max).z - errand.to.z;
        crane.moves = Cable::Falls;
        if height <= SETS_DOWN_FROM || crane.cable >= crane.rest + LONGEST_CABLE || gives_up {
            crane.moves = Cable::Stays;
            let entity = self.objects.get(&driver).map(|own| own.entity);
            let entity = entity.map(|own| &self.entities[own]);
            let pause = entity.and_then(|own| own.number("releasepause"));
            errand.waits = Some(self.now + steps(pause.unwrap_or_default().clamp(0.0, 60.0)));
            crane.errand = Some(errand);
            self.fire(driver, "OnPausingBeforeDrop", "", driver);
        }
    }
}
