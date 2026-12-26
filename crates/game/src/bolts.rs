//! The bolt of a crossbow: it flies straight, sticks in walls and pins whom it kills to them.
//! `docs/behaviour/weapons.md`, section 4.11.
//!
//! shortcut: it bounces off all walls that it meets at a flat angle, not only off metal and stone: the logic
//! does not know what a wall is made of. Tell it when somebody misses that.

use glam::{DAffine3, DMat3, DQuat, DVec3};
use headwater_movement::TICK;
use headwater_world::decisions::{
    BOLT_BOUNCES, BOLT_IN_WATER, BOLT_LIVES, BOLT_PINS, BOLT_SPEED, BOLT_STICKS, MOST_BOLTS,
};
use headwater_world::items::BOLT;
use headwater_world::keep;

use crate::Game;
use crate::damage::{Blow, harm};
use crate::kit::number;
use crate::object::{Id, Kind, PLAYER};
use crate::signals::steps;
use crate::sounds::Event;
use crate::weapons::{BULLET, Strike};

const FLIES: &str = "Weapon_Crossbow.BoltFly";
const HITS_WALL: &str = "Weapon_Crossbow.BoltHitWorld";
const HITS_BODY: &str = "Weapon_Crossbow.BoltHitBody";
const PINS: &str = "Weapon_Crossbow.BoltSkewer";
pub const SOUNDS: [&str; 4] = [FLIES, HITS_WALL, HITS_BODY, PINS];

/// It meets no more than so many things in one step.
const MOST_MEETINGS: usize = 8;

#[derive(Default)]
pub struct Bolt {
    /// Zero when it sticks somewhere.
    velocity: DVec3,
    /// The step in which it is gone.
    ends: u64,
    has_bounced: bool,
}
keep!(struct Bolt { velocity, ends, has_bounced });

/// Its point goes ahead.
pub(crate) fn turned(velocity: DVec3) -> DMat3 {
    let up = velocity.z.atan2(velocity.truncate().length());
    let turn = DQuat::from_rotation_z(velocity.y.atan2(velocity.x)) * DQuat::from_rotation_y(-up);
    DMat3::from_quat(turn)
}

impl Game {
    pub(crate) fn launch_bolt(&mut self, from: DVec3, ahead: DVec3) {
        let all = self.acting.iter().copied().filter(|id| {
            let object = self.objects.get(id);
            object.is_some_and(|own| matches!(own.kind, Kind::Bolt(_)))
        });
        let all: Vec<_> = all.collect();
        if all.len() >= MOST_BOLTS {
            self.remove(all[0], false);
        }
        let velocity = ahead * BOLT_SPEED;
        let place = DAffine3 {
            matrix3: turned(velocity),
            translation: from,
        };
        let Some(id) = self.make(BOLT, place) else {
            return;
        };
        self.set_solid(id, false);
        if let Some(object) = self.objects.get_mut(&id) {
            object.kind = Kind::Bolt(Bolt {
                velocity,
                ends: self.now + steps(BOLT_LIVES),
                has_bounced: false,
            });
        }
        self.acting.insert(id);
        self.tell(id, Event::Hums(FLIES.to_owned()));
    }

    /// One step of its flight.
    pub(crate) fn fly_bolt(&mut self, id: Id, bolt: &mut Bolt) {
        if self.now >= bolt.ends {
            self.remove(id, false);
            return;
        }
        if bolt.velocity == DVec3::ZERO {
            return;
        }
        let mut place = self.objects[&id].place;
        let slow = if self.is_wet(place.translation) {
            BOLT_IN_WATER
        } else {
            1.0
        };
        let mut left = TICK.as_secs_f64() * slow;
        for _ in 0..MOST_MEETINGS {
            let from = place.translation;
            let Some(strike) = self.trace(BULLET, from, bolt.velocity * left) else {
                place.translation += bolt.velocity * left;
                break;
            };
            left -= strike.place.distance(from) / BOLT_SPEED;
            place.translation = strike.place;
            if self.meet_bolt(id, strike, bolt) {
                if !self.objects.contains_key(&id) {
                    return;
                }
                continue;
            }
            let into = bolt.velocity.dot(strike.normal);
            let angle = (-into / BOLT_SPEED).clamp(-1.0, 1.0).asin().to_degrees();
            if angle < BOLT_BOUNCES && !bolt.has_bounced && strike.thing.is_none() {
                bolt.has_bounced = true;
                bolt.velocity -= strike.normal * into * 2.0;
                place.translation += strike.normal * BULLET.width;
                place.matrix3 = turned(bolt.velocity);
                self.sparks.push((strike.place, strike.normal, self.now));
                continue;
            }
            self.tell(id, Event::Quiet(FLIES.to_owned()));
            self.tell(id, Event::Plays(HITS_WALL.to_owned()));
            self.sparks.push((strike.place, strike.normal, self.now));
            if strike.thing.is_some() {
                // What can move would leave it behind in the air.
                self.remove(id, false);
                return;
            }
            bolt.velocity = DVec3::ZERO;
            bolt.ends = self.now + steps(BOLT_STICKS);
            break;
        }
        let bottom = self.world.bottom();
        if bottom.is_none_or(|bottom| place.translation.z < bottom) {
            self.remove(id, false);
        } else {
            self.put(id, place);
        }
    }

    /// It has met something. Returns whether it flies on, or is gone.
    fn meet_bolt(&mut self, id: Id, strike: Strike, bolt: &Bolt) -> bool {
        // One is enough for the head too, so no part counts more than another.
        let strike = Strike {
            is_bullet: false,
            ..strike
        };
        self.tell(PLAYER, Event::Struck(strike));
        let Some((other, _)) = strike.thing else {
            return false;
        };
        let is_alive = self.people.contains(&other);
        let blow = Blow {
            amount: number(&self.arms.skill, "sk_plr_dmg_crossbow"),
            kind: harm::BULLET,
            from: Some(strike.place - bolt.velocity),
            at: Some(strike.place),
            by: PLAYER,
        };
        let is_end = self.hurt(other, blow);
        if !is_alive {
            // Through glass and boards that break.
            return is_end;
        }
        self.tell(id, Event::Quiet(FLIES.to_owned()));
        self.tell(id, Event::Plays(HITS_BODY.to_owned()));
        if is_end {
            let ahead = bolt.velocity.normalize_or_zero();
            let wall = self.trace(BULLET, strike.place, ahead * BOLT_PINS);
            let wall = wall.filter(|wall| wall.thing.is_none());
            if wall.is_some_and(|wall| self.pin_limp(other, strike.place, wall.place, wall.normal))
            {
                self.tell(id, Event::Plays(PINS.to_owned()));
            }
        }
        self.remove(id, false);
        true
    }
}
