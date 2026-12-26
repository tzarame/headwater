//! What a soldier does that a policeman does not: he goes around his foe while others shoot, keeps firing at
//! where somebody has hidden, drives the player out with grenades, and strikes with his gun.
//! `docs/behaviour/enemies.md`, 14.1 to 14.3. All else is in `police`.
//!
//! shortcut: there are no elite soldiers yet, with their health and the ball of the AR2. The first ones are
//! on `d2_prison_04`.

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::{PLACEHOLDERS, Player, TICK, Who};
use headwater_world::enemies::{AIMS, ARMED_CITIZEN, GRENADE, fighter};
use headwater_world::keep;

use super::numbers::*;
use super::police::{Does, Gun, Holds, Officer};
use super::senses::Feeling;
use super::{Enemy, HUMAN, Mind, allies};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::grenades::{BALL, Charge, Missile};
use crate::kit::number;
use crate::object::{Id, Keys, Kind, PLAYER, number as read};
use crate::signals::steps;

const SMG_SHOT: &str = "Weapon_SMG1.NPC_Single";
const AR2_SHOT: &str = allies::AR2_SHOT;
const SHOTGUN_SHOT: &str = allies::RIFLE_SHOT;
const BASHES: &str = "NPC_Combine.WeaponBash";
const THROWS: &str = "WeaponFrag.Throw";
/// So far behind a turret he pushes it over: his gun reaches a little farther.
const PUSHES_FROM: f64 = 40.0;
pub const STEPS: [[&str; 2]; 2] = [
    ["NPC_CombineS.FootstepLeft", "NPC_CombineS.FootstepRight"],
    [
        "NPC_CombineS.RunFootstepLeft",
        "NPC_CombineS.RunFootstepRight",
    ],
];
pub const SOUNDS: [&str; 9] = [
    SMG_SHOT,
    AR2_SHOT,
    SHOTGUN_SHOT,
    BASHES,
    THROWS,
    STEPS[0][0],
    STEPS[0][1],
    STEPS[1][0],
    STEPS[1][1],
];

pub static GUNS: [Gun; 3] = [
    Gun {
        aim: &AIMS[3],
        run: "runaimall1",
        shot: "gesture_shoot_smg1",
        loads: ["reload", "reload_low"],
        sound: SMG_SHOT,
        harm: "sk_npc_dmg_smg1",
        clip: 45,
        bursts: [[2, 7], [7, 15], [10, 10]],
        every: 0.13,
        range: SOLDIER_RANGE,
        spread: SPREAD,
        pellets: 1,
        whole: None,
    },
    Gun {
        aim: &AIMS[4],
        run: "runaimall1",
        shot: "gesture_shoot_ar2",
        loads: ["reload", "reload_low"],
        sound: AR2_SHOT,
        harm: "sk_npc_dmg_ar2",
        clip: 30,
        bursts: [[2, 7], [7, 15], [10, 10]],
        every: 0.13,
        range: SOLDIER_RANGE,
        spread: SPREAD,
        pellets: 1,
        whole: None,
    },
    Gun {
        aim: &AIMS[5],
        run: "runaimall1_sg",
        shot: "gesture_shoot_shotgun",
        loads: ["reload", "reload_low"],
        sound: SHOTGUN_SHOT,
        harm: "sk_npc_dmg_buckshot",
        clip: 6,
        bursts: [[1, 1]; 3],
        every: 1.5,
        range: SHOTGUN_RANGE,
        spread: SPREAD,
        pellets: PELLETS,
        whole: None,
    },
];

/// What he is about with [`Does::Drills`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    /// At where his foe has disappeared.
    KeepsFiring,
    /// The others shall come.
    Signals,
    /// A grenade, to this place.
    Throws(DVec3),
    /// One that stays behind his cover.
    Leaves,
    Strikes,
}
keep!(
    enum Act {
        KeepsFiring,
        Signals,
        Throws(place),
        Leaves,
        Strikes,
    }
);

