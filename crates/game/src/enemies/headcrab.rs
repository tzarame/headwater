//! Headcrabs: they run to somebody and jump at the face. `docs/behaviour/enemies.md`, section 5, and 12.4
//! for the fast one, which hardly rests, and the black one, which creeps, warns, poisons and hides.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{PLACEHOLDERS, Player};
use headwater_world::enemies::CRAWLS;
use headwater_world::keep;

use super::numbers::*;
use super::{Enemy, Way, box_of_body, do_touch};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::decisions::{PULSE_LIFTS, PULSE_THROWS, STEP_OF_PEOPLE};
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::people::yaw_of;
use crate::signals::steps;

const COMES: &str = "NPC_HeadCrab.BurrowOut";
const DIGS_IN: &str = "NPC_HeadCrab.BurrowIn";
const THREATENS: &str = "NPC_BlackHeadcrab.Threat";
const TELEGRAPHS: &str = "NPC_BlackHeadcrab.Telegraph";
const SCURRIES: &str = "NPC_BlackHeadcrab.Footstep";
pub const SOUNDS: [&str; 4] = [CLASSIC.jumps, CLASSIC.bites, COMES, DIGS_IN];
pub const FAST_SOUNDS: [&str; 2] = [FAST.jumps, FAST.bites];
pub const BLACK_SOUNDS: [&str; 5] = [BLACK.jumps, BLACK.bites, THREATENS, TELEGRAPHS, SCURRIES];

const JUMP_EVENT: &str = "ae_headcrab_jumpattack";
const TELEGRAPH_EVENT: &str = "ae_headcrab_jump_telegraph";
const THREAT_EVENT: &str = "ae_poisonheadcrab_threat_sound";
const STEP_EVENT: &str = "ae_poisonheadcrab_footstep";
const SCURRY: &str = "scurry";
const HOPS: [&str; 2] = ["hopleft", "hopright"];

/// So fast it leaves the rim of a canister, for its movements end there and no way leads down.
const HOPS_OFF: f64 = 100.0;

/// What is different for each kind of them.
struct Manner {
    /// Sounds of the jump and of the bite.
    jumps: &'static str,
    bites: &'static str,
    /// The movement of the jump, and when it leaves the floor if that does not tell it.
    jump: &'static str,
    jumps_at: f64,
    is_fast: bool,
    is_black: bool,
    /// How it comes out of a canister: to the left, straight ahead and to the right.
    crawls: [&'static str; 3],
}

const CLASSIC: Manner = Manner {
    jumps: "NPC_HeadCrab.Attack",
    bites: "NPC_HeadCrab.Bite",
    jump: "jumpattack_broadcast",
    jumps_at: JUMPS_AT,
    is_fast: false,
    is_black: false,
    crawls: CRAWLS[0],
};
const FAST: Manner = Manner {
    jumps: "NPC_FastHeadcrab.Attack",
    bites: "NPC_FastHeadcrab.Bite",
    jump: "attack",
    jumps_at: 0.0,
    is_fast: true,
    is_black: false,
    crawls: CRAWLS[1],
};
const BLACK: Manner = Manner {
    jumps: "NPC_BlackHeadcrab.Attack",
    bites: "NPC_BlackHeadcrab.Bite",
    jump: "tele_attack_a",
    jumps_at: BLACK_JUMPS_AT,
    is_fast: false,
    is_black: true,
    crawls: CRAWLS[2],
};

/// `hinttype` of an `info_node_hint` where headcrabs dig themselves in.
const HOLE: i64 = 450;

#[derive(Clone, Copy)]
enum Breed {
    Classic,
    Fast,
    Black,
}
keep!(
    enum Breed {
        Classic,
        Fast,
        Black,
    }
);

impl Breed {
    fn manner(self) -> &'static Manner {
        match self {
            Self::Classic => &CLASSIC,
            Self::Fast => &FAST,
            Self::Black => &BLACK,
        }
    }
}

