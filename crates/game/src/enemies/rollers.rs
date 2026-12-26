//! Roller mines: balls that roll at somebody by themselves, shock them, and hold on to a car.
//! `docs/behaviour/enemies.md`, section 17.
//!
//! What it leaves open is decided here:
//! - One that holds on to a car lets go when nobody drives it any more.
//! - Enemies do not mind them: nothing that these do hurts one.
//!
//! shortcut: one that holds on to a car stays behind when the car goes on to the next map. Take it along when a player
//! misses it there.
//! shortcut: a friend of the player, bit 65536, only lies there. The one of `d1_eli_02` is all there is, for the
//! dog to play with.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::enemies::{ROLLER, SPIKES};
use headwater_world::keep;

use super::Side;
use super::numbers::{LOOKS_EVERY, SIGHT};
use crate::damage::{Blow, harm};
use crate::grenades::{Charge, EXPLODES};
use crate::kit::number;
use crate::object::{Id, Keys, Kind, NOBODY, PLAYER};
use crate::signals::steps;
use crate::weapons::BULLET;
use crate::{Event, Game};

const ROLLS: &str = "NPC_RollerMine.Roll";
const ROLLS_OPEN: &str = "NPC_RollerMine.RollWithSpikes";
const OPENS: &str = "NPC_RollerMine.OpenSpikes";
const CLOSES: &str = "NPC_RollerMine.CloseSpikes";
const SHOCKS: &str = "NPC_RollerMine.Shock";
const JOLTS: &str = "NPC_RollerMine.JoltVehicle";
const HELD: &str = "NPC_RollerMine.Held";
const TOSSED: &str = "NPC_RollerMine.Tossed";
const TAUNTS: &str = "NPC_RollerMine.Taunt";
const HURTS: &str = "NPC_RollerMine.Hurt";
const SOUNDS: [&str; 10] = [
    ROLLS, ROLLS_OPEN, OPENS, CLOSES, SHOCKS, JOLTS, HELD, TOSSED, TAUNTS, HURTS,
];

pub fn sounds(class: &str) -> &'static [&'static str] {
    if class == ROLLER { &SOUNDS } else { &[] }
}

/// From how far one that sleeps notices somebody on foot and in a car, and how far it sees when it is awake.
const WAKES_FROM: [f64; 2] = [350.0, 1200.0];
const SEES: f64 = SIGHT;
/// It comes out of the ground this fast, for so long.
const COMES_UP: f64 = 200.0;
const COMES_FOR: f64 = 0.5;
/// Our own: a hop no higher than this does not count as one.
const LITTLE_HOP: f64 = 6.0;
/// How fast it rolls at somebody on foot and at a car, and it goes for where that will be so much later.
const ROLLS_WITH: f64 = 400.0;
const ROLLS_AT_CAR: f64 = 700.0;
const LEADS_BY: f64 = 0.7;
/// So much faster it gets in a second: its surface does not hold on to the ground any better.
const GAINS: f64 = 450.0;
const OPENS_WITHIN: f64 = 200.0;
/// How it leaps back from whom it has shocked.
const LEAPS_BACK: f64 = 300.0;
const LEAPS_UP: f64 = 200.0;
/// So many hold on to one car, and each pushes it aside so often. One alone never throws a car off its road, three of
/// them on one side do within some seconds.
const ON_ONE_CAR: usize = 3;
const JOLTS_EVERY: f64 = 3.0;
const JOLTS_ASIDE: f64 = 40.0;
/// Thrown faster than this it is stunned.
const THROWN_WITH: f64 = 300.0;
const BLASTS: f64 = 30.0;
const BLAST_REACH: f64 = 125.0;
/// After so long without anybody it lies still, and so far away from the player it is gone.
const GIVES_UP: f64 = 20.0;
const GONE_FROM: f64 = 4000.0;
/// Our own: half of its width, if it has no shape, and it is heard only if it rolls as fast as this.
const RADIUS: f64 = 11.5;
const HEARD_FROM: f64 = 40.0;
/// `InteractivePowerDown` lets it explode when its sound ends.
/// shortcut: the pitch of that sound varies by a tenth, and so its end does. Let `Event::Plays` say a pitch if a map
/// sends this signal, none of the game does.
const POWERS_DOWN: f64 = 0.8;

