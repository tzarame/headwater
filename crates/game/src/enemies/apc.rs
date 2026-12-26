//! The APC itself: how it drives over the ground, what hurts it, and what is left of it. Its gun and its rockets
//! are those of its driver, see `drivers`. `docs/behaviour/helicopter.md`, section 6.
//!
//! What it leaves open is decided here:
//! - It slows down as much as it needs to get to the next point, which it could circle around otherwise.
//! - No bullets hurt it but those of the gun of the boat.
//! - It explodes like one of its own rockets.
//!
//! shortcut: people who are no enemies of it and stand in its way are not pushed aside. No map has any there.

use glam::{DAffine3, DMat3, DVec3};
use headwater_movement::{Body, Hit, PLACEHOLDERS, Player, TICK, Who};

use headwater_world::enemies::{APC_PIECES, APC_WRECK};
use headwater_world::keep;

use super::Mind;
use super::drivers::{ABOVE_CAR, DRIVERS};
use crate::Game;
use crate::boat::wrapped;
use crate::damage::{Blow, harm};
use crate::decisions::{HIT_EVERY, HIT_UNIT};
use crate::grenades::{Charge, EXPLODES};
use crate::kit::number;
use crate::object::{Id, Keys, Kind, PLAYER, number as read};
use crate::signals::steps;

/// In units in a second, and how that changes in a second. Before a sharp turn it only has half of it.
const FASTEST: f64 = 616.0;
const GAINS: f64 = 200.0;
const BRAKES: f64 = 400.0;
const SHARP: f64 = 30.0;
/// Degrees in a second.
const TURNS: f64 = 60.0;
/// It has passed a point if it is as near as this. Without a first point it takes one within that distance.
const PASSES: f64 = 64.0;
const FINDS_WITHIN: f64 = 256.0;
/// Our own: this slow it can get to every point.
const CRAWLS: f64 = 60.0;

/// Where its wheels are, and from how far above and below them it looks for the ground.
const WHEELS: [[f64; 2]; 4] = [[-53.0, 68.0], [53.0, 68.0], [-53.0, -76.0], [53.0, -76.0]];
const WHEEL: f64 = 28.0;
const LOOKS_FROM: f64 = 60.0;
const LOOKS_TO: f64 = 120.0;
const POINT: Body = Body {
    width: 1.0,
    height: 1.0,
};
/// It leans as far as this, and nearly all of that within this time.
const LEANS: f64 = 30.0;
const LEANS_IN: f64 = 0.3;
/// How far a wheel gets out of its body, and how far the front ones turn.
const SPRINGS: f64 = 5.5;
const STEERS: f64 = 30.0;

/// The part of its body that has to be free ahead of it, how high that begins, and where its nose is.
const HULL: Body = Body {
    width: 120.0,
    height: 60.0,
};
const HULL_FROM: f64 = 40.0;
const NOSE: f64 = 117.0;
const MASS: f64 = 2500.0;
/// It pushes things up to this mass away, and whoever it meets faster than this is hurt.
const PUSHES: f64 = 250.0;
const HURTS_FROM: f64 = 200.0;

/// Its explosion, and what flies away from it.
const BLAST_REACH: f64 = 128.0;
const PIECES_FLY: f64 = 300.0;
const PIECES_LIE: f64 = 30.0;

const YAW: usize = 0;
const PITCH: usize = 1;
const STEER: usize = 2;
const HEIGHTS: usize = 3;
const SPINS: usize = 7;
const DIALS: [&str; 11] = [
    "vehicle_weapon_yaw",
    "vehicle_weapon_pitch",
    "vehicle_steer",
    "vehicle_wheel_fl_height",
    "vehicle_wheel_fr_height",
    "vehicle_wheel_rl_height",
    "vehicle_wheel_rr_height",
    "vehicle_wheel_fl_spin",
    "vehicle_wheel_fr_spin",
    "vehicle_wheel_rl_spin",
    "vehicle_wheel_rr_spin",
];

