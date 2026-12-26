//! The zombie, whole or only its upper half, and the poison zombie, who throws headcrabs: they walk to
//! somebody and strike. `docs/behaviour/enemies.md`, sections 6 and 12.4.

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, PLACEHOLDERS, Player};
use headwater_world::enemies::{BACKS, WITHOUT_CRAB, crabs_on_back};
use headwater_world::keep;

use super::headcrab::Crab;
use super::numbers::*;
use super::senses::Senses;
use super::{Enemy, HUMAN, Mind, crosses};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::decisions::{GRAVITY, STEP_OF_PEOPLE};
use crate::jolts::Swipe;
use crate::kit::number;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::people::{standing, yaw_of};
use crate::signals::steps;

const CRIES: &str = "Zombie.Attack";
pub(super) const HITS: &str = "Zombie.AttackHit";
pub(super) const MISSES: &str = "Zombie.AttackMiss";
/// Of a movement: an event and what is heard then.
const STEPS: [(&str, &str); 4] = [
    ("ae_zombie_step_left", "Zombie.FootstepLeft"),
    ("ae_zombie_step_right", "Zombie.FootstepRight"),
    ("ae_zombie_scuff_left", "Zombie.ScuffLeft"),
    ("ae_zombie_scuff_right", "Zombie.ScuffRight"),
];
const MOANS: [[&str; 1]; 4] = [
    ["NPC_BaseZombie.Moan1"],
    ["NPC_BaseZombie.Moan2"],
    ["NPC_BaseZombie.Moan3"],
    ["NPC_BaseZombie.Moan4"],
];
const DOOR: &str = "NPC_BaseZombie.PoundDoor";
const SWATS_THING: &str = "NPC_BaseZombie.Swat";
pub const SOUNDS: [&str; 13] = [
    DOOR,
    SWATS_THING,
    CRIES,
    HITS,
    MISSES,
    STEPS[0].1,
    STEPS[1].1,
    STEPS[2].1,
    STEPS[3].1,
    MOANS[0][0],
    MOANS[1][0],
    MOANS[2][0],
    MOANS[3][0],
];

const POISON_CRIES: &str = "NPC_PoisonZombie.Attack";
const POISON_STEPS: [(&str, &str); 2] = [
    ("ae_zombie_step_left", "NPC_PoisonZombie.FootstepLeft"),
    ("ae_zombie_step_right", "NPC_PoisonZombie.FootstepRight"),
];
const POISON_MOANS: [[&str; 1]; 1] = [["NPC_PoisonZombie.Moan1"]];
const WARNS: &str = "NPC_PoisonZombie.ThrowWarn";
const THROWS: &str = "NPC_PoisonZombie.Throw";
/// It has no sounds of its own for blows that hit and miss, so these are those of the ordinary one.
pub const POISON_SOUNDS: [&str; 8] = [
    POISON_CRIES,
    HITS,
    MISSES,
    POISON_STEPS[0].1,
    POISON_STEPS[1].1,
    POISON_MOANS[0][0],
    WARNS,
    THROWS,
];

/// With one hand, and then with both.
const STRIKES: [&str; 6] = [
    "attacka", "attackb", "attackc", "attackd", "attacke", "attackf",
];
const WITH_BOTH: [&str; 2] = ["attacke", "attackf"];
/// The event of the last one names the other hand.
const WITH_THE_LEFT: [&str; 3] = ["attackc", "attackd", "melee_01"];
const CRY_EVENT: &str = "ae_zombie_attack_scream";
const STRIKE_EVENTS: [&str; 3] = [
    "ae_zombie_attack_right",
    "ae_zombie_attack_left",
    "ae_zombie_attack_both",
];

const POUND_EVENT: &str = "ae_zombie_pound";
const POUNDS: &str = "wallpound";
const SWAT_EVENT: &str = "ae_zombie_swatitem";
/// Things that lie low and high, with the left and the right hand.
const SWATS_WITH: [[&str; 2]; 2] = [
    ["swatleftlow", "swatrightlow"],
    ["swatleftmid", "swatrightmid"],
];

const WALKS: [&str; 4] = ["walk", "walk2", "walk3", "walk4"];
const BURNS: &str = "firewalk";
const STANDS_BURNING: &str = "fireidle";

const WARN_EVENT: &str = "ae_zombie_poison_throw_warn_sound";
const THROW_SOUND_EVENT: &str = "ae_zombie_poison_throw_sound";
const THROW_EVENT: &str = "ae_zombie_poison_throw_crab";
const WARNING: &str = "throwwarning";
const THROW: &str = "throw";
const LETS_LEAP: &str = "headcrab2leap";

