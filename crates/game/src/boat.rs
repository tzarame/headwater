//! The boat of the canals: it floats, somebody gets in, drives and gets out.
//! `docs/behaviour/vehicles.md`, sections 4 and 7.
//!
//! To the map it is a loose thing like others. What it has besides that is here. The buggy of the coast is one
//! of the boats, too, for whoever gets in or is in its way: only how it moves is its own, in `buggy`. The same
//! goes for a `crane`.

use std::f64::consts::TAU;

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, Controls, Player, TICK};
use headwater_world::keep;
use headwater_world::vehicles::{self, BOOM, CRANE, JEEP, Vehicle, Way};

use crate::bodies::{Handle, Strike};
use crate::buggy::{COUGHS, Rolling, STALLS};
use crate::cannon::{self, Cannon};
use crate::crane::{self, Crane};
use crate::decisions::{
    BOAT_IS_CALM, BOAT_REACHES, BOAT_SLEEPS_AFTER, BRAKES, COASTS, DIES_AFTER, DRAUGHT, DRIFTS,
    EYES_ABOVE, EYES_BELOW, EYES_JOIN_IN, EYES_RISE_IN, FASTEST_BOAT, FLOATS_BEND_FOR,
    FLOATS_REACH, GETS_UP_IN, GRAVITY, LANDS_HARD, LEVELS_IN, LIES_FOR, NOISE_EVERY, ON_ITS_BACK,
    PROPELLER_BLURS, PROPELLER_STARTS_IN, PROPELLER_TURNS, RAMS_FROM, ROUGH, SCRAPES_FROM,
    SEES_BOAT_BEFORE, SEES_BOAT_FROM, SHOWS_KEYS, THRUST, THRUST_IN_AIR, TURNED_OVER, TURNS_BY,
    TURNS_FROM, TURNS_IN, TURNS_LITTLE, UNLOCKS_AFTER, VIEW_TILTS, VIEW_TILTS_IN, WAKE_EVERY,
    WAKE_FROM, WAY_OUT_WIDTH,
};
use crate::object::{Id, Keys, PLAYER};
use crate::signals::steps;
use crate::{Event, Game};

/// What turns its parts, and the place of each in [`Boat::dials`].
const DIALS: [&str; 9] = [
    "vehicle_steer",
    "gauge",
    "frame_flex_l",
    "frame_flex_r",
    "steer_shock",
    "vehicle_weapon_yaw",
    "vehicle_weapon_pitch",
    "prop_spin",
    "blur2_spin",
];
const SPEED: usize = 1;
const PROPELLER: usize = 7;
/// Its floor is felt for from so high above the bottom of the floats, in units.
const FEELS_FROM: f64 = 10.0;
/// What it meets is below it and not a wall, as the height of the direction.
const STEEPEST_WALL: f64 = 0.7;
/// What has to be free for a boat that rolls over, three times one behind the other, and the height of
/// its body.
const ROOM: Body = Body {
    width: 82.0,
    height: 100.0,
};
const HEIGHT: f64 = 71.0;

/// What is heard of it once (8). There is no file for a soft landing.
pub const SOUNDS: [&str; 9] = [
    STARTS,
    STOPS,
    SCRAPES[0],
    SCRAPES[1],
    LANDS,
    SPLASHES,
    CRASHES[0].2,
    CRASHES[1].2,
    cannon::STOPS,
];
const STARTS: &str = "Airboat_engine_start";
const STOPS: &str = "Airboat_engine_stop";
/// Those of the buggy. Its starting engine is one of those that go on.
pub const SOUNDS_OF_BUGGY: [&str; 6] = [
    "ATV_engine_stop",
    STALLS,
    COUGHS,
    ROLLS_OVER,
    CRASHES_OF_BUGGY[0].2,
    CRASHES_OF_BUGGY[1].2,
];
pub(crate) const ROLLS_OVER: &str = "ATV_rollover";
/// On something smooth and on something rough.
const SCRAPES: [&str; 2] = ["Airboat_skid_smooth", "Airboat_skid_rough"];
const LANDS: &str = "Airboat_impact_hard";
const SPLASHES: &str = "Airboat_impact_splash";
/// Against a wall: how fast it is at least, and how fast it comes towards the wall. The numbers are those of
/// its script (2).
const CRASHES: [(f64, f64, &str); 2] = [
    (500.0, 400.0, "ATV_impact_heavy"),
    (400.0, 300.0, "ATV_impact_medium"),
];
const CRASHES_OF_BUGGY: [(f64, f64, &str); 2] = [
    (450.0, 350.0, "ATV_impact_heavy"),
    (350.0, 250.0, "ATV_impact_medium"),
];
/// This starting sound is over after so many seconds.
pub const ENGINE_STARTS_IN: f64 = 3.15;

/// What goes on and on in a boat, for the ears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Engine {
    /// For how many seconds it has run. `None`: it does not.
    pub runs: Option<f64>,
    pub has_gas: bool,
    /// As a share of the top speed, from 0 to 1.
    pub speed: f64,
    pub is_afloat: bool,
    /// Its gun fires.
    pub fires: bool,
}

