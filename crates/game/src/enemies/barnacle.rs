//! The barnacle: it hangs below a ceiling, and whatever touches its tongue is pulled up and eaten.
//! `docs/behaviour/enemies.md`, section 4.
//!
//! Its prey is led by it, as people are by a script: nothing else moves it meanwhile.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, Player, TICK};
use headwater_world::keep;

use super::numbers::*;
use super::senses::Feeling;
use super::{Enemy, do_touch};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::object::{Id, Keys, Kind, Object, PLAYER};
use crate::signals::steps;

const STRETCHES: &str = "NPC_Barnacle.TongueStretch";
const PULLS: &str = "NPC_Barnacle.PullPant";
const BITES: &str = "NPC_Barnacle.FinalBite";
const CHEWS: &str = "NPC_Barnacle.Digest";
const BREAKS: &str = "NPC_Barnacle.BreakNeck";
pub const SOUNDS: [&str; 5] = [STRETCHES, PULLS, BITES, CHEWS, BREAKS];

/// Bit of `spawnflags`: the tongue is not there until `DropTongue`.
const HAS_NO_TONGUE: u32 = 131_072;
const BITE_EVENT: &str = "ae_barnacle_bite";
const SPIT_EVENT: &str = "ae_barnacle_spit";

/// How far below its place its mouth is if it has no body.
const MOUTH: f64 = 40.0;

/// Things that touch the tongue are looked for in every so many steps.
const THINGS_EVERY: u64 = 5;

/// What the tip looks for the floor with.
const TIP: Body = Body {
    width: 1.0,
    height: 1.0,
};

pub struct Tongue {
    is_out: bool,
    /// How far above the floor it ends.
    rest: f64,
    /// How far below the place of the barnacle it ends, now and when it hangs down.
    length: f64,
    full: f64,
    /// The step in which the floor is looked for again.
    next: u64,
    state: State,
}
keep!(struct Tongue { is_out, rest, length, full, next, state });

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// It hangs there, or is on its way down.
    Hangs,
    /// How many steps the prey has not moved.
    Pulls(Id, u64),
    Eats(Id),
    /// It has eaten somebody and is busy until this step.
    Chews(u64),
}
keep!(
    enum State {
        Hangs,
        Pulls(id, step),
        Eats(id),
        Chews(step),
    }
);

impl Tongue {
    pub fn new(entity: &Entity) -> Self {
        let rest = entity.number("RestDist").filter(|rest| *rest >= 0.0);
        Self {
            is_out: entity.flags() & HAS_NO_TONGUE == 0,
            rest: rest.unwrap_or(TONGUE_REST).min(LONGEST_TONGUE),
            length: 0.0,
            full: 0.0,
            next: 0,
            state: State::Hangs,
        }
    }

    pub fn drop_down(&mut self) {
        self.is_out = true;
    }
}

