//! Gets into the boat or the buggy of a map, drives it along some points and gets out again, with the ordinary
//! controls. What follows says boat for both.
//! Tells how it lies in the water, how fast it gets and where it ends. Needs an installed game and changes
//! nothing in it.
//!
//! cargo run --release -p headwater-game --example drive -- <GAME_FOLDER> <GAME> <MAP> [X,Y]...
//!     [X,Y>X,Y>...]... [away=UNITS] [random=SECONDS,SEED] [before=SECONDS] [fine] [signals] [guns] [light] [where=NAME]... [trail=NAME]... [reload=SECONDS]... [-NAME] [#NUMBER.KEY=VALUE] [at=X,Y:NAME.INPUT]...
//!     [foot=X,Y,Z[:SECONDS]]... [push=X,Y,Z[:TIMES]]... [shoot=X,Y,Z]...
//!     [stand=X,Y,Z]... [crane=NAME,THING,X,Y]... [picture=SECONDS:X,Y,Z:PITCH,YAW:FILE]...
//!     [picture=SECONDS:eyes:FILE]... [to <MAP> ...]...
//!
//! X,Y: finds a way there, one after the other, and to the exit in the end if another map follows. Without
//! any it drives straight ahead.
//! X,Y>X,Y: finds a way to the first point and drives from there straight to the second one, and on to more
//! of them: over a jump.
//! foot=X,Y,Z:SECONDS: gets out there, walks to what is at this place and holds the use key for so long. Without
//! the seconds it only walks there.
//! stand=X,Y,Z: gets out and is put there: the way itself is not tried out.
//! crane=NAME,THING,X,Y: is put into the crane with this name, fetches the first thing with that name or of that
//!     class, sets it down there, and gets out.
//! push=X,Y,Z:TIMES: gets out there and pushes what is at this place with the gravity gun so many times.
//! shoot=X,Y,Z: gets out there and shoots at this place until something breaks. If nothing does from where the
//!     player stands, walks to where nothing is between them.
//! After both it walks back to the boat and gets in, before the next point.
//! random=SECONDS,SEED: presses random keys for so long instead, and tells what goes wrong.
//! before=SECONDS: gets in so long after the boat has come down, and not after 10 seconds.
//! signals: every signal is printed.
//! light: with the lamp of the boat on.
//! guns: with a gun on the boat the player shoots at the nearest enemy in sight all the way. Tells for how long
//!     there was one.
//! fine: tells ten times a second where it is, and not only once.
//! away=UNITS: how far it drives without points. 512 if it is not there.
//! -NAME: things with this name or of this class are not there.
//! #NUMBER.KEY=VALUE: another value for a key of an entity, with commas for spaces: where the boat begins.
//! reload=SECONDS: saves the game then and goes on from that.
//! trail=NAME: tells ten times a second where the things with this name are.
//! where=NAME: tells in the end where the things with this name are.
//! at=...: sends this signal when the boat comes near this point: what nobody has done yet to open a gate.
//! to: the exit has to lead to this map, and the player goes on in it. What follows counts for that one.
//! picture=...: what one would see from there so many seconds after the start, as a PNG file.
//! eyes: the same as the player sees it.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::rc::Rc;

use glam::{DVec2, DVec3};
use headwater_files::Game;
use headwater_formats::bsp::{Entity, Map};
use headwater_game::{Event, Game as Logic, Id, Luggage};
use headwater_movement::{Body, Controls, PLACEHOLDERS, Player, Who};
use headwater_world::models::Models;
use headwater_world::placement::View;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;
use headwater_world::vehicles::{AIRBOAT, is_driven};

#[path = "common/camera.rs"]
mod camera;
use camera::Camera;
#[path = "common/foot.rs"]
mod foot;

/// As near to a point the boat has got there, in units.
const NEAR: f64 = 96.0;
/// So long without getting nearer it is stuck, in seconds.
const PATIENCE: f64 = 8.0;
/// From so near a signal is sent that belongs to a point.
const REACH: f64 = 600.0;
/// How it is steered: so many seconds ahead, and how much of its velocity is taken off the direction in
/// which it shall go. From this angle on it brakes, in degrees.
const LOOKS_AHEAD: f64 = 0.4;
const SHORTEST_LOOK: f64 = 64.0;
const COUNTERS: f64 = 0.8;
const SHARP: f64 = 50.0;
/// As fast as the boat gets, and as fast as it goes where there is little room.
const SPEED: f64 = 598.0;
/// It drives like that through narrow places: the boat, and the buggy, whose wheels do not turn as far when
/// it is faster.
const SLOWLY: [f64; 2] = [300.0, 240.0];

/// The way is looked for in cells of this width, with a box that is as wide as the boat.
const CELL: f64 = 32.0;
const HULL: Body = Body {
    width: 90.0,
    height: 48.0,
};
/// Widths of more room around it, and how much more a way without that costs. Without the second one it is
/// tight.
const ROOMS: [(f64, f64); 3] = [(300.0, 1.0), (190.0, 3.0), (130.0, 8.0)];
/// It climbs so steep a slope with a run-up, so steep a one always, and gets over steps up to this height.
const STEEPEST: f64 = 0.75;
const STEEP: f64 = 0.5;
const LOWEST_STEP: f64 = 3.0;
const WADES: f64 = 16.0;
/// It falls as deep as this: the boat into water, and the buggy on its wheels.
const DEEPEST: [f64; 2] = [600.0, 128.0];
/// The buggy keeps so far away from edges if it can, for what costs, and drives slowly along them.
const EDGES: [(f64, f64); 2] = [(96.0, 30.0), (192.0, 5.0)];
/// It drives around things that are at least so large, if there is a way.
const LARGE: f64 = 80.0;
/// So many cells are searched while it does that, and then.
const MOST_CELLS: [usize; 2] = [400_000, 1_200_000];
/// So long without getting nearer the buggy uses its boost, in seconds: it hops then.
const TURBO_AFTER: f64 = 2.0;
/// After so many seconds it backs out and tries again, so often on each way.
const BACKS_AFTER: f64 = 5.0;
const BACKS: usize = 4;
/// A buggy that backs out less far than this is held fast, and is pushed so often at most.
const HELD_FAST: f64 = 40.0;
const PUSHES_FREE: usize = 12;
/// For so many seconds it tries to get out of what is locked.
const LOCKED_UP: usize = 90;
/// How often another way is looked for from where it is stuck.
const TRIES: usize = 14;
/// So many seconds.
const PUSHES: f64 = 5.0;
/// So much longer a way may be that does not lead where it got stuck, for each cell.
const BAD: f64 = 30_000.0;

/// On foot: how near the eyes come to what is used, to what is shot at, and how far before its middle that
/// ends.
const USES_FROM: f64 = 80.0;
/// The same for a point on the way.
const WALKS_TO: f64 = 48.0;
const GETS_IN_FROM: f64 = 95.0;
const SHOOTS_FROM: f64 = 600.0;
const PUSHES_FROM: f64 = 190.0;
const BEFORE_IT: f64 = 16.0;
const FIGHTS_FROM: f64 = 500.0;
/// The same for the gun of the boat.
const GUN_FROM: f64 = 3000.0;
const MOST_SHOTS: usize = 100;
const FIRST_SHOTS: usize = 30;
const GUNS: [&str; 3] = ["weapon_pistol", "weapon_smg1", "weapon_357"];

