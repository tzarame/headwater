//! The fast zombie: it runs, leaps at somebody, strikes with both claws in turn, and gets over gaps and up
//! walls. `docs/behaviour/enemies.md`, 12.3.

use glam::DVec3;
use headwater_formats::graph::Means;
use headwater_movement::{Controls, PLACEHOLDERS, Player, TICK};
use headwater_world::keep;

use super::numbers::*;
use super::{Enemy, Mind, Way, box_of_body, do_touch};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::decisions::STEP_OF_PEOPLE;
use crate::jolts::Swipe;
use crate::object::{Id, Kind, PLAYER};
use crate::people::{standing, yaw_of};
use crate::signals::steps;
use crate::ways::{HIGHEST_LEAP, Pass};

const CRIES: [&str; 2] = ["NPC_FastZombie.AlertNear", "NPC_FastZombie.AlertFar"];
const SCREAMS: &str = "NPC_FastZombie.Scream";
const LEAPS: &str = "NPC_FastZombie.LeapAttack";
const STRIKES: &str = "NPC_FastZombie.Attack";
const HITS: &str = "NPC_FastZombie.AttackHit";
const MISSES: &str = "NPC_FastZombie.AttackMiss";
const ROARS_OUT: &str = "NPC_FastZombie.Frenzy";
const STEPS: [(&str, &str); 2] = [
    ("ae_fastzombie_gallop_left", "NPC_FastZombie.GallopLeft"),
    ("ae_fastzombie_gallop_right", "NPC_FastZombie.GallopRight"),
];
pub const SOUNDS: [&str; 10] = [
    CRIES[0], CRIES[1], SCREAMS, LEAPS, STRIKES, HITS, MISSES, ROARS_OUT, STEPS[0].1, STEPS[1].1,
];

const RUN: &str = "run";
const LEAP: &str = "leap";
const FLIES: &str = "leapstrike";
const LANDS_WITH: [&str; 2] = ["landleft", "landright"];
const CLAWS: &str = "melee";
const SLASH: &str = "br2_attack";
const ROAR: &str = "br2_roar";
const MOUNT: &str = "climbmount";
const CLIMB: &str = "climbloop";
const DISMOUNT: &str = "climbdismount";
const STANDS_BURNING: &str = "idle_onfire";
const STANDS: &str = "idle_angry";

const LEAP_EVENT: &str = "ae_fastzombie_leap";
const CLAW_EVENTS: [&str; 2] = ["ae_zombie_attack_right", "ae_zombie_attack_left"];

pub struct Runner {
    state: State,
    /// Whom it has seen last.
    knows: Option<Id>,
    /// It is about to roar.
    is_angry: bool,
    /// The step from which on it can leap again.
    leaps: u64,
    /// How many rounds it has struck with its claws, and in which step this one ends.
    rounds: u32,
    round_ends: u64,
    /// A heavy blow has just met it.
    is_struck: bool,
    /// The next wall or gap on its way, until this step, and from which one on it can look for another.
    pass: Option<(Pass, u64)>,
    seeks: u64,
    /// Whom the map has set it on.
    prey: Option<Id>,
    /// Gaps that it cannot get over: from there to there.
    shut: Vec<[DVec3; 2]>,
}
keep!(struct Runner {
    state, knows, is_angry, leaps, rounds, round_ends, is_struck, pass, seeks, prey, shut,
});

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Runs,
    /// Until this step it stands and roars, slides on after a leap, or gets up.
    Waits(u64),
    /// It is about to leave the floor.
    Crouches,
    /// Whether it strikes whom it meets there.
    Flies(bool),
    /// It lost its leap to a blow.
    Falls,
    Strikes,
    /// Up a wall.
    Climbs {
        climb: Climb,
        foot: DVec3,
        /// How high the wall ends.
        top: f64,
    },
}
keep!(enum State {
    Runs, Waits(end), Crouches, Flies(strikes), Falls, Strikes, Climbs { climb, foot, top },
});

#[derive(Clone, Copy, Debug, PartialEq)]
enum Climb {
    /// Until this step.
    Mounts(u64),
    Goes,
    Dismounts(u64),
}
keep!(
    enum Climb {
        Mounts(end),
        Goes,
        Dismounts(end),
    }
);