/// Bits of `spawnflags`.
const IS_FRIEND: u32 = 65_536;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// In the ground.
    Buried,
    Rolls,
    /// It only rolls on until this step.
    Stunned(u64),
    /// Until it jolts its car again.
    Clings(u64),
}
keep!(
    enum State {
        Buried,
        Rolls,
        Stunned(until),
        Clings(jolts),
    }
);

pub struct Roller {
    state: State,
    /// Whom it goes for, and when it has seen them last.
    foe: Option<(Id, u64)>,
    /// In the ground, or because nobody was there for a long time.
    sleeps: bool,
    /// It has just come out and is still in the air.
    hops: bool,
    /// Those with the same name wake up together.
    squad: String,
    sees_all: bool,
    is_friend: bool,
    is_on: bool,
    is_held: bool,
    /// It has come from a ship, and stays wherever the player goes.
    is_dropped: bool,
    spikes: Option<Id>,
    is_open: bool,
    /// Whether one hears it roll, and with its spikes out.
    hums: Option<bool>,
    /// In this step it explodes.
    ends: Option<u64>,
}
keep!(struct Roller {
    state, foe, sleeps, hops, squad, sees_all, is_friend, is_on, is_held, is_dropped, spikes, is_open, hums, ends,
});

impl Roller {
    pub fn new(entity: &Entity) -> Self {
        Self {
            state: if entity.is_on("startburied") {
                State::Buried
            } else {
                State::Rolls
            },
            foe: None,
            sleeps: entity.is_on("startburied"),
            hops: false,
            squad: entity.name("squadname"),
            sees_all: entity.is_on("uniformsightdist"),
            is_friend: entity.flags() & IS_FRIEND != 0,
            is_on: true,
            is_held: false,
            is_dropped: false,
            spikes: None,
            is_open: false,
            hums: None,
            ends: None,
        }
    }
}

impl Game {
    pub(crate) fn tell_roller(&mut self, id: Id, input: &str) -> bool {
        let now = self.now;
        let Some(roller) = self.rollers.get_mut(&id) else {
            return false;
        };
        match input {
            "turnon" => roller.is_on = true,
            "turnoff" => roller.is_on = false,
            "break" => roller.ends = Some(now),
            "interactivepowerdown" | "powerdown" => {
                roller.is_on = false;
                roller.ends.get_or_insert(now + steps(POWERS_DOWN));
                for own in [Some(id), roller.spikes].into_iter().flatten() {
                    self.paint(own, "color", "255 0 0");
                }
                self.tell(id, Event::Plays(HURTS.to_owned()));
            }
            _ => return false,
        }
        true
    }

    /// Lets one fall out of a ship.
    pub(super) fn drop_roller(&mut self, from: DVec3, velocity: DVec3) {
        let Some(id) = self.make(ROLLER, DAffine3::from_translation(from)) else {
            return;
        };
        if let Some(roller) = self.rollers.get_mut(&id) {
            roller.is_dropped = true;
        }
        if let Some(body) = self.objects[&id].body {
            self.bodies.set_velocity(body, velocity, DVec3::ZERO);
        }
    }

    /// Only explosions, fire and water are its end.
    pub(crate) fn hurt_roller(&mut self, id: Id, blow: Blow) {
        if blow.kind & (harm::BLAST | harm::FIRE) != 0 {
            let now = self.now;
            if let Some(roller) = self.rollers.get_mut(&id) {
                roller.ends.get_or_insert(now);
            }
            return;
        }
        self.with_kind(id, |game, kind| {
            if let Kind::Thing(thing) = kind {
                game.shove(id, thing, &blow);
            }
        });
    }