#[derive(Clone, Copy)]
pub struct Boat {
    has_gun: bool,
    is_locked: bool,
    is_on: bool,
    /// Its lamp shines.
    pub has_light: bool,
    /// From -1, left, to 1.
    pub(crate) rudder: f64,
    /// The propeller, from 0 to 1.
    spins: f64,
    /// One step earlier and now, in the order of [`DIALS`].
    dials: [[f64; DIALS.len()]; 2],
    /// For how many steps it has lain on its back, and has hardly moved.
    pub(crate) lies: u64,
    pub(crate) calm: u64,
    /// For how many steps its engine has run.
    runs: Option<u64>,
    pub(crate) has_gas: bool,
    is_afloat: bool,
    /// Until these steps it does not scrape and does not bang again.
    quiet: [u64; 2],
    /// The way since the last ring on the water.
    ringed: f64,
    /// It is not locked any longer than until this step.
    unlocks: Option<u64>,
    pub(crate) cannon: Cannon,
    /// `None` for all but a buggy.
    pub(crate) rolling: Option<Rolling>,
    pub(crate) crane: Option<Crane>,
}
keep!(struct Boat {
    has_gun, is_locked, is_on, has_light, rudder, spins, dials, lies, calm, runs, has_gas, is_afloat, quiet,
    ringed, unlocks, cannon, rolling, crane
});

/// The player in a boat.
pub struct Ride {
    boat: Id,
    phase: Phase,
    /// The step in which the phase has begun, and where the eyes were then, seen from the boat.
    since: u64,
    from: DVec3,
    /// Where the eyes belong, where they are because they follow smoothly, and how fast they rise.
    target: DVec3,
    height: f64,
    rises: f64,
    /// Where the nose points, and what of its tilt is in the view.
    course: f64,
    tilt: f64,
    /// How far the view has turned with the boat in the last step.
    sway: [f64; 2],
}
keep!(struct Ride { boat, phase, since, from, target, height, rises, course, tilt, sway });

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// The number of the way.
    Enters(usize),
    Sits,
    Leaves(usize),
}
keep!(
    enum Phase {
        Enters(way),
        Sits,
        Leaves(way),
    }
);

/// What the driver wants.
#[derive(Clone, Copy, Default)]
pub(crate) struct Wheel {
    /// From -1 to 1, ahead and to the right.
    pub gas: f64,
    pub turn: f64,
    pub brakes: bool,
}

impl Boat {
    pub fn new(entity: &Entity) -> Self {
        Self {
            has_gun: entity.is_on("EnableGun"),
            is_locked: entity.is_on("VehicleLocked"),
            is_on: true,
            has_light: false,
            rudder: 0.0,
            spins: 0.0,
            dials: [[0.0; DIALS.len()]; 2],
            lies: 0,
            calm: 0,
            runs: None,
            has_gas: false,
            is_afloat: false,
            quiet: [0; 2],
            ringed: 0.0,
            unlocks: None,
            cannon: Cannon::with(entity),
            rolling: (entity.class() == JEEP.as_bytes()).then(Rolling::default),
            crane: (entity.class() == CRANE.as_bytes()).then(Crane::new),
        }
    }

    /// Whether its engine runs.
    pub(crate) fn has_driver(&self) -> bool {
        self.runs.is_some()
    }

    /// What a map says of it under the keys `EnableGun` and `VehicleLocked`.
    pub fn keys(&self) -> [bool; 2] {
        [self.has_gun, self.is_locked]
    }

    /// Which of its looks it has now.
    fn look(&self) -> &'static str {
        match (self.spins > PROPELLER_BLURS, self.has_gun) {
            (false, false) => vehicles::STILL,
            (false, true) => vehicles::STILL_WITH_GUN,
            (true, false) => vehicles::FAST,
            (true, true) => vehicles::FAST_WITH_GUN,
        }
    }

    /// How its parts are turned, `share` of the way from the step before to the last one.
    pub fn dials(&self, share: f64) -> Vec<(&'static str, f64)> {
        if let Some(rolling) = &self.rolling {
            return rolling.dials(share);
        }
        if let Some(crane) = &self.crane {
            return vec![(BOOM, crane.out(share))];
        }
        let [before, now] = self.dials;
        let dials = DIALS.iter().enumerate().map(|(n, name)| {
            let value = before[n] + (now[n] - before[n]) * share;
            (
                *name,
                if n >= PROPELLER {
                    wrapped(value)
                } else {
                    value
                },
            )
        });
        dials.collect()
    }
}

/// Degrees from -180 to 180.
pub(crate) fn wrapped(angle: f64) -> f64 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

/// The share of a way that is made in `time` by what has made nearly all of it `within` that time.
fn nearer(time: f64, within: f64) -> f64 {
    1.0 - (-3.0 * time / within).exp()
}

/// Whether it lies on its side or on its back.
pub(crate) fn is_turned_over(place: DAffine3) -> bool {
    place.transform_vector3(DVec3::Z).z < TURNED_OVER.to_radians().cos()
}

fn level_nose(place: DAffine3) -> DVec3 {
    let nose = place.transform_vector3(DVec3::Y).with_z(0.0);
    nose.normalize_or(DVec3::Y)
}

