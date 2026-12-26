//! What flies into somebody or something hurts. One rule for the player, people, enemies and things:
//! `docs/behaviour/weapons.md`, 4.6.
//!
//! What it leaves open is decided here:
//! - Only as much as a thing moves itself counts for those who live: who runs into a crate that stands
//!   there is not hurt.
//! - What breaks and is not loose, like boards of a wall and windows, is hurt like somebody who lives.
//! - What the player holds hurts nobody and is not hurt.
//! - What an explosion has sent flying counts as thrown, by the player or by nobody.
//! - A boat has a rule of its own.
//! - What Dog or a friend throws to somebody hurts nobody who lives.

use glam::{DAffine3, DVec3};
use headwater_movement::{Player, TICK};
use headwater_world::keep;

use crate::bodies::{Handle, STANDS_ON, Strike};
use crate::damage::{Blow, harm};
use crate::decisions::{
    CRUSHES_ABOVE, CRUSHES_FROM, GRAVITY, HARMFUL_SPEED, HARMLESS_FOR_GLASS, HARMLESS_FOR_THINGS,
    HIT_EVERY, HIT_UNIT, KEEPS_AFTER_HIT, MOST_HARM_OF_HIT, PERSON, PINS_FROM, PINS_WITH,
    PLAYER_MASS, RAM_LIFTS, RAMS_FROM, SOFTEST_HIT, STICKS_DEEP, STICKS_FROM, SWATTED_LIKE,
    THROWN_FOR, WAY_OUT,
};
use crate::enemies::{guard, is_grigori};
use crate::object::{Id, Keys, Kind, NOBODY, Object, PLAYER};
use crate::signals::steps;
use crate::weapons::{self, BULLET};
use crate::{Event, Game};

/// Marks of paint (`scripts/decals_subrect.txt`), and how far from the middle of the can they get.
const PAINTS: [&str; 3] = ["paintsplatblue", "paintsplatgreen", "paintsplatpink"];
const PAINTS_WITHIN: f64 = 24.0;

/// Bits of a `func_breakable`: any hit of a thing breaks it, and none harms it.
const BREAKS_BY_HITS: u32 = 512;
const STANDS_HITS: u32 = 1024;

/// Somebody has sent a thing on its way.
pub struct Throw {
    by: Id,
    /// This is known until then, or until it lies still.
    until: u64,
    /// It has left the hands of the player with force and has not met anything yet.
    is_first: bool,
    /// The player has thrown it without the gravity gun.
    by_hand: bool,
}
keep!(struct Throw { by, until, is_first, by_hand });

impl Game {
    pub(crate) fn let_fly(&mut self, thing: Id, by: Id, is_first: bool) {
        let until = self.now + steps(THROWN_FOR);
        let throw = Throw {
            by,
            until,
            is_first,
            by_hand: false,
        };
        self.thrown.insert(thing, throw);
    }

    pub(crate) fn note_hand(&mut self, thing: Id) {
        if let Some(throw) = self.thrown.get_mut(&thing) {
            throw.by_hand = true;
        }
    }

    /// Whether something flies that the player has thrown with the hands.
    pub(crate) fn flies_from_hand(&self) -> bool {
        self.thrown.values().any(|own| own.by_hand)
    }

    /// An explosion has thrown a thing. If somebody has done so before, it is still theirs.
    pub(crate) fn fling(&mut self, thing: Id, by: Id) {
        if !self.thrown.contains_key(&thing) {
            self.let_fly(thing, if by == PLAYER { PLAYER } else { NOBODY }, false);
        }
    }

    /// Whether the player has thrown this and it still flies.
    pub(crate) fn is_thrown_by_player(&self, thing: Id) -> bool {
        self.thrown.get(&thing).is_some_and(|own| own.by == PLAYER)
    }