    pub(crate) fn clings(&self, id: Id) -> bool {
        let roller = self.rollers.get(&id);
        roller.is_some_and(|own| matches!(own.state, State::Clings(_)))
    }

    /// The gravity gun has torn it off a car.
    pub(crate) fn tear_roller_off(&mut self, id: Id) {
        if self.clings(id) {
            self.let_go_of_car(id);
            self.stun_roller(id);
        }
    }

    fn let_go_of_car(&mut self, id: Id) {
        self.take_off(id);
        self.meet_things(id, true);
    }

    fn stun_roller(&mut self, id: Id) {
        let seconds = number(&self.arms.skill, "sk_rollermine_stun_delay");
        let until = self.now + steps(seconds);
        if let Some(roller) = self.rollers.get_mut(&id) {
            roller.state = State::Stunned(until);
        }
    }

    /// It has met something in the last step of the simulation. Returns whether that is somebody whom it goes for.
    pub(crate) fn roller_meets(&mut self, id: Id, other: Option<Id>) -> bool {
        let Some(other) = other else {
            return false;
        };
        let is_ready =
            |own: &Roller| own.state == State::Rolls && own.is_on && !own.is_friend && !own.is_held;
        let is_car = self.ridden() == Some(other);
        let is_foe = other == PLAYER || self.is_foe_of_rollers(other);
        if !(is_car || is_foe) || !self.rollers.get(&id).is_some_and(is_ready) {
            return is_foe;
        }
        let Some(body) = self.objects[&id].body else {
            return false;
        };
        if is_car {
            let clinging = self.objects[&other].children.iter();
            let clinging = clinging.filter_map(|own| match self.rollers.get(own)?.state {
                State::Clings(jolts) => Some(jolts),
                _ => None,
            });
            let jolts: Vec<_> = clinging.collect();
            if jolts.len() < ON_ONE_CAR && self.attach(id, other) {
                // It does not hold up the car that carries it.
                self.meet_things(id, false);
                // They take turns.
                let after = jolts
                    .iter()
                    .max()
                    .map(|last| last + steps(JOLTS_EVERY / 3.0));
                let next = (self.now + steps(JOLTS_EVERY)).max(after.unwrap_or_default());
                if let Some(roller) = self.rollers.get_mut(&id) {
                    roller.state = State::Clings(next);
                }
                return true;
            }
        }
        let middle = self.bodies.middle(body);
        let there = if other == PLAYER {
            self.player_feet
        } else {
            self.objects[&other].place.translation
        };
        // Who finds no room on a car leaps back as well: it would push it along.
        if is_foe {
            let blow = Blow {
                amount: number(&self.arms.skill, "sk_rollermine_shock"),
                kind: harm::SHOCK,
                from: Some(middle),
                at: None,
                by: id,
            };
            self.hurt(other, blow);
            self.tell(id, Event::Plays(SHOCKS.to_owned()));
        }
        let away = (middle - there).with_z(0.0).normalize_or(DVec3::X);
        let velocity = away * LEAPS_BACK + DVec3::Z * LEAPS_UP;
        self.bodies.set_velocity(body, velocity, DVec3::ZERO);
        self.stun_roller(id);
        true
    }

    fn is_foe_of_rollers(&self, who: Id) -> bool {
        if !self.is_living_enemy(who) {
            return false;
        }
        let Kind::Enemy(enemy) = &self.objects[&who].kind else {
            return false;
        };
        matches!(enemy.breed.side, Side::Ally | Side::Antlion | Side::Beast)
    }

