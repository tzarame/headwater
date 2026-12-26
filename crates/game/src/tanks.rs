//! Guns on a stand, for policemen and for the player: `func_tank`, and `func_tankairboatgun` with the gun of a boat.
//! `docs/behaviour/helicopter.md`, section 7. How somebody of the map stands behind one is in `enemies::gunners`.
//!
//! What it leaves open is decided here:
//! - The gun turns as fast as its keys `yawrate` and `pitchrate` say, in degrees in a second.
//! - Whoever takes it waits until it has unfolded.
//!
//! shortcut: none of them shoots by itself (bit 1), or at what a signal names. The coast needs that.

use glam::{DAffine3, DQuat, DVec3, EulerRot};
use headwater_formats::bsp::Entity;
use headwater_movement::{Controls, Player, TICK};
use headwater_world::keep;

use crate::damage::harm;
use crate::hands::ahead;
use crate::object::{Id, Keys, PLAYER, number};
use crate::signals::steps;
use crate::weapons::BULLET;
use crate::{Event, Game, seconds};

pub const CLASSES: [&str; 2] = ["func_tank", BOAT_GUN];
const BOAT_GUN: &str = "func_tankairboatgun";

/// Bits of `spawnflags`: the player may use it, somebody of the map may, and it looks for one of them.
const IS_ON: u32 = 1;
const FOR_PLAYER: u32 = 32;
const FOR_OTHERS: u32 = 1024;
const SEARCHES: u32 = 256;

/// It unfolds for so long: the movement `activate` of its model.
const UNFOLDS: f64 = 1.17;
/// What its model shows of a look ahead, and how far that goes for the whole angle up and down.
const LEVEL: f64 = 7.5;
const DIAL: f64 = 42.5;
const UP: f64 = 35.0;
const DOWN: f64 = 50.0;
/// The bullets of the player leave their aim by so many degrees, and fly so far.
const SPREAD: f64 = 1.0;
const RANGE: f64 = 8192.0;
/// What a bullet of the gun of a boat takes from a helicopter.
const HURTS_HELICOPTER: f64 = 8.0;
/// A harder blow than this throws the player off.
pub const THROWS_OFF: f64 = 25.0;

const BOAT_GUN_SHOOTS: &str = "Airboat.FireGunLoop";
const BOAT_GUN_STOPS: &str = "Airboat.FireGunRevDown";
const SHOOTS: &str = "Weapon_functank.Single";
const BEGINS: &str = "Func_Tank.BeginUse";
const SOUNDS: [&str; 4] = [SHOOTS, BEGINS, BOAT_GUN_SHOOTS, BOAT_GUN_STOPS];

pub fn sounds(class: &str) -> &'static [&'static str] {
    if CLASSES.contains(&class) {
        &SOUNDS
    } else {
        &[]
    }
}

/// Somebody at whom it shoots by itself.
pub struct Target {
    pub who: Id,
    /// Where that one was seen last, and when.
    pub place: DVec3,
    pub seen: u64,
    pub is_set: bool,
}
keep!(struct Target { who, place, seen, is_set });

impl Target {
    fn new(who: Id) -> Self {
        Self {
            who,
            place: DVec3::ZERO,
            seen: 0,
            is_set: true,
        }
    }
}

pub struct Tank {
    /// It shoots by itself at whom a signal names.
    is_on: bool,
    pub target: Option<Target>,
    /// How far, if a signal has said so.
    pub reaches: Option<f64>,
    /// What a bullet takes from everybody but the player.
    pub amount: f64,
    /// Whether it looks for somebody to stand behind it, and the name of the only one who may.
    searches: bool,
    whom: String,
    /// Who comes to it, and since which step that one is there.
    pub gunner: Option<(Id, Option<u64>)>,
    /// How it stands, and where it points: to the left and down, in degrees, a step ago and now.
    base: DQuat,
    aims: [[f64; 2]; 2],
    /// The next shot, in seconds after the start of the map.
    pub next: f64,
    hums: bool,
    /// Since which step it points at somebody.
    pub aims_since: Option<u64>,
}
keep!(struct Tank { is_on, target, reaches, amount, searches, whom, gunner, base, aims, next, hums, aims_since });

impl Tank {
    pub fn new(entity: &Entity, place: DAffine3) -> Self {
        let bits = FOR_OTHERS | SEARCHES;
        Self {
            is_on: entity.flags() & IS_ON != 0,
            target: None,
            reaches: None,
            amount: entity.number("bullet_damage").unwrap_or_default(),
            searches: entity.flags() & bits == bits,
            whom: String::new(),
            gunner: None,
            base: place.to_scale_rotation_translation().1,
            aims: [[0.0; 2]; 2],
            next: 0.0,
            hums: false,
            aims_since: None,
        }
    }