struct Drive {
    map: Rc<Map>,
    logic: Logic,
    player: Player,
    look: [f32; 2],
    steps: u32,
    camera: Option<Camera>,
    fastest: f64,
    /// How many things have broken so far.
    broken: usize,
    /// It tells where it is after so many steps.
    every: u32,
    /// Signals that are sent at some places.
    helps: Vec<(DVec2, String, String)>,
    /// Where the boat got stuck: other ways are better.
    bad: Vec<DVec2>,
    /// For so long after it got stuck the buggy uses its boost, to push away what is there.
    pushes_until: f64,
    /// The game is lost if the buggy gets in there.
    abysses: Vec<usize>,
    has_guns: bool,
    has_light: bool,
    /// When the game is saved and goes on from that, and what the map is made of.
    reloads: Vec<f64>,
    solids: Solids,
    /// Things whose way is told.
    trails: Vec<String>,
    is_buggy: bool,
    /// Since when an enemy is in sight of the gun.
    sees_since: Option<f64>,
    /// The map it is on its way to. Exits to others are not taken.
    next: Option<String>,
}

impl Drive {
    fn slowly(&self) -> f64 {
        SLOWLY[usize::from(self.is_buggy)]
    }

    fn time(&self) -> f64 {
        f64::from(self.steps) * 0.01
    }

    fn step(&mut self, controls: Controls, is_using: bool) {
        self.logic.kit.health = 100.0;
        if self.has_guns && self.logic.cannon_is_free().is_some() {
            let foe = self.nearest_foe(GUN_FROM);
            // For how long there is something to shoot at.
            let time = self.time();
            match (foe, self.sees_since) {
                (Some(_), None) => self.sees_since = Some(time),
                (None, Some(since)) => {
                    println!(
                        "{time:7.1} s  somebody was in sight for {:.2} s",
                        time - since
                    );
                    self.sees_since = None;
                }
                _ => {}
            }
            if let Some(chest) = foe {
                self.look_at(chest);
                self.logic.wants.attack = true;
            }
        }
        let controls = Controls {
            look: self.look,
            ..controls
        };
        let was_in = self.logic.ridden().is_some();
        if let Some(jump) = self.logic.tick(&mut self.player, &controls, is_using) {
            self.look = jump.look.unwrap_or(self.look);
        }
        self.logic
            .exit
            .take_if(|exit| Some(&exit.map) != self.next.as_ref());
        let sway = self.logic.sway();
        if was_in && self.logic.ridden().is_none() {
            println!(
                "{:7.1} s  out of the boat at {:.0}",
                self.time(),
                self.player.feet()
            );
        }
        self.look = [0, 1].map(|n| self.look[n] + sway[n]);
        self.steps += 1;
        let time = self.time();
        if self.reloads.extract_if(.., |at| *at <= time).count() > 0 {
            self.reload();
        }
        for name in self.trails.iter().filter(|_| self.steps.is_multiple_of(10)) {
            for id in self.logic.find(name) {
                let Some(own) = self.logic.whereabouts(id) else {
                    continue;
                };
                let [min, max] = own.bounds;
                println!(
                    "{time:7.1} s  {name} from {min:.0} to {max:.0}, the middle at {:.0}, {:.0} units a second",
                    min.midpoint(max),
                    own.speed
                );
            }
        }
        for (id, event) in self.logic.events() {
            let speed = self.player.velocity().length();
            match event {
                Event::Refused => println!("{time:7.1} s  {id} does not want to"),
                Event::Broke { entity, .. } => {
                    self.broken += 1;
                    let own = &self.map.entities[*entity];
                    let class = String::from_utf8_lossy(own.class());
                    println!("{time:7.1} s  breaks #{entity} {class} at {speed:.0}");
                }
                Event::Plays(sound) => println!("{time:7.1} s  heard: {sound} at {speed:.0}"),
                Event::Took { class, .. } => println!("{time:7.1} s  takes {class}"),
                _ => {}
            }
        }
        for note in std::mem::take(&mut self.logic.notes) {
            println!("{time:7.1} s  {note}");
        }
        for warning in std::mem::take(&mut self.logic.warnings) {
            println!("{time:7.1} s  WARNING {warning}");
        }
        if let Some(camera) = &mut self.camera {
            let view = View {
                position: self.player.eyes().as_vec3(),
                angles: [self.look[0], self.look[1], 0.0],
            };
            camera.look(&self.logic, time, &view);
        }
    }