pub struct Crab {
    breed: Breed,
    state: State,
    /// It has had a foe since it was in the ground.
    has_fought: bool,
    /// Where it wants to dig itself in.
    hole: Option<DVec3>,
    /// Something has sent it on its way so fast, and whether it bites whom it meets there.
    tossed: Option<(DVec3, bool)>,
    /// A blow has just met it.
    is_hurt: bool,
    /// It has shown somebody that it is dangerous.
    has_warned: bool,
    /// Where it hides after a bite.
    refuge: Option<DVec3>,
    /// The canister that has brought it, which is not in its way before it is on the ground.
    shell: Option<Id>,
}
keep!(struct Crab { breed, state, has_fought, hole, tossed, is_hurt, has_warned, refuge, shell });

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// In the ground.
    Buried,
    /// It comes out until this step, or digs itself in.
    Comes(u64),
    Digs(u64),
    /// It comes out of a canister with one of its movements: from there, since this step.
    Crawls(u32, DAffine3, u64),
    /// It has come into the map somewhere above the floor.
    Falls,
    Runs,
    /// It is about to leave the floor.
    Crouches,
    /// Whether it has bitten already.
    Flies(bool),
    /// It only turns until this step.
    Rests(u64),
    /// It is in the air on its way to another place beside somebody.
    Hops,
    /// It rears up, or runs away and hides, until this step.
    Threatens(u64),
    Scurries(u64),
    /// It dies in this step.
    Drowns(u64),
}
keep!(
    enum State {
        Buried,
        Comes(end),
        Digs(end),
        Crawls(way, from, since),
        Falls,
        Runs,
        Crouches,
        Flies(has_bitten),
        Rests(end),
        Hops,
        Threatens(end),
        Scurries(end),
        Drowns(end),
    }
);

impl Crab {
    pub fn new(class: &str, entity: &Entity) -> Self {
        Self {
            breed: match class {
                "npc_headcrab_fast" => Breed::Fast,
                "npc_headcrab_black" | "npc_headcrab_poison" => Breed::Black,
                _ => Breed::Classic,
            },
            state: if entity.is_on("startburrowed") {
                State::Buried
            } else {
                State::Falls
            },
            has_fought: false,
            hole: None,
            tossed: None,
            is_hurt: false,
            has_warned: false,
            refuge: None,
            shell: None,
        }
    }

    /// It comes into the map flying, and bites whom it meets.
    pub fn fly(&mut self, velocity: DVec3) {
        self.tossed = Some((velocity, true));
        self.has_warned = true;
    }

    /// The same, but it only wants to get away from there.
    pub fn leap_off(&mut self, velocity: DVec3) {
        self.tossed = Some((velocity, false));
    }

    /// It comes out of this canister, as the so-many-th one. Returns the movement.
    pub fn crawl_out(&mut self, shell: Id, number: u32, from: DAffine3, now: u64) -> &'static str {
        let way = number % 3;
        self.shell = Some(shell);
        self.state = State::Crawls(way, from, now);
        self.breed.manner().crawls[way as usize]
    }

    pub fn is_buried(&self) -> bool {
        matches!(self.state, State::Buried)
    }

    pub fn is_struck(&mut self, place: DVec3, blow: Blow) {
        let is_out = !matches!(
            self.state,
            State::Buried | State::Comes(_) | State::Digs(_) | State::Crawls(..) | State::Drowns(_)
        );
        self.is_hurt = true;
        if blow.kind & harm::PULSE != 0 && is_out {
            let way = blow.from.map(|from| (place - from).with_z(0.0));
            let way = way.unwrap_or_default().normalize_or_zero();
            self.leap_off(way * PULSE_THROWS[0] + DVec3::Z * PULSE_LIFTS);
        }
    }
}