    /// Along the barrel.
    fn ahead(&self) -> DVec3 {
        let [left, down] = self.aims[1].map(f64::to_radians);
        self.base * DQuat::from_euler(EulerRot::ZYX, left, down, 0.0) * DVec3::X
    }
}

impl Game {
    fn stand_text(&self, id: Id) -> &Entity {
        &self.entities[self.objects[&id].entity]
    }

    /// The thing with the model of the gun, and whether that turns with the stand and not by itself.
    fn gun_of(&self, id: Id) -> (Option<Id>, bool) {
        let object = &self.objects[&id];
        if object.class != BOAT_GUN {
            return (object.parent.as_ref().map(|parent| parent.0), false);
        }
        let name = self.stand_text(id).name("airboat_gun_model");
        (self.find(&name).first().copied(), true)
    }

    /// Where it turns around, and where its bullets come from.
    fn barrel(&self, id: Id) -> [DVec3; 2] {
        let tank = &self.tanks[&id];
        let (gun, is_whole) = self.gun_of(id);
        let point = |name: &str| {
            let own = self.objects.get(&gun?)?;
            let body = self.timing.bodies.get(&own.entity)?;
            Some(body.point(name, own.place, 0.0, None)?.translation)
        };
        let own = self.objects[&id].place.translation;
        if is_whole {
            return [own, point("muzzle").unwrap_or(own)];
        }
        let axis = point("aimrotation").unwrap_or(own);
        let long = point("muzzle").map(|muzzle| muzzle.distance(axis));
        let long = long.or_else(|| self.stand_text(id).number("barrel"));
        [axis, axis + tank.ahead() * long.unwrap_or_default()]
    }

    pub(crate) fn muzzle_of_tank(&self, id: Id) -> DVec3 {
        self.barrel(id)[1]
    }

    /// Whether it turns far enough aside to point to a place.
    pub(crate) fn is_before_tank(&self, id: Id, goal: DVec3) -> bool {
        let way = self.tanks[&id].base.inverse() * (goal - self.objects[&id].place.translation);
        let most = self.stand_text(id).number("yawrange").unwrap_or_default();
        way.y.atan2(way.x).to_degrees().abs() <= most
    }

    /// Turns the gun towards a place. Returns whether it points there.
    pub(crate) fn turn_tank(&mut self, id: Id, goal: DVec3, player: &Player) -> bool {
        let text = self.stand_text(id);
        let key = |name: &str| text.number(name).unwrap_or_default().max(0.0);
        let speeds = [key("yawrate"), key("pitchrate")];
        let [aside, high] = [key("yawrange"), key("pitchrange")];
        let [axis, _] = self.barrel(id);
        let is_whole = self.gun_of(id).1;
        let tank = self.tanks.get_mut(&id).expect("whoever turns it has it");
        let way = tank.base.inverse() * (goal - axis);
        let wanted = [
            way.y.atan2(way.x).to_degrees(),
            -way.z.atan2(way.truncate().length()).to_degrees(),
        ];
        let [up, down] = if is_whole {
            [high; 2]
        } else {
            [high.min(UP), high.min(DOWN)]
        };
        let most = [[-aside, aside], [-up, down]];
        for n in 0..2 {
            let goal = wanted[n].clamp(most[n][0], most[n][1]);
            let step = speeds[n] * TICK.as_secs_f64();
            tank.aims[1][n] += (goal - tank.aims[1][n]).clamp(-step, step);
        }
        let is_there = (0..2).all(|n| (tank.aims[1][n] - wanted[n]).abs() < SPREAD);
        if is_whole {
            let ahead = tank.ahead();
            let [left, down] = tank.aims[1].map(f64::to_radians);
            let turn = tank.base * DQuat::from_euler(EulerRot::ZYX, left, down, 0.0);
            debug_assert!(ahead.is_finite());
            let place = self.objects[&id].place.translation;
            let place = DAffine3::from_rotation_translation(turn, place);
            self.shift_past(id, place, player);
        }
        is_there
    }