/// The turn that brings it upright, in radians. On its back it can go both ways: the side with the point
/// `hit` goes up.
pub(crate) fn way_up(place: DAffine3, hit: Option<DVec3>) -> DVec3 {
    let nose = level_nose(place);
    let up = place.transform_vector3(DVec3::Z);
    // It rolls around its nose, unless it stands on that.
    if place.transform_vector3(DVec3::Y).z.abs() >= 0.5 {
        return up.cross(DVec3::Z).normalize_or(nose) * up.angle_between(DVec3::Z);
    }
    let right = nose.cross(DVec3::Z);
    let leans = up.dot(right).atan2(up.z);
    let side = hit.map_or(0.0, |hit| (hit - place.translation).dot(right));
    let goes_round = leans.abs() > ON_ITS_BACK.to_radians() && leans * side < 0.0;
    -nose
        * if goes_round {
            leans - leans.signum() * TAU
        } else {
            leans
        }
}

impl Game {
    /// The boat in which the player is.
    pub fn ridden(&self) -> Option<Id> {
        self.ride.as_ref().map(|ride| ride.boat)
    }

    /// The same once the player has got to the seat, and until the player leaves it.
    pub(crate) fn seated_in(&self) -> Option<Id> {
        let ride = self.ride.as_ref();
        Some(ride.filter(|ride| ride.phase == Phase::Sits)?.boat)
    }

    /// Whether every boat is one, and so is that of the player: a save can say anything.
    pub(crate) fn has_boats(&self) -> bool {
        let vehicle = |id: &Id| self.vehicles.get(&self.objects.get(id)?.entity);
        let is_usable = |ride: &Ride| {
            // If something has just taken it away, the ride ends in the next step.
            if !self.objects.contains_key(&ride.boat) {
                return true;
            }
            let own = vehicle(&ride.boat).filter(|_| self.boats.contains_key(&ride.boat));
            own.is_some_and(|own| match ride.phase {
                Phase::Enters(way) => way < own.enters.len() && ride.since <= self.now,
                Phase::Sits | Phase::Leaves(_) => ride.since <= self.now,
            })
        };
        self.boats.keys().all(|id| vehicle(id).is_some()) && self.ride.iter().all(is_usable)
    }

    /// Whether the view of the player turns by itself: whoever gets in looks ahead in the end (4.1). Or the map
    /// does not let the player look around.
    pub fn turns_player(&self) -> bool {
        self.is_frozen() || self.ride.as_ref().is_some_and(|ride| self.gets_in(ride))
    }

    /// Until the movement of getting in is over.
    fn gets_in(&self, ride: &Ride) -> bool {
        let object = self.objects.get(&ride.boat);
        let vehicle = object.and_then(|own| self.vehicles.get(&own.entity));
        let (Phase::Enters(way), Some(vehicle)) = (ride.phase, vehicle) else {
            return false;
        };
        self.now - ride.since < steps(EYES_JOIN_IN + vehicle.enters[way].seconds)
    }

    /// How far the view of the player has turned with a boat in the last step: pitch and yaw.
    pub fn sway(&self) -> [f32; 2] {
        let sway = self.ride.as_ref().map(|ride| ride.sway);
        sway.unwrap_or_default().map(|angle| angle as f32)
    }

    /// How much of the tilt of this boat is in the view of the player, who sits in it.
    pub(crate) fn view_tilt(&self, id: Id) -> Option<f64> {
        let ride = self.ride.as_ref().filter(|ride| ride.boat == id);
        ride.map(|ride| ride.tilt)
    }

    /// What goes on and on in each boat that is there now.
    pub fn engines(&self) -> impl Iterator<Item = (Id, Engine)> {
        let is_boat = |boat: &Boat| boat.rolling.is_none() && boat.crane.is_none();
        let boats = self.boats.iter().filter(move |(_, boat)| is_boat(boat));
        boats.map(|(id, boat)| {
            let engine = Engine {
                runs: boat.runs.map(|steps| steps as f64 * TICK.as_secs_f64()),
                has_gas: boat.has_gas,
                speed: boat.dials[1][SPEED],
                is_afloat: boat.is_afloat,
                fires: boat.cannon.fires,
            };
            (*id, engine)
        })
    }

    /// The player has come into the map in this boat.
    pub(crate) fn go_on_riding(&mut self, id: Id, tilt: f64, player: &mut Player) {
        let object = &self.objects[&id];
        let Some(vehicle) = self.vehicles.get(&object.entity).cloned() else {
            return;
        };
        let place = object.place;
        let eyes = place.transform_point3(vehicle.eyes);
        let velocity = object_velocity(self, id);
        player.sit(place.transform_point3(vehicle.seat), eyes, velocity);
        if let Some(boat) = self.boats.get_mut(&id) {
            // Its engine has not stopped.
            boat.runs = Some(steps(ENGINE_STARTS_IN));
        }
        self.ride = Some(Ride {
            boat: id,
            phase: Phase::Sits,
            since: self.now,
            from: DVec3::ZERO,
            target: eyes,
            height: eyes.z,
            rises: velocity.z,
            course: course(place).unwrap_or_default(),
            tilt,
            sway: [0.0; 2],
        });
    }