    /// Saves the game and goes on with what comes out of that.
    fn reload(&mut self) {
        let data = self.logic.save(&self.player).unwrap();
        let timing = std::mem::take(&mut self.logic.timing);
        let (solids, arms) = (self.solids.clone(), self.logic.arms.clone());
        let is_traced = self.logic.is_traced;
        (self.logic, self.player) =
            Logic::restore(self.map.clone(), solids, timing, arms, &data).unwrap();
        self.logic.is_traced = is_traced;
        println!(
            "{:7.1} s  saved and loaded, {} bytes",
            self.time(),
            data.len()
        );
    }

    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 100.0) as u32 {
            self.step(Controls::default(), false);
        }
    }

    /// Place, direction of the nose and velocity, if there is a boat.
    fn boat(&self) -> Option<(Id, DVec3, DVec2, f64)> {
        let mut placed = self.logic.placed(1.0);
        let boat = placed.find(|own| is_driven(&self.map.entities[own.entity]))?;
        let nose = boat.turn * DVec3::Y;
        let up = (boat.turn * DVec3::Z)
            .z
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees();
        Some((boat.id, boat.origin, nose.truncate(), up))
    }

    /// How far the bottom of the floats is below the water.
    fn draught(&self, place: DVec3) -> Option<f64> {
        let water = self.logic.water_at(place - DVec3::Z)?;
        Some(water.surface - place.z)
    }

    fn get_in(&mut self) -> bool {
        let (_, place, nose, _) = self.boat().unwrap();
        let aside = nose.perp().extend(0.0) * if self.is_buggy { 80.0 } else { 64.0 };
        self.player.teleport(
            place - aside + DVec3::Z * 24.0,
            DVec3::ZERO,
            &self.logic.world,
        );
        self.wait(0.5);
        let (_, place, ..) = self.boat().unwrap();
        self.look_at(place + DVec3::Z * 30.0);
        self.step(Controls::default(), true);
        for _ in 0..300 {
            self.step(Controls::default(), false);
        }
        self.logic.ridden().is_some()
    }

    fn look_at(&mut self, there: DVec3) {
        let way = there - self.player.eyes();
        let [x, y, z] = way.to_array();
        self.look = [-z.atan2(x.hypot(y)), y.atan2(x)].map(|a| a.to_degrees() as f32);
    }

    /// What a box as large as the boat meets.
    fn tell_what_is_near(&self, place: DVec3) {
        let size = Body {
            width: 150.0,
            height: 70.0,
        };
        for touch in self.logic.world.touches(size, place + DVec3::Z * 6.0, 8.0) {
            let entity = self.logic.entity_of(touch.mover);
            let Some(entity) = entity.filter(|own| !is_driven(&self.map.entities[*own])) else {
                continue;
            };
            let own = &self.map.entities[entity];
            let word =
                |key: &str| String::from_utf8_lossy(own.get(key).unwrap_or_default()).into_owned();
            let bounds = self.logic.world.bounds(touch.mover);
            println!(
                "    near it: #{entity} {} {} from {:.0} to {:.0}",
                word("classname"),
                word("targetname"),
                bounds[0],
                bounds[1]
            );
        }
    }

    /// Drives along points that lie close together. Returns whether the boat has got to the last one, or
    /// into an exit.
    fn drive_along(&mut self, points: &[Point]) -> bool {
        let last = points.len() - 1;
        let mut next = 0;
        let mut nearest = (f64::INFINITY, self.time());
        let mut backs = 0;
        loop {
            let Some((_, place, nose, tilt)) = self.boat() else {
                println!("{:7.1} s  the boat is gone", self.time());
                return false;
            };
            let there = place.truncate();
            if self.logic.exit.is_some() {
                return true;
            }
            if self.logic.is_lost() {
                return false;
            }
            for (_, name, input) in self
                .helps
                .extract_if(.., |own| own.0.distance(there) < REACH)
            {
                println!(
                    "{:7.1} s  HELPED: {name}.{input}",
                    f64::from(self.steps) * 0.01
                );
                self.logic.signal(&name, &input);
            }
            let far = |point: usize| points[point].place.distance(there);
            let velocity = self.player.velocity();
            self.fastest = self.fastest.max(velocity.length());
            // It heads for a point that is some way ahead, the farther the faster it is.
            let ahead = SHORTEST_LOOK + velocity.length() * LOOKS_AHEAD;
            while next < last && (far(next) < ahead || far(next + 1) < far(next)) {
                next += 1;
                nearest = (f64::INFINITY, self.time());
            }
            if next == last && far(last) < NEAR {
                return true;
            }
            if far(next) < nearest.0 - 1.0 {
                nearest = (far(next), self.time());
            }
            if self.is_buggy && self.time() - nearest.1 > BACKS_AFTER && backs < BACKS {
                backs += 1;
                self.back_out();
                nearest = (f64::INFINITY, self.time());
                continue;
            }
            if self.time() - nearest.1 > PATIENCE {
                return false;
            }
            let way = (points[next].place - there).normalize_or_zero();
            // What it still has of its old direction it has to lose.
            let way = way * velocity.length().max(SPEED) - velocity.truncate() * COUNTERS;
            let angle = nose.angle_to(way.normalize_or(nose)).to_degrees();
            let is_sharp = angle.abs() > SHARP && velocity.length() > self.slowly();
            let is_tight = points[next].is_tight && velocity.length() > self.slowly();
            let much = if self.is_buggy { 1.2 } else { 1.5 };
            let brakes = is_sharp || is_tight && velocity.length() > much * self.slowly();
            self.step(
                Controls {
                    walk: [
                        match (is_sharp || is_tight, brakes && self.is_buggy) {
                            (_, true) => -1.0,
                            (true, _) => 0.0,
                            _ => 1.0,
                        },
                        (angle / 20.0).clamp(-1.0, 1.0) as f32,
                    ],
                    up: f32::from(brakes && !self.is_buggy),
                    is_fast: self.is_buggy
                        && (self.time() < self.pushes_until
                            || self.time() - nearest.1 > TURBO_AFTER),
                    ..Controls::default()
                },
                false,
            );
            if self.steps.is_multiple_of(self.every) {
                println!(
                    "{:7.1} s  at {place:.0}, nose {:.0}, {:.0} units a second, tilted {tilt:.0}, eyes {:.0} above it",
                    self.time(),
                    nose.to_angle().to_degrees(),
                    velocity.length(),
                    self.player.eyes().z - place.z
                );
            }
        }
    }

    /// Turns nearly on the spot until the nose points there.
    fn turn_to(&mut self, there: DVec2) {
        for step in 1..=1500 {
            let Some((_, place, nose, _)) = self.boat() else {
                return;
            };
            if self.is_buggy && step % 300 == 0 {
                // Its nose can be at a wall.
                self.back_out();
            }
            let angle = nose
                .angle_to((there - place.truncate()).normalize_or(nose))
                .to_degrees();
            let speed = self.player.velocity().length();
            if angle.abs() < 4.0 && speed < 100.0 {
                return;
            }
            let walk = [0.15, (angle / 20.0).clamp(-1.0, 1.0) as f32];
            self.step(
                Controls {
                    walk,
                    up: f32::from(speed > 80.0),
                    ..Controls::default()
                },
                false,
            );
        }
    }

    /// Backwards out of something.
    fn back_out(&mut self) {
        for _ in 0..150 {
            let walk = [-1.0, 0.0];
            self.step(
                Controls {
                    walk,
                    ..Controls::default()
                },
                false,
            );
        }
    }

    /// Where the boat would be at this place if it came from a bit higher: on the floor or on water.
    fn rests(&self, feet: DVec3) -> Option<DVec3> {
        let deepest = DEEPEST[usize::from(self.is_buggy)];
        let way = DVec3::NEG_Z * deepest;
        let floor = self
            .logic
            .world
            .sweep(HULL, feet, way)
            .map(|hit| feet + way * hit.share);
        // The water is looked for a little below each height on the way down.
        let lowest = floor.map_or(feet.z - deepest, |floor| floor.z);
        let depths = (0..).map(|n| feet.z - f64::from(n) * 24.0);
        let mut depths = depths.take_while(|z| *z > lowest - 24.0);
        let water = depths.find_map(|z| self.logic.water_at(feet.with_z(z.max(lowest) + 1.0)));
        let water = water.map(|water| water.surface).filter(|z| *z < feet.z);
        if self.is_buggy {
            // It wades, but it does not swim.
            let is_dry = |floor: &DVec3| water.is_none_or(|water| water < floor.z + WADES);
            return floor.filter(is_dry);
        }
        match (floor, water) {
            (Some(floor), Some(water)) => Some(floor.with_z(floor.z.max(water))),
            (floor, water) => floor.or(water.map(|water| feet.with_z(water))),
        }
    }

    /// A way for the boat to somewhere, far from walls if there is room. What can be broken, opened,
    /// pushed away or run over is not in its way.
    fn plan(&mut self, goal: impl Fn(DVec3) -> bool, middle: DVec2) -> Option<Vec<Point>> {
        let careful = self.is_buggy.then(|| self.plan_so(&goal, middle, true));
        careful
            .flatten()
            .or_else(|| self.plan_so(&goal, middle, false))
    }

    fn plan_so(
        &mut self,
        goal: impl Fn(DVec3) -> bool,
        middle: DVec2,
        is_careful: bool,
    ) -> Option<Vec<Point>> {
        let (_, start, ..) = self.boat()?;
        let class =
            |entity: usize| String::from_utf8_lossy(self.map.entities[entity].class()).into_owned();
        let mut changed = Vec::new();
        for (mover, entity) in self.logic.solid_entities() {
            let is_solid = self.logic.world.is_solid(mover);
            let blocks = match &class(entity)[..] {
                "func_vehicleclip" => true,
                "func_brush" | "func_wall" | "func_tracktrain" => is_solid,
                own if own.starts_with("prop_physics") && is_careful => {
                    let [min, max] = self.logic.world.bounds(mover);
                    is_solid && (max - min).truncate().max_element() > LARGE
                }
                own if own.starts_with("prop_dynamic") => is_solid,
                _ => false,
            };
            if blocks != is_solid {
                changed.push((mover, is_solid));
            }
        }
        for (mover, is_solid) in &changed {
            self.logic.world.set_solid(*mover, !is_solid);
        }
        self.logic.world.set_who(Who::Thing);
        let most = MOST_CELLS[usize::from(self.is_buggy && !is_careful)];
        let found = self.search(start, goal, middle, most);
        self.logic.world.set_who(Who::Player);
        for (mover, is_solid) in changed {
            self.logic.world.set_solid(mover, is_solid);
        }
        found
    }

    /// Where the boat ends on this way along the floor or the water. Slopes have no steps, and logs do.
    fn rolls(&self, from: DVec3, way: DVec3) -> Option<DVec3> {
        let part = way / 4.0;
        let climbs = DVec3::Z * (STEEPEST * part.length() + LOWEST_STEP);
        let world = &self.logic.world;
        (0..4).try_fold(from, |place, _| {
            let from = place + climbs;
            let is_open = world.is_free(HULL, from) && world.sweep(HULL, from, part).is_none();
            is_open.then(|| self.rests(from + part)).flatten()
        })
    }

    fn search(
        &self,
        start: DVec3,
        goal: impl Fn(DVec3) -> bool,
        middle: DVec2,
        most: usize,
    ) -> Option<Vec<Point>> {
        let cell = |place: DVec3| {
            [
                (place.x / CELL).floor() as i64,
                (place.y / CELL).floor() as i64,
                (place.z / 32.0).round() as i64,
            ]
        };
        let sides = [
            [1, 0],
            [-1, 0],
            [0, 1],
            [0, -1],
            [1, 1],
            [1, -1],
            [-1, 1],
            [-1, -1],
        ];
        let world = &self.logic.world;
        let volumes = self.logic.solid_entities().into_iter();
        let volumes = volumes.filter(|(_, own)| self.is_buggy && self.abysses.contains(own));
        let abysses: Vec<_> = volumes.map(|(mover, _)| mover).collect();
        // On a slope the box lies higher than the tilted boat, and beside a wall farther away than the turned
        // one.
        let lifts = [8.0, 24.0, 48.0, 72.0];
        let around = [0.0, CELL, 2.0 * CELL].into_iter().flat_map(|far| {
            let sides = sides.into_iter();
            sides.flat_map(move |[x, y]| {
                let aside = DVec3::new(x as f64, y as f64, 0.0) * far;
                lifts.map(|lift| start + aside + DVec3::Z * lift)
            })
        });
        let free = around.into_iter().find(|from| world.is_free(HULL, *from))?;
        let first = self.rests(free)?;
        // Place, where it came from, the cost until there, and whether it is tight.
        let mut known: HashMap<[i64; 3], (DVec3, [i64; 3], f64, bool)> = HashMap::new();
        known.insert(cell(first), (first, cell(first), 0.0, false));
        let rest = |place: DVec3| place.truncate().distance(middle);
        let mut waiting = BinaryHeap::from([(Reverse(rest(first) as u64), cell(first))]);
        let mut done = HashSet::new();
        while let Some((_, at)) = waiting.pop() {
            if !done.insert(at) {
                continue;
            }
            let (place, _, cost, _) = known[&at];
            if goal(place) {
                let mut points = Vec::new();
                let mut at = at;
                loop {
                    let (place, from, _, is_tight) = known[&at];
                    points.push(Point {
                        place: place.truncate(),
                        is_tight,
                    });
                    if from == at {
                        break;
                    }
                    at = from;
                }
                points.reverse();
                return Some(points);
            }
            if done.len() > most {
                break;
            }
            for [x, y] in sides {
                let way = DVec3::new(x as f64, y as f64, 0.0) * CELL;
                let Some(there) = self.rolls(place, way) else {
                    continue;
                };
                let next = cell(there);
                let is_in = |own: &usize| world.meet(*own, HULL, there, DVec3::NEG_Z).is_some();
                if done.contains(&next) || abysses.iter().any(is_in) {
                    continue;
                }
                let has_room = |width: f64| {
                    let body = Body { width, ..HULL };
                    world.is_free(body, there + DVec3::Z * 36.0)
                };
                let narrow = ROOMS.map(|(width, costs)| if has_room(width) { 0.0 } else { costs });
                let is_edge = |far: f64| {
                    sides[..4].iter().any(|[x, y]| {
                        let aside = DVec3::new(*x as f64, *y as f64, 0.0) * far;
                        self.rests(there + aside + DVec3::Z * CELL).is_none()
                    })
                };
                let mut edges = EDGES.iter().filter(|_| self.is_buggy);
                let edge = edges.find(|(far, _)| is_edge(*far));
                let edge = edge.map_or(0.0, |(_, costs)| *costs);
                let is_tight = narrow[1] > 0.0 || edge > 0.0;
                // From heights it falls, and that is no way for a quiet driver.
                let falls = (place.z - there.z - CELL).max(0.0) * 4.0;
                let climbs = (there.z - place.z - STEEP * way.length()).max(0.0) * 40.0;
                let at_bad = |bad: &DVec2| bad.distance(there.truncate()) < CELL * 3.0;
                let bad = self.bad.iter().filter(|bad| at_bad(bad)).count() as f64 * BAD;
                let cost = cost
                    + way.length() * (1.0 + narrow.iter().sum::<f64>() + edge)
                    + falls
                    + climbs
                    + bad;
                if known.get(&next).is_none_or(|known| known.2 > cost) {
                    known.insert(next, (there, at, cost, is_tight));
                    waiting.push((Reverse((cost + rest(there)) as u64), next));
                }
            }
        }
        let nearest = done.iter().map(|at| known[at].0);
        let nearest = nearest.min_by(|a, b| rest(*a).total_cmp(&rest(*b)));
        println!(
            "{:7.1} s  no way among {} places, nearest is {:.0}",
            self.time(),
            done.len(),
            nearest.unwrap_or(first)
        );
        None
    }

    /// Finds ways until the boat is there. Returns whether it has got there or into an exit.
    fn find_and_drive(&mut self, goal: impl Fn(DVec3) -> bool, middle: DVec2) -> bool {
        let mut failures = 0;
        for tries in 0..TRIES {
            let Some(points) = self.plan(&goal, middle) else {
                // It can stand on a slope that no way crosses.
                self.back_out();
                failures += 1;
                if failures > 2 {
                    return false;
                }
                continue;
            };
            if tries == 0 {
                println!(
                    "{:7.1} s  a way of {} points to {middle:.0}",
                    self.time(),
                    points.len()
                );
            }
            if self.drive_along(&points) {
                return true;
            }
            let Some((_, place, ..)) = self.boat() else {
                return false;
            };
            if self.logic.is_lost() {
                println!("{:7.1} s  the game is lost at {place:.0}", self.time());
                return false;
            }
            println!("{:7.1} s  stuck at {place:.0}", self.time());
            self.tell_what_is_near(place);
            let (_, _, nose, _) = self.boat().expect("it was there");
            self.bad.push(place.truncate() + nose * 70.0);
            self.back_out();
            self.pushes_until = self.time() + PUSHES;
            let backed = self.boat().map(|own| own.1.distance(place));
            if self.is_buggy && backed.is_some_and(|far| far < HELD_FAST) && !self.push_free() {
                return false;
            }
        }
        false
    }
}