    /// How the parts of the gun are turned whose model this is.
    pub(crate) fn dials_of_gun(&self, gun: Id, share: f64) -> Vec<(&'static str, f64)> {
        if let Some(dials) = self.dials_of_container(gun, share) {
            return dials;
        }
        let is_its = |(id, _): &(&Id, &Tank)| {
            let parent = self.objects.get(id).and_then(|own| own.parent.as_ref());
            parent.is_some_and(|parent| parent.0 == gun)
        };
        let Some((_, tank)) = self.tanks.iter().find(is_its) else {
            return Vec::new();
        };
        let [before, now] = tank.aims;
        let [left, down] = [0, 1].map(|n| before[n] + (now[n] - before[n]) * share);
        let down = down * DIAL / if down < 0.0 { UP } else { DOWN };
        vec![("aim_yaw", left), ("aim_pitch", LEVEL + down)]
    }

    pub(crate) fn tell_tank(
        &mut self,
        id: Id,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        let named = self.find(parameter.trim()).first().copied();
        let Some(tank) = self.tanks.get_mut(&id) else {
            return false;
        };
        match input {
            "findnpctomantank" => {
                (tank.searches, tank.whom) = (true, parameter.trim().to_owned());
            }
            "stopfindingnpcs" => tank.searches = false,
            "forcenpcoff" => self.free_tank(id),
            "activate" | "turnon" => tank.is_on = true,
            "deactivate" | "turnoff" => (tank.is_on, tank.target) = (false, None),
            "settargetentity" => tank.target = Some(Target::new(activator)),
            "settargetentityname" => tank.target = named.map(Target::new),
            // It goes on for a while at where that one was.
            "cleartargetentity" => {
                if let Some(target) = &mut tank.target {
                    target.is_set = false;
                }
            }
            "setmaxrange" => tank.reaches = number(parameter),
            "setdamage" => tank.amount = number(parameter).unwrap_or(tank.amount),
            _ => return false,
        }
        true
    }

    /// Whoever of the map stands behind it does so no more.
    pub(crate) fn free_tank(&mut self, id: Id) {
        let gunner = self.tanks.get_mut(&id).and_then(|tank| tank.gunner.take());
        if let Some((who, Some(_))) = gunner {
            self.fire(id, "OnLostController", "", who);
        }
    }

    /// Somebody stands behind it now.
    pub(crate) fn man_tank(&mut self, id: Id, who: Id) {
        let ready = seconds(self.now) + UNFOLDS;
        if let Some(tank) = self.tanks.get_mut(&id) {
            tank.next = ready;
            if who != PLAYER {
                tank.gunner = Some((who, Some(self.now)));
            }
        }
        self.fire(id, "OnGotController", "", who);
    }

    /// One step of it.
    pub(crate) fn work_tank(&mut self, id: Id, player: &Player) {
        let Some(tank) = self.tanks.get_mut(&id) else {
            return;
        };
        tank.aims[0] = tank.aims[1];
        if self.mans == Some(id) {
            if self.is_helpless() || !self.is_at_tank(id, player) {
                self.leave_tank();
            } else {
                self.shoot_tank(id, player);
            }
            return;
        }
        if let Some((who, _)) = tank.gunner {
            if self.is_living_enemy(who) {
                return;
            }
            self.free_tank(id);
        }
        let tank = &self.tanks[&id];
        if tank.is_on && tank.target.is_some() {
            self.run_tank(id, player);
        }
        let tank = &self.tanks[&id];
        if tank.searches && self.now.is_multiple_of(steps(1.0)) {
            let whom = tank.whom.clone();
            let place = self.stand_of_tank(id);
            let found = place.and_then(|place| self.somebody_for_tank(id, &whom, place));
            if let Some(tank) = self.tanks.get_mut(&id) {
                tank.gunner = found.map(|who| (who, None));
            }
        }
    }

    /// Where somebody stands behind it.
    pub(crate) fn stand_of_tank(&self, id: Id) -> Option<DVec3> {
        let point = self.stand_text(id).name("npc_man_point");
        let points = self.find(&point);
        Some(self.objects[points.first()?].place.translation)
    }

    // The player.

    fn is_at_tank(&self, id: Id, player: &Player) -> bool {
        let volume = self.stand_text(id).name("control_volume");
        let volumes = self.find(&volume);
        volumes.iter().any(|volume| {
            let mover = self.objects[volume].mover;
            let meets = |mover| (self.world).meet(mover, player.body(), player.feet(), DVec3::ZERO);
            mover.and_then(meets).is_some()
        })
    }