    pub(crate) fn tell_boat(
        &mut self,
        id: Id,
        input: &str,
        parameter: &str,
        player: &mut Player,
    ) -> bool {
        let now = self.now;
        let Some(boat) = self.boats.get_mut(&id) else {
            return false;
        };
        match input {
            "forceplayerin" => self.get_in(id, player),
            "enablegun" => {
                boat.has_gun = parameter.trim() != "0";
                // Whoever builds it in locks the boat meanwhile, and can fail to come to the end of that.
                boat.unlocks = boat.has_gun.then(|| now + steps(UNLOCKS_AFTER));
            }
            "lock" => boat.is_locked = true,
            "unlock" => boat.is_locked = false,
            "turnon" => boat.is_on = true,
            "turnoff" => boat.is_on = false,
            "exitvehicle" => {
                if self.ridden() == Some(id)
                    && let Some((_, room)) = self.way_out(id, player, None)
                {
                    self.get_out(player, room);
                }
            }
            _ => return false,
        }
        true
    }

    /// What it does in one step of the simulation, before that.
    pub(crate) fn drive_boats(&mut self, controls: &Controls) {
        let boats: Vec<_> = self.boats.iter().map(|(id, boat)| (*id, *boat)).collect();
        for (id, mut boat) in boats {
            self.drive_boat(id, &mut boat, controls);
            if boat.unlocks.is_some_and(|step| step <= self.now) {
                boat.unlocks = None;
                boat.is_locked = false;
            }
            let look = boat.look();
            self.boats.insert(id, boat);
            if self.seated_in() != Some(id) {
                self.stop_cannon(id);
            }
            let now = self.now;
            if boat.rolling.is_none()
                && boat.crane.is_none()
                && let Some(object) = self.objects.get_mut(&id)
                && object
                    .movement
                    .as_ref()
                    .is_none_or(|(name, _)| name != look)
            {
                object.movement = Some((look.to_owned(), now));
            }
        }
    }

    /// What the player wants of this boat, `None` for whoever does not drive it.
    fn wheel(&self, id: Id, boat: &Boat, controls: &Controls) -> Option<Wheel> {
        let ride = self.ride.as_ref().filter(|ride| ride.boat == id);
        let has_it = ride.is_some_and(|ride| match ride.phase {
            Phase::Sits => true,
            Phase::Leaves(_) => false,
            Phase::Enters(_) => !self.gets_in(ride),
        });
        let is_dead = boat.rolling.is_some() && boat.lies > steps(DIES_AFTER);
        if !has_it || !boat.is_on || is_dead || self.is_dead() {
            return None;
        }
        let [ahead, left] = controls.walk.map(f64::from);
        Some(Wheel {
            gas: ahead,
            turn: -left,
            brakes: controls.jump || controls.up > 0.0,
        })
    }

    fn drive_boat(&mut self, id: Id, boat: &mut Boat, controls: &Controls) {
        let object = &self.objects[&id];
        let Some(vehicle) = self.vehicles.get(&object.entity).cloned() else {
            return;
        };
        let (body, mover) = (object.body, object.mover);
        let wheel = self.wheel(id, boat, controls);
        if let (Some(crane), Some(boom)) = (&mut boat.crane, &vehicle.boom) {
            boat.runs = wheel.map(|_| boat.runs.map_or(0, |steps| steps + 1));
            self.drive_crane(id, crane, (&vehicle, boom), wheel);
            return;
        }
        let mut is_stalled = false;
        if let (Some(wheels), Some(rolling)) = (&vehicle.wheels, &mut boat.rolling) {
            let is_flooded = self.is_wet(object.place.transform_point3(wheels.engine));
            let gas = wheel.as_ref().map(|wheel| wheel.gas);
            let sound = rolling.stall(gas, is_flooded, boat.runs.is_some(), self.now);
            is_stalled = rolling.is_stalled();
            if let Some(sound) = sound {
                self.tell(id, Event::Plays(sound.to_owned()));
            }
            if is_stalled {
                // It rolls on without its engine, and the driver still steers and brakes.
                boat.runs = None;
            }
        }
        let engine = wheel.filter(|_| !is_stalled);
        if engine.is_some() != boat.runs.is_some() {
            let sound = match (&vehicle.wheels, &engine) {
                (None, Some(_)) => Some(STARTS),
                (None, None) => Some(STOPS),
                (Some(_), Some(_)) => None,
                (Some(_), None) => Some(SOUNDS_OF_BUGGY[0]),
            };
            if let Some(sound) = sound {
                self.tell(id, Event::Plays(sound.to_owned()));
            }
        }
        boat.runs = engine.map(|_| boat.runs.map_or(0, |steps| steps + 1));
        if let Some(wheels) = &vehicle.wheels {
            let wheel = wheel.map(|wheel| Wheel {
                gas: if is_stalled { 0.0 } else { wheel.gas },
                ..wheel
            });
            self.drive_buggy(id, boat, (&vehicle, wheels), wheel, controls);
            return;
        }
        let wheel = wheel.unwrap_or_default();
        boat.has_gas = wheel.gas != 0.0;
        let time = self.bodies.pace();
        let speed = body.map_or(0.0, |body| {
            let place = self.bodies.place(body);
            let nose = place.transform_vector3(DVec3::Y);
            self.bodies.velocity(body).dot(nose)
        });

        let [slow, fast, rest] = vehicle.steering;
        let share = (speed.abs() / vehicle.top_speed[0]).min(1.0);
        let rate = if wheel.turn == 0.0 {
            rest
        } else {
            slow + (fast - slow) * share
        };
        boat.rudder += (wheel.turn - boat.rudder).clamp(-rate * time, rate * time);
        let change = time / PROPELLER_STARTS_IN;
        boat.spins += (wheel.gas.abs() - boat.spins).clamp(-change, change);

        let [_, now] = boat.dials;
        let bends = |n: usize| now[n] * (1.0 - nearer(time, FLOATS_BEND_FOR));
        let mut bent = [bends(2), bends(3)];
        if let (Some(body), Some(mover)) = (body, mover)
            && self.bodies.is_loose(body)
        {
            if wheel.gas != 0.0 || is_turned_over(self.bodies.place(body)) {
                self.bodies.wake(body);
            }
            if !self.bodies.is_asleep(body) {
                let hits = self.move_boat(id, boat, &vehicle, &wheel, body, mover);
                bent = [bent[0].max(hits[0]), bent[1].max(hits[1])];
            }
        }
        let angle = wrapped(now[PROPELLER]);
        let turned = angle + boat.spins * PROPELLER_TURNS * time;
        let mut before = now;
        before[PROPELLER] = angle;
        before[PROPELLER + 1] = angle;
        let shock = (bent[0] + bent[1]) / 2.0;
        let [yaw, pitch] = boat.cannon.aim;
        let dials = [
            boat.rudder,
            share,
            bent[0],
            bent[1],
            shock,
            yaw,
            pitch,
            turned,
            turned,
        ];
        boat.dials = [before, dials];
    }