pub struct Drill {
    /// Citizens have learned nothing but to fire on.
    is_soldier: bool,
    act: Act,
    /// How many he has. `None`: they never end.
    grenades: Option<u32>,
    /// The step in which his squad threw the last one.
    threw: Option<u64>,
    /// Since when it is his turn to shoot.
    turn: Option<u64>,
    /// He has fired at where his foe has disappeared.
    has_fired_on: bool,
    /// He is on the way around his foe.
    flanks: bool,
    /// From these steps on he can strike again, and is afraid of explosions.
    strikes: u64,
    fears: u64,
}
keep!(struct Drill {
    is_soldier, act, grenades, threw, turn, has_fired_on, flanks, strikes, fears,
});

/// As many as this stand for no end.
const NO_END: i64 = 999_999;
/// Bit of `spawnflags`: he leaves no grenade.
const KEEPS_GRENADES: u32 = 131_072;

impl Drill {
    /// `None` for all others.
    pub fn new(entity: &Entity) -> Option<Self> {
        let grenades = entity.whole("numgrenades");
        let is_soldier = match &fighter(entity)[..] {
            "npc_combine_s" => true,
            ARMED_CITIZEN => false,
            _ => return None,
        };
        let has_no_end = is_soldier && grenades >= NO_END;
        Some(Self {
            is_soldier,
            act: Act::Signals,
            grenades: (!has_no_end).then(|| u32::try_from(grenades).unwrap_or_default()),
            threw: None,
            turn: None,
            has_fired_on: false,
            flanks: false,
            strikes: 0,
            fears: 0,
        })
    }
}

impl Officer {
    pub fn is_soldier(&self) -> bool {
        self.drill.as_ref().is_some_and(|drill| drill.is_soldier)
    }

    /// How near he comes to his foe.
    pub fn comes_to(&self) -> f64 {
        match self.holds {
            Holds::Gun(gun) if gun.pellets > 1 => SHOTGUN_COMES,
            _ => SOLDIER_COMES,
        }
    }

    /// `IgnoreDangerSounds`: for so many seconds he does not run from grenades.
    pub fn ignore_dangers(&mut self, now: u64, seconds: &str) {
        if let Some(drill) = &mut self.drill {
            drill.fears = now.saturating_add(steps(read(seconds).unwrap_or_default().max(0.0)));
        }
    }
}