impl Game {
    pub(super) fn creep(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        crab: &mut Crab,
        player: &mut Player,
    ) {
        let place = self.objects[&id].place;
        let feet = place.translation;
        let foe = enemy.senses.foe;
        let target = self.target(enemy, player);
        let falls = (PLACEHOLDERS.gravity, None);
        if !matches!(crab.state, State::Buried | State::Drowns(_))
            && self.is_wet(feet + DVec3::Z * enemy.breed.body.height)
        {
            self.halt(id);
            self.show_anew(enemy, "drown");
            let time = self.length_of(id, enemy.shows, DROWNS_AFTER);
            crab.state = State::Drowns(self.now + time);
        }
        let manner = crab.breed.manner();
        if let Some((velocity, bites)) = crab.tossed.take() {
            self.halt(id);
            self.show_anew(enemy, manner.jump);
            let flies = (PLACEHOLDERS.gravity, Some(velocity));
            self.drift(id, enemy, flies, yaw_of(&place), player);
            crab.state = State::Flies(!bites);
            return;
        }
        let is_on_floor = matches!(
            crab.state,
            State::Runs | State::Crouches | State::Rests(_) | State::Threatens(_)
        );
        if std::mem::take(&mut crab.is_hurt) && manner.is_black && is_on_floor {
            self.scurry(id, crab, player);
        }
        match crab.state {
            State::Buried => {
                self.set_hidden(id, true);
                // It has heard somebody.
                if enemy.senses.lead.is_some() {
                    self.set_hidden(id, false);
                    self.utter(id, COMES);
                    self.show_anew(enemy, "burrowout");
                    let time = self.length_of(id, enemy.shows, COMES_OUT);
                    crab.state = State::Comes(self.now + time);
                }
            }
            State::Comes(end) => {
                if self.now >= end {
                    crab.state = State::Runs;
                }
            }
            State::Digs(end) => {
                if self.now >= end {
                    crab.state = State::Buried;
                    (crab.has_fought, crab.hole) = (false, None);
                    (enemy.senses.foe, enemy.senses.lead) = (None, None);
                }
            }
            State::Crawls(way, from, since) => {
                let movement = manner.crawls[way as usize];
                if let Some(ahead) = self.crawl_on(id, movement, from, since) {
                    let hops = (PLACEHOLDERS.gravity, Some(ahead * HOPS_OFF));
                    self.fall_past(id, enemy, crab.shell, hops, player);
                    crab.state = State::Falls;
                }
            }
            State::Falls => {
                let way = self.fall_past(id, enemy, crab.shell, falls, player);
                if way == Way::Player {
                    self.slides_off(id, enemy, way, player);
                } else if has_landed(enemy) {
                    (crab.state, crab.shell) = (State::Runs, None);
                }
            }
            State::Runs => {
                let is_done = target.is_none() && crab.has_fought;
                crab.has_fought |= target.is_some();
                if target.is_some() {
                    crab.hole = None;
                }
                if manner.is_black && target.is_none() {
                    // It sits and waits for somebody to come.
                    crab.has_warned = false;
                    self.halt(id);
                    self.keep_showing(enemy, "");
                    return;
                }
                if let Some(to) = target.filter(|_| foe.is_some_and(|foe| foe.is_seen)) {
                    if manner.is_black && !crab.has_warned {
                        crab.has_warned = true;
                        self.halt(id);
                        self.show_anew(enemy, "threatdisplay");
                        let time = self.length_of(id, enemy.shows, THREATENS_FOR);
                        crab.state = State::Threatens(self.now + time);
                        return;
                    }
                    if to.distance(feet) < JUMP_RANGE {
                        self.halt(id);
                        if self.bearing(id, to).abs() < JUMP_ANGLE {
                            if !manner.is_black {
                                self.utter(id, manner.jumps);
                            }
                            self.show_anew(enemy, manner.jump);
                            crab.state = State::Crouches;
                        } else {
                            self.face(id, to, player);
                        }
                        return;
                    }
                }
                if crab.hole.is_some_and(|hole| hole.distance(feet) < THERE) {
                    self.halt(id);
                    self.utter(id, DIGS_IN);
                    self.show_anew(enemy, "burrowin");
                    let time = self.length_of(id, enemy.shows, DIGS);
                    crab.state = State::Digs(self.now + time);
                    return;
                } else if is_done
                    && enemy.senses.lead.is_none()
                    && (self.now + u64::from(id)).is_multiple_of(steps(LOOKS_EVERY))
                {
                    // It has looked where it lost somebody.
                    crab.hole = self.hole_near(feet);
                    if let Some(hole) = crab.hole {
                        enemy.senses.follow(hole, self.now);
                    }
                }
                if manner.is_black
                    && let Some(to) = target
                    && let Some(aside) = self.beside(id, to)
                    && self.go(id, enemy, aside, "run1", player)
                {
                    return;
                }
                self.approach(id, enemy, "run1", player);
            }
            State::Threatens(end) => {
                if self.happens(id, enemy, &[THREAT_EVENT], THREATENS_AT) {
                    self.utter(id, THREATENS);
                }
                if let Some(to) = target {
                    self.face(id, to, player);
                }
                if self.now >= end {
                    crab.state = State::Runs;
                }
            }
            State::Crouches => {
                if manner.is_black && self.happens(id, enemy, &[TELEGRAPH_EVENT], TELEGRAPHS_AT) {
                    self.utter(id, TELEGRAPHS);
                }
                if self.happens(id, enemy, &[JUMP_EVENT], manner.jumps_at) {
                    if manner.is_black {
                        self.utter(id, manner.jumps);
                    }
                    let velocity = self.leap(id, foe.map(|foe| foe.id), player);
                    let leaps = (PLACEHOLDERS.gravity, Some(velocity));
                    self.drift(id, enemy, leaps, yaw_of(&place), player);
                    crab.state = State::Flies(false);
                }
            }
            State::Flies(has_bitten) => {
                let way = self.drift(id, enemy, falls, yaw_of(&place), player);
                let own = self.objects[&id].place.translation;
                let own = box_of_body(enemy.breed.body, own);
                let foe = foe.map(|foe| foe.id).filter(|_| !has_bitten);
                let foe = foe.filter(|foe| *foe == PLAYER || self.is_living_enemy(*foe));
                let bitten = foe.filter(|foe| {
                    let around = self.box_around(*foe, player);
                    do_touch(own, around, BITE_REACH)
                });
                let mut met = (way == Way::Player).then(|| player.feet());
                if let Some(foe) = bitten {
                    met = Some(self.feet_of(foe, player));
                    if manner.is_black {
                        self.poison(foe, id, feet);
                    } else {
                        let amount = crate::kit::number(&self.arms.skill, "sk_headcrab_melee_dmg");
                        let blow = Blow {
                            amount,
                            kind: harm::CLAWS,
                            from: Some(feet),
                            at: None,
                            by: id,
                        };
                        self.hurt(foe, blow);
                    }
                    self.utter(id, manner.bites);
                    crab.state = State::Flies(true);
                }
                if let Some(met) = met {
                    let [back, up] = BOUNCES;
                    let away = (feet - met).with_z(0.0).normalize_or_zero();
                    let bounces = (PLACEHOLDERS.gravity, Some(away * back + DVec3::Z * up));
                    self.drift(id, enemy, bounces, yaw_of(&place), player);
                } else if has_landed(enemy) && manner.is_black {
                    self.scurry(id, crab, player);
                } else if has_landed(enemy) && manner.is_fast && target.is_some() {
                    let side = (self.random() * 2.0) as usize;
                    self.show_anew(enemy, HOPS[side]);
                    let aside = DVec3::Y * [HOPS_ASIDE, -HOPS_ASIDE][side];
                    let up = DVec3::Z * PLACEHOLDERS.gravity * HOPS_FOR / 2.0;
                    let way = self.objects[&id].place.transform_vector3(aside) + up;
                    let hops = (PLACEHOLDERS.gravity, Some(way));
                    self.drift(id, enemy, hops, yaw_of(&place), player);
                    crab.state = State::Hops;
                } else if has_landed(enemy) {
                    crab.state = self.rests(id, enemy, manner);
                }
            }
            State::Hops => {
                let way = self.drift(id, enemy, falls, yaw_of(&place), player);
                if way == Way::Player {
                    self.slides_off(id, enemy, way, player);
                } else if has_landed(enemy) {
                    crab.state = self.rests(id, enemy, manner);
                }
            }
            State::Scurries(end) => {
                if self.happens(id, enemy, &[STEP_EVENT], f64::MAX) {
                    self.utter(id, SCURRIES);
                }
                let goes = crab
                    .refuge
                    .filter(|refuge| refuge.distance(feet) > THERE)
                    .is_some_and(|refuge| self.go(id, enemy, refuge, SCURRY, player));
                if !goes {
                    self.halt(id);
                    self.keep_showing(enemy, "");
                }
                if self.now >= end {
                    crab.state = State::Runs;
                }
            }
            State::Rests(end) => {
                if let Some(to) = target {
                    self.face(id, to, player);
                }
                if self.now >= end {
                    crab.state = State::Runs;
                }
            }
            State::Drowns(end) => {
                if self.now >= end {
                    self.drown(id, enemy);
                }
            }
        }
    }