    /// Changes the speeds of a boat that is awake. Returns how hard its floats have hit the water, left
    /// and right, from 0 to 1.
    fn move_boat(
        &mut self,
        id: Id,
        boat: &mut Boat,
        vehicle: &Vehicle,
        wheel: &Wheel,
        body: Handle,
        mover: usize,
    ) -> [f64; 2] {
        let time = self.bodies.pace();
        let place = self.bodies.place(body);
        let [right, nose, up] =
            [DVec3::X, DVec3::Y, DVec3::Z].map(|way| place.transform_vector3(way));
        let supports = vehicle.supports.map(|point| place.transform_point3(point));

        // The water carries the four points below its floats (7.2).
        let weight = self.bodies.mass(body) * GRAVITY;
        let mut hits = [0.0_f64; 2];
        let mut wet = 0.0;
        let mut falls = 0.0_f64;
        for (n, point) in supports.into_iter().enumerate() {
            let Some(water) = self.water_at(point) else {
                continue;
            };
            wet += 0.25;
            let sinks = water.flow.z - self.bodies.velocity_at(body, point).z;
            falls = falls.max(sinks);
            let slows = 2.0 * (GRAVITY / DRAUGHT).sqrt() / GRAVITY;
            let share = (water.surface - point.z) / DRAUGHT + slows * sinks;
            let share = share.clamp(0.0, 4.0);
            self.bodies
                .press(body, DVec3::Z * weight / 4.0 * share, point);
            hits[n % 2] = hits[n % 2].max((share - 1.0) / 3.0);
        }

        if !std::mem::replace(&mut boat.is_afloat, wet > 0.0) && falls >= LANDS_HARD {
            self.bang(id, &mut boat.quiet[1], &[LANDS, SPLASHES]);
        }

        let floors = self.floors_below(supports, body);
        let near = floors.iter().flatten().count();
        let mut velocity = self.bodies.velocity(body);
        let mut spin = self.bodies.spin(body);
        let pace = velocity.length();
        if pace > SCRAPES_FROM
            && let Some(friction) = self.bodies.rubs(body)
        {
            let sound = SCRAPES[usize::from(friction >= ROUGH)];
            self.bang(id, &mut boat.quiet[0], &[sound]);
        }
        if wet > 0.0 && pace > WAKE_FROM {
            boat.ringed += pace * time;
            if boat.ringed > WAKE_EVERY {
                boat.ringed %= WAKE_EVERY;
                let there = place.transform_point3(vehicle.wake);
                if let Some(water) = self.water_at(there) {
                    self.wakes.push((there.with_z(water.surface), self.now));
                }
            }
        }
        if is_turned_over(place) {
            self.get_boat_up(boat, body, mover, place);
            return hits;
        }
        boat.lies = 0;

        // The propeller pushes against the air, so it does it there too (7.3).
        let along = velocity.dot(nose);
        let coasts = nose * along * wet * (1.0 - (-COASTS * time).exp());
        if wheel.gas == 0.0 {
            velocity -= coasts;
        } else if wheel.gas > 0.0 && near == 0 {
            // There it has all of its engine and no top speed: the jumps of the maps need that.
            velocity += nose * THRUST_IN_AIR * wheel.gas * time;
        } else {
            let way = wheel.gas.signum();
            let limit = vehicle.top_speed[usize::from(way < 0.0)];
            let rises = up * velocity.dot(up);
            let flat = velocity - rises;
            let pushed = flat + nose * way * THRUST * wheel.gas.abs() * time;
            // Up to its top speed, but it does not brake whoever is faster. Our own: that is the speed in all
            // directions, or whoever drifts could get faster and faster.
            velocity = rises + pushed.clamp_length_max(flat.length().max(limit));
            // What a jump has given it is lost again in the water.
            let more = (flat.length() - limit).max(0.0);
            velocity -= coasts.clamp_length_max(more);
        }
        if wheel.brakes && near > 0 {
            velocity -= velocity.with_z(0.0).clamp_length_max(BRAKES * time);
        }
        velocity -= right * velocity.dot(right) * wet * (1.0 - (-DRIFTS * time).exp());
        velocity = velocity.clamp_length_max(FASTEST_BOAT);

        // The rudder (7.4).
        let speed = along.abs();
        let sets_out = if wheel.gas == 0.0 { 0.0 } else { TURNS_LITTLE };
        let share = if near == 0 {
            TURNS_LITTLE
        } else {
            (speed / TURNS_FROM).clamp(sets_out, 1.0)
        };
        let goes = if speed < BOAT_IS_CALM {
            wheel.gas
        } else {
            along
        };
        let wanted = -boat.rudder * TURNS_BY.to_radians() * share;
        let wanted = if goes < 0.0 { -wanted } else { wanted };
        spin += up * (wanted - spin.dot(up)) * nearer(time, TURNS_IN);

        // It lies down on what is below, and in the air it does not topple over (7.5).
        let level = match floors {
            [None, None, None, None] => Some(DVec3::Z),
            [Some(a), Some(b), Some(c), Some(d)] => {
                Some((b - c).cross(a - d).normalize_or(DVec3::Z))
            }
            _ => None,
        };
        if let Some(level) = level {
            let pace = 4.0 / LEVELS_IN;
            let tilts = spin - up * spin.dot(up);
            let missing = up.cross(level);
            spin += (missing * pace * pace - tilts * 2.0 * pace) * time;
        }

        let is_calm = velocity.length() < BOAT_IS_CALM && wheel.gas == 0.0 && wheel.turn == 0.0;
        boat.calm = if is_calm && near > 0 {
            boat.calm + 1
        } else {
            0
        };
        if boat.calm as f64 * time >= BOAT_SLEEPS_AFTER {
            boat.calm = 0;
            self.bodies.sleep(body);
        } else {
            self.bodies.set_velocity(body, velocity, spin);
        }
        hits
    }

