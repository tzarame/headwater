//! The gunship of the coast: it flies like a helicopter, its head follows whom it hates, and only rockets hurt it.
//! `docs/behaviour/helicopter.md`, section 12.
//!
//! What it leaves open is decided here:
//! - Its three shots at a rocket are as far apart as those of a burst.
//! - From its third wound on it burns at both exhausts.
//!
//! shortcut: its muzzle stays where it is while it looks ahead, a head turned aside moves only the picture.
//! shortcut: fewer rockets do not suffice on the lowest difficulty, and its engine is not moved by its speed.

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::enemies::GUNSHIP_PIECES;
use headwater_world::keep;
use headwater_world::particles::{self, Source};

use super::Enemy;
use super::downing::Fall;
use super::helicopter::{Chopper, Frame};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::kit::number;
use crate::object::{Id, Kind, PLAYER};
use crate::people::yaw_of;
use crate::seconds;
use crate::signals::steps;

pub const CLASS: &str = "npc_combinegunship";
/// Where it falls to, if one of them is on.
pub const FALLS_TO: &str = "info_target_gunshipcrash";

const FLIES: [&str; 2] = [
    "NPC_CombineGunship.RotorSound",
    "NPC_CombineGunship.ExhaustSound",
];
const SHOOTS: &str = "NPC_CombineGunship.CannonSound";
const FLIES_AND_SHOOTS: [&str; 3] = [FLIES[0], FLIES[1], SHOOTS];
const BEGINS: &str = "NPC_CombineGunship.CannonStartSound";
const ENDS: &str = "NPC_CombineGunship.CannonStopSound";
const SEES: &str = "NPC_CombineGunship.SeeEnemy";
const CRIES: &str = "NPC_CombineGunship.Pain";
const DIES: &str = "NPC_CombineGunship.DyingSound";
const EXPLODES: &str = "NPC_CombineGunship.Explode";
pub const SOUNDS: [&str; 9] = [
    FLIES[0], FLIES[1], SHOOTS, BEGINS, ENDS, SEES, CRIES, DIES, EXPLODES,
];

const FRAME: Frame = Frame {
    speed: 650.0,
    gains: 500.0,
    turns: 70.0,
    leans: [25.0, 35.0],
};
const FALL: Fall = Fall {
    lasts: 6.0,
    belly: 52.0,
    crashes: EXPLODES,
    pieces: &GUNSHIP_PIECES,
    burns: false,
    harm: 25.0,
    tells: "OnCrashed",
};
/// So near to where it shall fall it explodes.
const FALLS_WITHIN: f64 = 100.0;

/// How far it sees.
pub const RANGE: f64 = 5000.0;
/// Its head turns so far to each side, and so fast.
const HEAD: f64 = 75.0;
const HEAD_TURNS: f64 = 120.0;
/// It aims at one place for so long, shoots so many bullets within this time, and rests.
const AIMS_FOR: f64 = 0.6;
const SHOOTS_FOR: f64 = 1.5;
const RESTS: [f64; 2] = [1.2, 2.0];
/// Whoever stands in the open is hit nine times by a burst from 900 away, and four times from 1700.
const SPREAD: f64 = 1.25;
/// It looks at somebody if its head is no more degrees aside.
const LOOKS_WITHIN: f64 = 2.5;
/// Its bullets run over the ground from so far before its foe, in so many seconds.
const RUNS_FROM: f64 = 200.0;
const RUNS_FOR: f64 = 0.5;

/// A rocket so near before its nose it shoots at, after so long, with so many bullets. Each one hits if the way to
/// the rocket turns by less than so many degrees in a second.
const FEARS_WITHIN: f64 = 1500.0;
const TAKES_AIM: f64 = 0.7;
const TRIES: u32 = 3;
const SEES_TURN: f64 = 15.0;

/// So near an explosion has to be, and for so long a wound makes it slower, to this share.
const WOUND_REACH: f64 = 100.0;
const SLOW_FOR: f64 = 1.0;
const SLOWER: f64 = 2.0 / 3.0;
const WOUNDS: [&str; 4] = [
    "OnFirstDamage",
    "OnSecondDamage",
    "OnThirdDamage",
    "OnFourthDamage",
];
const BURNS_FROM: u32 = 3;
/// How long `hit_leftside` is, if no movement tells it.
const FLINCHES: f64 = 2.07;