/// What is different for each kind of them.
struct Manner {
    strikes: &'static [&'static str],
    range: f64,
    cries: &'static str,
    steps: &'static [(&'static str, &'static str)],
    moans: &'static [[&'static str; 1]],
    walks: &'static [&'static str],
    /// The names of what one hand and both take.
    harm: [&'static str; 2],
    is_torso: bool,
    /// It strikes doors, and things that lie in its way.
    clears_way: bool,
}

const WHOLE: Manner = Manner {
    strikes: &STRIKES,
    range: STRIKE_RANGE,
    cries: CRIES,
    steps: &STEPS,
    moans: &MOANS,
    walks: &WALKS,
    harm: ["sk_zombie_dmg_one_slash", "sk_zombie_dmg_both_slash"],
    is_torso: false,
    clears_way: true,
};
const TORSO: Manner = Manner {
    strikes: &["attack"],
    walks: &["crawl"],
    is_torso: true,
    clears_way: false,
    ..WHOLE
};
const POISON: Manner = Manner {
    strikes: &["melee_01"],
    range: POISON_STRIKES,
    cries: POISON_CRIES,
    steps: &POISON_STEPS,
    moans: &POISON_MOANS,
    walks: &["walk"],
    harm: ["sk_zombie_poison_dmg_spit"; 2],
    is_torso: false,
    clears_way: false,
};

#[derive(Clone, Copy)]
enum Breed {
    Whole,
    Torso,
    Poison,
}
keep!(
    enum Breed {
        Whole,
        Torso,
        Poison,
    }
);

impl Breed {
    fn manner(self) -> &'static Manner {
        match self {
            Self::Whole => &WHOLE,
            Self::Torso => &TORSO,
            Self::Poison => &POISON,
        }
    }
}

pub struct Zombie {
    breed: Breed,
    /// Headcrabs on its back.
    pub back: usize,
    /// It throws one of them or lets it leap until this step, and from which step on it may do that
    /// again.
    throws: Option<u64>,
    throws_again: u64,
    /// It strikes until this step.
    strikes: Option<u64>,
    /// It strikes a thing and not somebody, and from which step on it may do that again.
    is_swatting: bool,
    swats_again: u64,
}
keep!(struct Zombie { breed, back, throws, throws_again, strikes, is_swatting, swats_again });

impl Zombie {
    pub fn new(class: &str, entity: &Entity) -> Self {
        let (breed, back) = match class {
            "npc_zombie_torso" => (Breed::Torso, 0),
            "npc_poisonzombie" => (Breed::Poison, crabs_on_back(entity)),
            _ => (Breed::Whole, 0),
        };
        Self {
            breed,
            back,
            throws: None,
            throws_again: 0,
            strikes: None,
            is_swatting: false,
            swats_again: 0,
        }
    }

    pub fn stop(&mut self) {
        self.strikes = None;
        self.throws = None;
    }
}