    /// The simulation has stopped a thing before the player, who is nearer than `reach`.
    pub(crate) fn bump(&mut self, id: Id, velocity: DVec3, player: &Player, reach: f64) {
        let mover = self.objects[&id].mover;
        let touches = self.world.touches(player.body(), player.feet(), reach);
        let Some(touch) = touches.iter().find(|touch| Some(touch.mover) == mover) else {
            return;
        };
        self.meet(&Strike {
            struck: Some(PLAYER),
            by: id,
            speed: velocity.dot(touch.away),
            velocity,
            towards: touch.away,
            at: Some(touch.point),
        });
    }

    /// A loose thing has run into something in the last step of the simulation.
    pub(crate) fn meet(&mut self, strike: &Strike) {
        let id = strike.by;
        let is_held = self.held.as_ref().is_some_and(|held| held.is(id));
        let body = self.objects.get(&id).and_then(|object| object.body);
        let Some(body) = body.filter(|_| self.things.contains(&id) && !is_held) else {
            return;
        };
        if self.boats.contains_key(&id) {
            self.ram(strike, body);
            return;
        }
        if self.bombs.contains_key(&id) {
            self.bomb_meets(id, strike.struck);
            return;
        }
        if self.rollers.contains_key(&id) && self.roller_meets(id, strike.struck)
            || self.hopper_meets(id, strike.struck)
        {
            return;
        }
        let throw = self.thrown.get_mut(&id);
        let throw = throw.map(|own| (own.by, std::mem::take(&mut own.is_first)));
        let (by, is_first) = throw.unwrap_or((NOBODY, false));
        match strike.struck {
            Some(who) if who == PLAYER || self.people.contains(&who) => {
                if !self.is_gift(by) {
                    self.hit_somebody(who, strike, body, by);
                }
            }
            Some(other) => {
                let breaks = self.has_kind(other, |kind| matches!(kind, Kind::Breakable(_)));
                if breaks && self.break_through(other, strike, body, by) {
                    // Whatever breaks a pane or a board is not held up by it (`map-physics.md`, 2.10).
                    let spin = self.bodies.spin(body);
                    self.bodies.set_velocity(body, strike.velocity, spin);
                }
                let own = self.objects.get(&other).and_then(|other| other.body);
                if own.is_some_and(|own| !self.bodies.is_loose(own)) {
                    self.hit_thing(other, strike.speed, by);
                }
                self.hit_thing(id, strike.speed, by);
            }
            None => self.hit_thing(id, strike.speed, by),
        }
        let Some(object) = self.objects.get(&id) else {
            return;
        };
        let handling = self.arms.handling.get(&object.entity).copied();
        let handling = handling.unwrap_or_default();
        if is_first && handling.splashes {
            self.splash(id, body, strike.towards);
        }
        // shortcut: only walls of the map itself. Let it stick in brushes that move when a map needs it.
        if handling.sticks && strike.struck.is_none() && strike.speed > STICKS_FROM {
            self.stick(id, body, strike);
        }
        if is_first && handling.is_brittle {
            self.break_thing(id, by);
        }
    }

    /// A thing has run into something that the map holds. Returns whether that is broken now.
    fn break_through(&mut self, other: Id, strike: &Strike, body: Handle, by: Id) -> bool {
        let flags = self.entities[self.objects[&other].entity].flags();
        let is_it = |kind: &Kind| matches!(kind, Kind::Breakable(own) if !own.only_signals);
        if flags & STANDS_HITS != 0 || !self.has_kind(other, is_it) {
            return false;
        }
        let blow = self.blow_of(other, strike, body, strike.speed, by);
        if flags & BREAKS_BY_HITS != 0 && self.lets_harm(other, &blow) {
            let breaks = strike.speed > SOFTEST_HIT;
            if breaks {
                self.break_thing(other, by);
            }
            breaks
        } else {
            strike.speed >= HARMFUL_SPEED && self.hurt(other, blow)
        }
    }