    fn rests(&mut self, id: Id, enemy: &mut Enemy, manner: &Manner) -> State {
        let time = if manner.is_fast {
            self.show_anew(enemy, "");
            steps(self.between(FAST_JUMP_PAUSE))
        } else {
            let (movement, usual) = JUMP_PAUSES[(self.random() * 2.0) as usize];
            self.show_anew(enemy, movement);
            self.length_of(id, movement, usual)
        };
        State::Rests(self.now + time)
    }

    /// It runs away, best to where nobody sees it.
    fn scurry(&mut self, id: Id, crab: &mut Crab, player: &Player) {
        self.halt(id);
        crab.state = State::Scurries(self.now + steps(SCURRIES_FOR));
        let own = self.objects[&id].place.translation;
        let up = DVec3::Z * STEP_OF_PEOPLE;
        let (feet, eyes) = (player.feet(), player.eyes());
        let around = SCURRIES_TO.iter().flat_map(|far| {
            (0..8).map(move |n| {
                let angle = f64::from(n) * std::f64::consts::FRAC_PI_4;
                DVec3::new(angle.cos(), angle.sin(), 0.0) * *far
            })
        });
        let places = around.filter_map(|way| self.floor_at(own + way));
        let places = places.filter(|place| self.is_clear(own + up, *place + up));
        let places: Vec<_> = places.collect();
        let hidden = places
            .iter()
            .find(|place| !self.is_clear(eyes, **place + up));
        let far = |place: &&DVec3| place.distance(feet);
        let farthest = || places.iter().max_by(|a, b| far(a).total_cmp(&far(b)));
        crab.refuge = hidden.or_else(farthest).copied();
    }