    /// One step of all of them.
    pub(crate) fn work_rollers(&mut self, player: &Player) {
        for id in self.rollers.keys().copied().collect::<Vec<_>>() {
            let Some(mut roller) = self.rollers.remove(&id) else {
                continue;
            };
            let Some(body) = self.objects.get(&id).and_then(|own| own.body) else {
                if let Some(spikes) = roller.spikes {
                    self.remove(spikes, false);
                }
                continue;
            };
            let middle = self.bodies.middle(body);
            let is_buried = roller.state == State::Buried;
            if !is_buried && self.is_wet(middle) {
                roller.ends.get_or_insert(self.now);
            }
            if roller.ends.is_some_and(|step| self.now >= step) {
                self.remove(id, true);
                let charge = Charge {
                    amount: BLASTS,
                    radius: BLAST_REACH,
                    by: NOBODY,
                    without: 0,
                    kind: harm::BLAST,
                };
                self.explode(middle, charge, EXPLODES, player);
                continue;
            }
            self.look_from_roller(id, &mut roller, middle, player);
            self.move_roller(id, &mut roller, player);
            let far = middle.distance(player.feet());
            let is_forgotten = !is_buried && roller.sleeps;
            if is_forgotten && !roller.is_dropped && far > GONE_FROM {
                self.remove(id, true);
                continue;
            }
            self.show_spikes(id, &mut roller, player);
            self.hum_of_roller(id, &mut roller);
            self.rollers.insert(id, roller);
        }
    }

    /// Where somebody is, and how fast. The player in a car is where that is.
    fn prey_of_roller(&self, who: Id, player: &Player) -> Option<(DVec3, DVec3, bool)> {
        if who != PLAYER {
            let there = self
                .is_foe_of_rollers(who)
                .then(|| self.box_around(who, player))?;
            return Some((there[0].midpoint(there[1]), self.walks(who), false));
        }
        if self.is_dead() || player.is_flying() {
            return None;
        }
        let car = self.ridden().and_then(|car| self.objects.get(&car)?.body);
        Some(match car {
            Some(body) => (self.bodies.middle(body), self.bodies.velocity(body), true),
            None => {
                let middle = player.feet() + DVec3::Z * player.body().height / 2.0;
                (middle, player.velocity(), false)
            }
        })
    }

