//! The strider: it walks high above the streets from point to point, sweeps them with one gun, and shoots with the
//! other one at what the map names. `docs/behaviour/enemies.md`, section 18.
//!
//! What it leaves open is decided here:
//! - It turns as fast as the APC, and gets fast and slow within about a second.
//! - A point that lies in a wall counts as seen if nothing but that wall is before it.
//! - The key `target` names the first point of its path, as with a helicopter.
//! - A maker on the ground puts it at the nearest of its points.
//! - Whoever stands where a leg comes down can walk out of it, as out of a person.
//!
//! shortcut: its feet do not look for the ground, the model walks as if that were level. Set them down one by one
//! when that is seen.
//! shortcut: the shot of the big gun looks like that of a bullet that leaves a trace, without the bubble before it.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use glam::{DAffine3, DVec3};
use headwater_movement::{Body, Player, TICK};
use headwater_world::enemies::STRIDER_BODY;
use headwater_world::keep;

use super::Enemy;
use crate::Game;
use crate::boat::wrapped;
use crate::damage::{Blow, harm};
use crate::difficulty::Difficulty;
use crate::kit::number;
use crate::object::{Id, Keys, PLAYER};
use crate::people::{shortest, standing, yaw_of};
use crate::signals::steps;
use crate::weapons::BULLET;

pub const CLASS: &str = "npc_strider";

const CHARGES: &str = "NPC_Strider.Charge";
const SHOOTS: &str = "NPC_Strider.Shoot";
const GUN_SHOOTS: &str = "NPC_Strider.FireMinigun";
const STEPS: &str = "NPC_Strider.Footstep";
const CRIES: &str = "NPC_Strider.Pain";
const DIES: &str = "NPC_Strider.Death";
const FALLS: &str = "NPC_Strider.HitGround";
pub const ALERT: &str = "NPC_Strider.Alert";
pub const SOUNDS: [&str; 7] = [CHARGES, SHOOTS, GUN_SHOOTS, STEPS, CRIES, DIES, FALLS];

/// How far it sees, all around.
pub const RANGE: f64 = 4096.0;
/// `hinttype` of its points in the air, how far the next one may be, and what has to get through between them.
const POINT: i64 = 904;
const NEXT_WITHIN: f64 = 800.0;
const GETS_THROUGH: Body = Body {
    width: 90.0,
    height: 100.0,
};
/// So fast it walks, and while it sees a foe. Units and degrees in a second.
const WALKS: f64 = 365.0;
const STALKS: f64 = 150.0;
const GAINS: f64 = 300.0;
const TURNS: f64 = 60.0;
const IS_THERE: f64 = 16.0;
/// Its foe is gone after so long, and then it looks from somewhere else.
const LOSES: f64 = 3.0;
const THINKS_EVERY: f64 = 1.0;

/// Its body above the ground, upright and crouched, and how long that takes.
const TALL: f64 = 500.0;
const LOW: f64 = 200.0;
const CROUCHES: f64 = 5.0;

/// The ends of its guns, in the space of the model.
const GUN: DVec3 = DVec3::new(92.0, 2.0, -73.0);
const CANNON: DVec3 = DVec3::new(91.0, -2.0, -96.0);
/// The small one points down ahead by so many degrees, and turns so far from there.
const GUN_POINTS: f64 = -45.0;
const GUN_TURNS: [f64; 2] = [90.0, 45.0];
/// A burst takes so long, and begins so far beside its foe: after a second it is there. Of so many shots in a second
/// somebody without cover survives one burst and not two.
const BURST: f64 = 2.0;
const RESTS: f64 = 2.0;
const SHOTS: f64 = 10.0;
const RUNS_FROM: f64 = 200.0;
const RUNS_FOR: f64 = 1.0;