/// Its fins and feelers follow the flight so many seconds later.
const FINS_LAG: f64 = 0.2;
/// Names of the parameters of its model, in the order of [`Gunship::dials`].
const DIALS: [&str; 6] = [
    "flex_horz",
    "flex_vert",
    "fin_accel",
    "fin_sway",
    "antenna_accel",
    "antenna_sway",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Gun {
    /// Until this step.
    Rests(u64),
    /// Until this step, at one place.
    Aims(u64, DVec3),
    /// Since this step.
    Shoots(u64),
}
keep!(
    enum Gun {
        Rests(end),
        Aims(end, place),
        Shoots(since),
    }
);

/// A rocket that it shoots at: which one, since when, how many bullets have flown, and the way to it a step ago.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Duel {
    rocket: Id,
    since: u64,
    tries: u32,
    way: DVec3,
}
keep!(struct Duel { rocket, since, tries, way });

pub struct Gunship {
    pub flight: Chopper,
    gun: Gun,
    /// It also shoots at where somebody has hidden.
    is_blind: bool,
    duel: Option<Duel>,
    wounds: u32,
    /// Until this step its last wound slows it.
    slow: u64,
    flinches: u64,
    /// In which step it has begun to fall, and where to.
    falls: Option<(u64, Option<DVec3>)>,
    /// Its velocity a step ago.
    velocity: DVec3,
    dials: [[f64; DIALS.len()]; 2],
}
keep!(struct Gunship { flight, gun, is_blind, duel, wounds, slow, flinches, falls, velocity, dials });

impl Gunship {
    pub fn new(entity: &Entity) -> Self {
        Self {
            flight: Chopper::with_frame(entity, FRAME),
            gun: Gun::Rests(0),
            is_blind: false,
            duel: None,
            wounds: 0,
            slow: 0,
            flinches: 0,
            falls: None,
            velocity: DVec3::ZERO,
            dials: [[0.0; DIALS.len()]; 2],
        }
    }

    pub fn dials(&self, share: f64) -> Vec<(&'static str, f64)> {
        let [before, now] = self.dials;
        let dials = DIALS.iter().enumerate();
        dials
            .map(|(n, name)| (*name, before[n] + (now[n] - before[n]) * share))
            .collect()
    }
}

impl Game {
    pub(super) fn tell_gunship(
        &mut self,
        id: Id,
        gunship: &mut Gunship,
        input: &str,
        parameter: &str,
    ) -> bool {
        match input {
            "blindfireon" => gunship.is_blind = true,
            "blindfireoff" => gunship.is_blind = false,
            "selfdestruct" => self.end_gunship(id, gunship, id),
            "enablegroundattack" | "disablegroundattack" => {}
            _ => return self.tell_chopper(id, &mut gunship.flight, input, parameter),
        }
        true
    }