/// Where the boat goes, and whether there is little room around it.
#[derive(Clone, Copy)]
struct Point {
    place: DVec2,
    is_tight: bool,
}

impl Drive {
    /// Presses random keys and gets in again whenever the player is out. The boat has to stay in the map.
    fn drive_at_random(&mut self, seconds: f64, mut seed: u32) {
        let mut below = |limit: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) % limit
        };
        let limits = &self.map.models[0];
        let [min, max] =
            [limits.mins, limits.maxs].map(|corner| DVec3::from(corner.map(f64::from)));
        let until = self.time() + seconds;
        let (mut way, mut rides, mut most_tilt) = (0.0, 0, 0.0_f64);
        while self.time() < until {
            let controls = Controls {
                // Mostly ahead.
                walk: [
                    [1.0, 1.0, 0.0, -1.0][below(4) as usize],
                    below(3) as f32 - 1.0,
                ],
                up: f32::from(below(8) == 0),
                ..Controls::default()
            };
            let gets_out = below(100) == 0;
            for step in 0..10 + below(80) {
                self.step(controls, gets_out && step == 0);
                let Some((_, place, _, tilt)) = self.boat() else {
                    println!("{:7.1} s  the boat is gone", self.time());
                    return;
                };
                assert!(place.is_finite() && self.player.eyes().is_finite());
                assert!(
                    place.cmpgt(min - 512.0).all() && place.cmplt(max + 512.0).all(),
                    "out of the map at {place}"
                );
                way += self.player.velocity().length() * 0.01;
                self.fastest = self.fastest.max(self.player.velocity().length());
                most_tilt = most_tilt.max(tilt);
            }
            if self.logic.ridden().is_none() {
                self.wait(1.0);
                rides += 1;
                if !self.get_in() {
                    let (_, place, ..) = self.boat().unwrap();
                    println!("{:7.1} s  cannot get in at {place:.0}", self.time());
                }
            }
        }
        println!(
            "{:7.1} s  {way:.0} units, fastest {:.0}, got in {rides} times again, tilted {most_tilt:.0} at \
             most, {:?} things and those that move",
            self.time(),
            self.fastest,
            self.logic.loose_things()
        );
    }
}