    /// Looks for somebody to go for, and forgets whom it has not seen for long.
    fn look_from_roller(&mut self, id: Id, roller: &mut Roller, middle: DVec3, player: &Player) {
        if roller.is_friend || !roller.is_on {
            roller.foe = None;
            return;
        }
        if let State::Clings(_) = roller.state {
            roller.foe = Some((PLAYER, self.now));
            return;
        }
        if !(self.now + u64::from(id)).is_multiple_of(steps(LOOKS_EVERY)) {
            return;
        }
        // How far away somebody is whom it sees.
        let sees = |game: &Self, who: Id, sleeps: bool| {
            let (there, _, drives) = game.prey_of_roller(who, player)?;
            let within = if sleeps && !roller.sees_all {
                WAKES_FROM[usize::from(drives)]
            } else {
                SEES
            };
            let far = there.distance(middle);
            (far < within && game.sees_from_roller(id, middle, who, there)).then_some(far)
        };
        if let Some((who, seen)) = roller.foe {
            if sees(self, who, false).is_some() {
                roller.foe = Some((who, self.now));
                return;
            }
            if self.prey_of_roller(who, player).is_some() && self.now < seen + steps(GIVES_UP) {
                return;
            }
            // Whoever is dead or gone is none any more, but it looks for others before it sleeps.
            roller.foe = None;
            roller.sleeps |= self.now >= seen + steps(GIVES_UP);
        }
        let others = self.people.iter().copied();
        let all = others
            .filter(|who| self.is_foe_of_rollers(*who))
            .chain([PLAYER]);
        let seen = all.filter_map(|who| Some((sees(self, who, roller.sleeps)?, who)));
        let Some((_, foe)) = seen.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            return;
        };
        if std::mem::take(&mut roller.sleeps) && !roller.squad.is_empty() {
            let mates = self.rollers.values_mut();
            for mate in mates.filter(|mate| mate.squad == roller.squad && mate.sleeps) {
                mate.sleeps = false;
                mate.foe = Some((foe, self.now));
            }
        }
        roller.foe = Some((foe, self.now));
        self.tell(id, Event::Plays(TAUNTS.to_owned()));
    }

    /// Whether nothing is between it and somebody. It looks over the edge of its own hole.
    fn sees_from_roller(&self, id: Id, middle: DVec3, who: Id, there: DVec3) -> bool {
        let from = middle + DVec3::Z * RADIUS * 2.0;
        let strike = self.trace_past(BULLET, from, there - from, |entity| {
            let own = |id: Id| Some(self.objects[&id].entity) == entity;
            own(id) || self.lets_reach_through(entity)
        });
        let car = self.ridden().filter(|_| who == PLAYER);
        strike.is_none_or(|strike| {
            strike
                .thing
                .is_some_and(|(own, _)| own == who || Some(own) == car)
        })
    }

    fn move_roller(&mut self, id: Id, roller: &mut Roller, player: &Player) {
        let is_held = self.held.as_ref().is_some_and(|held| held.is(id));
        let Some(body) = self.objects[&id].body else {
            return;
        };
        if is_held != std::mem::replace(&mut roller.is_held, is_held) {
            let speed = self.bodies.velocity(body).length();
            let is_thrown = !is_held && speed > THROWN_WITH;
            let sound = if is_held { HELD } else { TOSSED };
            if is_held || is_thrown {
                self.tell(id, Event::Plays(sound.to_owned()));
            }
            let seconds = number(&self.arms.skill, "sk_rollermine_stun_delay");
            let time = if is_thrown { steps(seconds) } else { 0 };
            roller.state = State::Stunned(self.now + time);
        }
        if is_held {
            return;
        }
        match roller.state {
            State::Buried => {
                if self.objects[&id].is_visible {
                    self.set_there(id, false);
                    // Maps have them some way above their holes.
                    let mut place = self.objects[&id].place;
                    if let Some(floor) = self.ground_below(place.translation) {
                        place.translation = floor + DVec3::Z * RADIUS;
                        self.put(id, place);
                    }
                }
                if roller.foe.is_some() {
                    self.set_there(id, true);
                    self.bodies
                        .set_velocity(body, DVec3::Z * COMES_UP, DVec3::ZERO);
                    roller.state = State::Stunned(self.now + steps(COMES_FOR));
                    roller.hops = true;
                }
            }
            State::Stunned(until) if self.now >= until => roller.state = State::Rolls,
            State::Stunned(_) => {}
            State::Clings(next) => {
                let car = self.objects[&id].parent.map(|(car, _)| car);
                let car = car.filter(|car| self.ridden() == Some(*car));
                let Some(car) = car else {
                    self.let_go_of_car(id);
                    roller.state = State::Stunned(self.now);
                    return;
                };
                if self.now >= next {
                    roller.state = State::Clings(self.now + steps(JOLTS_EVERY));
                    self.jolt_car(id, car);
                }
            }
            State::Rolls => {
                let foe = roller.foe.filter(|_| roller.is_on);
                let prey = foe.and_then(|(who, _)| self.prey_of_roller(who, player));
                let Some((there, velocity, drives)) = prey else {
                    return;
                };
                let (most, there) = if drives {
                    (ROLLS_AT_CAR, there + velocity * LEADS_BY)
                } else {
                    (ROLLS_WITH, there)
                };
                let way = (there - self.bodies.middle(body)).with_z(0.0);
                let wanted = way.normalize_or_zero() * most;
                let towards = |own: DVec3, wanted: DVec3| {
                    let change = GAINS * TICK.as_secs_f64();
                    own + (wanted - own).clamp_length_max(change)
                };
                let spin = self.bodies.spin(body) * RADIUS;
                let spin = towards(spin, DVec3::Z.cross(wanted)) / RADIUS;
                let mut along = self.bodies.velocity(body);
                // Its corners would cost it most of its speed: on the ground it never slips. The hop that brings it out
                // of the ground is still going on when it begins to roll, and does not hold it up either. Nor do the
                // little ones that these corners make of its way.
                // shortcut: they do on the way to a car. Without them it runs into that so fast that it pushes the car
                // farther aside than one alone may. Take that push away if they have to be faster there.
                let is_free = self.bodies.is_free(body);
                roller.hops &= is_free;
                let middle = self.bodies.middle(body);
                let floor = self.ground_below(middle);
                let is_low = floor.is_some_and(|floor| middle.z - floor.z < RADIUS + LITTLE_HOP);
                if roller.hops || is_low && !drives || !is_free {
                    along = towards(along.with_z(0.0), wanted).with_z(along.z);
                }
                self.bodies.set_velocity(body, along, spin);
            }
        }
    }

    /// Under the ground nobody sees or meets it.
    fn set_there(&mut self, id: Id, is_there: bool) {
        if let Some(object) = self.objects.get_mut(&id) {
            object.is_visible = is_there;
        }
        self.set_solid(id, is_there);
        self.with_kind(id, |game, kind| {
            if let Kind::Thing(thing) = kind {
                game.hold_still(id, thing, !is_there);
            }
        });
    }

    /// The car goes aside, away from the one that holds on to it. It turns by itself, for the push meets it where that
    /// one sits, and does not fall over: at the height of its middle.
    fn jolt_car(&mut self, id: Id, car: Id) {
        self.tell(id, Event::Plays(JOLTS.to_owned()));
        let Some(body) = self.objects[&car].body else {
            return;
        };
        // Cars look along y.
        let (own, car) = (self.objects[&id].place, self.objects[&car].place);
        let side = match (car.inverse() * own).translation.x {
            x if x > 0.0 => -1.0,
            x if x < 0.0 => 1.0,
            _ if self.random() < 0.5 => -1.0,
            _ => 1.0,
        };
        let aside = car.transform_vector3(DVec3::X).with_z(0.0);
        let push = aside.normalize_or_zero() * side * JOLTS_ASIDE * self.bodies.mass(body);
        let height = self.bodies.middle(body).z;
        self.bodies
            .strike(body, push, own.translation.with_z(height));
    }

    // What one sees and hears of it.

    /// Another model has the spikes: it is there in place of the ball.
    fn show_spikes(&mut self, id: Id, roller: &mut Roller, player: &Player) {
        let place = self.objects[&id].place;
        let prey = roller
            .foe
            .and_then(|(who, _)| self.prey_of_roller(who, player));
        let is_near =
            prey.is_some_and(|(there, ..)| there.distance(place.translation) < OPENS_WITHIN);
        let is_open = matches!(roller.state, State::Clings(_))
            || roller.state == State::Rolls && is_near && !roller.is_held;
        if is_open == std::mem::replace(&mut roller.is_open, is_open) {
            return;
        }
        if roller.spikes.is_none()
            && let Some(spikes) = self.make_marked(SPIKES, place)
        {
            self.set_solid(spikes, false);
            self.attach(spikes, id);
            roller.spikes = Some(spikes);
        }
        if let Some(spikes) = roller.spikes.and_then(|own| self.objects.get_mut(&own)) {
            spikes.is_visible = is_open;
            if let Some(object) = self.objects.get_mut(&id) {
                object.is_visible = !is_open;
            }
        }
        let sound = if is_open { OPENS } else { CLOSES };
        self.tell(id, Event::Plays(sound.to_owned()));
    }

    fn hum_of_roller(&mut self, id: Id, roller: &mut Roller) {
        let body = self.objects[&id].body;
        let speed = body.map_or(0.0, |body| self.bodies.velocity(body).length());
        let is_free = matches!(roller.state, State::Rolls | State::Stunned(_)) && !roller.is_held;
        let wanted = (is_free && speed >= HEARD_FROM).then_some(roller.is_open);
        let name = |is_open: bool| if is_open { ROLLS_OPEN } else { ROLLS }.to_owned();
        let before = std::mem::replace(&mut roller.hums, wanted);
        if before != wanted {
            if let Some(before) = before {
                self.tell(id, Event::Quiet(name(before)));
            }
            if let Some(wanted) = wanted {
                self.tell(id, Event::Hums(name(wanted)));
            }
        }
    }
}