impl Game {
    pub(super) fn shamble(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        zombie: &mut Zombie,
        player: &mut Player,
    ) {
        let manner = zombie.breed.manner();
        let is_burning = self.burning.contains_key(&id) && !manner.is_torso;
        enemy.calm = if is_burning { STANDS_BURNING } else { "" };
        if let Some(end) = zombie.throws {
            self.throw_crab(id, enemy, zombie, player);
            if self.now >= end {
                zombie.throws = None;
                if enemy.shows == WARNING {
                    self.show_anew(enemy, THROW);
                    zombie.throws = Some(self.now + self.length_of(id, THROW, THROWS_FOR));
                }
            }
            return;
        }
        if let Some(end) = zombie.strikes {
            if zombie.is_swatting {
                self.swat(id, enemy, player);
            } else {
                self.strike_out(id, enemy, manner, player);
            }
            if self.now >= end {
                zombie.strikes = None;
            }
            return;
        }
        self.sound_events(id, manner.steps);
        let target = self.target(enemy, player);
        let moan: &'static [&'static str] = match target {
            Some(_) => &manner.moans[id as usize % manner.moans.len()],
            None => &[],
        };
        self.hum(id, enemy, moan);
        if let Some(to) = target
            && enemy.senses.foe.is_some_and(|foe| foe.is_seen)
        {
            let way = to - self.objects[&id].place.translation;
            let far = way.truncate().length();
            let is_near = far < manner.range;
            if is_near && way.z.abs() < enemy.breed.body.height {
                self.halt(id);
                if self.bearing(id, to).abs() > STRIKE_ANGLE {
                    self.face(id, to, player);
                    return;
                }
                let all = manner.strikes;
                let own = all[(self.random() * all.len() as f64) as usize];
                self.show_anew(enemy, own);
                zombie.strikes = Some(self.now + self.length_of(id, own, STRIKE_TIME));
                zombie.is_swatting = false;
                return;
            }
            if zombie.back > 0 && self.now >= zombie.throws_again && far < THROW_RANGE[1] {
                self.halt(id);
                if self.bearing(id, to).abs() > STRIKE_ANGLE {
                    self.face(id, to, player);
                    return;
                }
                // From near by it leaps off by itself.
                let (own, usual) = if far < THROW_RANGE[0] {
                    (LETS_LEAP, LETS_LEAP_FOR)
                } else {
                    (WARNING, WARNS_FOR)
                };
                self.show_anew(enemy, own);
                zombie.throws = Some(self.now + self.length_of(id, own, usual));
                zombie.throws_again = self.now + steps(THROWS_EVERY);
                return;
            }
            let may_swat = manner.clears_way && self.now >= zombie.swats_again;
            if may_swat && let Some((_, [place, _])) = self.thing_to_swat(id, to) {
                self.halt(id);
                let feet = self.objects[&id].place.translation;
                let is_high = place.z - feet.z > SWATS_HIGH;
                let is_right = self.bearing(id, place) < 0.0;
                let own = SWATS_WITH[usize::from(is_high)][usize::from(is_right)];
                self.show_anew(enemy, own);
                zombie.strikes = Some(self.now + self.length_of(id, own, SWAT_TIME));
                zombie.is_swatting = true;
                zombie.swats_again = self.now + steps(SWATS_EVERY);
                return;
            }
        }
        if manner.clears_way && target.is_some() && self.pounds_on_door(id, enemy) {
            return;
        }
        let own = if is_burning {
            BURNS
        } else {
            manner.walks[id as usize % manner.walks.len()]
        };
        let own = if self.pace(id, own).is_some() {
            own
        } else {
            manner.walks[0]
        };
        self.approach(id, enemy, own, player);
    }

    /// A closed door that keeps it from going on is struck until somebody opens it.
    fn pounds_on_door(&mut self, id: Id, enemy: &mut Enemy) -> bool {
        // Whoever still walks has not come to it yet.
        if self.own_goal(id).is_some() || !self.is_before_closed_door(id) {
            return false;
        }
        self.keep_showing(enemy, POUNDS);
        if self.happens(id, enemy, &[POUND_EVENT], POUNDS_AT) {
            self.utter(id, DOOR);
        }
        true
    }

    fn is_before_closed_door(&self, id: Id) -> bool {
        let place = self.objects[&id].place;
        let ahead = place.transform_vector3(DVec3::X) * POUNDS_WITHIN;
        let feet = place.translation + DVec3::Z * STEP_OF_PEOPLE;
        let body = Body {
            height: HUMAN.height - STEP_OF_PEOPLE,
            ..HUMAN
        };
        self.acting.iter().any(|other| {
            let Some(object) = self.objects.get(other) else {
                return false;
            };
            let is_closed = matches!(&object.kind, Kind::Door(door) if !door.stands_open());
            let mover = object.mover.filter(|_| is_closed && object.is_solid);
            mover.is_some_and(|mover| self.world.meet(mover, body, feet, ahead).is_some())
        })
    }

    /// Whether a zombie can send a thing away that is in its way.
    fn can_swat(&self, thing: Id) -> bool {
        let object = &self.objects[&thing];
        let is_free = matches!(&object.kind, Kind::Thing(thing) if !thing.is_frozen);
        let has_mass = |body| SWATS.contains(&self.bodies.mass(body));
        is_free && object.is_solid && object.body.is_some_and(has_mass)
    }

    /// The nearest loose thing in the way of a zombie that can fly to somebody with the feet at this
    /// place: where its middle is, and where it has to go.
    fn thing_to_swat(&mut self, id: Id, feet: DVec3) -> Option<(Id, [DVec3; 2])> {
        let to = feet + DVec3::Z * HUMAN.height / 2.0;
        let place = self.objects[&id].place;
        if place.translation.distance(to) > SWATS_WITHIN {
            return None;
        }
        let ahead = place.transform_vector3(DVec3::X) * SWAT_REACH;
        let feet = place.translation + DVec3::Z;
        let near = self.things.iter().filter(|other| self.can_swat(**other));
        let met = near.filter_map(|other| {
            let object = &self.objects[other];
            let share = self.world.meet(object.mover?, HUMAN, feet, ahead)?;
            Some((share, *other, self.bodies.middle(object.body?)))
        });
        let (_, thing, middle) = met.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let is_open = self.without(thing, |game| game.is_clear(middle, to));
        is_open.then_some((thing, [middle, to]))
    }

    /// The hand sends a thing to somebody.
    fn swat(&mut self, id: Id, enemy: &Enemy, player: &Player) {
        if !self.happens(id, enemy, &[SWAT_EVENT], SWATS_AT) {
            return;
        }
        let Some(to) = self.target(enemy, player) else {
            return;
        };
        if let Some((thing, [middle, to])) = self.thing_to_swat(id, to)
            && let Some(body) = self.objects[&thing].body
        {
            self.utter(id, SWATS_THING);
            let way = to - middle;
            // It falls on the way there.
            let up = GRAVITY * way.length() / SWAT_SPEED / 2.0;
            let velocity = way.normalize_or_zero() * SWAT_SPEED + DVec3::Z * up;
            self.bodies.set_velocity(body, velocity, DVec3::ZERO);
            self.let_fly(thing, id, false);
        }
    }

    /// A headcrab leaves the back: thrown at somebody, or by itself.
    fn throw_crab(&mut self, id: Id, enemy: &mut Enemy, zombie: &mut Zombie, player: &mut Player) {
        if let Some(to) = self.target(enemy, player) {
            self.face(id, to, player);
        }
        if enemy.shows == WARNING {
            if self.happens(id, enemy, &[WARN_EVENT], THREATENS_AT) {
                self.utter(id, WARNS);
            }
            return;
        }
        let leaps = enemy.shows == LETS_LEAP;
        if !leaps && self.happens(id, enemy, &[THROW_SOUND_EVENT], 1.0) {
            self.utter(id, THROWS);
        }
        let usual = if leaps { LETS_LEAP_AT } else { THROWS_CRAB_AT };
        if zombie.back == 0 || !self.happens(id, enemy, &[THROW_EVENT], usual) {
            return;
        }
        let place = self.objects[&id].place;
        let from = place.translation + DVec3::Z * enemy.breed.eyes;
        let to = match enemy.senses.foe.map(|foe| foe.id) {
            Some(PLAYER) => player.eyes(),
            Some(foe) if self.can_be_fought(foe) => {
                let [min, max] = self.box_around(foe, player);
                min.midpoint(max)
            }
            _ => place.transform_point3(DVec3::X * THROW_RANGE[0]),
        };
        let way = to - from;
        let time = (way.length() / THROWN_CRAB).max(JUMP_TIME[0]);
        let up = DVec3::Z * PLACEHOLDERS.gravity * time / 2.0;
        zombie.back -= 1;
        self.dress(id, Some(BACKS[zombie.back]));
        self.let_crab_go(id, from, |crab, senses| {
            crab.fly(way / time + up);
            senses.foe = enemy.senses.foe;
        });
    }

    /// Makes the headcrab of a zombie at a place.
    fn let_crab_go(
        &mut self,
        id: Id,
        place: DVec3,
        begin: impl FnOnce(&mut Crab, &mut Senses),
    ) -> bool {
        let object = &self.objects[&id];
        let class =
            headwater_world::enemies::crab_of(&self.entities[object.entity].name("classname"));
        let there = standing(yaw_of(&object.place), place);
        let Some(crab) = class.and_then(|class| self.make(class, there)) else {
            return false;
        };
        self.with_kind(crab, |_, kind| {
            if let Kind::Enemy(own) = kind
                && let Mind::Headcrab(crab) = &mut own.mind
            {
                begin(crab, &mut own.senses);
            }
        });
        true
    }

    /// The cry comes first, then the hand.
    fn strike_out(&mut self, id: Id, enemy: &Enemy, manner: &Manner, player: &Player) {
        if self.happens(id, enemy, &[CRY_EVENT], CRIES_AT) {
            self.utter(id, manner.cries);
        }
        if !self.happens(id, enemy, &STRIKE_EVENTS, STRIKES_AT) {
            return;
        }
        let name = manner.harm[usize::from(WITH_BOTH.contains(&enemy.shows))];
        let amount = number(&self.arms.skill, name);
        let swipe = match enemy.shows {
            both if WITH_BOTH.contains(&both) => Swipe::Down,
            left if WITH_THE_LEFT.contains(&left) => Swipe::Left,
            _ => Swipe::Right,
        };
        let is_hit = self.claw(id, enemy, player, (amount, STRIKE_RANGE), swipe);
        self.utter(id, if is_hit { HITS } else { MISSES });
    }

    /// A hand strikes at the foe: how much it takes, and how far ahead it reaches. Whoever is not there
    /// any more is not hit. Returns whether somebody was.
    pub(super) fn claw(
        &mut self,
        id: Id,
        enemy: &Enemy,
        player: &Player,
        (amount, reach): (f64, f64),
        swipe: Swipe,
    ) -> bool {
        let place = self.objects[&id].place;
        let yaw = yaw_of(&place).to_radians();
        let ahead = DVec3::new(yaw.cos(), yaw.sin(), 0.0);
        let chest = place.translation + DVec3::Z * enemy.breed.body.height / 2.0;
        let is_hit = |around: [DVec3; 2]| {
            let [min, max] = around;
            let half = DVec3::from(if enemy.breed.class == super::antlion::CLASS {
                super::antlion::STRIKE_BOX
            } else {
                STRIKE_BOX
            });
            crosses([min - half, max + half], chest, ahead * reach).is_some()
                && self.is_clear(chest, min.midpoint(max))
        };
        let foe = enemy.senses.foe.map(|foe| foe.id);
        let foe = foe.filter(|foe| *foe == crate::PLAYER || self.can_be_fought(*foe));
        let Some(hit) = foe.filter(|foe| is_hit(self.box_around(*foe, player))) else {
            return false;
        };
        let blow = Blow {
            amount,
            kind: harm::CLAWS,
            from: Some(place.translation),
            at: None,
            by: id,
        };
        if hit == PLAYER && !self.is_player_safe() {
            self.jolt(amount, swipe);
        }
        self.hurt(hit, blow);
        true
    }

    /// The headcrab of a killed zombie always gets away, unless it has been hit enough or burns too, or a blade
    /// has gone through it.
    pub(super) fn is_crab_alive(&self, id: Id, enemy: &Enemy, blow: &Blow) -> bool {
        let burns = blow.kind & (harm::BLAST | harm::FIRE) != 0 || self.burning.contains_key(&id);
        let head = self.objects[&id].place.translation.z + self.head_of(id);
        let is_cut = blow.kind & harm::BLADE != 0 && blow.at.is_some_and(|at| at.z >= head);
        !burns && !is_cut && enemy.head < CRAB_TAKES
    }

    /// The headcrabs of a killed zombie leave it. Those on the back all leap off.
    pub(super) fn leave_crab(&mut self, id: Id, enemy: &Enemy, blow: Blow) {
        let place = self.objects[&id].place;
        if let Mind::Zombie(zombie) = &enemy.mind {
            for n in 0..zombie.back {
                let turn = std::f64::consts::TAU * (n as f64 + 0.5) / zombie.back as f64;
                let away = DVec3::new(turn.cos(), turn.sin(), 0.0);
                let [back, up] = BOUNCES;
                let side = place.transform_vector3(away);
                // Beside each other, so that they do not lie in one another.
                let from = place.translation + DVec3::Z * enemy.breed.eyes + side * STRIKE_BOX[0];
                self.let_crab_go(id, from, |crab, senses| {
                    crab.leap_off(side * back + DVec3::Z * up);
                    senses.foe = enemy.senses.foe;
                });
            }
            if zombie.back > 0 {
                self.dress(id, Some(BACKS[0]));
            }
        }
        if self.is_crab_alive(id, enemy, &blow) {
            self.leave_head(id);
        }
    }

    /// The headcrab leaves the head. Returns whether it could.
    pub(super) fn leave_head(&mut self, id: Id) -> bool {
        let head = self.objects[&id].place.translation + DVec3::Z * self.head_of(id);
        let leaves = self.let_crab_go(id, head, |_, _| {});
        if leaves {
            self.dress(id, Some(WITHOUT_CRAB));
        }
        leaves
    }

    /// The top of the body, where the headcrab sits.
    pub(super) fn head_of(&self, id: Id) -> f64 {
        let object = &self.objects[&id];
        let own = object.mover.map(|own| self.world.bounds(own)[1].z);
        own.map_or(0.0, |top| {
            (top - object.place.translation.z - 16.0).max(0.0)
        })
    }
}