/// What cannot be done from the boat.
impl Drive {
    /// Gets out, or waits until that is possible: the crane of `d2_coast_01` carries whoever sits there.
    fn leave(&mut self) {
        for _ in 0..LOCKED_UP {
            if self.logic.ridden().is_none() {
                return;
            }
            while self.player.velocity().length() > 10.0 {
                let brakes = Controls {
                    up: 1.0,
                    ..Controls::default()
                };
                self.step(brakes, false);
            }
            self.step(Controls::default(), true);
            self.wait(1.0);
        }
    }

    /// Gets out if necessary, and walks there. Tries again if something has moved on the way.
    fn walk(&mut self, there: DVec3, is_there: impl Fn(&Player, &Logic) -> bool) -> bool {
        self.leave();
        for _ in 0..TRIES {
            self.fight();
            // Not in the middle of a fall.
            for _ in 0..300 {
                let own = &self.player;
                if own.is_on_floor() || own.is_swimming() || own.is_on_ladder() {
                    break;
                }
                self.step(Controls::default(), false);
            }
            let player = self.player.clone();
            let find = |logic: &mut Logic| {
                foot::way(&player, &logic.world, there, |own| is_there(own, logic))
            };
            let way = self.logic.without_people(find);
            let way = match way {
                Ok(way) => way,
                Err(nearest) => {
                    println!(
                        "{:7.1} s  no way on foot from {:.0} to {there:.0}, nearest is {nearest:.0}",
                        self.time(),
                        self.player.feet()
                    );
                    return false;
                }
            };
            println!(
                "{:7.1} s  walks {:.1} s from {:.0} to {there:.0}",
                self.time(),
                way.len() as f64 / 100.0,
                self.player.feet()
            );
            for controls in way {
                self.look = controls.look;
                self.step(controls, false);
            }
            self.wait(0.3);
            if is_there(&self.player, &self.logic) {
                println!("{:7.1} s  is there: {:.0}", self.time(), self.player.feet());
                return true;
            }
        }
        false
    }

    /// Drives a crane until its magnet hangs still above this place. Returns whether it does.
    fn turn_crane(&mut self, [axis, tip, magnet]: [Id; 3], to: DVec2) -> bool {
        const PATIENCE: usize = 9000;
        let place = |own: &Self, id: Id| {
            let [min, max] = own.logic.whereabouts(id).unwrap().bounds;
            min.midpoint(max).truncate()
        };
        let axis = {
            let placed = self.logic.placed(1.0).find(|own| own.id == axis);
            placed.map_or(DVec2::ZERO, |own| own.origin.truncate())
        };
        let mut before = place(self, magnet);
        let mut calm = 0;
        for _ in 0..PATIENCE {
            let (own, goal) = (place(self, tip) - axis, to - axis);
            let left = own.angle_to(goal).to_degrees();
            let out = goal.length() - own.length();
            // It goes on for half a second when nobody turns it any more.
            let key = |left: f64, ahead: f64| (left / ahead).clamp(-1.0, 1.0) as f32;
            let is_there = left.abs() < 1.0 && out.abs() < 12.0;
            let walk = [key(out, 60.0), key(left, 12.0)];
            let controls = Controls {
                walk: if is_there { [0.0; 2] } else { walk },
                ..Controls::default()
            };
            self.step(controls, false);
            let now = place(self, magnet);
            let is_calm = is_there && now.distance(before) < 0.4 && now.distance(to) < 40.0;
            calm = if is_calm { calm + 1 } else { 0 };
            before = now;
            if calm > 50 {
                return true;
            }
        }
        false
    }