pub struct Apc {
    health: Option<f64>,
    /// Who has hurt it last.
    by: Id,
    pub(super) driver: Option<Id>,
    is_new: bool,
    /// The point of its path that comes next, and whether it goes there.
    next: Option<Id>,
    goes: bool,
    /// Shares of its highest speed: the most, and the least before a turn.
    most: f64,
    least: f64,
    /// With the brake, or without the engine.
    is_held: bool,
    is_off: bool,
    speed: f64,
    /// How fast it falls.
    falls: f64,
    /// Where the gun points: to the left and up, in degrees.
    pub(super) aim: [f64; 2],
    /// A step ago and now, see [`DIALS`].
    dials: [[f64; 11]; 2],
}
keep!(struct Apc {
    health, by, driver, is_new, next, goes, most, least, is_held, is_off, speed, falls, aim, dials,
});

impl Apc {
    pub fn new() -> Self {
        Self {
            health: None,
            by: PLAYER,
            driver: None,
            is_new: true,
            next: None,
            goes: false,
            most: 1.0,
            least: 0.0,
            is_held: false,
            is_off: false,
            speed: 0.0,
            falls: 0.0,
            aim: [0.0; 2],
            dials: [[0.0; 11]; 2],
        }
    }

    pub fn dials(&self, share: f64) -> Vec<(&'static str, f64)> {
        let [before, now] = self.dials;
        let dials = DIALS.iter().enumerate().map(|(n, name)| {
            let goes_round = n == YAW || n >= SPINS;
            let way = now[n] - before[n];
            let way = if goes_round { wrapped(way) } else { way };
            let value = before[n] + way * share;
            (*name, if goes_round { wrapped(value) } else { value })
        });
        dials.collect()
    }
}

/// Where its nose points, on the level.
fn nose(place: &DAffine3) -> DVec3 {
    let nose = place.transform_vector3(DVec3::Y).with_z(0.0);
    nose.normalize_or(DVec3::Y)
}

impl Game {
    pub(crate) fn tell_apc(&mut self, id: Id, input: &str) -> bool {
        let Some(apc) = self.apcs.get_mut(&id) else {
            return false;
        };
        match input {
            "handbrakeon" => apc.is_held = true,
            "handbrakeoff" => apc.is_held = false,
            "turnoff" => apc.is_off = true,
            "turnon" => apc.is_off = false,
            "destroy" => apc.health = Some(0.0),
            _ => return false,
        }
        true
    }

    /// It hangs on nothing any more.
    pub(super) fn let_apc_fall(&mut self, id: Id) {
        if let Some(apc) = self.apcs.get_mut(&id) {
            apc.falls = f64::MIN_POSITIVE;
        }
    }

    /// Orders for the driver that are about the way.
    pub(super) fn tell_way(&mut self, car: Id, driver: Id, input: &str, parameter: &str) -> bool {
        let share = read(parameter).map(|share| share.clamp(0.0, 1.0));
        let next = match input {
            "startforward" => self.first_point(car, driver),
            "gotopathcorner" => self.find(parameter).first().copied(),
            _ => None,
        };
        let Some(apc) = self.apcs.get_mut(&car) else {
            return false;
        };
        match input {
            "startforward" | "gotopathcorner" => {
                // After a stop it goes on from where it was.
                apc.next = match input {
                    "startforward" => apc.next.or(next),
                    _ => next,
                };
                apc.goes = apc.next.is_some();
            }
            "stop" => apc.goes = false,
            "setdriversmaxspeed" => apc.most = share.unwrap_or(apc.most),
            "setdriversminspeed" => apc.least = share.unwrap_or(apc.least),
            _ => return false,
        }
        true
    }