    /// One step of it.
    pub(super) fn fly_gunship(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        gunship: &mut Gunship,
        player: &Player,
    ) {
        gunship.dials[0] = gunship.dials[1];
        if let Some((since, goal)) = gunship.falls {
            self.fall_gunship(id, enemy, gunship, (since, goal), player);
            return;
        }
        if !gunship.flight.is_awake {
            return;
        }
        if enemy.shows.is_empty() {
            self.show_anew(enemy, "prop_turn");
            self.take_first_route(id, &mut gunship.flight);
        } else if self.now >= gunship.flinches {
            self.keep_showing(enemy, "prop_turn");
        }
        let is_slow = self.now < gunship.slow;
        gunship.flight.frame.speed = FRAME.speed * if is_slow { SLOWER } else { 1.0 };
        let prey = self.prey(id, enemy, player);
        self.follow_route(id, &mut gunship.flight, prey);
        self.move_chopper(id, enemy, &mut gunship.flight, (None, player));
        self.fight_rocket(id, gunship);
        self.shoot_from_nose(id, enemy, gunship, player);
        self.move_fins(id, gunship);
        let is_shooting = matches!(gunship.gun, Gun::Shoots(_));
        let sounds: &'static [&'static str] = if is_shooting {
            &FLIES_AND_SHOOTS
        } else {
            &FLIES
        };
        self.hum(id, enemy, sounds);
    }

    /// Where its bullets come from.
    fn nose_of(&self, id: Id) -> DVec3 {
        let object = &self.objects[&id];
        let body = self.timing.bodies.get(&object.entity);
        let point = body.and_then(|body| body.point("muzzle", object.place, 0.0, None));
        let nose = || object.place.transform_point3(DVec3::X * 75.0);
        point.map_or_else(nose, |point| point.translation)
    }

    /// Turns its head to a place. Returns whether it looks there now.
    fn turn_head(&mut self, id: Id, gunship: &mut Gunship, goal: Option<DVec3>) -> bool {
        let place = self.objects[&id].place;
        let wanted = goal.map(|goal| {
            let own = place.inverse().transform_vector3(goal - self.nose_of(id));
            // Its model looks to the left and down with positive numbers.
            let down = -own.z.atan2(own.truncate().length());
            [own.y.atan2(own.x), down].map(f64::to_degrees)
        });
        let step = HEAD_TURNS * TICK.as_secs_f64();
        let now = &mut gunship.dials[1];
        for (dial, wanted) in now.iter_mut().zip(wanted.unwrap_or_default()) {
            *dial += (wanted.clamp(-HEAD, HEAD) - *dial).clamp(-step, step);
        }
        let looks = |wanted: [f64; 2]| (0..2).all(|n| (wanted[n] - now[n]).abs() < LOOKS_WITHIN);
        wanted.is_some_and(looks)
    }

    /// A rocket that comes straight to it it shoots down.
    fn fight_rocket(&mut self, id: Id, gunship: &mut Gunship) {
        let nose = self.nose_of(id);
        let yaw = yaw_of(&self.objects[&id].place).to_radians();
        let ahead = DVec3::new(yaw.cos(), yaw.sin(), 0.0);
        let near = self.acting.iter().filter_map(|other| {
            let object = self.objects.get(other)?;
            let way = object.place.translation - nose;
            let is_it =
                matches!(&object.kind, Kind::Rocket(own) if own.burns() && own.by == PLAYER);
            let is_before = way.angle_between(ahead).to_degrees() < HEAD;
            (is_it && is_before && way.length() < FEARS_WITHIN).then_some((*other, way))
        });
        let near = near.min_by(|a, b| a.1.length().total_cmp(&b.1.length()));
        let Some((rocket, way)) = near else {
            gunship.duel = None;
            return;
        };
        let known = gunship.duel.filter(|duel| duel.rocket == rocket);
        let mut duel = known.unwrap_or(Duel {
            rocket,
            since: self.now,
            tries: 0,
            way,
        });
        let turns = duel.way.angle_between(way).to_degrees() / TICK.as_secs_f64();
        duel.way = way;
        let every = SHOOTS_FOR / self.shots_of_burst();
        let next = duel.since + steps(TAKES_AIM + every * f64::from(duel.tries));
        let looks = self.turn_head(id, gunship, Some(nose + way));
        gunship.gun = Gun::Rests(self.now + 1);
        if duel.tries < TRIES && self.now >= next && looks {
            duel.tries += 1;
            self.utter(id, SHOOTS);
            self.fire(id, "OnFireCannon", "", rocket);
            if turns < SEES_TURN {
                self.with_kind(rocket, |game, kind| {
                    if let Kind::Rocket(own) = kind {
                        game.quench(rocket, own);
                    }
                });
            }
        }
        gunship.duel = Some(duel);
    }

    /// How many bullets are in a burst.
    fn shots_of_burst(&self) -> f64 {
        number(&self.arms.skill, "sk_gunship_burst_size").max(1.0)
    }

    fn shoot_from_nose(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        gunship: &mut Gunship,
        player: &Player,
    ) {
        if gunship.duel.is_some() {
            return;
        }
        let nose = self.nose_of(id);
        let prey = self
            .prey(id, enemy, player)
            .filter(|_| gunship.flight.has_gun);
        let prey = prey.filter(|prey| prey.distance(nose) < RANGE);
        let is_seen = enemy.senses.foe.is_some_and(|foe| foe.is_seen) || gunship.is_blind;
        let now = self.now;
        let goal = match gunship.gun {
            Gun::Aims(_, place) => Some(place),
            _ => prey,
        };
        let looks = self.turn_head(id, gunship, goal);
        match gunship.gun {
            Gun::Rests(end) => {
                if let Some(prey) = prey.filter(|_| now >= end && looks && is_seen) {
                    self.utter(id, BEGINS);
                    gunship.gun = Gun::Aims(now + steps(AIMS_FOR), prey);
                }
            }
            Gun::Aims(end, _) => {
                if now >= end {
                    gunship.gun = Gun::Shoots(now + 1);
                }
            }
            Gun::Shoots(since) => {
                let passed = seconds(now - since);
                let every = SHOOTS_FOR / self.shots_of_burst();
                if passed >= SHOOTS_FOR || prey.is_none() {
                    self.utter(id, ENDS);
                    let rest = self.between(RESTS);
                    gunship.gun = Gun::Rests(now + steps(rest));
                    return;
                }
                let Some(prey) = prey.filter(|_| (now - since).is_multiple_of(steps(every))) else {
                    return;
                };
                let left = (1.0 - passed / RUNS_FOR).max(0.0);
                let back = (nose - prey).with_z(0.0).normalize_or_zero();
                let below = DVec3::NEG_Z * player.body().height / 2.0;
                let goal = prey + (back * RUNS_FROM + below) * left;
                let is_player = enemy.senses.foe.is_none_or(|foe| foe.id == PLAYER);
                let name = if is_player {
                    "sk_npc_dmg_gunship_to_plr"
                } else {
                    "sk_npc_dmg_gunship"
                };
                let amount = number(&self.arms.skill, name);
                // Its head cannot turn farther than it does.
                let place = self.objects[&id].place;
                let own = place.inverse().transform_vector3(goal - nose);
                if own.y.atan2(own.x).to_degrees().abs() > HEAD {
                    return;
                }
                let way = self.scatter(goal - nose, SPREAD);
                self.fire(id, "OnFireCannon", "", id);
                self.fly_bullet(id, enemy, [nose, way], amount, player);
            }
        }
    }

    fn move_fins(&mut self, id: Id, gunship: &mut Gunship) {
        let time = TICK.as_secs_f64();
        let change = (gunship.flight.velocity - gunship.velocity) / time / FRAME.gains;
        gunship.velocity = gunship.flight.velocity;
        let own = self.objects[&id].place.inverse().transform_vector3(change);
        let share = time / FINS_LAG;
        let [_, _, dials @ ..] = &mut gunship.dials[1];
        // They stay behind: with positive numbers they lean back and to the left.
        for (dial, wanted) in dials.iter_mut().zip([own.x, -own.y, own.x, -own.y]) {
            *dial += (wanted.clamp(-1.0, 1.0) - *dial) * share;
        }
    }

    // Its wounds.

    /// Only a rocket that explodes near by hurts it, and each of them takes the same.
    pub(super) fn wound_gunship(
        &mut self,
        id: Id,
        gunship: &mut Gunship,
        enemy: &mut Enemy,
        blow: Blow,
    ) {
        let [min, max] = self.objects[&id]
            .mover
            .map_or([DVec3::ZERO; 2], |mover| self.world.bounds(mover));
        let is_near = blow
            .from
            .is_some_and(|from| from.distance(from.clamp(min, max)) < WOUND_REACH);
        if blow.kind & harm::ROCKET == 0 || !is_near || gunship.falls.is_some() {
            return;
        }
        if gunship.flight.is_indestructible {
            return;
        }
        gunship.wounds += 1;
        self.fire(id, "OnDamaged", "", blow.by);
        let Some(output) = WOUNDS.get(gunship.wounds as usize - 1) else {
            self.end_gunship(id, gunship, blow.by);
            return;
        };
        self.fire(id, output, "", blow.by);
        self.utter(id, CRIES);
        let from = blow.from.unwrap_or_default();
        let side = (self.objects[&id].place.inverse()).transform_point3(from).y;
        let movement = if side > 0.0 {
            "hit_leftside"
        } else {
            "hit_rightside"
        };
        self.show_anew(enemy, movement);
        gunship.flinches = self.now + self.length_of(id, movement, FLINCHES);
        gunship.slow = self.now + steps(SLOW_FOR);
        gunship.flight.velocity *= SLOWER;
    }

    fn end_gunship(&mut self, id: Id, gunship: &mut Gunship, by: Id) {
        if gunship.falls.is_some() {
            return;
        }
        let own = self.objects[&id].place.translation;
        let all = self.find(FALLS_TO);
        let places = all.iter().filter_map(|place| {
            let object = &self.objects[place];
            let is_on = matches!(object.kind, Kind::Hint(true));
            is_on.then_some(object.place.translation)
        });
        let nearest = places.min_by(|a, b| a.distance(own).total_cmp(&b.distance(own)));
        gunship.falls = Some((self.now, nearest));
        self.fire(id, "OnDeath", "", by);
        self.utter(id, DIES);
    }

    fn fall_gunship(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        gunship: &mut Gunship,
        (since, goal): (u64, Option<DVec3>),
        player: &Player,
    ) {
        let place = self.objects[&id].place;
        let Some(goal) = goal else {
            self.fall_down(id, enemy, &mut gunship.flight, (&FALL, since), player);
            return;
        };
        let way = goal - place.translation;
        gunship.flight.velocity = way.normalize_or_zero() * FRAME.speed;
        let mut there = place;
        there.translation += gunship.flight.velocity * TICK.as_secs_f64();
        if way.length() < FALLS_WITHIN || !self.shift_past(id, there, player) {
            self.crash_down(id, &FALL, player);
        }
    }

    /// Where it burns, for the pictures.
    pub(super) fn exhausts_of(&self, id: Id, gunship: &Gunship) -> Vec<Source<'static>> {
        let exhausts = ["exhaustl", "exhaustr"].into_iter();
        if let Some((since, _)) = gunship.falls {
            return self.fires_at(id, exhausts.take(1), (particles::ENGINE, since));
        }
        if gunship.wounds < BURNS_FROM {
            return Vec::new();
        }
        self.fires_at(id, exhausts, (particles::THING, self.now))
    }
}