    fn work_crane(&mut self, text: &str) -> bool {
        let words: Vec<_> = text.split(',').collect();
        let [name, thing, x, y] = words[..] else {
            panic!("crane=NAME,THING,X,Y");
        };
        let to = DVec2::new(x.parse().unwrap(), y.parse().unwrap());
        self.leave();
        let first = |own: &Self, name: &str| own.logic.find(name).first().copied();
        let (Some(crane), Some(load)) = (first(self, name), first(self, thing)) else {
            println!("{:7.1} s  there is no crane or no {thing}", self.time());
            return false;
        };
        let number = self.logic.whereabouts(crane).unwrap().entity;
        let magnet = self.map.entities[number].get("magnetname");
        let magnet = String::from_utf8_lossy(magnet.unwrap_or_default()).to_lowercase();
        let cable = headwater_world::ropes::cables(number)[0].clone();
        let (Some(tip), Some(magnet)) = (first(self, &cable), first(self, &magnet)) else {
            return false;
        };
        self.logic.signal(name, "forceplayerin");
        self.wait(4.5);
        let own = [crane, tip, magnet];
        let height = |own: &Self| own.logic.whereabouts(load).unwrap().bounds[0].z;
        let from = self.logic.whereabouts(load).unwrap().bounds;
        let from = from[0].midpoint(from[1]).truncate();
        for attempt in 1..=5 {
            let is_there = self.turn_crane(own, from);
            println!("{:7.1} s  the magnet is above it: {is_there}", self.time());
            let low = height(self);
            self.logic.wants.attack = true;
            self.wait(12.0);
            println!(
                "{:7.1} s  it is lifted by {:.0}",
                self.time(),
                height(self) - low
            );
            if height(self) > low + 100.0 {
                break;
            }
            if attempt == 5 {
                return false;
            }
        }
        let is_there = self.turn_crane(own, to);
        println!("{:7.1} s  it is above its goal: {is_there}", self.time());
        self.logic.wants.attack = true;
        self.wait(4.0);
        let place = self.logic.whereabouts(load).unwrap().bounds;
        println!(
            "{:7.1} s  it lies at {:.0}",
            self.time(),
            place[0].midpoint(place[1])
        );
        self.step(Controls::default(), true);
        self.wait(4.0);
        let is_out = self.logic.ridden().is_none();
        println!(
            "{:7.1} s  gets out: {is_out}, {:.0}",
            self.time(),
            self.player.feet()
        );
        is_there && is_out
    }

    fn act_on_foot(&mut self, what: &str, text: &str) -> bool {
        if what == "crane" {
            return self.work_crane(text);
        }
        let (place, seconds) = text.split_once(':').unwrap_or((text, ""));
        let numbers: Vec<f64> = place.split(',').map(|n| n.parse().unwrap()).collect();
        let place = DVec3::from_slice(&numbers);
        if what == "stand" {
            self.leave();
            let world = &self.logic.world;
            self.player.teleport(place, DVec3::ZERO, world);
            self.wait(0.5);
            println!(
                "{:7.1} s  HELPED: stands at {:.0}",
                self.time(),
                self.player.feet()
            );
            return true;
        }
        let reach = match what {
            "foot" => USES_FROM,
            "push" => PUSHES_FROM,
            _ => SHOOTS_FROM,
        };
        let is_there = |player: &Player, logic: &Logic| {
            let way = place - player.eyes();
            let before = place - way.normalize_or_zero() * BEFORE_IT;
            way.length() < reach
                && player.is_on_floor()
                && !player.is_crouched()
                && logic.world.is_open(player.eyes(), before)
        };
        if what == "foot" && seconds.is_empty() {
            return self.walk(place, |player, _| player.feet().distance(place) < WALKS_TO);
        }
        if what == "shoot" && self.logic.ridden().is_none() && self.breaks(place, FIRST_SHOTS) {
            // Bullets get through meshes that nobody can walk through.
            return true;
        }
        let is_here = self.logic.ridden().is_none() && is_there(&self.player, &self.logic);
        if !is_here && !self.walk(place, is_there) {
            return false;
        }
        if what == "push" {
            if !self.takes_gravity_gun() {
                return false;
            }
            for _ in 0..seconds.parse().unwrap_or(1) {
                println!(
                    "{:7.1} s  pushes what is at {place:.0} from {:.0}",
                    self.time(),
                    self.player.feet()
                );
                self.look_at(place);
                self.logic.wants.attack = true;
                self.wait(1.0);
            }
            self.logic.wants.swap = true;
            return true;
        }
        self.look_at(place);
        if what == "foot" {
            let seconds: f64 = seconds.parse().unwrap();
            for _ in 0..(seconds * 100.0) as usize + 1 {
                self.step(Controls::default(), true);
            }
            self.wait(1.0);
            return true;
        }
        let is_done = self.breaks(place, MOST_SHOTS);
        if !is_done {
            println!("{:7.1} s  nothing breaks at {place:.0}", self.time());
        }
        is_done
    }

    /// Shoots there until something breaks, so many times at most.
    fn breaks(&mut self, place: DVec3, most: usize) -> bool {
        let before = self.broken;
        (0..most).any(|_| {
            self.shoot_at(place);
            self.broken > before
        })
    }

    /// Looks there and fires once, or takes something to fire with.
    fn shoot_at(&mut self, place: DVec3) {
        let is_gun = |class: &str| GUNS.contains(&class);
        let choice = self.logic.choice();
        let choice = choice.map(|own| &self.logic.arms.weapons[own.weapon].class);
        let held = self.logic.weapon().map(|(own, _)| &own.class);
        if choice.or(held).is_some_and(|class| is_gun(class)) {
            // The rounds never end: this is not about the fight.
            if let Some(class) = held.filter(|class| is_gun(class)).cloned() {
                let own = self.logic.kit.weapons.entry(class).or_default();
                *own = (*own).max(1);
            }
            self.logic.wants.attack = true;
        } else {
            self.logic.wants.scroll = 1;
        }
        self.look_at(place);
        self.wait(0.15);
    }

    /// The middle of the nearest enemy who can be seen and is no farther away than this.
    fn nearest_foe(&self, far: f64) -> Option<DVec3> {
        let eyes = self.player.eyes();
        let foes = self.logic.enemies().filter_map(|(id, ..)| {
            let [min, max] = self.logic.whereabouts(id)?.bounds;
            Some(min.midpoint(max))
        });
        let seen = foes
            .filter(|chest| chest.distance(eyes) < far && self.logic.world.is_open(eyes, *chest));
        seen.min_by(|a, b| a.distance(eyes).total_cmp(&b.distance(eyes)))
    }

    /// Shoots at whoever is near and can be seen, for a while.
    fn fight(&mut self) {
        for shot in 0..MOST_SHOTS {
            let Some(chest) = self.nearest_foe(FIGHTS_FROM) else {
                return;
            };
            if shot == 0 {
                println!("{:7.1} s  shoots at somebody at {chest:.0}", self.time());
            }
            self.shoot_at(chest);
        }
    }

    fn takes_gravity_gun(&mut self) -> bool {
        const GUN: &str = "weapon_physcannon";
        let gun = self.logic.kit.weapons.entry(GUN.to_owned());
        gun.or_default();
        for _ in 0..4 {
            let held = self.logic.weapon();
            if held.is_some_and(|(own, _)| own.class == GUN) {
                return true;
            }
            self.logic.wants.swap = true;
            self.wait(1.5);
        }
        println!("{:7.1} s  the gravity gun is not in the hands", self.time());
        false
    }