    /// A place beside somebody on the side where it is already, if one can stand there. `None` if it is
    /// not farther away than that.
    fn beside(&self, id: Id, to: DVec3) -> Option<DVec3> {
        let way = (to - self.objects[&id].place.translation).with_z(0.0);
        if way.length() < 2.0 * CREEPS_ASIDE {
            return None;
        }
        let look = f64::from(self.look[1]).to_radians();
        let side = DVec3::new(-look.sin(), look.cos(), 0.0) * CREEPS_ASIDE;
        let side = if side.dot(way) > 0.0 { -side } else { side };
        let up = DVec3::Z * STEP_OF_PEOPLE;
        let place = self.floor_at(to + side)?;
        self.is_clear(to + up, place + up).then_some(place)
    }

    /// The nearest point of the map where it can dig itself in.
    fn hole_near(&self, feet: DVec3) -> Option<DVec3> {
        let holes = self.objects.values().filter(|object| {
            matches!(object.kind, Kind::Hint(true))
                && self.entities[object.entity].whole("hinttype") == HOLE
        });
        let places = holes.map(|object| object.place.translation);
        let near = places.filter(|place| place.distance(feet) < DIGS_IN_WITHIN);
        near.min_by(|a, b| a.distance(feet).total_cmp(&b.distance(feet)))
    }

    /// The speed of a jump whose arc ends in the eyes of somebody.
    fn leap(&self, id: Id, foe: Option<Id>, player: &Player) -> DVec3 {
        let place = self.objects[&id].place;
        let to = match foe {
            Some(PLAYER) => player.eyes(),
            Some(foe) if self.is_living_enemy(foe) => {
                let [min, max] = self.box_around(foe, player);
                min.midpoint(max).with_z(max.z)
            }
            _ => place.transform_point3(DVec3::X * JUMP_RANGE / 2.0),
        };
        let way = to - place.translation;
        let [least, most] = JUMP_TIME;
        let time = (way.truncate().length() / JUMP_SPEED).clamp(least, most);
        let mut velocity = way / time;
        velocity.z += PLACEHOLDERS.gravity * time / 2.0;
        velocity
    }

    /// One step down, past the canister from which it comes.
    fn fall_past(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        shell: Option<Id>,
        falls: (f64, Option<DVec3>),
        player: &Player,
    ) -> Way {
        let yaw = yaw_of(&self.objects[&id].place);
        match shell.filter(|shell| self.objects.contains_key(shell)) {
            Some(shell) => self.without(shell, |game| game.drift(id, enemy, falls, yaw, player)),
            None => self.drift(id, enemy, falls, yaw, player),
        }
    }

    pub(crate) fn set_hidden(&mut self, id: Id, is_hidden: bool) {
        let object = self.objects.get_mut(&id).expect("it is there");
        if object.is_visible == is_hidden {
            object.is_visible = !is_hidden;
            self.set_solid(id, !is_hidden);
        }
    }
}

fn has_landed(enemy: &Enemy) -> bool {
    enemy.flyer.as_ref().is_some_and(Player::is_on_floor)
}