/// The big one: how long it charges, when the beam comes in the movement, and how often it can. An order is over
/// if it cannot see its target for so long.
const CHARGE: f64 = 1.25;
const BEAM_AT: f64 = 0.17;
const CANNON_EVERY: f64 = 5.0;
const FORGETS: f64 = 10.0;
/// Whoever is so near to where it hits, or to the beam, takes so much.
const HIT_REACH: f64 = 128.0;
const BEAM_REACH: f64 = 32.0;
const CANNON_HARM: f64 = 150.0;
const IN_THE_WALL: f64 = 96.0;

/// A blast has to be this near to its body. What a rocket of the player takes from somebody else.
const BLAST_REACH: f64 = 128.0;
const ROCKET: f64 = 100.0;
const FLINCHES: f64 = 1.2;
const FLINCHES_BIG: f64 = 2.83;
const FALLS_AFTER: f64 = 2.0;
const LIES: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Gun {
    /// Until this step.
    Rests(u64),
    /// Since when, and where the bullets have begun to run.
    Shoots(u64, DVec3),
}
keep!(
    enum Gun {
        Rests(until),
        Shoots(since, from),
    }
);

/// An order for the big gun.
#[derive(Clone, Copy, Debug)]
struct Shot {
    target: Id,
    /// When it has seen that last.
    seen: u64,
    /// It is charged in this step.
    ready: Option<u64>,
}
keep!(struct Shot { target, seen, ready });

pub struct Strider {
    is_new: bool,
    /// Where it goes, one place after the other.
    way: VecDeque<DVec3>,
    /// The point of the map to which that leads.
    goal: Option<Id>,
    speed: f64,
    /// Lower than its points by so much.
    crouch: f64,
    is_crouched: bool,
    gun: Gun,
    shot: Option<Shot>,
    /// The big gun can shoot again.
    next: u64,
    /// It does not shoot until this step: something has hurt it.
    silent: u64,
    thinks: u64,
    half: bool,
    dies: Option<u64>,
    /// `body_height`, and the small gun to the left and up, a step ago and now.
    dials: [[f64; 3]; 2],
}
keep!(struct Strider {
    is_new, way, goal, speed, crouch, is_crouched, gun, shot, next, silent, thinks, half, dies, dials,
});

impl Strider {
    pub fn new() -> Self {
        Self {
            is_new: true,
            way: VecDeque::new(),
            goal: None,
            speed: 0.0,
            crouch: 0.0,
            is_crouched: false,
            gun: Gun::Rests(0),
            shot: None,
            next: 0,
            silent: 0,
            thinks: 0,
            half: false,
            dies: None,
            dials: [[TALL, 0.0, 0.0]; 2],
        }
    }

    pub fn dials(&self, share: f64) -> Vec<(&'static str, f64)> {
        let [before, now] = self.dials;
        let [height, left, up] = [0, 1, 2].map(|n| before[n] + (now[n] - before[n]) * share);
        vec![
            ("body_height", height),
            ("minigunyaw", -left),
            ("minigunpitch", -up),
        ]
    }
}

impl Game {
    pub(super) fn tell_strider(
        &mut self,
        id: Id,
        strider: &mut Strider,
        input: &str,
        parameter: &str,
    ) -> bool {
        match input {
            "settargetpath" => {
                let goal = self.find(parameter).first().copied();
                if let Some(goal) = goal {
                    self.send_strider(id, strider, goal);
                }
            }
            "cleartargetpath" => strider.goal = None,
            "setcannontarget" => {
                let target = self.find(parameter).first().copied();
                strider.shot = target.map(|target| Shot {
                    target,
                    seen: self.now,
                    ready: None,
                });
            }
            "crouch" => strider.is_crouched = true,
            "stand" => strider.is_crouched = false,
            // Nobody has seen what they do.
            "disablecrouchwalk" | "enablecrouchwalk" => {}
            _ => return false,
        }
        true
    }

    // Its way.

    /// To a point of the map, and along the path that begins there.
    pub(super) fn send_strider(&self, id: Id, strider: &mut Strider, goal: Id) {
        let from = self.objects[&id].place.translation;
        let there = self.objects[&goal].place.translation;
        (strider.way, strider.goal) = (self.way_of_strider(from, there), Some(goal));
    }