    fn first_point(&self, car: Id, driver: Id) -> Option<Id> {
        let target = self.entities[self.objects[&driver].entity].name("target");
        if let Some(first) = self.find(&target).first().filter(|_| !target.is_empty()) {
            return Some(*first);
        }
        let from = self.objects[&car].place.translation;
        let near = self.objects.iter().filter_map(|(id, own)| {
            let far = own.place.translation.distance(from);
            (own.class == "path_corner" && far < FINDS_WITHIN).then_some((far, *id))
        });
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|own| own.1)
    }

    pub(super) fn point_after(&self, point: Id) -> Option<Id> {
        if matches!(self.objects.get(&point)?.kind, Kind::Stop(_)) {
            return self.next_stop(point);
        }
        let target = self.entities[self.objects[&point].entity].name("target");
        let next = self.find(&target).first().copied();
        next.filter(|_| !target.is_empty())
    }

    /// Returns whether that is its end.
    pub(crate) fn hurt_apc(&mut self, id: Id, blow: Blow) -> bool {
        let share = if blow.by == PLAYER {
            self.difficulty.share_for_enemy(blow.kind, &self.arms.skill)
        } else {
            1.0
        };
        let full = number(&self.arms.skill, "sk_apc_health");
        let Some(apc) = self.apcs.get_mut(&id) else {
            return false;
        };
        let before = apc.health.unwrap_or(full);
        let is_felt = blow.kind & (harm::BLAST | harm::BOAT_GUN) != 0;
        let left = before - if is_felt { blow.amount * share } else { 0.0 };
        (apc.health, apc.by) = (Some(left), blow.by);
        let driver = apc.driver;
        // Whatever it is that hits it, he notices that.
        if let Some(driver) = driver.filter(|own| self.objects.contains_key(own)) {
            self.fire(driver, "OnDamaged", "", blow.by);
            if blow.by == PLAYER {
                self.fire(driver, "OnDamagedByPlayer", "", blow.by);
            }
            self.with_kind(driver, |game, kind| {
                if let Kind::Enemy(enemy) = kind {
                    game.wake(driver, enemy);
                    game.feel_blow(driver, enemy, blow);
                }
            });
        }
        before > 0.0 && left <= 0.0
    }

    /// One step of all of them.
    pub(crate) fn work_apcs(&mut self, player: &mut Player) {
        for id in self.apcs.keys().copied().collect::<Vec<_>>() {
            let Some(mut apc) = self.apcs.remove(&id) else {
                continue;
            };
            if !self.objects.contains_key(&id) {
                self.dismiss(&apc);
                continue;
            }
            if std::mem::take(&mut apc.is_new) {
                self.take_driver(id, &mut apc);
            }
            if apc.health.is_some_and(|left| left <= 0.0) {
                self.dismiss(&apc);
                self.wreck(id, &apc, player);
                continue;
            }
            apc.dials[0] = apc.dials[1];
            // The one goes to the left, and the other one down.
            (apc.dials[1][YAW], apc.dials[1][PITCH]) = (apc.aim[0], -apc.aim[1]);
            if self.objects[&id].parent.is_none() {
                self.drive_apc(id, &mut apc, player);
            }
            self.apcs.insert(id, apc);
        }
    }

    /// Whoever is to drive it sits there from now on.
    fn take_driver(&mut self, id: Id, apc: &mut Apc) {
        let name = self.objects[&id].name.clone();
        let is_his = |own: &Id| {
            let own = &self.objects[own];
            let entity = &self.entities[own.entity];
            DRIVERS.contains(&&*own.class) && entity.name("vehicle") == name
        };
        let mut all = self.objects.keys().copied();
        let Some(driver) = all.find(is_his).filter(|_| !name.is_empty()) else {
            return;
        };
        let place = self.objects[&id].place;
        let entity = self.objects[&driver].entity;
        if let Some(share) = self.entities[entity].number("drivermaxspeed") {
            apc.most = share.clamp(0.0, 1.0);
        }
        if let Some(share) = self.entities[entity].number("driverminspeed") {
            apc.least = share.clamp(0.0, 1.0);
        }
        self.put(
            driver,
            place * DAffine3::from_translation(DVec3::Z * ABOVE_CAR),
        );
        self.attach(driver, id);
        self.with_kind(driver, |_, kind| {
            if let Kind::Enemy(enemy) = kind
                && let Mind::Driver(own) = &mut enemy.mind
            {
                own.car = Some(id);
            }
        });
        apc.driver = Some(driver);
    }

    fn dismiss(&mut self, apc: &Apc) {
        if let Some(driver) = apc.driver.filter(|own| self.objects.contains_key(own)) {
            self.remove(driver, false);
        }
    }

    /// It explodes. What is left has its name, for the map can take it away by that.
    fn wreck(&mut self, id: Id, apc: &Apc, player: &Player) {
        let object = &self.objects[&id];
        let (place, name) = (object.place, object.name.clone());
        self.fire(id, "OnDeath", "", apc.by);
        self.remove(id, false);
        let middle = place.transform_point3(DVec3::Z * HULL.height);
        let charge = Charge {
            amount: number(&self.arms.skill, "sk_npc_dmg_rpg_round"),
            radius: BLAST_REACH,
            by: apc.by,
            without: 0,
            kind: harm::BLAST,
        };
        self.explode(middle, charge, EXPLODES, player);
        let along = nose(&place) * apc.speed;
        if let Some(wreck) = self.make_marked(APC_WRECK, place) {
            if let Some(object) = self.objects.get_mut(&wreck) {
                object.name.clone_from(&name);
            }
            if !name.is_empty() {
                self.names.insert((name, wreck));
            }
            if let Some(body) = self.objects[&wreck].body {
                self.bodies.set_velocity(body, along, DVec3::ZERO);
            }
            self.burn_piece(wreck);
        }
        let away = (nose(&place) + DVec3::Z).normalize() * PIECES_FLY;
        for model in APC_PIECES {
            let Some(piece) = self.make_marked(model, place) else {
                continue;
            };
            if let Some(body) = self.objects[&piece].body {
                let own = self.bodies.middle(body) - middle;
                let away = (away + own.normalize_or_zero() * PIECES_FLY) / 2.0;
                self.bodies.set_velocity(body, along + away, DVec3::ZERO);
            }
            self.debris.insert(piece, self.now + steps(PIECES_LIE));
        }
    }

    fn drive_apc(&mut self, id: Id, apc: &mut Apc, player: &mut Player) {
        let time = TICK.as_secs_f64();
        let place = self.objects[&id].place;
        let from = place.translation;
        let has_driver = apc
            .driver
            .is_some_and(|own| self.objects.contains_key(&own));
        let mut goal = None;
        while apc.goes && goal.is_none() {
            let next = apc.next.filter(|own| self.objects.contains_key(own));
            let Some(next) = next else {
                (apc.next, apc.goes) = (None, false);
                break;
            };
            let there = self.objects[&next].place.translation;
            if there.truncate().distance(from.truncate()) >= PASSES {
                goal = Some((next, there));
                break;
            }
            self.fire(next, "OnPass", "", id);
            apc.next = self.point_after(next).filter(|own| *own != next);
        }
        let goal = goal.filter(|_| has_driver && !apc.is_held && !apc.is_off);
        if goal.is_none() && apc.speed == 0.0 && apc.falls == 0.0 {
            apc.dials[1][STEER] = 0.0;
            return;
        }

        let ahead = nose(&place);
        let mut turn = 0.0;
        let mut wanted = 0.0;
        if let Some((point, there)) = goal {
            let way = (there - from).with_z(0.0);
            turn = ahead.truncate().angle_to(way.truncate()).to_degrees();
            wanted = self.speed_to(apc, point, way, turn);
        }
        let change = (wanted - apc.speed).clamp(-BRAKES * time, GAINS * time);
        apc.speed = (apc.speed + change).max(0.0);
        if self.is_apc_stopped(id, from, ahead, apc.speed, player) {
            apc.speed = 0.0;
        }
        let turned = turn.clamp(-TURNS * time, TURNS * time);
        let turned = if apc.speed > 1.0 { turned } else { 0.0 };
        let ahead = DMat3::from_rotation_z(turned.to_radians()) * ahead;
        let there = from + ahead * apc.speed * time;

        let (place, heights) = self.stand_apc(id, apc, &place, there, ahead);
        apc.dials[1][STEER] = (-turn / STEERS).clamp(-1.0, 1.0);
        apc.dials[1][HEIGHTS..SPINS].copy_from_slice(&heights);
        let rolls = (apc.speed * time / WHEEL).to_degrees();
        for spin in &mut apc.dials[1][SPINS..] {
            *spin = wrapped(*spin + rolls);
        }
        if place != self.objects[&id].place {
            self.push(id, place, player, true);
        }
    }

    /// How fast it may be on its way to the next point.
    fn speed_to(&self, apc: &Apc, point: Id, way: DVec3, turn: f64) -> f64 {
        let top = FASTEST * apc.most;
        let far = way.length();
        let corner = (top / 2.0).max(FASTEST * apc.least).min(top);
        let there = self.speed_at(point, way, [top, corner], 0.0);
        let brakes = (there * there + 2.0 * BRAKES * (far - PASSES).max(0.0)).sqrt();
        // The circle through both places that begins where its nose points.
        let bends = 2.0 * turn.abs().min(90.0).to_radians().sin() / far.max(1.0);
        let turns = TURNS.to_radians() / bends.max(1e-6);
        let slowest = CRAWLS.min(top);
        top.min(brakes.max(slowest)).min(turns.max(slowest))
    }

    /// How fast it may be at a point to which it comes along `way`: it can still get slower for what follows. That is
    /// so far from the first point that it has looked at.
    fn speed_at(&self, point: Id, way: DVec3, speeds: [f64; 2], gone: f64) -> f64 {
        let [top, corner] = speeds;
        // From there on it can stop in any case.
        if gone > top * top / (2.0 * BRAKES) {
            return top;
        }
        let Some(after) = self.point_after(point).filter(|own| *own != point) else {
            return 0.0;
        };
        let next = self.objects[&after].place.translation - self.objects[&point].place.translation;
        let next = next.with_z(0.0);
        let far = next.length().max(1.0);
        let turn = way.truncate().angle_to(next.truncate()).to_degrees().abs();
        let most = if turn > SHARP { corner } else { top };
        let then = self.speed_at(after, next, speeds, gone + far);
        most.min((then * then + 2.0 * BRAKES * far).sqrt())
    }

    /// Whether something is ahead that it cannot push away. Whoever is there is hurt.
    fn is_apc_stopped(
        &mut self,
        id: Id,
        from: DVec3,
        ahead: DVec3,
        speed: f64,
        player: &Player,
    ) -> bool {
        if speed <= 0.0 {
            return false;
        }
        let far = NOSE - HULL.width / 2.0 + speed * TICK.as_secs_f64();
        let feet = from + DVec3::Z * HULL_FROM;
        let way = ahead * far;
        let to = player.feet() - from;
        let aside = ahead.cross(DVec3::Z).dot(to).abs();
        let reach = player.body().width / 2.0;
        let is_there = ahead.dot(to) > 0.0
            && ahead.dot(to) < NOSE + reach + 1.0
            && aside < HULL.width / 2.0 + reach
            && (-HULL.height..NOSE).contains(&to.z);
        if is_there && !player.is_apart() {
            self.run_over(id, PLAYER, speed);
        }
        let hit = self.meet_with_apc(id, HULL, feet, way);
        let Some(hit) = hit.filter(|hit| hit.normal.z.abs() < 0.5) else {
            return false;
        };
        let Some(other) = hit.mover.and_then(|mover| self.of_mover(mover)) else {
            return true;
        };
        if self.people.contains(&other) {
            self.run_over(id, other, speed);
            return false;
        }
        let blow = Blow {
            amount: MASS * speed / HIT_UNIT,
            kind: harm::CRUSH,
            from: Some(from),
            at: None,
            by: id,
        };
        if self.has_kind(other, |kind| matches!(kind, Kind::Breakable(_))) {
            return !self.hurt(other, blow);
        }
        let body = self.objects[&other].body;
        let body = body.filter(|body| self.bodies.is_loose(*body));
        body.is_none_or(|body| self.bodies.mass(body) > PUSHES)
    }

    /// Walls that hold only the player are none for it.
    fn meet_with_apc(&mut self, id: Id, body: Body, from: DVec3, way: DVec3) -> Option<Hit> {
        self.with_walls_for(Who::Thing, |game| {
            game.without(id, |game| game.world.sweep(body, from, way))
        })
    }

    fn run_over(&mut self, id: Id, who: Id, speed: f64) {
        let pair = [id, who];
        if speed < HURTS_FROM || self.hits.contains_key(&pair) {
            return;
        }
        self.hits.insert(pair, self.now + steps(HIT_EVERY));
        let blow = Blow {
            amount: MASS * speed / HIT_UNIT,
            kind: harm::CRUSH,
            from: Some(self.objects[&id].place.translation),
            at: None,
            by: id,
        };
        self.hurt(who, blow);
    }

    /// Puts it with its wheels on the ground, or lets it fall. Also how far each wheel is out of its body.
    fn stand_apc(
        &mut self,
        id: Id,
        apc: &mut Apc,
        place: &DAffine3,
        there: DVec3,
        ahead: DVec3,
    ) -> (DAffine3, [f64; 4]) {
        let time = TICK.as_secs_f64();
        let right = ahead.cross(DVec3::Z);
        let grounds = WHEELS.map(|[x, y]| {
            let top = there + right * x + ahead * y + DVec3::Z * LOOKS_FROM;
            let way = DVec3::NEG_Z * (LOOKS_FROM + LOOKS_TO);
            let hit = self.meet_with_apc(id, POINT, top, way);
            hit.map(|hit| top + way * hit.share)
        });
        let before = place.transform_vector3(DVec3::Z);
        let mut up = before;
        let mut floor = None;
        if let [Some(fl), Some(fr), Some(rl), Some(rr)] = grounds {
            let along = (fl + fr - rl - rr) / 2.0;
            let across = (fr + rr - fl - rl) / 2.0;
            let plane = across.cross(along).normalize_or(DVec3::Z);
            let angle = DVec3::Z.angle_between(plane);
            let share = (LEANS.to_radians() / angle.max(1e-6)).min(1.0);
            let plane = DVec3::Z.lerp(plane, share).normalize_or(DVec3::Z);
            up = before
                .lerp(plane, 3.0 * time / LEANS_IN)
                .normalize_or(plane);
            floor = Some((fl + fr + rl + rr).z / 4.0);
        }
        let mut origin = there;
        apc.falls += PLACEHOLDERS.gravity * time;
        origin.z -= apc.falls * time;
        if let Some(floor) = floor.filter(|floor| origin.z <= *floor) {
            (origin.z, apc.falls) = (floor, 0.0);
        }
        let front = ahead.reject_from_normalized(up).normalize_or(ahead);
        let turn = DMat3::from_cols(front.cross(up), front, up);
        let place = DAffine3::from_mat3_translation(turn, origin);
        let mut heights = [0.0; 4];
        for ((own, ground), [x, y]) in heights.iter_mut().zip(grounds).zip(WHEELS) {
            let wheel = place.transform_point3(DVec3::new(x, y, 0.0));
            let below = ground.map_or(SPRINGS, |ground| wheel.z - ground.z);
            *own = (below / SPRINGS).clamp(-1.0, 1.0);
        }
        (place, heights)
    }
}