    /// Whether the player does not feel a thing: it is light, and nobody has thrown it.
    fn spares_player(&self, id: Id, body: Handle) -> bool {
        !self.thrown.contains_key(&id) && self.bodies.mass(body) < CRUSHES_FROM
    }

    /// Heavy things harm whoever they press against something, as if they had just hit them, as long as there
    /// is no way out.
    pub(crate) fn crush_pinned(&mut self, player: &Player) {
        if !self.now.is_multiple_of(steps(HIT_EVERY)) {
            return;
        }
        let pressed = std::mem::take(&mut self.pressed);
        let car = self.ridden().filter(|id| self.is_buggy(*id));
        let car = car.filter(|id| self.boats[id].has_gas);
        let car = car.and_then(|id| self.objects[&id].body);
        let pushed = car.map_or_else(Vec::new, |car| self.bodies.touching(car));
        for id in self.things.clone() {
            let body = self.objects.get(&id).and_then(|own| own.body);
            let body = body.filter(|body| self.bodies.mass(*body) > PINS_FROM);
            let is_held = self.held.as_ref().is_some_and(|held| held.is(id));
            let Some(body) = body.filter(|_| !is_held && !self.boats.contains_key(&id)) else {
                continue;
            };
            let weight = self.bodies.mass(body) * GRAVITY;
            for (who, away) in self.bodies.leans_on(body) {
                // What the car of the player pushes crushes an enemy whether he has a way out or not.
                let is_crushed = pushed.contains(&id)
                    && away.z < STANDS_ON
                    && self.people.contains(&who)
                    && self.falls_under_things(who);
                if is_crushed {
                    self.pressed.insert([id, who]);
                    if pressed.contains(&[id, who]) && !self.hits.contains_key(&[id, who]) {
                        self.squash(id, body, who, away);
                    }
                }
            }
            for (who, force) in self.bodies.presses(body) {
                let is_player = who == PLAYER;
                let lives = is_player || self.people.contains(&who);
                if !lives
                    || force.length() < PINS_WITH * weight
                    || is_player && self.spares_player(id, body)
                    || self.hits.contains_key(&[id, who])
                {
                    continue;
                }
                let towards = force.normalize();
                let (shape, feet) = if is_player {
                    (player.body(), player.feet())
                } else {
                    (PERSON, self.objects[&who].place.translation)
                };
                // A step up, so that the floor itself does not count for who is pushed along it.
                let out = feet + towards * WAY_OUT + DVec3::Z;
                let is_free = |game: &mut Self| game.world.is_free(shape, out);
                if self.without(id, |game| game.without(who, is_free)) {
                    continue;
                }
                self.squash(id, body, who, towards);
            }
        }
    }

    /// Something heavy harms somebody whom it presses as if it had just hit them.
    fn squash(&mut self, id: Id, body: Handle, who: Id, towards: DVec3) {
        let strike = Strike {
            struck: Some(who),
            by: id,
            speed: HARMFUL_SPEED,
            velocity: towards * HARMFUL_SPEED,
            towards,
            at: None,
        };
        let by = self.thrown.get(&id).map_or(NOBODY, |own| own.by);
        self.hurt(who, self.blow_of(who, &strike, body, HARMFUL_SPEED, by));
    }