    /// Gets out of a buggy that is held fast, pushes it from there with the gravity gun, and gets in again.
    fn push_free(&mut self) -> bool {
        self.leave();
        if !self.takes_gravity_gun() {
            return false;
        }
        let from = self.boat().map(|own| own.1);
        for _ in 0..PUSHES_FREE {
            let Some((_, place, _, tilt)) = self.boat() else {
                return false;
            };
            println!(
                "{:7.1} s  pushes it at {place:.0}, tilted {tilt:.0}, from {:.0}",
                self.time(),
                self.player.feet()
            );
            if from.is_some_and(|from| from.distance(place) > HELD_FAST) {
                break;
            }
            self.look_at(place + DVec3::Z * 30.0);
            self.logic.wants.attack = true;
            self.wait(1.0);
        }
        self.logic.wants.swap = true;
        self.board()
    }

    /// Walks back to the boat and gets in, unless the player sits there.
    fn board(&mut self) -> bool {
        if self.logic.ridden().is_some() {
            return true;
        }
        let Some((_, place, ..)) = self.boat() else {
            return false;
        };
        let seat = place + DVec3::Z * 30.0;
        if !self.walk(seat, |player, _| {
            player.eyes().distance(seat) < GETS_IN_FROM
        }) {
            return false;
        }
        let (_, place, nose, _) = self.boat().unwrap();
        self.look_at(place + DVec3::Z * 30.0);
        self.step(Controls::default(), true);
        self.wait(3.0);
        self.look = [0.0, nose.to_angle().to_degrees() as f32];
        println!(
            "{:7.1} s  gets in again: {}",
            self.time(),
            self.logic.ridden().is_some()
        );
        self.logic.ridden().is_some()
    }
}

impl Drive {
    /// Opens a map, with whoever comes from the one before.
    fn open(game: &mut Game, name: &str, rest: &[String], before: Option<Self>) -> Self {
        let mut map = game.open_map(name.as_ref()).unwrap();
        for text in rest.iter().filter_map(|text| text.strip_prefix('#')) {
            let (number, change) = text.split_once('.').expect("NUMBER.KEY=VALUE");
            let (key, value) = change.split_once('=').expect("KEY=VALUE");
            let own = &mut map.entities[number.parse::<usize>().unwrap()];
            own.pairs
                .retain(|(own, _)| !own.eq_ignore_ascii_case(key.as_bytes()));
            own.pairs.push((key.into(), value.replace(',', " ").into()));
        }
        // Before those who come along, who are counted from the end.
        headwater_world::items::add_patterns(&mut map);
        headwater_world::pieces::add_patterns(game, &mut map);
        headwater_world::talk::add_scenes(game, &mut map);
        let luggage: Option<Luggage> = before.as_ref().map(|before| {
            let exit = before.logic.exit.as_ref().expect("it is in one");
            assert_eq!(exit.map, name);
            before.logic.pack(exit, &mut map).unwrap()
        });
        let map = Rc::new(map);
        let models = Models::load(game, &map);
        let timing = Timing::load(game, &map, &models);
        let mut solids = Solids::new(&map, &models);
        let is_left_out = |entity: usize| {
            let own = &map.entities[entity];
            let mut names = rest.iter().filter_map(|text| text.strip_prefix('-'));
            names.any(|name| {
                [Some(own.class()), own.get("targetname")].contains(&Some(name.as_bytes()))
            })
        };
        solids.entities.retain(|own| {
            let is_out = is_left_out(own.entity);
            if is_out {
                println!("HELPED: #{} is left out", own.entity);
            }
            !is_out
        });
        let before_solids = solids.clone();
        let (mut logic, player) = match (&before, &luggage) {
            (Some(before), Some(luggage)) => {
                let mut player = before.player.clone();
                let logic = Logic::arrive(map.clone(), solids, luggage, &mut player);
                (logic, player)
            }
            _ => {
                let logic = Logic::new(map.clone(), solids, true);
                let start = headwater_world::placement::start(&map).unwrap().0;
                let mut player = Player::new(PLACEHOLDERS, start.as_dvec3());
                player.stop_flying(&logic.world);
                (logic, player)
            }
        };
        logic.learn(timing);
        logic.is_traced = rest.iter().any(|text| text == "signals");
        logic.arms = models.arsenal.clone();
        let helps = rest.iter().filter_map(|text| text.strip_prefix("at="));
        let helps = helps.map(|text| {
            let (at, signal) = text.split_once(':').unwrap();
            let (name, input) = signal.split_once('.').unwrap();
            (point(at).unwrap(), name.to_owned(), input.to_owned())
        });
        Self {
            helps: helps.collect(),
            bad: Vec::new(),
            pushes_until: 0.0,
            abysses: abysses(&map),
            next: None,
            sees_since: None,
            is_buggy: !map
                .entities
                .iter()
                .any(|own| own.class() == AIRBOAT.as_bytes()),
            has_guns: rest.iter().any(|text| text == "guns"),
            has_light: rest.iter().any(|text| text == "light"),
            reloads: rest
                .iter()
                .filter_map(|text| text.strip_prefix("reload=")?.parse().ok())
                .collect(),
            solids: before_solids,
            trails: rest
                .iter()
                .filter_map(|text| text.strip_prefix("trail=").map(str::to_owned))
                .collect(),
            camera: Camera::new(game, &map, rest),
            map,
            logic,
            player,
            look: before.map_or([0.0; 2], |before| before.look),
            steps: 0,
            fastest: 0.0,
            broken: 0,
            every: if rest.iter().any(|text| text == "fine") {
                10
            } else {
                100
            },
        }
    }

    /// Waits until the boat rests, and gets in after so many seconds more.
    fn begin(&mut self, before: f64) {
        self.wait(0.1);
        if self.boat().is_none() {
            println!("the template of the boat is asked for");
            self.logic.signal("template_airboat", "forcespawn");
            self.wait(0.1);
        }
        self.wait(3.0);
        let (id, first, ..) = self.boat().expect("there is no boat");
        self.wait(before);
        let (_, rests, nose, tilt) = self.boat().unwrap();
        println!(
            "boat {id} rests at {rests:.1}, nose {:.0}, tilted {tilt:.1}, draught {:.2?}, {:.2} units away from \
             where it was {before} s before",
            nose.to_angle().to_degrees(),
            self.draught(rests),
            rests.distance(first)
        );
        assert!(self.get_in(), "the player is not in the boat");
        println!(
            "{:7.1} s  sits, eyes at {:.1}, looks to {:.0?}",
            self.time(),
            self.player.eyes(),
            self.look
        );
        if self.has_light {
            self.logic.wants.light = true;
            self.wait(0.05);
        }
    }