    /// Makes some noise, but not all the time.
    fn bang(&mut self, id: Id, quiet: &mut u64, sounds: &[&str]) {
        if self.now >= *quiet {
            *quiet = self.now + steps(NOISE_EVERY);
            for sound in sounds {
                self.tell(id, Event::Plays((*sound).to_owned()));
            }
        }
    }

    /// It has run into something that has stopped it.
    pub(crate) fn crash(&mut self, strike: &Strike) {
        let id = strike.by;
        let Some(mut boat) = self.boats.get(&id).copied() else {
            return;
        };
        if strike.towards.z < -STEEPEST_WALL {
            if strike.speed >= LANDS_HARD && boat.rolling.is_none() {
                self.bang(id, &mut boat.quiet[1], &[LANDS]);
            }
        } else {
            let fits = |crash: &&(f64, f64, &str)| {
                strike.velocity.length() >= crash.0 && strike.speed >= crash.1
            };
            let crashes = match boat.rolling {
                Some(_) => &CRASHES_OF_BUGGY,
                None => &CRASHES,
            };
            if let Some((.., sound)) = crashes.iter().find(fits) {
                self.bang(id, &mut boat.quiet[1], &[sound]);
            }
        }
        self.boats.insert(id, boat);
    }

    /// The boat that will soon run over somebody who stands there: which way leads out of its way.
    pub(crate) fn boat_comes(&self, feet: DVec3) -> Option<DVec3> {
        let comes = |id: &Id| {
            let velocity = object_velocity(self, *id).with_z(0.0);
            let way = (feet - self.objects.get(id)?.place.translation).with_z(0.0);
            let speed = velocity.length();
            if speed < RAMS_FROM || way.length() > SEES_BOAT_FROM {
                return None;
            }
            let along = velocity / speed;
            let ahead = way.dot(along);
            let aside = way - along * ahead;
            let is_near = (0.0..speed * SEES_BOAT_BEFORE).contains(&ahead);
            let away = aside.try_normalize().unwrap_or(along.cross(DVec3::Z));
            (is_near && aside.length() < BOAT_REACHES).then_some(away)
        };
        self.boats.keys().find_map(comes)
    }

    /// What is right below these points of a boat: water or something solid.
    fn floors_below(&self, points: [DVec3; 4], body: Handle) -> [Option<DVec3>; 4] {
        points.map(|point| {
            let from = point + DVec3::Z * FEELS_FROM;
            let way = DVec3::NEG_Z * (FEELS_FROM + FLOATS_REACH);
            let floor = self.bodies.first_on_way(body, from, way);
            let water = self.water_at(point - DVec3::Z * FLOATS_REACH);
            let water = water.map(|water| point.with_z(water.surface.min(from.z)));
            match (floor, water) {
                (Some(floor), Some(water)) if water.z > floor.z => Some(water),
                (floor, water) => floor.or(water),
            }
        })
    }

    /// Turns a boat that lies on its back or on its side around its nose, after a while and if there is
    /// room (7.5).
    fn get_boat_up(&mut self, boat: &mut Boat, body: Handle, mover: usize, place: DAffine3) {
        // Not while everything still finds its place.
        boat.lies += u64::from(self.now > 0);
        let time = self.bodies.pace();
        let left = LIES_FOR + GETS_UP_IN - boat.lies as f64 * time;
        if left > GETS_UP_IN {
            return;
        }
        if !self.has_room_to_stand(mover, place, 0.0) {
            boat.lies -= 1;
            return;
        }
        let middle = place.transform_point3(DVec3::Z * HEIGHT / 2.0);
        let turn = way_up(place, None);
        // The middle of its shape stays where it is, whatever the centre of its mass does.
        let spin = turn / left.max(4.0 * time);
        let arm = self.bodies.middle(body) - middle;
        self.bodies
            .set_velocity(body, spin.cross(arm) + DVec3::Z * GRAVITY * time, spin);
        if left <= time {
            // It has tried for long enough and begins anew.
            boat.lies = 0;
        }
    }