fn time_of(way: DVec3) -> f64 {
    (way.length() / LEAP_SPEED).max(JUMP_TIME[0])
}

/// How fast whoever flies that far in this time leaves the floor.
fn speed_for(way: DVec3, time: f64) -> DVec3 {
    way / time + DVec3::Z * PLACEHOLDERS.gravity * time / 2.0
}

impl Runner {
    /// The map waits for its end: on `d1_town_02a` Grigori leads on when three of them are dead. So it
    /// does not only stand there after it has lost somebody.
    pub fn set_on(&mut self, prey: Id) {
        self.prey = Some(prey);
    }

    pub fn new() -> Self {
        Self {
            state: State::Runs,
            knows: None,
            is_angry: false,
            leaps: 0,
            rounds: 0,
            round_ends: 0,
            is_struck: false,
            pass: None,
            prey: None,
            shut: Vec::new(),
            seeks: 0,
        }
    }

    pub fn strike(&mut self, blow: Blow) {
        self.is_struck |= blow.amount >= LEAP_BREAKS;
    }

    /// Whether it holds on to a wall, which is no obstacle then.
    pub fn climbs(&self) -> bool {
        matches!(self.state, State::Climbs { .. })
    }
}

impl Game {
    pub(super) fn sprint(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        runner: &mut Runner,
        player: &mut Player,
    ) {
        self.sound_events(id, &STEPS);
        let place = self.objects[&id].place;
        let feet = place.translation;
        let falls = (PLACEHOLDERS.gravity, None);
        if std::mem::take(&mut runner.is_struck)
            && matches!(
                runner.state,
                State::Crouches | State::Flies(_) | State::Climbs { .. }
            )
        {
            self.halt(id);
            self.show_anew(enemy, "");
            let drops = (PLACEHOLDERS.gravity, Some(DVec3::ZERO));
            self.drift(id, enemy, drops, yaw_of(&place), player);
            runner.state = State::Falls;
            return;
        }
        let is_burning = self.burning.contains_key(&id);
        enemy.calm = if is_burning { STANDS_BURNING } else { STANDS };
        let target = self.target(enemy, player);
        let foe = enemy.senses.foe;
        let seen = target.filter(|_| foe.is_some_and(|foe| foe.is_seen));
        match runner.state {
            State::Waits(end) => {
                let down = DVec3::NEG_Z * (STEP_OF_PEOPLE + 1.0);
                let body = enemy.breed.body;
                let below = self.without(id, |game| game.world.sweep(body, feet + DVec3::Z, down));
                if below.is_none() {
                    // It has slid over an edge.
                    self.drift(id, enemy, falls, yaw_of(&place), player);
                    runner.state = State::Falls;
                } else if self.now >= end {
                    runner.state = State::Runs;
                }
            }
            State::Falls => {
                let way = self.drift(id, enemy, falls, yaw_of(&place), player);
                if way == Way::Player {
                    self.slides_off(id, enemy, way, player);
                } else if enemy.flyer.as_ref().is_some_and(Player::is_on_floor) {
                    runner.state = State::Waits(self.now + steps(LEAP_FALLS_FOR));
                }
            }
            State::Crouches => {
                if self.happens(id, enemy, &[LEAP_EVENT], LEAPS_AT) {
                    let to = match foe.map(|foe| foe.id) {
                        Some(foe) if foe == PLAYER || self.is_living_enemy(foe) => {
                            let [min, max] = self.box_around(foe, player);
                            min.lerp(max, 0.5).with_z(min.z + (max.z - min.z) * CHEST)
                        }
                        _ => place.transform_point3(DVec3::X * LEAP_RANGE[0]),
                    };
                    // Its own chest is what meets there.
                    let from = feet + DVec3::Z * enemy.breed.body.height * CHEST;
                    self.utter(id, LEAPS);
                    self.leap_to(id, enemy, to - from, time_of(to - from), player);
                    runner.state = State::Flies(true);
                }
            }
            State::Flies(strikes) => {
                let way = self.drift(id, enemy, falls, yaw_of(&place), player);
                let own = self.objects[&id].place.translation;
                let own = box_of_body(enemy.breed.body, own);
                let foe = foe.map(|foe| foe.id).filter(|_| strikes);
                let foe = foe.filter(|foe| *foe == PLAYER || self.is_living_enemy(*foe));
                let met = foe.filter(|foe| {
                    way == Way::Player && *foe == PLAYER
                        || do_touch(own, self.box_around(*foe, player), BITE_REACH)
                });
                if let Some(met) = met {
                    self.crash_into(id, met, feet, player);
                    runner.state = State::Flies(false);
                }
                if enemy.flyer.as_ref().is_some_and(Player::is_on_floor) {
                    if strikes || met.is_some() {
                        let side = (self.random() * 2.0) as usize;
                        self.show_anew(enemy, LANDS_WITH[side]);
                        let time = self.length_of(id, enemy.shows, LANDS);
                        runner.state = State::Waits(self.now + time);
                    } else {
                        runner.state = State::Runs;
                    }
                } else if way == Way::Player {
                    self.slides_off(id, enemy, way, player);
                }
            }
            State::Climbs { .. } => self.climb(id, enemy, runner),
            State::Strikes => self.strike_on(id, enemy, runner, seen, player),
            State::Runs => self.run_on(id, enemy, runner, (target, seen), player),
        }
    }