    /// A boat has run into somebody or something (`docs/behaviour/vehicles.md`, 10.1). What breaks or dies of it
    /// does not hold it up, everything else does.
    fn ram(&mut self, strike: &Strike, body: Handle) {
        if let Some(other) = strike.struck.filter(|own| self.rollers.contains_key(own)) {
            self.roller_meets(other, Some(strike.by));
        }
        let other = strike.struck.filter(|_| strike.speed >= RAMS_FROM);
        // Nobody drives the one that the player meets.
        if let Some(other) = other.filter(|other| *other != PLAYER) {
            let is_somebody = self.people.contains(&other);
            let pair = [strike.by, other];
            if is_somebody && self.is_scripted(other) || self.hits.contains_key(&pair) {
                return;
            }
            let by =
                self.ridden().map_or(
                    NOBODY,
                    |ridden| {
                        if ridden == strike.by { PLAYER } else { NOBODY }
                    },
                );
            if is_somebody {
                self.hits.insert(pair, self.now + steps(HIT_EVERY));
                let flies = strike.velocity + DVec3::Z * strike.velocity.length() * RAM_LIFTS;
                self.with_kind(other, |game, kind| {
                    if let Kind::Enemy(enemy) = kind {
                        // Half of it goes to the part that is hit.
                        enemy.push = (game.now, flies * 2.0 * PLAYER_MASS);
                    }
                });
            }
            let blow = Blow {
                amount: strike.speed * self.share_of_hits(other),
                kind: harm::CRUSH,
                from: Some(self.bodies.middle(body)),
                at: strike.at,
                by,
            };
            if self.hurt(other, blow) {
                let spin = self.bodies.spin(body);
                self.bodies.set_velocity(body, strike.velocity, spin);
                return;
            }
        }
        self.crash(strike);
    }

    /// Paint on the wall or on whoever is there.
    fn splash(&mut self, id: Id, body: Handle, towards: DVec3) {
        let middle = self.bodies.middle(body);
        let way = towards * PAINTS_WITHIN;
        let met = self.without(id, |game| game.trace(BULLET, middle, way));
        if let Some(strike) = met {
            let color = PAINTS[(self.random() * PAINTS.len() as f64) as usize];
            let strike = weapons::Strike {
                leaves: Some(color),
                is_bullet: false,
                ..strike
            };
            self.tell(id, Event::Struck(strike));
        }
    }

    /// Something sharp stays in the wall. The gun can tear it out again.
    fn stick(&mut self, id: Id, body: Handle, strike: &Strike) {
        let place = self.bodies.place(body);
        let shape = self.shapes.get(&self.objects[&id].entity);
        let points = shape
            .into_iter()
            .flat_map(|own| own.pieces.iter().flatten());
        let far = points.map(|point| place.transform_point3(*point).dot(strike.towards));
        let far = far.max_by(f64::total_cmp);
        let (Some(at), Some(far)) = (strike.at, far) else {
            return;
        };
        let missing = at.dot(strike.towards) + STICKS_DEEP - far;
        let there = DAffine3::from_translation(strike.towards * missing) * place;
        self.put(id, there);
        self.with_kind(id, |game, kind| {
            if let Kind::Thing(thing) = kind {
                game.hold_still(id, thing, true);
                thing.freed_by_gun = true;
            }
        });
        self.thrown.remove(&id);
    }