    /// Returns whether the boat has got to the end, or into the exit to the next map if there is one.
    fn go(&mut self, rest: &[String], next: Option<&str>) -> bool {
        let (_, place, nose, _) = self.boat().expect("there is no boat");
        // The points of the coast are only roughly on the road.
        let near = if self.is_buggy { 5.0 } else { 2.0 } * CELL;
        let is_near = |middle: DVec2| move |place: DVec3| place.truncate().distance(middle) < near;
        let straight = |from: DVec2, to: DVec2| -> Vec<Point> {
            let count = (from.distance(to) / CELL).ceil().max(1.0) as usize;
            let point = |n| Point {
                place: from.lerp(to, n as f64 / count as f64),
                is_tight: false,
            };
            (0..=count).map(point).collect()
        };
        let mut is_there = true;
        let mut has_points = false;
        for text in rest {
            if let Some((what, place)) = text
                .split_once('=')
                .filter(|own| ["foot", "push", "shoot", "stand", "crane"].contains(&own.0))
            {
                has_points = true;
                is_there = is_there && self.act_on_foot(what, place);
                continue;
            }
            if text.contains(['=', '#']) {
                continue;
            }
            // Not a point but something else: a name.
            let line: Option<Vec<DVec2>> = text.split('>').map(point).collect();
            let Some([first, run @ ..]) = line.as_deref() else {
                continue;
            };
            has_points = true;
            is_there = is_there && self.board();
            let first = *first;
            let [second, ..] = run else {
                is_there = is_there && self.find_and_drive(is_near(first), first);
                continue;
            };
            let mut tries = 0;
            let mut is_over = false;
            while is_there && !is_over && tries < TRIES {
                tries += 1;
                is_there = self.find_and_drive(is_near(first), first);
                self.turn_to(*second);
                let mut from = self.boat().map_or(first, |(_, place, ..)| place.truncate());
                let line = run.iter().flat_map(|to| {
                    let part = straight(from, *to);
                    from = *to;
                    part
                });
                let line: Vec<_> = line.collect();
                is_over = self.drive_along(&line);
                println!(
                    "{:7.1} s  over to {}: {is_over}",
                    self.time(),
                    run[run.len() - 1]
                );
            }
            is_there &= is_over;
        }
        is_there = is_there && self.board();
        if let Some(next) = next {
            let is_it = |own: &&Entity| {
                let has = |key: &str, value: &str| {
                    own.get(key)
                        .is_some_and(|own| own.eq_ignore_ascii_case(value.as_bytes()))
                };
                let flags = own
                    .numbers::<1>("spawnflags")
                    .map_or(0, |[flags]| flags as u32);
                has("classname", "trigger_changelevel") && has("map", next) && flags & 2 == 0
            };
            // Without one a signal does it, at the last point.
            let exit = self.map.entities.iter().find(is_it).cloned();
            if let Some(exit) = exit.filter(|_| self.logic.exit.is_none()) {
                let model = &self.map.models[exit.model.expect("it has a volume")];
                let place = headwater_world::placement::exact(&exit).translation;
                let [min, max] =
                    [model.mins, model.maxs].map(|own| place + DVec3::from(own.map(f64::from)));
                let middle = min.midpoint(max).truncate();
                let is_in = move |place: DVec3| {
                    let place = place.truncate();
                    place.cmpge(min.truncate() - CELL).all()
                        && place.cmple(max.truncate() + CELL).all()
                };
                is_there = is_there && self.find_and_drive(is_in, middle);
                if is_there && self.logic.exit.is_none() {
                    let from = self
                        .boat()
                        .map_or(middle, |(_, place, ..)| place.truncate());
                    // Right through it.
                    let beyond = middle + (middle - from).normalize_or(nose) * 300.0;
                    self.drive_along(&straight(from, beyond));
                }
            } else if self.logic.exit.is_none() {
                self.wait(5.0);
            }
            is_there = self.logic.exit.is_some();
        } else if !has_points {
            let away = rest.iter().find_map(|text| text.strip_prefix("away="));
            let away = away.map_or(512.0, |text| text.parse().unwrap());
            let from = place.truncate();
            is_there = self.drive_along(&straight(from, from + nose * (away + NEAR)));
        }
        let Some((_, place, _, tilt)) = self.boat() else {
            return false;
        };
        println!(
            "{:7.1} s  the end {}: at {place:.0}, tilted {tilt:.0}, fastest {:.1}",
            self.time(),
            if is_there { "reached" } else { "NOT REACHED" },
            self.fastest
        );
        for name in rest.iter().filter_map(|text| text.strip_prefix("where=")) {
            for own in self.logic.find(name) {
                let Some(own) = self.logic.whereabouts(own) else {
                    continue;
                };
                let [min, max] = own.bounds;
                println!(
                    "    {name} #{} lies from {min:.0} to {max:.0}, the middle at {:.0}",
                    own.entity,
                    min.midpoint(max)
                );
            }
        }
        is_there
    }

    fn end(&mut self) {
        self.step(Controls::default(), true);
        self.wait(3.0);
        let feet = self.player.feet();
        let is_free = self.logic.world.is_free(self.player.body(), feet);
        println!(
            "{:7.1} s  got out: {}, feet {feet:.0}, not inside of anything: {is_free}",
            self.time(),
            self.logic.ridden().is_none()
        );
    }
}

/// Entities in whose volumes the map loads the last save because the buggy has fallen.
fn abysses(map: &Map) -> Vec<usize> {
    let loads = |own: &Entity| {
        let mut values = own.pairs.iter().map(|(_, value)| value);
        let is_it = |value: &[u8]| {
            String::from_utf8_lossy(value)
                .to_lowercase()
                .contains(",reload,")
        };
        own.class().starts_with(b"trigger_") && values.any(|value| is_it(value))
    };
    let entities = map.entities.iter().enumerate();
    entities
        .filter(|(_, own)| loads(own))
        .map(|(number, _)| number)
        .collect()
}

fn point(text: &str) -> Option<DVec2> {
    let numbers: Option<Vec<f64>> = text.split([',', ' ']).map(|n| n.parse().ok()).collect();
    let numbers = numbers.filter(|numbers| numbers.len() > 1);
    numbers.map(|numbers| DVec2::from_slice(&numbers))
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, maps @ ..] = &arguments[..] else {
        panic!("GAME_FOLDER GAME MAP [X,Y]...");
    };
    let mut game = Game::open(folder.as_ref(), name).unwrap();
    let mut before: Option<Drive> = None;
    let mut parts = maps.split(|word| word == "to").peekable();
    while let Some(part) = parts.next() {
        let (map, rest) = part.split_first().expect("the name of a map");
        let is_first = before.is_none();
        println!("== {map}");
        let mut drive = Drive::open(&mut game, map, rest, before.take());
        if is_first {
            let wait = rest.iter().find_map(|text| text.strip_prefix("before="));
            drive.begin(wait.map_or(10.0, |text| text.parse().unwrap()));
        } else {
            let count = drive.logic.placed(1.0);
            let count = count.filter(|own| is_driven(&drive.map.entities[own.entity]));
            let looks: Vec<_> = count
                .map(|own| own.movement.map(|(name, _)| name))
                .collect();
            println!(
                "        sits in the boat: {}, all boats: {looks:?}, {:.0} units a second",
                drive.logic.ridden().is_some(),
                drive.player.velocity().length()
            );
        }
        if let Some(text) = rest.iter().find_map(|text| text.strip_prefix("random=")) {
            let (seconds, seed) = text.split_once(',').unwrap();
            return drive.drive_at_random(seconds.parse().unwrap(), seed.parse().unwrap());
        }
        let next = parts.peek().map(|part| &part[0][..]);
        drive.next = next.map(str::to_owned);
        if !drive.go(rest, next) {
            std::process::exit(1);
        }
        if drive.logic.exit.is_none() {
            drive.end();
        }
        before = Some(drive);
    }
}
