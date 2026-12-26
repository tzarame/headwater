//! The bombs of the helicopter, and what tells the map that it flies over a place.
//! `docs/behaviour/helicopter.md`, section 3.2.
//!
//! shortcut: a bomb has no red light, and the flap of the helicopter stays closed. Add them when anybody looks
//! for them.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{PLACEHOLDERS, Player, TICK};
use headwater_world::enemies::{BOMB, SENSOR};
use headwater_world::items::PATTERN;
use headwater_world::keep;

use super::helicopter::BAY;
use crate::Game;
use crate::damage::harm;
use crate::decisions::PUSH_OF_DEATH;
use crate::grenades::{Charge, EXPLODES};
use crate::kit::number;
use crate::object::{Id, Kind, PLAYER};
use crate::signals::steps;

const DROPS: &str = "NPC_AttackHelicopter.DropMine";
const PINGS: &str = "NPC_AttackHelicopterGrenade.Ping";
pub const SOUNDS: [&str; 2] = [DROPS, PINGS];

/// It explodes so many seconds after it has met water or a floor. It pings all that time, at first every so
/// many seconds, and three times as fast at the end.
const BURNS_FOR: f64 = 3.0;
const PINGS_EVERY: f64 = 0.45;
const PINGS_FASTER: f64 = 3.0;
/// It loses its speed on the water within two seconds. Our own: that is what is left of it after one.
const KEEPS_SPEED: f64 = 0.1;
/// If there are more of them, the oldest one explodes.
const MOST_BOMBS: usize = 48;
/// The radius of the bomb.
const RADIUS: f64 = 16.0;
/// So far below its bay it begins to fall: that lies inside of the body of the helicopter, which would hold it.
const BELOW_BAY: f64 = 95.0;
/// A bomb that is meant for a place is not dropped if the player is within its reach there. Whoever only drives
/// there has passed it before it is down.
const SPARES_WITHIN: f64 = 275.0;
/// No thing gets more speed from one, in units in a second. A third of the push goes up.
const FASTEST: f64 = 600.0;
const LIFTS: f64 = 1.0 / 3.0;

pub struct Bomb {
    by: Id,
    /// The step in which it explodes, since it has met something.
    ends: Option<u64>,
    /// In which step it pings again.
    pings: u64,
}
keep!(struct Bomb { by, ends, pings });

impl Game {
    pub(crate) fn make_marked(&mut self, mark: &str, place: DAffine3) -> Option<Id> {
        let entities = self.entities.clone();
        let is_it = |own: &Entity| own.get(PATTERN) == Some(mark.as_bytes());
        let number = entities.iter().position(is_it)?;
        let id = self.create(number, &entities[number], place);
        self.sort_out(&[id]);
        Some(id)
    }

    /// The map notices by this one where a helicopter flies.
    pub(super) fn give_sensor(&mut self, chopper: Id) {
        let place = self.objects[&chopper].place;
        let bay = place * DAffine3::from_translation(BAY);
        if let Some(sensor) = self.make_marked(SENSOR, bay) {
            self.attach(sensor, chopper);
            self.sensors.insert(sensor);
        }
    }

    /// Lets a bomb fall, with this speed. Returns whether the game has any.
    pub(super) fn drop_bomb(&mut self, chopper: Id, velocity: DVec3) -> bool {
        let from = self.leaves_from(chopper);
        if self.is_bomb_forbidden(from) {
            return true;
        }
        let Some(bomb) = self.make_marked(BOMB, DAffine3::from_translation(from)) else {
            return false;
        };
        if let Some(body) = self.objects[&bomb].body {
            self.bodies.set_velocity(body, velocity, DVec3::ZERO);
            self.let_fly(bomb, chopper, false);
        }
        self.tell(chopper, crate::Event::Plays(DROPS.to_owned()));
        let own = Bomb {
            by: chopper,
            ends: None,
            pings: 0,
        };
        self.bombs.insert(bomb, own);
        true
    }

    /// The same for one that shall fall on a place, unless it would hurt the player there.
    pub(super) fn drop_bomb_at(
        &mut self,
        chopper: Id,
        target: DVec3,
        is_ruthless: bool,
        player: &Player,
    ) {
        let far = (player.feet() - target).truncate().length();
        if !is_ruthless && far < SPARES_WITHIN {
            return;
        }
        let from = self.leaves_from(chopper);
        let fall = (from.z - target.z).max(1.0);
        let time = (2.0 * fall / PLACEHOLDERS.gravity).sqrt();
        let aside = (target - from).with_z(0.0) / time;
        self.drop_bomb(chopper, aside);
    }

    fn leaves_from(&self, chopper: Id) -> DVec3 {
        self.objects[&chopper].place.transform_point3(BAY) + DVec3::NEG_Z * BELOW_BAY
    }