impl Game {
    pub(super) fn hang(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        tongue: &mut Tongue,
        player: &mut Player,
    ) {
        let place = self.objects[&id].place.translation;
        let own = self.objects[&id].mover;
        // The lowest point of its body. The prey does not get into that.
        let mouth = own.map_or(MOUTH, |own| place.z - self.world.bounds(own)[0].z);
        if self.now >= tongue.next {
            tongue.next = self.now + steps(LOOKS_EVERY);
            let from = place - DVec3::Z * (mouth + TIP.height);
            let way = DVec3::NEG_Z * LONGEST_TONGUE;
            let below = self.without_people(|game| game.world.sweep(TIP, from, way));
            // Without a floor it does not know how long to be.
            let depth = below.map_or(0.0, |hit| hit.share * LONGEST_TONGUE + TIP.height);
            let full = mouth + (depth - tongue.rest).max(0.0);
            // A loose thing below the tongue is a floor too, but one that has come beside it is prey.
            let thing = below.and_then(|hit| hit.mover);
            let thing = thing.and_then(|own| self.of_mover(own));
            let thing = thing.map(|id| &self.objects[&id]);
            let is_prey =
                mouth + depth < tongue.length && thing.is_some_and(|thing| self.is_light(thing));
            if tongue.full == 0.0 {
                tongue.length = full;
            }
            if !is_prey {
                tongue.full = full;
            }
        }
        // Whoever was led away by a script or has died is not its prey any more.
        if let State::Pulls(prey, _) | State::Eats(prey) = tongue.state
            && !self.has_prey(id, prey, player)
        {
            self.lose_prey(id, enemy, tongue);
        }
        match tongue.state {
            State::Hangs => {
                self.keep_showing(enemy, "");
                self.hum(id, enemy, &[]);
                let speed = TONGUE_PULLS * TICK.as_secs_f64();
                let full = if tongue.is_out { tongue.full } else { mouth };
                // Down at an even speed, up at once: the floor can rise.
                tongue.length = (tongue.length.max(mouth) + speed).min(full);
                if tongue.is_out && tongue.length >= tongue.full {
                    self.catch(id, enemy, tongue, mouth, player);
                }
            }
            State::Pulls(prey, held) => {
                self.keep_showing(enemy, "slurp");
                self.hum(id, enemy, &[PULLS]);
                let [low, high] = self.box_around(prey, player);
                let up = place.z - mouth - high.z;
                let aside = (place - low.midpoint(high)).with_z(0.0);
                let most = TONGUE_PULLS * TICK.as_secs_f64();
                tongue.length = place.z - high.z;
                if up <= most {
                    tongue.state = State::Eats(prey);
                    self.hum(id, enemy, &[]);
                    let movement = match prey {
                        PLAYER => "attack_player",
                        _ if self.is_living_enemy(prey) => "eat_humanoid",
                        _ => "taste_spit",
                    };
                    self.show_anew(enemy, movement);
                    return;
                }
                let ways = [
                    aside.clamp_length_max(most) + DVec3::Z * most,
                    DVec3::Z * most,
                    aside.clamp_length_max(most),
                ];
                let has_moved = ways.into_iter().any(|way| self.lift(prey, way, player));
                let held = if has_moved { 0 } else { held + 1 };
                tongue.state = State::Pulls(prey, held);
                if held > steps(TONGUE_TIRES) {
                    self.lose_prey(id, enemy, tongue);
                }
            }
            State::Eats(prey) => {
                if prey == PLAYER {
                    // Nothing holds the player there but this.
                    self.lift(prey, DVec3::ZERO, player);
                    if self.happens(id, enemy, &[BITE_EVENT], BITES_AT) {
                        self.utter(id, BITES);
                        self.bite(id, prey, BARNACLE_BITE);
                    }
                    let round = self.length_of(id, enemy.shows, EATS);
                    if (self.now - enemy.since).is_multiple_of(round) {
                        // A movement that does not go round by itself.
                        enemy.since = self.now;
                    }
                } else if self.is_living_enemy(prey) {
                    if self.happens(id, enemy, &[BITE_EVENT], BITES_AT) {
                        self.utter(id, BREAKS);
                        self.bite(id, prey, f64::MAX);
                        // Nothing is left of it.
                        self.remove(prey, false);
                        let end = enemy.since + self.length_of(id, enemy.shows, EATS);
                        tongue.state = State::Chews(end);
                    }
                } else if self.happens(id, enemy, &[SPIT_EVENT], SPITS_AT) {
                    self.lose_prey(id, enemy, tongue);
                }
            }
            State::Chews(end) => {
                tongue.length = mouth;
                if self.now >= end {
                    if enemy.shows == "chew_humanoid" {
                        tongue.state = State::Hangs;
                    } else {
                        self.utter(id, CHEWS);
                        self.show_anew(enemy, "chew_humanoid");
                        let end = self.now + self.length_of(id, enemy.shows, EATS);
                        tongue.state = State::Chews(end);
                    }
                }
            }
        }
        if let Some(object) = self.objects.get_mut(&id) {
            object.told.tongue = Some(tongue.length as f32);
        }
    }

    /// Where its mouth is.
    pub(super) fn jaws_of(&self, id: Id) -> DVec3 {
        let object = &self.objects[&id];
        let place = object.place.translation;
        let low = object.mover.map(|own| self.world.bounds(own)[0].z);
        place.with_z(low.unwrap_or(place.z - MOUTH))
    }

    fn has_prey(&self, id: Id, prey: Id, player: &Player) -> bool {
        let is_there = if prey == PLAYER {
            !player.is_flying() && !self.is_dead()
        } else {
            self.objects.contains_key(&prey)
        };
        is_there && self.leaders.get(&prey) == Some(&id)
    }