    fn run_on(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        runner: &mut Runner,
        (target, seen): (Option<DVec3>, Option<DVec3>),
        player: &mut Player,
    ) {
        let feet = self.objects[&id].place.translation;
        let foe = enemy.senses.foe.map(|foe| foe.id);
        if let Some(to) = seen {
            let far = to.distance(feet);
            if runner.knows != foe {
                runner.knows = foe;
                self.utter(id, CRIES[usize::from(far > CRIES_FAR)]);
                runner.is_angry |= self.random() < ROARS;
            }
            if std::mem::take(&mut runner.is_angry) {
                self.halt(id);
                self.show_anew(enemy, ROAR);
                self.utter(id, ROARS_OUT);
                runner.state = State::Waits(self.now + self.length_of(id, ROAR, ROARS_FOR));
                return;
            }
            if self.is_in_reach(enemy, to - feet) {
                self.halt(id);
                (runner.state, runner.rounds) = (State::Strikes, 0);
                runner.round_ends = self.now;
                return;
            }
            let [least, most] = LEAP_RANGE;
            if (least..most).contains(&far) && self.now >= runner.leaps {
                self.halt(id);
                if self.bearing(id, to).abs() > LEAP_ANGLE {
                    self.face(id, to, player);
                    return;
                }
                runner.leaps = self.now + steps(LEAP_EVERY);
                self.utter(id, SCREAMS);
                self.show_anew(enemy, LEAP);
                runner.state = State::Crouches;
                return;
            }
        }
        if target.is_none() {
            runner.knows = None;
            if let Some(prey) = runner.prey.filter(|_| enemy.senses.lead.is_none()) {
                self.find_again(id, enemy, prey, player);
            }
        }
        if let Some((pass, until)) = runner.pass {
            if self.now < until && self.get_over(id, enemy, runner, pass, player) {
                return;
            }
            runner.pass = None;
        }
        self.approach(id, enemy, RUN, player);
        // Where nobody else gets on, there may be a wall or a gap. Also on the way to where the foe was.
        let lead = enemy.senses.lead.filter(|lead| lead.is_walked(self.now));
        if let Some(to) = target.or(lead.map(|lead| lead.place))
            && self.own_goal(id).is_none()
            && self.now >= runner.seeks
            && self.searched != self.now
        {
            self.searched = self.now;
            runner.seeks = self.now + steps(SEEKS_IN_VAIN);
            let pass = self.way_over_walls(id, feet, to, &runner.shut);
            runner.pass = pass.map(|pass| (pass, self.now + steps(NO_WAY_TO_POINT)));
            enemy.seeks = self.now;
        }
    }

    fn is_in_reach(&self, enemy: &Enemy, way: DVec3) -> bool {
        way.truncate().length() < CLAWS_REACH && way.z.abs() < enemy.breed.body.height
    }