    /// Those who live do not stop it.
    fn hit_somebody(&mut self, who: Id, strike: &Strike, body: Handle, by: Id) {
        // The simulation does not know how those move whom the logic moves.
        let moved = if who == PLAYER {
            self.player_moves[1]
        } else {
            let object = &self.objects[&who];
            (object.place.translation - object.before.translation) / TICK.as_secs_f64()
        };
        let own = strike.velocity.dot(strike.towards);
        let speed = own.min(own - moved.dot(strike.towards));
        let pair = [strike.by, who];
        // Something heavy does not stop at an enemy because it is slow, unless he stands on it.
        let is_heavy = self.bodies.mass(body) > PINS_FROM && strike.towards.z < STANDS_ON;
        let is_crushed = is_heavy && speed < HARMFUL_SPEED && self.falls_under_things(who);
        let least = if is_crushed {
            CRUSHES_ABOVE
        } else {
            HARMFUL_SPEED
        };
        if speed < least || self.hits.contains_key(&pair) {
            return;
        }
        let mut blow = self.blow_of(who, strike, body, speed, by);
        if is_crushed && !self.lets_harm(who, &blow) {
            return;
        }
        let until = self.now + steps(HIT_EVERY);
        self.hits.insert(pair, until);
        // Also if whoever threw it is dead by now.
        let is_swatted = ![PLAYER, NOBODY].contains(&by);
        // Our choice: the same for Grigori.
        let is_grigori = matches!(&self.objects.get(&who).map(|own| &own.kind),
            Some(Kind::Enemy(enemy)) if is_grigori(enemy));
        if (who == PLAYER || is_grigori) && is_swatted {
            let is_guard = |own: &Object| own.class == guard::CLASS;
            let most = if self.objects.get(&by).is_some_and(is_guard) {
                guard::HARDEST_THROW
            } else {
                crate::kit::number(&self.arms.skill, SWATTED_LIKE)
            };
            blow.amount = blow.amount.min(most);
        }
        // Maps drop boards beside the player, who has to get through unharmed, but they mean their logs.
        if who == PLAYER && self.spares_player(strike.by, body) {
            blow.amount = 0.0;
        }
        let push = strike.velocity * self.bodies.mass(body);
        self.with_kind(who, |game, kind| {
            if let Kind::Enemy(enemy) = kind {
                enemy.push = (game.now, push);
            }
        });
        let first = self.next;
        self.hurt(who, blow);
        // Whatever has come out of somebody, like a headcrab or the upper half, is still at that place.
        for new in first..self.next {
            self.hits.insert([strike.by, new], until);
        }
        let around = self.bodies.spin(body);
        let along = strike.velocity * KEEPS_AFTER_HIT;
        self.bodies.set_velocity(body, along, around);
    }

    fn blow_of(&self, whom: Id, strike: &Strike, body: Handle, speed: f64, by: Id) -> Blow {
        let amount = self.bodies.mass(body) * speed / HIT_UNIT * self.share_of_hits(whom);
        Blow {
            amount: amount.min(MOST_HARM_OF_HIT),
            kind: if self.spin_of(strike.by).is_some() {
                harm::CLAWS | harm::BLADE
            } else {
                harm::CRUSH
            },
            from: Some(self.bodies.middle(body)),
            at: strike.at,
            by,
        }
    }

    /// A thing has met something hard.
    fn hit_thing(&mut self, id: Id, speed: f64, by: Id) {
        let is_hurt = |kind: &Kind| matches!(kind, Kind::Thing(thing) if !thing.stands_hits);
        if self.has_kind(id, is_hurt) {
            let is_brittle = self.toughness(id).is_some_and(|tough| tough.is_brittle);
            let harmless = if is_brittle {
                HARMLESS_FOR_GLASS
            } else {
                HARMLESS_FOR_THINGS
            };
            let blow = Blow {
                amount: (speed - harmless) * self.share_of_hits(id),
                kind: harm::CRUSH,
                from: None,
                at: None,
                by,
            };
            self.hurt(id, blow);
        }
    }

    /// `physdamagescale`. The usual values are those that nearly all of their kind have.
    pub(crate) fn share_of_hits(&self, id: Id) -> f64 {
        let own = self.objects.get(&id);
        let own = own.and_then(|own| self.entities[own.entity].number("physdamagescale"));
        own.unwrap_or(if self.things.contains(&id) { 0.1 } else { 1.0 })
    }

    pub(crate) fn has_kind(&self, id: Id, is_it: impl Fn(&Kind) -> bool) -> bool {
        self.objects.get(&id).is_some_and(|own| is_it(&own.kind))
    }

    /// Forgets what counts no more.
    pub(crate) fn forget_hits(&mut self) {
        let now = self.now;
        self.hits.retain(|_, until| now < *until);
        let awake = &self.awake;
        self.thrown
            .retain(|id, throw| now < throw.until && awake.contains(id));
        let is_over = |id: &Id, until: &mut u64| now >= *until || !awake.contains(id);
        let over: Vec<_> = self.passing.extract_if(.., is_over).collect();
        for (id, _) in over {
            self.set_solid(id, true);
        }
    }
}