impl Game {
    /// A soldier fights: something that a policeman would not do now. Returns whether there is nothing else
    /// to do for him.
    pub(super) fn drill(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        way: (DVec3, &'static str),
        player: &mut Player,
    ) -> bool {
        let Some(mut drill) = officer.drill.take() else {
            return false;
        };
        let is_busy = self.order_soldier(id, enemy, officer, &mut drill, way, player);
        officer.drill = Some(drill);
        is_busy
    }

    fn order_soldier(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        drill: &mut Drill,
        (to, run): (DVec3, &'static str),
        player: &mut Player,
    ) -> bool {
        let (Some(foe), Holds::Gun(gun)) = (enemy.senses.foe, officer.holds) else {
            return false;
        };
        let own = self.objects[&id].place.translation;
        let distance = own.distance(to);
        drill.turn = officer.has_turn.then(|| drill.turn.unwrap_or(self.now));
        if !drill.is_soldier {
            drill.has_fired_on &= !foe.is_seen;
            let is_busy = officer.is_hurt || self.rounds_left(officer) == 0;
            return !is_busy
                && !foe.is_seen
                && self.fight_hidden(id, enemy, officer, drill, to, player);
        }
        if self.now >= drill.strikes && self.reaches_with_gun(id, foe.id, player) {
            drill.act = Act::Strikes;
            self.set_about(
                id,
                enemy,
                officer,
                (Does::Drills, "melee_gunhit", BASH_TIME),
            );
            drill.strikes = officer.ends + steps(BASH_EVERY);
            return true;
        }
        if drill.is_soldier && foe.is_seen && self.is_turret_up(foe.id) {
            return self.fight_turret(id, enemy, officer, drill, run, player);
        }
        let is_too_near = foe.id == PLAYER && distance < CLEAR_OF_FOE;
        if officer.is_hurt || self.rounds_left(officer) == 0 || is_too_near {
            drill.flanks = false;
            return false;
        }
        if std::mem::take(&mut drill.flanks)
            && officer.place.distance(own) < THERE
            && !officer.stays
        {
            drill.act = Act::Signals;
            self.set_about(
                id,
                enemy,
                officer,
                (Does::Drills, "signal_advance", SIGNAL_TIME),
            );
            return true;
        }
        if !foe.is_seen {
            return self.fight_hidden(id, enemy, officer, drill, to, player);
        }
        drill.has_fired_on = false;
        let is_over = |since: u64| self.now >= since + steps(TURN_LASTS);
        if drill.turn.is_some_and(is_over) && !enemy.squad.is_empty() {
            // Whoever waits for a turn gets it in the pause.
            let pause = steps(self.between(officer.manner.pauses));
            officer.next = officer.next.max(self.now + pause);
            (officer.has_turn, drill.turn) = (false, None);
        }
        if officer.stays {
            return false;
        }
        let has_shotgun = gun.pellets > 1;
        // While the player loads he runs at him.
        let may_rush =
            foe.id == PLAYER && self.hands.is_loading() && distance < SHOTGUN_RUSHES_FROM;
        let near = match has_shotgun {
            true if may_rush => SHOTGUN_RUSHES_TO,
            _ => officer.comes_to(),
        };
        if distance > near && distance <= gun.range && !self.is_held(officer, to, distance) {
            self.approach(id, enemy, run, player);
            if self.own_goal(id).is_some() {
                if !has_shotgun {
                    self.shoot_on_the_way(id, enemy, officer, to, player);
                }
                return true;
            }
        }
        !officer.has_turn
            && self.shooters_near(id, enemy) >= SHOOT_AT_ONCE
            && self.wait_for_turn(id, enemy, officer, drill, player)
    }

    /// Bullets do nothing to a turret: he throws a grenade at it, or goes behind it and pushes it over. Returns
    /// whether he is busy with that.
    fn fight_turret(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        drill: &mut Drill,
        run: &'static str,
        player: &mut Player,
    ) -> bool {
        let turret = enemy.senses.foe.expect("he sees one").id;
        let place = self.objects[&turret].place;
        let there = place.translation;
        if (self.now + u64::from(id)).is_multiple_of(steps(LOOKS_EVERY))
            && self.has_throw(id, enemy, drill, there)
            && self.throw_at(id, enemy, officer, drill, there)
        {
            return true;
        }
        if officer.stays {
            return false;
        }
        let behind = place.transform_point3(DVec3::NEG_X * PUSHES_FROM);
        let walks = self.go(id, enemy, behind, run, player);
        if !walks {
            self.face(id, there, player);
        }
        walks
    }

    /// He begins to throw a grenade, if a way for it is free.
    fn throw_at(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        drill: &mut Drill,
        there: DVec3,
    ) -> bool {
        let hand = self.hand_of(id);
        if hand.is_none_or(|hand| self.arc(id, hand, there).is_none()) {
            return false;
        }
        self.crouch(id, enemy, false);
        self.squad_throws(id, enemy, drill);
        drill.act = Act::Throws(there);
        self.radio(id, &enemy.squad, "throw_grenade");
        officer.has_turn = false;
        self.set_about(id, enemy, officer, (Does::Drills, "grenthrow", THROW_TIME));
        true
    }

    /// He does not see his foe any more.
    fn fight_hidden(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        drill: &mut Drill,
        to: DVec3,
        player: &mut Player,
    ) -> bool {
        let foe = enemy.senses.foe.expect("somebody has hidden");
        if drill.is_soldier
            && (self.now + u64::from(id)).is_multiple_of(steps(LOOKS_EVERY))
            && self.can_throw(id, enemy, drill)
            && self.throw_at(id, enemy, officer, drill, foe.place)
        {
            return true;
        }
        // All citizens shoot at once.
        let is_first = drill.turn.is_some_and(|own| {
            let mut turns = self
                .mates(id, enemy)
                .filter_map(|(mate, (_, other))| Some((other.turn?, mate)));
            !drill.is_soldier || !turns.any(|other| other < (own, id))
        });
        let waits = officer.has_turn && self.now < foe.seen + steps(TURN_UNSEEN);
        if !waits {
            return false;
        }
        let Holds::Gun(gun) = officer.holds else {
            return false;
        };
        self.halt(id);
        self.keep_showing(enemy, gun.aim.movements[usize::from(enemy.is_low)]);
        self.face(id, to, player);
        if is_first && !drill.has_fired_on && self.now >= officer.next {
            drill.has_fired_on = true;
            drill.act = Act::KeepsFiring;
            let [least, most] = gun.bursts[officer.manner.burst];
            officer.left = least + (f64::from(most - least + 1) * self.random()) as u32;
            officer.does = Does::Drills;
        }
        true
    }

    /// Two others shoot. He goes around his foe, or behind something near by.
    fn wait_for_turn(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        drill: &mut Drill,
        player: &Player,
    ) -> bool {
        // The map has told him where to be.
        let is_free = self.group_of(officer).is_empty() && officer.manner.reacts.is_none();
        if is_free
            && self.now >= officer.moves
            && let Some(place) = self.side_of_foe(id, enemy, player)
        {
            self.set_out(id, enemy, officer, place, Does::Moves);
            officer.ends = self.now + steps(FLANKS_FOR);
            officer.moves = officer.ends + steps(self.between(MOVES_EVERY));
            drill.flanks = true;
            self.radio(id, &enemy.squad, "flank");
            return true;
        }
        is_free && self.take_cover(id, enemy, officer, player, |_| true)
    }

    /// A point of the map to the side of his foe, on the way to which he is seen least.
    /// shortcut: that looks at the straight line to it. Take the way through the graph if soldiers are often
    /// seen where a wall was near.
    fn side_of_foe(&mut self, id: Id, enemy: &Enemy, player: &Player) -> Option<DVec3> {
        let foe = enemy.senses.foe?;
        let first = self.mates(id, enemy);
        let first = first.filter_map(|(mate, (_, drill))| Some((drill.turn?, mate)));
        let (_, first) = first.min()?;
        let line = (self.objects[&first].place.translation - foe.place).truncate();
        let nodes = self.timing.graph.iter().flat_map(|graph| &graph.nodes);
        let nodes = nodes.flatten();
        let nodes = nodes.map(|node| DVec3::from(node.map(f64::from)));
        let mut places: Vec<_> = nodes
            .filter(|node| {
                let way = (*node - foe.place).truncate();
                FLANK_RANGE.contains(&node.distance(foe.place))
                    && FLANK_ANGLE.contains(&way.angle_to(line).to_degrees().abs())
            })
            .collect();
        let own = self.objects[&id].place.translation;
        let eyes = self.eyes_of_foe(enemy, player)?;
        let mut best: Option<(usize, DVec3)> = None;
        for _ in 0..FLANK_LOOKS.min(places.len()) {
            let one = (self.random() * places.len() as f64) as usize;
            let Some(place) = self.floor_at(places.swap_remove(one)) else {
                continue;
            };
            if self.is_taken(id, place) {
                continue;
            }
            let looks = (1..=FLANK_LOOKS).map(|n| own.lerp(place, n as f64 / FLANK_LOOKS as f64));
            let seen = looks.filter(|at| self.is_visible(eyes, *at + DVec3::Z * enemy.breed.eyes));
            let seen = seen.count();
            if best.is_none_or(|(least, _)| seen < least) {
                best = Some((seen, place));
            }
        }
        best.map(|(_, place)| place)
    }

    /// Goes on with what only soldiers do.
    pub(super) fn drill_on(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        (to, _): (DVec3, &'static str),
        player: &mut Player,
    ) {
        let act = officer.drill.as_ref().map(|drill| drill.act);
        self.face(id, to, player);
        match act {
            Some(Act::KeepsFiring) => {
                if self.now < officer.next {
                    return;
                }
                let line = [
                    self.muzzle_of(id, enemy),
                    to + DVec3::Z * HUMAN.height * CHEST,
                ];
                if officer.left > 0 && self.rounds_left(officer) > 0 {
                    self.fire_gun(id, enemy, officer, (line, 0.0), player);
                    return;
                }
                officer.next = self.now + steps(self.between(officer.manner.pauses));
                (officer.left, officer.ends) = (0, self.now);
            }
            Some(Act::Throws(place)) => {
                if self.happens(id, enemy, &["7"], THROWS_AT)
                    && let Some(hand) = self.hand_of(id)
                    && let Some(velocity) = self.arc(id, hand, place)
                {
                    self.let_grenade_go(id, officer, (hand, velocity));
                }
            }
            Some(Act::Leaves) => {
                if self.happens(id, enemy, &["9"], PLACES_AT) {
                    let feet = self.objects[&id].place.translation;
                    let place = feet + DVec3::Z * BALL.height;
                    self.let_grenade_go(id, officer, (place, DVec3::ZERO));
                }
            }
            Some(Act::Strikes) => {
                let foe = enemy.senses.foe.map(|foe| foe.id);
                if self.happens(id, enemy, &["3"], BASHES_AT)
                    && let Some(foe) = foe.filter(|foe| self.reaches_with_gun(id, *foe, player))
                {
                    self.strike_with_gun(id, foe, player);
                }
            }
            Some(Act::Signals) | None => {}
        }
        if self.now >= officer.ends {
            officer.does = Does::Ready;
        }
    }

    // Blows with the gun.

    fn reaches_with_gun(&self, id: Id, foe: Id, player: &Player) -> bool {
        let feet = self.feet_of(foe, player);
        let own = self.objects[&id].place.translation;
        let way = feet - own;
        let [min, max] = self.box_around(foe, player);
        way.truncate().length() < BASH_RANGE
            && way.z.abs() < HUMAN.height
            && self.bearing(id, feet).abs() < STRIKE_ANGLE
            // A door can close while he swings.
            && self.is_clear(own + DVec3::Z * HUMAN.height * CHEST, min.midpoint(max))
    }

    fn strike_with_gun(&mut self, id: Id, foe: Id, player: &mut Player) {
        let from = self.objects[&id].place.translation;
        let away = (self.feet_of(foe, player) - from).with_z(0.0);
        self.utter(id, BASHES);
        let blow = Blow {
            amount: number(&self.arms.skill, "sk_combine_s_kick"),
            kind: harm::CLUB,
            from: Some(from),
            at: None,
            by: id,
        };
        self.hurt(foe, blow);
        if foe == PLAYER && !player.is_flying() {
            player.set_speed(player.velocity() + away.normalize_or_zero() * BASH_SHOVES);
        }
    }

    // Grenades.

    /// The others of his squad who live, if he has one.
    fn mates<'a>(
        &'a self,
        id: Id,
        enemy: &'a Enemy,
    ) -> impl Iterator<Item = (Id, (&'a Enemy, &'a Drill))> {
        let others = self.people.iter().copied();
        others
            .filter(move |other| *other != id)
            .filter_map(|other| {
                let Kind::Enemy(own) = &self.objects[&other].kind else {
                    return None;
                };
                let Mind::Police(officer) = &own.mind else {
                    return None;
                };
                let is_mate = !enemy.squad.is_empty() && own.squad == enemy.squad;
                let drill = officer.drill.as_deref().filter(|_| is_mate)?;
                Some((other, (&**own, drill)))
            })
    }

    /// Whether it is time to drive the player out of where nobody of the squad sees him.
    fn can_throw(&self, id: Id, enemy: &Enemy, drill: &Drill) -> bool {
        let Some(foe) = enemy.senses.foe.filter(|foe| foe.id == PLAYER) else {
            return false;
        };
        let foes = self.mates(id, enemy);
        let foes = foes.filter_map(|(_, (mate, _))| mate.senses.foe);
        let seen = foes.filter(|own| own.id == PLAYER).map(|own| own.seen);
        let seen = seen.chain([foe.seen]).max();
        let is_hidden = seen.is_some_and(|seen| self.now >= seen + steps(GRENADE_UNSEEN));
        is_hidden && self.has_throw(id, enemy, drill, foe.place)
    }

    /// Whether he has a grenade for this place, and nobody of the squad has thrown one just now.
    fn has_throw(&self, id: Id, enemy: &Enemy, drill: &Drill, there: DVec3) -> bool {
        let own = self.objects[&id].place.translation;
        if drill.grenades == Some(0) || !GRENADE_RANGE.contains(&own.distance(there)) {
            return false;
        }
        let mates = || self.mates(id, enemy);
        let threw = mates().filter_map(|(_, (_, drill))| drill.threw);
        let threw = threw.chain(drill.threw).max();
        let is_time = threw.is_none_or(|threw| self.now >= threw + steps(GRENADE_EVERY));
        let is_friend = |other: &Id| {
            self.is_living_enemy(*other)
                && self.feels(id, enemy.breed, *other) == Feeling::Likes
                && self.objects[other].place.translation.distance(there) < GRENADE_ROOM
        };
        is_time && !self.people.iter().any(is_friend)
    }

    /// Nobody of them throws another one soon.
    fn squad_throws(&mut self, id: Id, enemy: &Enemy, drill: &mut Drill) {
        let now = Some(self.now);
        drill.threw = now;
        let mates: Vec<_> = self.mates(id, enemy).map(|(mate, _)| mate).collect();
        for mate in mates {
            self.with_kind(mate, |_, kind| {
                if let Kind::Enemy(own) = kind
                    && let Mind::Police(officer) = &mut own.mind
                    && let Some(drill) = &mut officer.drill
                {
                    drill.threw = now;
                }
            });
        }
    }

    /// The hand without the gun.
    fn hand_of(&self, id: Id) -> Option<DVec3> {
        let object = &self.objects[&id];
        let seconds = self.time(1.0) - crate::seconds(object.born);
        let stance = self.stance(id, 1.0);
        let body = self.timing.bodies.get(&object.entity);
        let hand =
            body.and_then(|body| body.point("lefthand", object.place, seconds, stance.as_ref()));
        let eyes = object.place.translation + DVec3::Z * super::breed(&object.class)?.eyes;
        let hand = hand.map_or(eyes, |hand| hand.translation);
        // Not on the other side of a wall.
        self.is_clear(eyes, hand).then_some(hand)
    }

    /// How fast something has to leave a hand to fall near a place. `None` if a wall is in the way.
    fn arc(&mut self, id: Id, from: DVec3, to: DVec3) -> Option<DVec3> {
        // Walls that hold only those who walk let it through.
        let before = self.world.set_who(Who::Thing);
        let way = self.without(id, |game| {
            GRENADE_FLIES.into_iter().find_map(|time| {
                let pull = DVec3::NEG_Z * PLACEHOLDERS.gravity;
                let velocity = (to - from) / time - pull * time / 2.0;
                if velocity.truncate().length() > GRENADE_SPEED {
                    return None;
                }
                let at = |time: f64| from + velocity * time + pull * time * time / 2.0;
                let half = DVec3::Z * BALL.height / 2.0;
                let pieces = (time / (10.0 * TICK.as_secs_f64())).ceil() as usize;
                let hit = (0..pieces).find_map(|n| {
                    let ends = [n, n + 1].map(|n| at(time * n as f64 / pieces as f64));
                    let hit = game.world.sweep(BALL, ends[0] - half, ends[1] - ends[0])?;
                    Some(ends[0].lerp(ends[1], hit.share))
                });
                let end = hit.unwrap_or(to);
                // Beside it is good enough, but not behind the last wall.
                let is_near = end.distance(to) < GRENADE_MISSES
                    && game.is_clear(end + half, to + DVec3::Z * HUMAN.height / 2.0);
                is_near.then_some(velocity)
            })
        });
        self.world.set_who(before);
        way
    }

    fn let_grenade_go(&mut self, id: Id, officer: &mut Officer, way: (DVec3, DVec3)) {
        if let Some(left) = officer.drill.as_mut().and_then(|own| own.grenades.as_mut()) {
            *left = left.saturating_sub(1);
        }
        self.utter(id, THROWS);
        let skill = |name| number(&self.arms.skill, name);
        let charge = Charge {
            amount: skill("sk_npc_dmg_fraggrenade"),
            radius: skill("sk_fraggrenade_radius"),
            by: id,
            without: 0,
            kind: harm::BLAST,
        };
        self.throw_grenade(way, charge, Missile::Grenade);
    }

    /// He sits behind something, and the player comes running: he puts a grenade down and goes away.
    pub(super) fn leaves_grenade(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &Player,
    ) -> bool {
        if !officer.is_soldier() {
            return false;
        }
        let Some(mut drill) = officer.drill.take() else {
            return false;
        };
        let way = player.feet() - self.objects[&id].place.translation;
        let is_after_him = player.velocity().truncate().length() > LOUD_STEP
            && player.velocity().dot(way) < 0.0
            && way.length() < LEAVES_GRENADE;
        let mates = self.mates(id, enemy);
        let threw = mates.filter_map(|(_, (_, own))| own.threw);
        let threw = threw.chain(drill.threw).max();
        let is_time = threw.is_none_or(|threw| self.now >= threw + steps(GRENADE_EVERY));
        let does = enemy
            .senses
            .foe
            .is_some_and(|foe| foe.id == PLAYER && !foe.is_seen)
            && is_after_him
            && is_time
            && drill.grenades != Some(0);
        if does {
            self.squad_throws(id, enemy, &mut drill);
            drill.act = Act::Leaves;
            self.crouch(id, enemy, false);
            self.set_about(id, enemy, officer, (Does::Drills, "grenplace", PLACE_TIME));
        }
        officer.drill = Some(drill);
        does
    }

    /// Where something near him will explode, if he knows it.
    pub(super) fn danger_near(&self, id: Id, enemy: &Enemy, officer: &Officer) -> Option<DVec3> {
        let eyes = self.eyes_of(id, enemy);
        let grenade = self.grenade_near(eyes, FLEES_FROM);
        let Some(drill) = officer.drill.as_ref().filter(|own| own.is_soldier) else {
            return grenade;
        };
        if self.now < drill.fears {
            return None;
        }
        let burning = self.burning.keys().filter(|own| {
            let tough = self.toughness(**own);
            tough.is_some_and(|tough| tough.bursts[0] > 0.0)
        });
        let burning = burning.map(|own| self.objects[own].place.translation);
        let near = burning.chain(grenade);
        let near = near.filter(|place| place.distance(eyes) < FLEES_FROM);
        near.min_by(|a, b| a.distance(eyes).total_cmp(&b.distance(eyes)))
    }

    /// Whoever has killed him may find one.
    pub(super) fn drop_grenade(&mut self, id: Id, enemy: &Enemy, by: Id) {
        let is_soldier = matches!(&enemy.mind, Mind::Police(officer) if officer.is_soldier());
        if is_soldier
            && by == PLAYER
            && enemy.flags & KEEPS_GRENADES == 0
            && self.random() < DROPS_GRENADE
        {
            let mut place = self.objects[&id].place;
            place.translation.z += HUMAN.height / 2.0;
            self.make(GRENADE, place);
        }
    }
}