    /// Whether it fits in upright where it lies. It can be `jumps` higher when it gets there: the ground may
    /// slope.
    pub(crate) fn has_room_to_stand(&mut self, mover: usize, place: DAffine3, jumps: f64) -> bool {
        let nose = level_nose(place);
        let [min, max] = self.world.bounds(mover);
        let feet = ((min + max) / 2.0).with_z(min.z + 1.0);
        let was_solid = self.world.is_solid(mover);
        self.world.set_solid(mover, false);
        let is_free = [-30.0, 0.0, 30.0].into_iter().all(|ahead| {
            let lifted = |n| feet + nose * ahead + DVec3::Z * jumps * f64::from(n) / 4.0;
            (0..=4).any(|n| self.world.is_free(ROOM, lifted(n)))
        });
        self.world.set_solid(mover, was_solid);
        is_free
    }

    // Getting in and out (4).

    /// The player gets in, if nothing speaks against it.
    pub(crate) fn get_in(&mut self, id: Id, player: &mut Player) {
        let object = &self.objects[&id];
        let place = object.place;
        let Some(vehicle) = self.vehicles.get(&object.entity).cloned() else {
            return;
        };
        // A boat gets up by itself.
        let lies = vehicle.wheels.is_some() && is_turned_over(place);
        if self.boats[&id].is_locked || lies || self.ride.is_some() || player.is_apart() {
            self.ask_to_turn(id);
            self.tell(id, Event::Refused);
            return;
        }
        let from = place.inverse().transform_point3(player.eyes());
        let ways = vehicle.enters.iter().enumerate();
        let far = |way: &Way| way.place.distance_squared(from);
        let nearest = ways.min_by(|(_, a), (_, b)| far(a).total_cmp(&far(b)));
        let Some((way, _)) = nearest else {
            return;
        };
        self.drop_all();
        self.darken();
        self.fire(id, "PlayerOn", "", PLAYER);
        let boat = self.boats.get_mut(&id);
        if let Some(crane) = boat.and_then(|boat| boat.crane.as_mut()) {
            // shortcut: counted for each crane, and the player drives only one. Count it for the player when
            // another map has one, too.
            crane.sittings += 1;
            if crane.sittings <= SHOWS_KEYS {
                self.tell(PLAYER, Event::Hinted(crane::KEYS.to_owned()));
            }
        }
        let eyes = player.eyes();
        self.ride = Some(Ride {
            boat: id,
            phase: Phase::Enters(way),
            since: self.now,
            from,
            target: eyes,
            height: eyes.z,
            rises: 0.0,
            course: course(place).unwrap_or_default(),
            tilt: 0.0,
            sway: [0.0; 2],
        });
        let velocity = object_velocity(self, id);
        player.sit(place.transform_point3(vehicle.seat), eyes, velocity);
        if let Some(body) = self.objects[&id].body {
            self.bodies.wake(body);
        }
    }

    /// The use key of whoever sits in a boat.
    pub(crate) fn want_out(&mut self, player: &Player) {
        let Some(ride) = &self.ride else {
            return;
        };
        let (id, phase) = (ride.boat, ride.phase);
        let boat = self.boats.get(&id);
        let is_free = boat.is_some_and(|boat| !boat.is_locked && boat.is_on);
        if phase != Phase::Sits {
            return;
        }
        let way = self.way_out(id, player, None).filter(|_| is_free);
        match (way, &mut self.ride) {
            (Some((way, _)), Some(ride)) => {
                ride.phase = Phase::Leaves(way);
                ride.since = self.now;
            }
            _ => self.tell(id, Event::Refused),
        }
    }

    /// The first way out that is free, or this one if it is, and where the feet end.
    fn way_out(
        &mut self,
        id: Id,
        player: &Player,
        first: Option<usize>,
    ) -> Option<(usize, (DVec3, bool))> {
        let object = self.objects.get(&id)?;
        let (place, mover) = (object.place, object.mover?);
        let vehicle = self.vehicles.get(&object.entity)?.clone();
        let ways = ways_out(&vehicle, place);
        let seat = place.transform_point3(vehicle.eyes);
        let thin = Body {
            width: WAY_OUT_WIDTH,
            height: WAY_OUT_WIDTH,
        };
        let below = DVec3::Z * WAY_OUT_WIDTH / 2.0;
        let order = first.into_iter().chain(0..ways.len());
        for way in order.filter(|way| *way < ways.len()) {
            let end = place.transform_point3(ways[way].place);
            let Some(room) = player.room_below(end, &self.world) else {
                continue;
            };
            let was_solid = self.world.is_solid(mover);
            self.world.set_solid(mover, false);
            let wall = self.world.sweep(thin, seat - below, end - seat);
            self.world.set_solid(mover, was_solid);
            if wall.is_none() {
                return Some((way, room));
            }
        }
        None
    }