    /// Whether it is a thing that a tongue can carry.
    fn is_light(&self, object: &Object) -> bool {
        let is_free = matches!(&object.kind, Kind::Thing(thing) if !thing.is_frozen);
        let body = object.body.filter(|_| is_free && object.parent.is_none());
        body.is_some_and(|body| self.bodies.mass(body) < HEAVIEST_PREY)
    }

    fn lose_prey(&mut self, id: Id, enemy: &mut Enemy, tongue: &mut Tongue) {
        self.release(id);
        self.hum(id, enemy, &[]);
        tongue.state = State::Hangs;
        // From where the prey was.
        tongue.length = tongue.length.min(tongue.full * 0.999);
    }

    fn bite(&mut self, id: Id, prey: Id, amount: f64) {
        let blow = Blow {
            amount,
            kind: harm::CLAWS,
            from: Some(self.objects[&id].place.translation),
            at: None,
            by: id,
        };
        self.hurt(prey, blow);
    }

    /// Takes what touches the tongue.
    fn catch(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        tongue: &mut Tongue,
        mouth: f64,
        player: &Player,
    ) {
        let place = self.objects[&id].place.translation;
        let swing = DVec3::new(TONGUE_SWING, TONGUE_SWING, 0.0);
        let line = [
            place - DVec3::Z * tongue.length - swing,
            place - DVec3::Z * mouth + swing,
        ];
        let is_near = |around| do_touch(line, around, 0.0);
        let is_free = |who: &Id| !self.leaders.contains_key(who);
        let can_be_caught = |who: Id| self.feels(id, enemy.breed, who) != Feeling::Likes;

        let takes_player = !player.is_apart()
            && !self.is_dead()
            && is_free(&PLAYER)
            && can_be_caught(PLAYER)
            && is_near(self.box_around(PLAYER, player));
        let enemies = || {
            let mut others = self.people.iter().filter(|other| **other != id);
            others.find(|other| {
                self.is_living_enemy(**other)
                    && self.objects[*other].is_visible
                    && self.objects[*other].parent.is_none()
                    && is_free(other)
                    && is_near(self.box_around(**other, player))
                    && can_be_caught(**other)
            })
        };
        // Not in every step: there are more than a thousand of them.
        let is_turn = (self.now + u64::from(id)).is_multiple_of(THINGS_EVERY);
        let things = || {
            self.things.iter().find(|other| {
                self.is_light(&self.objects[*other])
                    && is_near(self.box_around(**other, player))
                    && is_free(other)
            })
        };
        let prey = if takes_player {
            Some(PLAYER)
        } else {
            let things = || if is_turn { things() } else { None };
            enemies().or_else(things).copied()
        };
        let Some(prey) = prey else {
            return;
        };
        self.leaders.insert(prey, id);
        self.halt(prey);
        self.with_kind(prey, |game, kind| {
            if let Kind::Thing(thing) = kind {
                game.hold_still(prey, thing, true);
            }
        });
        self.utter(id, STRETCHES);
        tongue.state = State::Pulls(prey, 0);
    }

    /// Moves the prey, if there is room for it there.
    fn lift(&mut self, prey: Id, way: DVec3, player: &mut Player) -> bool {
        if prey == PLAYER {
            let feet = player.feet() + way;
            let is_free = self.world.is_free(player.body(), feet);
            // It hangs there and does not fall.
            let feet = if is_free { feet } else { player.feet() };
            if self.world.is_free(player.body(), feet) {
                player.teleport(feet, DVec3::ZERO, &self.world);
            }
            return is_free && way != DVec3::ZERO;
        }
        if way == DVec3::ZERO {
            return false;
        }
        let place = DAffine3::from_translation(way) * self.objects[&prey].place;
        let [min, max] = self.box_around(prey, player);
        // A little smaller than the thing: it may stand close to a wall.
        let size = max - min - 2.0;
        let body = Body {
            width: size.x.min(size.y).max(1.0),
            height: size.z.max(1.0),
        };
        let feet = min.midpoint(max).with_z(min.z + 1.0) + way;
        let is_free = self.without(prey, |game| game.world.is_free(body, feet));
        is_free && self.shift_past(prey, place, player)
    }
}