    fn points_of_striders(&self) -> Vec<DVec3> {
        let all = self.entities.iter();
        let all = all.filter(|own| own.whole("hinttype") == POINT);
        let places = all.filter_map(|own| own.numbers::<3>("origin"));
        places.map(|own| DVec3::from(own.map(f64::from))).collect()
    }

    /// The one that is nearest to a place on the ground.
    pub(super) fn point_above(&self, place: DVec3) -> Option<DVec3> {
        let points = self.points_of_striders().into_iter();
        let far = |own: &DVec3| own.truncate().distance(place.truncate());
        points.min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// Whatever moves, itself for one, may stand before a wall: only what stands for good counts.
    fn gets_through(&self, from: DVec3, to: DVec3) -> bool {
        let start = from - DVec3::Z * GETS_THROUGH.height / 2.0;
        self.world.is_open_for(GETS_THROUGH, start, to - from)
    }

    /// From point to point to a place, the shortest way. Straight there if there is none.
    fn way_of_strider(&self, from: DVec3, to: DVec3) -> VecDeque<DVec3> {
        let mut points = self.points_of_striders();
        points.extend([from, to]);
        let (start, end) = (points.len() - 2, points.len() - 1);
        let mut best = vec![(f64::INFINITY, start); points.len()];
        best[start].0 = 0.0;
        // Lengths in hundredths of a unit: they have an order.
        let mut open = BinaryHeap::from([(Reverse(0), start)]);
        while let Some((Reverse(far), at)) = open.pop() {
            if at == end {
                break;
            }
            if far as f64 / 100.0 > best[at].0 + 0.02 {
                continue;
            }
            for next in 0..points.len() {
                let step = points[at].distance(points[next]);
                let far = best[at].0 + step;
                if step > NEXT_WITHIN || far >= best[next].0 || next == at {
                    continue;
                }
                let look = || self.gets_through(points[at], points[next]);
                let is_open = if at < start && next < start {
                    let mut known = self.passages.borrow_mut();
                    *known.entry([at, next]).or_insert_with(look)
                } else {
                    look()
                };
                debug_assert_eq!(is_open, look(), "{at} to {next} has changed");
                if is_open {
                    best[next] = (far, at);
                    open.push((Reverse((far * 100.0) as u64), next));
                }
            }
        }
        let mut way = VecDeque::from([to]);
        let mut at = end;
        while best[end].0.is_finite() && best[at].1 != start {
            at = best[at].1;
            way.push_front(points[at]);
        }
        way
    }

    /// To the nearest of its points from which a place can be seen.
    fn look_from_elsewhere(&self, strider: &mut Strider, own: DVec3, there: DVec3) {
        let mut points = self.points_of_striders();
        points.retain(|point| point.distance(there) < RANGE && point.distance(own) > IS_THERE);
        points.sort_by(|a, b| a.distance(own).total_cmp(&b.distance(own)));
        let point = points.into_iter().find(|own| self.is_visible(*own, there));
        if let Some(point) = point {
            strider.way = self.way_of_strider(own, point);
        }
    }

    /// One step of it.
    pub(super) fn walk_strider(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        strider: &mut Strider,
        player: &Player,
    ) {
        strider.dials[0] = strider.dials[1];
        if let Some(end) = strider.dies {
            if self.now >= end {
                self.drop_strider(id);
            }
            return;
        }
        if std::mem::take(&mut strider.is_new) {
            let entity = self.objects[&id].entity;
            let first = self.entities[entity].name("target");
            let first = self
                .find(&first)
                .first()
                .copied()
                .filter(|_| !first.is_empty());
            if let Some(first) = first.filter(|_| strider.goal.is_none()) {
                self.send_strider(id, strider, first);
            }
        }
        let foe = enemy.senses.foe;
        let seen = foe.filter(|foe| foe.is_seen);
        let own = self.objects[&id].place.translation;
        if strider.way.is_empty()
            && let Some(goal) = strider.goal.take()
        {
            // On to the next point of the path.
            self.fire(goal, "OnPass", "", id);
            if let Some(next) = self.point_after(goal) {
                self.send_strider(id, strider, next);
            }
        }
        if strider.goal.is_none() && self.now >= strider.thinks {
            strider.thinks = self.now + steps(THINKS_EVERY);
            let is_lost = |foe: &super::senses::Foe| self.now >= foe.seen + steps(LOSES);
            if let Some(foe) = foe.filter(is_lost)
                && strider.way.is_empty()
            {
                self.without(id, |game| game.look_from_elsewhere(strider, own, foe.place));
            }
        }
        let prey = seen.map(|foe| {
            let [min, max] = self.box_around(foe.id, player);
            min.midpoint(max)
        });
        let target = strider.shot.and_then(|shot| self.objects.get(&shot.target));
        let looks = target.map(|own| own.place.translation).or(prey);
        self.move_strider(id, enemy, strider, looks, seen.is_some());
        self.use_cannon_of_strider(id, strider, player);
        self.use_gun_of_strider(id, enemy, strider, prey, player);
        let mover = self.objects.get(&id).and_then(|own| own.mover);
        if let Some(mover) = mover
            && !player.is_apart()
            && self.world.is_solid(mover)
            && (self.world)
                .meet(mover, player.body(), player.feet(), DVec3::ZERO)
                .is_some()
        {
            self.give_way(id, mover);
        }
    }

    fn move_strider(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        strider: &mut Strider,
        looks: Option<DVec3>,
        sees: bool,
    ) {
        let time = TICK.as_secs_f64();
        let place = self.objects[&id].place;
        // Its points are for one that stands upright.
        let own = place.translation + DVec3::Z * strider.crouch;
        let far: f64 = {
            let ends = std::iter::once(own).chain(strider.way.iter().copied());
            let ends: Vec<_> = ends.collect();
            ends.windows(2).map(|pair| pair[0].distance(pair[1])).sum()
        };
        let top = if sees { STALKS } else { WALKS };
        let wanted = top.min((2.0 * GAINS * far).sqrt());
        strider.speed += (wanted - strider.speed).clamp(-GAINS * time, GAINS * time);
        let mut there = own;
        let mut left = strider.speed * time;
        while let Some(next) = strider.way.front().copied() {
            let way = next - there;
            if way.length() > left.max(0.01) {
                there += way.normalize_or_zero() * left;
                break;
            }
            left -= way.length();
            there = next;
            strider.way.pop_front();
        }
        let moved = there - own;
        let change = (TALL - LOW) / CROUCHES * time;
        let wanted = if strider.is_crouched { TALL - LOW } else { 0.0 };
        strider.crouch += (wanted - strider.crouch).clamp(-change, change);

        let ahead = if moved.truncate().length() > 0.01 {
            Some(moved)
        } else {
            looks.map(|looks| looks - own)
        };
        let yaw = yaw_of(&place);
        let turn = ahead.map_or(0.0, |way| {
            let wanted = way.y.atan2(way.x).to_degrees();
            shortest(wanted - yaw).clamp(-TURNS * time, TURNS * time)
        });
        let there = there - DVec3::Z * strider.crouch;
        let next = standing(yaw + turn, there);
        if next != place {
            self.shift(id, next);
        }
        let ground = self.without_people(|game| {
            game.trace(BULLET, there, DVec3::NEG_Z * 2.0 * TALL)
                .map_or(there.z - TALL, |own| own.place.z)
        });
        strider.dials[1][0] = (there.z - ground).clamp(LOW, TALL);
        let shows = if strider.speed > 1.0 && moved != DVec3::ZERO {
            "walk_all"
        } else {
            "idle01"
        };
        self.keep_showing(enemy, shows);
        // A foot comes down.
        if shows == "walk_all" && self.happens(id, enemy, &["1", "2", "3"], 0.0) {
            self.utter(id, STEPS);
        }
    }

    // The guns.

    fn use_cannon_of_strider(&mut self, id: Id, strider: &mut Strider, player: &Player) {
        let Some(mut shot) = strider.shot else {
            return;
        };
        let Some(target) = self.objects.get(&shot.target) else {
            strider.shot = None;
            return;
        };
        let there = target.place.translation;
        let gun = self.objects[&id].place.transform_point3(CANNON);
        let met = self.without(id, |game| game.trace(BULLET, gun, there - gun));
        if met.is_none_or(|met| met.place.distance(there) < IN_THE_WALL) {
            shot.seen = self.now;
        }
        if self.now >= shot.seen + steps(FORGETS) {
            self.note_once(id, "never sees what its cannon shall hit");
            strider.shot = None;
            return;
        }
        match shot.ready {
            None if shot.seen == self.now && self.now >= strider.next => {
                shot.ready = Some(self.now + steps(CHARGE));
                self.utter(id, CHARGES);
            }
            Some(ready) if self.now == ready => {
                self.utter(id, SHOOTS);
                self.gesture(id, "gesture_shoot");
            }
            Some(ready) if self.now >= ready + steps(BEAM_AT) => {
                strider.shot = None;
                strider.next = self.now + steps(CANNON_EVERY);
                self.fire_cannon_of_strider(id, shot.target, [gun, there], player);
                return;
            }
            _ => {}
        }
        strider.shot = Some(shot);
    }

    /// Its target is gone at once, and whoever is near to it or to the beam is hurt.
    fn fire_cannon_of_strider(
        &mut self,
        id: Id,
        target: Id,
        [gun, there]: [DVec3; 2],
        player: &Player,
    ) {
        self.traces.push(([gun, there], self.now));
        let blow = |amount: f64| Blow {
            amount,
            kind: harm::BLAST,
            from: Some(gun),
            at: Some(there),
            by: id,
        };
        self.hurt(target, blow(1e6));
        let way = there - gun;
        let is_met = |game: &Self, who: Id| {
            let [min, max] = game.box_around(who, player);
            let share = (min.midpoint(max) - gun).dot(way) / way.length_squared().max(1.0);
            let on_beam = gun + way * share.clamp(0.0, 1.0);
            let near = |place: DVec3, reach: f64| place.distance(place.clamp(min, max)) < reach;
            near(there, HIT_REACH) || near(on_beam, BEAM_REACH)
        };
        let others = self.people.iter().copied().filter(|own| *own != id);
        let mut met: Vec<_> = others.filter(|own| is_met(self, *own)).collect();
        if !player.is_flying() && is_met(self, PLAYER) {
            met.push(PLAYER);
        }
        for who in met {
            self.hurt(who, blow(CANNON_HARM));
        }
    }

    fn use_gun_of_strider(
        &mut self,
        id: Id,
        enemy: &Enemy,
        strider: &mut Strider,
        prey: Option<DVec3>,
        player: &Player,
    ) {
        let place = self.objects[&id].place;
        let muzzle = place.transform_point3(GUN);
        let is_busy = strider.shot.is_some_and(|shot| shot.ready.is_some());
        let prey = prey.filter(|own| {
            let is_near = own.distance(muzzle) < RANGE;
            is_near && self.now >= strider.silent && !is_busy
        });
        let foe = enemy.senses.foe;
        let (Some(prey), Some(foe)) = (prey, foe) else {
            if matches!(strider.gun, Gun::Shoots(..)) {
                strider.gun = Gun::Rests(self.now + steps(RESTS));
            }
            return;
        };
        let (since, from) = match strider.gun {
            Gun::Rests(until) if self.now < until => (self.now, prey),
            Gun::Rests(_) => {
                let way = (prey - muzzle).with_z(0.0).normalize_or(DVec3::X);
                let side = if self.random() < 0.5 { 1.0 } else { -1.0 };
                let from = prey + DVec3::Z.cross(way) * side * RUNS_FROM;
                strider.gun = Gun::Shoots(self.now, from);
                (self.now, from)
            }
            Gun::Shoots(since, from) => (since, from),
        };
        let age = crate::seconds(self.now - since);
        let aim = from.lerp(prey, (age / RUNS_FOR).min(1.0));
        let way = place.inverse().transform_vector3(aim - muzzle);
        let left = way.y.atan2(way.x).to_degrees();
        let up = way.z.atan2(way.truncate().length()).to_degrees() - GUN_POINTS;
        strider.dials[1][1] = wrapped(left).clamp(-GUN_TURNS[0], GUN_TURNS[0]);
        strider.dials[1][2] = up.clamp(-GUN_TURNS[1], GUN_TURNS[1]);
        if !matches!(strider.gun, Gun::Shoots(..)) {
            return;
        }
        if age >= BURST {
            strider.gun = Gun::Rests(self.now + steps(RESTS));
            return;
        }
        if !(self.now - since).is_multiple_of(steps(1.0 / SHOTS)) {
            return;
        }
        let name = if foe.id == PLAYER {
            "sk_npc_dmg_strider_to_plr"
        } else {
            "sk_npc_dmg_strider"
        };
        let amount = number(&self.arms.skill, name);
        self.utter(id, GUN_SHOOTS);
        let now = crate::seconds(self.now);
        if let Some(object) = self.objects.get_mut(&id) {
            object.told.shot = Some(now);
        }
        let way = (aim - muzzle).normalize_or_zero() * RANGE;
        self.fly_bullet(id, enemy, [muzzle, way], amount, player);
    }

    // Its wounds.

    /// Only explosions near its body count, and the ball of the AR2: so many rockets, whatever they take.
    pub(super) fn wound_strider(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        strider: &mut Strider,
        blow: Blow,
    ) {
        if strider.dies.is_some() {
            return;
        }
        self.fire(id, "OnDamaged", "", blow.by);
        let body = self.objects[&id].place.translation;
        let rockets = if blow.kind & harm::DISSOLVE != 0 {
            1.0
        } else if blow.kind & harm::BLAST != 0
            && blow
                .from
                .is_some_and(|from| from.distance(body) < BLAST_REACH)
        {
            blow.amount / ROCKET
        } else {
            return;
        };
        let full = self.full_health(enemy);
        let number_of = match self.difficulty {
            Difficulty::Easy => "sk_strider_num_missiles1",
            Difficulty::Usual => "sk_strider_num_missiles2",
            Difficulty::Hard => "sk_strider_num_missiles3",
        };
        let most = number(&self.arms.skill, number_of).max(1.0);
        let left = enemy.health.unwrap_or(full) - full / most * rockets;
        enemy.health = Some(left);
        // Sums of thirds and sevenths do not end at 0.
        if left <= 0.01 {
            strider.dies = Some(self.now + steps(FALLS_AFTER));
            self.utter(id, DIES);
            self.gesture(id, "gesture_death");
            self.fire(id, "OnDeath", "", blow.by);
            return;
        }
        let is_half = left <= full / 2.0;
        let (movement, time) = if is_half && !strider.half {
            self.fire(id, "OnHalfHealth", "", blow.by);
            ("flinch_gesture_big", FLINCHES_BIG)
        } else {
            ("flinch_gesture", FLINCHES)
        };
        strider.half = is_half;
        if self.now >= strider.silent {
            self.utter(id, CRIES);
            self.gesture(id, movement);
        }
        strider.silent = self.now + self.length_of(id, movement, time);
        strider.gun = Gun::Rests(strider.silent);
    }

    /// Its body falls to the ground.
    fn drop_strider(&mut self, id: Id) {
        let place: DAffine3 = self.objects[&id].place;
        self.utter(id, FALLS);
        self.remove(id, false);
        if let Some(body) = self.make_marked(STRIDER_BODY, place) {
            self.debris.insert(body, self.now + steps(LIES));
        }
    }
}