    fn is_bomb_forbidden(&self, place: DVec3) -> bool {
        self.objects.values().any(|own| {
            let bounds = own.mover.filter(|_| own.class == "npc_heli_nobomb");
            bounds.is_some_and(|mover| {
                let [min, max] = self.world.bounds(mover);
                place.cmpge(min).all() && place.cmple(max).all()
            })
        })
    }

    /// A bomb has met something in the last step of the simulation.
    pub(crate) fn bomb_meets(&mut self, id: Id, other: Option<Id>) {
        let is_victim =
            |own: &Id| *own == PLAYER || self.people.contains(own) || self.boats.contains_key(own);
        let now = self.now;
        let Some(by) = self.bombs.get(&id).map(|own| own.by) else {
            return;
        };
        let is_victim = other
            .filter(|own| *own != by)
            .as_ref()
            .is_some_and(is_victim);
        if let Some(bomb) = self.bombs.get_mut(&id).filter(|_| other != Some(by)) {
            let after = if is_victim { 0 } else { steps(BURNS_FOR) };
            let ends = now + after;
            bomb.ends = Some(bomb.ends.map_or(ends, |own| own.min(ends)));
        }
    }

    /// One step of all bombs and sensors.
    pub(crate) fn work_bombs(&mut self, player: &Player) {
        // A sensor goes with its helicopter.
        let lost = |id: &Id| self.objects.get(id).is_none_or(|own| own.parent.is_none());
        let lost: Vec<_> = self.sensors.iter().copied().filter(lost).collect();
        for id in lost {
            self.sensors.remove(&id);
            self.remove(id, false);
        }
        let mut surplus = self.bombs.len().saturating_sub(MOST_BOMBS);
        for id in self.bombs.keys().copied().collect::<Vec<_>>() {
            let by = self.bombs[&id].by;
            // Without its helicopter it is gone as well.
            if !self.objects.contains_key(&by) {
                self.remove(id, false);
            }
            let Some(object) = self.objects.get(&id) else {
                self.bombs.remove(&id);
                continue;
            };
            let body = object.body;
            let middle = body.map_or(object.place.translation, |body| self.bodies.middle(body));
            let now = self.now;
            let is_wet = self.water_at(middle - DVec3::Z * RADIUS).is_some();
            let bomb = self.bombs.get_mut(&id).expect("it was just listed");
            if is_wet {
                bomb.ends.get_or_insert(now + steps(BURNS_FOR));
            }
            let is_old = surplus > 0;
            surplus = surplus.saturating_sub(1);
            let left = bomb
                .ends
                .map(|ends| crate::seconds(ends.saturating_sub(now)));
            let passed = left.map(|left| 1.0 - left / BURNS_FOR);
            if is_old || passed.is_some_and(|passed| passed >= 1.0) {
                self.bombs.remove(&id);
                self.remove(id, false);
                self.explode_bomb(by, middle, player);
                continue;
            }
            let Some(passed) = passed else {
                continue;
            };
            if now >= bomb.pings {
                let faster = 1.0 + (PINGS_FASTER - 1.0) * passed;
                bomb.pings = now + steps(PINGS_EVERY / faster);
                self.tell(id, crate::Event::Plays(PINGS.to_owned()));
            }
            if let Some(body) = body {
                let velocity = self.bodies.velocity(body);
                let keeps = KEEPS_SPEED.powf(TICK.as_secs_f64());
                let velocity = velocity.with_z(0.0) * keeps + DVec3::Z * velocity.z;
                let spin = self.bodies.spin(body);
                self.bodies.set_velocity(body, velocity, spin);
            }
        }
    }

    fn explode_bomb(&mut self, by: Id, place: DVec3, player: &Player) {
        let skill = |name| number(&self.arms.skill, name);
        let charge = Charge {
            amount: skill("sk_helicopter_grenadedamage"),
            radius: skill("sk_helicopter_grenaderadius").max(1.0),
            by,
            without: 0,
            kind: harm::BLAST,
        };
        let force = skill("sk_helicopter_grenadeforce");
        let hit = self.explode(place, charge, EXPLODES, player);
        for id in hit {
            let Some(object) = self.objects.get(&id).filter(|_| id != PLAYER) else {
                continue;
            };
            let is_thing = matches!(object.kind, Kind::Thing(_));
            let Some(body) = object
                .body
                .filter(|body| is_thing && self.bodies.is_loose(*body))
            else {
                continue;
            };
            let middle = self.bodies.middle(body);
            let share = 1.0 - middle.distance(place) / charge.radius;
            // Its harm has pushed it already.
            let push = (force - charge.amount * PUSH_OF_DEATH) * share;
            let push = push.clamp(0.0, FASTEST * self.bodies.mass(body));
            let along = (middle - place).normalize_or_zero();
            self.bodies
                .strike(body, (along + DVec3::Z * LIFTS) * push, middle);
        }
    }
}