    fn get_out(&mut self, player: &mut Player, room: (DVec3, bool)) {
        if let Some(ride) = self.ride.take() {
            player.get_up(room, object_velocity(self, ride.boat));
            self.fire(ride.boat, "PlayerOff", "", PLAYER);
        }
    }

    /// The boat takes the player along, after it has moved.
    pub(crate) fn ride_on(&mut self, player: &mut Player, look: [f32; 2]) {
        let Some(mut ride) = self.ride.take() else {
            return;
        };
        let id = ride.boat;
        let object = self.objects.get(&id);
        let own = object.and_then(|own| Some((own.place, self.vehicles.get(&own.entity)?.clone())));
        let Some((place, vehicle)) = own.filter(|_| player.is_seated()) else {
            // Something has taken one of both away.
            if player.is_seated() {
                player.teleport(player.feet(), player.velocity(), &self.world);
            }
            self.fire(id, "PlayerOff", "", PLAYER);
            return;
        };
        let passed = (self.now - ride.since) as f64 * TICK.as_secs_f64();
        let ways = ways_out(&vehicle, place);
        let time = TICK.as_secs_f64();
        let mut leads = None;
        let eyes = match ride.phase {
            Phase::Enters(way) => {
                let way = &vehicle.enters[way];
                let left = passed - EYES_JOIN_IN;
                if left - way.seconds < time {
                    // Until its last frame, evenly from where the player looked at first.
                    let share = time / (time - left).max(time);
                    leads = Some((way.look_at(left / way.seconds.max(1e-3)), share));
                }
                let sits = left - way.seconds;
                if sits >= EYES_JOIN_IN {
                    ride.phase = Phase::Sits;
                }
                let begins = ride
                    .from
                    .lerp(way.at(0.0), (passed / EYES_JOIN_IN).min(1.0));
                let moves = way.at(left / way.seconds.max(1e-3));
                let ends = moves.lerp(vehicle.eyes, (sits / EYES_JOIN_IN).clamp(0.0, 1.0));
                if left < 0.0 { begins } else { ends }
            }
            Phase::Sits => vehicle.eyes,
            Phase::Leaves(way) => {
                // The boat can have turned over meanwhile, and then there are other ways.
                let own = &ways[way.min(ways.len() - 1)];
                let share = (passed / own.seconds.max(1e-3)).min(1.0);
                if share >= 1.0 {
                    if let Some((_, room)) = self.way_out(id, player, Some(way)) {
                        self.ride = Some(ride);
                        self.get_out(player, room);
                        return;
                    }
                    ride.phase = Phase::Sits;
                    self.tell(id, Event::Refused);
                    vehicle.eyes
                } else {
                    // What the movement misses at both ends is spread over it.
                    let join = 1.0 - (passed / EYES_JOIN_IN).min(1.0);
                    let begins = (vehicle.eyes - own.at(0.0)) * join;
                    own.at(share) + begins + (own.place - own.at(1.0)) * share
                }
            }
        };

        // Up and down the eyes follow a little later, but not on a long slope.
        let target = place.transform_point3(eyes);
        let rises = (target.z - ride.target.z) / time;
        let follows = nearer(time, EYES_RISE_IN);
        ride.rises += (rises - ride.rises) * follows;
        ride.height += ride.rises * time;
        ride.height += (target.z - ride.height) * follows;
        ride.height = ride
            .height
            .clamp(target.z - EYES_BELOW, target.z + EYES_ABOVE);
        ride.target = target;

        // The view turns with the nose, tilts a little with it, and never rolls.
        let now = course(place).unwrap_or(ride.course);
        let turned = wrapped(now - ride.course);
        ride.course = now;
        let nose = place.transform_vector3(DVec3::Y);
        let climbs = nose.z.clamp(-1.0, 1.0).asin().to_degrees();
        let ahead = (f64::from(look[1]) + turned - now).to_radians().cos();
        let tilt = (-climbs * VIEW_TILTS * ahead - ride.tilt) * nearer(time, VIEW_TILTS_IN);
        ride.tilt += tilt;
        ride.sway = [tilt, turned];
        if let Some(([pitch, yaw], share)) = leads {
            let [down, left] = look.map(f64::from);
            // The nose of the model points along y.
            let yaw = wrapped(now - 90.0 + yaw - left);
            ride.sway = [pitch + ride.tilt - down, yaw].map(|way| way * share);
        }

        let feet = place.transform_point3(vehicle.seat);
        player.sit(feet, target.with_z(ride.height), object_velocity(self, id));
        self.ride = Some(ride);
    }
}

/// Where the nose points, in degrees. `None` if that is up or down.
fn course(place: DAffine3) -> Option<f64> {
    let nose = place.transform_vector3(DVec3::Y).truncate();
    (nose.length() > 0.1).then(|| nose.y.atan2(nose.x).to_degrees())
}

fn ways_out(vehicle: &Vehicle, place: DAffine3) -> &[Way] {
    if is_turned_over(place) {
        &vehicle.exits_on_the_back
    } else {
        &vehicle.exits
    }
}

fn object_velocity(game: &Game, id: Id) -> DVec3 {
    let body = game.objects.get(&id).and_then(|object| object.body);
    body.map_or(DVec3::ZERO, |body| game.bodies.velocity(body))
}