    /// The use key near one that is free.
    pub(crate) fn take_tank(&mut self, player: &Player) {
        let is_free = |id: &&Id| {
            let tank = &self.tanks[id];
            let is_for_player = self.stand_text(**id).flags() & FOR_PLAYER != 0;
            is_for_player && tank.gunner.is_none() && self.is_at_tank(**id, player)
        };
        let Some(id) = self.tanks.keys().find(is_free).copied() else {
            return;
        };
        self.drop_all();
        self.mans = Some(id);
        self.man_tank(id, PLAYER);
        self.fire(id, "OnGotPlayerController", "", PLAYER);
        self.tell(id, Event::Plays(BEGINS.to_owned()));
    }

    pub(crate) fn leave_tank(&mut self) {
        let Some(id) = self.mans.take() else {
            return;
        };
        self.silence_tank(id);
        self.fire(id, "OnLostController", "", PLAYER);
        self.fire(id, "OnLostPlayerController", "", PLAYER);
    }

    /// Whoever stands behind one cannot walk.
    pub(crate) fn steady(&mut self, controls: &Controls) -> Controls {
        if self.mans.is_some_and(|id| !self.tanks.contains_key(&id)) {
            self.mans = None;
        }
        if self.mans.is_none() {
            return *controls;
        }
        Controls {
            look: controls.look,
            ..Controls::default()
        }
    }

    /// The gun follows the look, and shoots while the key is held.
    fn shoot_tank(&mut self, id: Id, player: &Player) {
        let wants = std::mem::take(&mut self.wants);
        let ahead = ahead(self.look) * RANGE;
        let eyes = player.eyes();
        let met = self.without_tank(id, |game| game.trace(BULLET, eyes, ahead));
        let goal = met.map_or(eyes + ahead, |strike| strike.place);
        let is_there = self.turn_tank(id, goal, player);
        let is_boat_gun = self.objects[&id].class == BOAT_GUN;
        let tank = &self.tanks[&id];
        let now = seconds(self.now);
        if !wants.attack || now < tank.next {
            if !wants.attack {
                self.silence_tank(id);
            }
            return;
        }
        let (amount, ahead) = (tank.amount, tank.ahead());
        let text = self.stand_text(id);
        let every = 1.0 / text.number("firerate").unwrap_or(1.0).clamp(0.1, 100.0);
        let spread = if text.number("firespread") == Some(0.0) {
            0.0
        } else {
            SPREAD
        };
        let muzzle = self.muzzle_of_tank(id);
        let way = if is_there { goal - muzzle } else { ahead };
        let way = self.scatter(way, spread);
        if let Some(tank) = self.tanks.get_mut(&id) {
            // Not all the shots at once that have waited for the key.
            tank.next = tank.next.max(now - TICK.as_secs_f64()) + every;
        }
        if is_boat_gun
            && !std::mem::replace(&mut self.tanks.get_mut(&id).expect("see above").hums, true)
        {
            self.tell(id, Event::Hums(BOAT_GUN_SHOOTS.to_owned()));
        }
        self.tank_fires(id, PLAYER);
        let Some(strike) = self.without_tank(id, |game| game.trace(BULLET, muzzle, way)) else {
            return;
        };
        let is_helicopter = strike.thing.is_some_and(|(id, _)| {
            self.objects
                .get(&id)
                .is_some_and(|own| own.class == "npc_helicopter")
        });
        let (amount, kind) = match (is_boat_gun, is_helicopter) {
            (true, true) => (HURTS_HELICOPTER, harm::BULLET | harm::BOAT_GUN),
            (true, false) => (amount, harm::BULLET | harm::BOAT_GUN),
            (false, _) => (amount, harm::BULLET),
        };
        self.strike(strike, amount, kind, muzzle, PLAYER);
    }

    /// The map and everybody around notice a shot.
    pub(crate) fn tank_fires(&mut self, id: Id, by: Id) {
        self.fire(id, "OnFire", "", by);
        if self.objects[&id].class != BOAT_GUN {
            self.tell(id, Event::Plays(SHOOTS.to_owned()));
        }
    }

    fn silence_tank(&mut self, id: Id) {
        let hums = self.tanks.get_mut(&id).map(|tank| &mut tank.hums);
        if hums.is_some_and(std::mem::take) {
            self.tell(id, Event::Hushes);
            self.tell(id, Event::Plays(BOAT_GUN_STOPS.to_owned()));
        }
    }

    /// Does something as if neither the gun nor its stand were there.
    pub(crate) fn without_tank<T>(&mut self, id: Id, act: impl FnOnce(&mut Self) -> T) -> T {
        let gun = self.gun_of(id).0;
        self.without(id, |game| match gun {
            Some(gun) => game.without(gun, act),
            None => act(game),
        })
    }
}