    /// Both claws in turn as long as somebody is near, and now and then a larger blow.
    fn strike_on(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        runner: &mut Runner,
        seen: Option<DVec3>,
        player: &mut Player,
    ) {
        let feet = self.objects[&id].place.translation;
        let near = seen.filter(|to| self.is_in_reach(enemy, *to - feet));
        let slashes = enemy.shows == SLASH;
        if self.now >= runner.round_ends {
            if near.is_none() {
                runner.state = State::Runs;
                return;
            }
            runner.rounds += 1;
            let (own, usual) = if runner.rounds.is_multiple_of(SLASH_EVERY) {
                (SLASH, SLASHES_FOR)
            } else {
                (CLAWS, CLAWS_FOR)
            };
            self.utter(id, STRIKES);
            self.show_anew(enemy, own);
            runner.round_ends = self.now + self.length_of(id, own, usual);
            return;
        }
        if let Some(to) = near {
            self.face(id, to, player);
        }
        let (usual, amount) = if slashes {
            (SLASHES_AT, SLASH_HARM)
        } else {
            (CLAWS_AT, CLAW_HARM)
        };
        for (n, event) in CLAW_EVENTS.into_iter().enumerate() {
            // Without a movement that tells it there is one blow in each round.
            let usual = if n == 0 { usual } else { f64::MAX };
            if !self.happens(id, enemy, &[event], usual) {
                continue;
            }
            let swipe = match n {
                _ if slashes => Swipe::Down,
                0 => Swipe::Right,
                _ => Swipe::Left,
            };
            let is_hit = self.claw(id, enemy, player, (amount, CLAWS_REACH), swipe);
            self.utter(id, if is_hit { HITS } else { MISSES });
        }
    }

    /// It meets somebody in the air.
    fn crash_into(&mut self, id: Id, whom: Id, from: DVec3, player: &mut Player) {
        let blow = Blow {
            amount: LEAP_HARM,
            kind: harm::CLAWS,
            from: Some(from),
            at: None,
            by: id,
        };
        self.hurt(whom, blow);
        self.utter(id, HITS);
        if whom == PLAYER && !player.is_flying() {
            let away = (player.feet() - from).with_z(0.0).normalize_or_zero();
            player.set_speed(player.velocity() + away * LEAP_SHOVES);
        }
    }

    /// How long a leap over a gap has to take: not longer than usual, unless there is a fence. `None` if
    /// something is in the way of all of them.
    fn time_over(&mut self, id: Id, enemy: &mut Enemy, way: DVec3) -> Option<f64> {
        let feet = self.objects[&id].place.translation;
        let usual = time_of(way);
        let times = (0..).map(|more| usual + 0.1 * f64::from(more));
        let mut times = times.take_while(|time| {
            let speed = speed_for(way, *time).z;
            *time == usual || speed * speed / (2.0 * PLACEHOLDERS.gravity) < HIGHEST_LEAP
        });
        self.without_pushed(id, |game| {
            game.without_people(|game| {
                times.find(|time| {
                    let Some(mut flyer) = game.flyer(enemy, feet, PLACEHOLDERS.gravity) else {
                        return false;
                    };
                    flyer.teleport(flyer.feet(), speed_for(way, *time), &game.world);
                    for _ in 0..steps(2.0 * time) {
                        flyer.tick(&Controls::default(), &game.world);
                        if flyer.is_on_floor() {
                            break;
                        }
                    }
                    flyer.feet().distance(feet + way) < THERE
                })
            })
        })
    }

    /// Leaves the floor so that it gets that far in this time.
    fn leap_to(&mut self, id: Id, enemy: &mut Enemy, way: DVec3, time: f64, player: &Player) {
        self.show_anew(enemy, FLIES);
        let yaw = if way.truncate().length() > 1.0 {
            way.y.atan2(way.x).to_degrees()
        } else {
            yaw_of(&self.objects[&id].place)
        };
        let leaps = (PLACEHOLDERS.gravity, Some(speed_for(way, time)));
        self.drift(id, enemy, leaps, yaw, player);
    }

    /// Goes to a wall or a gap and gets over it. `false` if it cannot.
    fn get_over(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        runner: &mut Runner,
        pass: Pass,
        player: &mut Player,
    ) -> bool {
        let feet = self.objects[&id].place.translation;
        let way = pass.from - feet;
        let is_near = way.truncate().length() < THERE && way.z.abs() < STEP_OF_PEOPLE;
        let is_going = self.own_goal(id).is_some();
        if !(is_near && !is_going) {
            // It may just have arrived: then there is no way any more, and it is near.
            return self.go(id, enemy, pass.from, RUN, player) || is_near;
        }
        runner.pass = None;
        self.halt(id);
        let up = pass.to.z - pass.from.z;
        match pass.means {
            // There is nothing that leads farther. It waits below somebody.
            Means::Walk => {
                self.keep_showing(enemy, enemy.calm);
                runner.pass = Some((pass, self.now + 1));
            }
            Means::Climb if up > DISMOUNTS_BY[1] => {
                self.shift(id, standing(pass.wall, pass.from));
                let mounts = up > MOUNTS_BY + DISMOUNTS_BY[1];
                let climb = if mounts {
                    self.show_anew(enemy, MOUNT);
                    Climb::Mounts(self.now + self.length_of(id, MOUNT, MOUNTS))
                } else {
                    self.show_anew(enemy, CLIMB);
                    Climb::Goes
                };
                runner.state = State::Climbs {
                    climb,
                    foot: pass.from,
                    top: pass.to.z,
                };
            }
            Means::Climb | Means::Leap => {
                let way = pass.to - feet;
                let Some(time) = self.time_over(id, enemy, way) else {
                    // Next time it takes another way.
                    runner.shut.push([pass.from, pass.to]);
                    runner.seeks = self.now;
                    return true;
                };
                self.leap_to(id, enemy, way, time, player);
                runner.state = State::Flies(false);
            }
        }
        true
    }

    /// One step up a wall. The movements themselves carry it: see `follow_movements`.
    fn climb(&mut self, id: Id, enemy: &mut Enemy, runner: &mut Runner) {
        let State::Climbs { climb, foot, top } = runner.state else {
            return;
        };
        let place = self.objects[&id].place;
        let yaw = yaw_of(&place);
        let at = |height: f64| standing(yaw, foot.with_z(height));
        let height = place.translation.z;
        let next = match climb {
            Climb::Mounts(end) if self.now < end => return,
            Climb::Mounts(_) => {
                self.shift(id, at(foot.z + MOUNTS_BY));
                self.show_anew(enemy, CLIMB);
                Climb::Goes
            }
            Climb::Goes if height + DISMOUNTS_BY[1] < top => {
                if self.pace(id, CLIMB).is_none_or(|pace| pace.path.is_empty()) {
                    // The file does not carry it. A round of 0.47 seconds leads 45 units up (12.3).
                    let step = 45.0 / 0.47 * TICK.as_secs_f64();
                    self.shift(id, at(height + step));
                }
                return;
            }
            Climb::Goes => {
                self.shift(id, at(top - DISMOUNTS_BY[1]));
                self.show_anew(enemy, DISMOUNT);
                Climb::Dismounts(self.now + self.length_of(id, DISMOUNT, DISMOUNTS))
            }
            Climb::Dismounts(end) if self.now < end => return,
            Climb::Dismounts(_) => {
                let ahead = place.transform_vector3(DVec3::X) * DISMOUNTS_BY[0];
                let there = foot.with_z(top) + ahead;
                let there = self.floor_at(there).unwrap_or(there);
                self.shift(id, standing(yaw, there));
                enemy.flyer = None;
                runner.state = State::Runs;
                return;
            }
        };
        runner.state = State::Climbs {
            climb: next,
            foot,
            top,
        };
    }

    /// The others who are near to one of them that dies get angry.
    pub(super) fn anger_the_fast(&mut self, id: Id) {
        let place = self.objects[&id].place.translation;
        for other in self.people.clone() {
            if other == id || self.objects[&other].place.translation.distance(place) > CRIES_FAR {
                continue;
            }
            let roars = self.random() < ROARS;
            self.with_kind(other, |_, kind| {
                if let Kind::Enemy(enemy) = kind
                    && let Mind::Fast(runner) = &mut enemy.mind
                {
                    runner.is_angry |= roars;
                }
            });
        }
    }
}
