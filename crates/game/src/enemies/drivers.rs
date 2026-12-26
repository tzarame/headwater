//! Whoever sits in an APC: nobody sees him. He takes the orders of the map, points the gun and lets rockets fly.
//! `docs/behaviour/helicopter.md`, 6.3 to 6.5. How the car itself moves is in `apc`.
//!
//! What it leaves open is decided here: the first rocket comes as soon as the first burst can.

use glam::DVec3;
use headwater_movement::{Player, TICK};
use headwater_world::enemies::{APC, MISSILE};
use headwater_world::items::ROCKET;
use headwater_world::keep;

use super::Enemy;
use crate::Game;
use crate::boat::wrapped;
use crate::object::{Id, Keys};
use crate::rockets::{Rocket, Seeks};
use crate::signals::steps;
use crate::{Event, Kind};

/// The first one shoots, the other one only drives.
pub const DRIVERS: [&str; 2] = ["npc_apcdriver", "npc_vehicledriver"];
/// He sits so high above the place of his car, just above its roof.
pub const ABOVE_CAR: f64 = 144.0;

const FIRES: &str = "PropAPC.FireCannon";
const LAUNCHES: &str = "PropAPC.FireRocket";
pub const SOUNDS: [&str; 5] = [
    FIRES,
    LAUNCHES,
    "Missile.Ignite",
    "Missile.Accelerate",
    "Missile.ShotDown",
];

/// Bits of `spawnflags`.
const SEES_FAR: u32 = 4;
const HAS_NO_ROCKETS: u32 = 65_536;
const HAS_NO_GUN: u32 = 131_072;
const SEES: [f64; 2] = [4000.0, 6000.0];

/// The gun, in the space of its car, and how far its muzzle is before that.
const GUN: DVec3 = DVec3::new(-15.0, -8.0, 106.0);
const BARREL: f64 = 53.0;
const UP_AND_DOWN: f64 = 45.0;
/// Degrees in a second. It shoots so long after it has come as near to its aim as this.
const TURNS: f64 = 60.0;
const POINTS_WITHIN: f64 = 5.0;
const TAKES_AIM: f64 = 0.5;
/// So many bullets in a burst, how long that takes, and how long it rests then.
const SHOTS: u64 = 8;
const BURST: f64 = 1.0;
const RESTS: f64 = 1.5;
const HARM: f64 = 3.0;
const SPREAD: f64 = 3.0;

const LAUNCHES_FROM: DVec3 = DVec3::new(0.0, 52.0, 76.0);
const LAUNCHES_EVERY: f64 = 5.0;
/// Up and ahead, each in units in a second.
const RISES: f64 = 300.0;

pub struct Driver {
    pub(super) car: Option<Id>,
    /// Since when he sees his foe, and since when the gun points there.
    sees: Option<u64>,
    points: Option<u64>,
    /// Where his foe was when he has seen it last.
    there: DVec3,
    /// When the burst has begun, and when the next one can.
    shoots: Option<u64>,
    next: u64,
    next_rocket: u64,
}
keep!(struct Driver { car, sees, points, there, shoots, next, next_rocket });

impl Driver {
    pub fn new() -> Self {
        Self {
            car: None,
            sees: None,
            points: None,
            there: DVec3::ZERO,
            shoots: None,
            next: 0,
            next_rocket: 0,
        }
    }
}

/// How far he sees.
pub fn sight(flags: u32) -> f64 {
    SEES[usize::from(flags & SEES_FAR != 0)]
}

impl Game {
    pub(super) fn tell_driver(
        &mut self,
        id: Id,
        driver: &Driver,
        input: &str,
        parameter: &str,
    ) -> bool {
        // Orders can come before he sits there.
        let car = driver.car.or_else(|| self.car_of(id));
        car.is_some_and(|car| self.tell_way(car, id, input, parameter))
    }

    fn car_of(&self, driver: Id) -> Option<Id> {
        let name = self.entities[self.objects[&driver].entity].name("vehicle");
        let all = self.find(&name).into_iter();
        let mut all = all.filter(|_| !name.is_empty());
        all.find(|id| self.objects[id].class == APC)
    }

    /// One step of his. `apc` lets the car drive.
    pub(super) fn man_apc(&mut self, id: Id, enemy: &Enemy, driver: &mut Driver, player: &Player) {
        let Some(car) = driver.car.filter(|car| self.apcs.contains_key(car)) else {
            return;
        };
        // He does nothing while a ship carries them.
        if self.objects[&car].parent.is_some() || enemy.breed.class != DRIVERS[0] {
            return;
        }
        let foe = enemy.senses.foe.filter(|foe| foe.is_seen);
        if let Some(foe) = foe {
            let [min, max] = self.box_around(foe.id, player);
            driver.there = min.midpoint(max);
            driver.sees.get_or_insert(self.now);
        } else {
            driver.sees = None;
        }
        if enemy.flags & HAS_NO_GUN == 0 {
            self.use_gun_of_apc(id, enemy, driver, car, player);
        }
        let is_ready = |since: u64| self.now >= since + steps(TAKES_AIM);
        if let Some(foe) = foe
            && enemy.flags & HAS_NO_ROCKETS == 0
            && self.now >= driver.next_rocket
            && driver.sees.is_some_and(is_ready)
        {
            driver.next_rocket = self.now + steps(LAUNCHES_EVERY);
            self.launch_from_apc(car, foe.id, driver.there);
        }
    }

    fn use_gun_of_apc(
        &mut self,
        id: Id,
        enemy: &Enemy,
        driver: &mut Driver,
        car: Id,
        player: &Player,
    ) {
        let place = self.objects[&car].place;
        let gun = place.transform_point3(GUN);
        let way = place.inverse().transform_vector3(driver.there - gun);
        let has_aim = driver.sees.is_some() || driver.shoots.is_some();
        let Some(apc) = self.apcs.get_mut(&car) else {
            return;
        };
        let most = TURNS * TICK.as_secs_f64();
        let mut is_there = false;
        if has_aim {
            let left = (-way.x).atan2(way.y).to_degrees();
            let up = way.z.atan2(way.truncate().length()).to_degrees();
            let off = [
                wrapped(left - apc.aim[0]),
                up.clamp(-UP_AND_DOWN, UP_AND_DOWN) - apc.aim[1],
            ];
            apc.aim[0] = wrapped(apc.aim[0] + off[0].clamp(-most, most));
            apc.aim[1] += off[1].clamp(-most, most);
            is_there = wrapped(left - apc.aim[0]).abs() <= POINTS_WITHIN
                && (up - apc.aim[1]).abs() <= POINTS_WITHIN;
        }
        let [left, up] = apc.aim.map(f64::to_radians);
        if is_there && driver.sees.is_some() {
            driver.points.get_or_insert(self.now);
        } else {
            driver.points = None;
        }
        let is_ready = |since: u64| self.now >= since + steps(TAKES_AIM);
        if driver.shoots.is_none() && self.now >= driver.next && driver.points.is_some_and(is_ready)
        {
            driver.shoots = Some(self.now);
        }
        let Some(since) = driver.shoots else {
            return;
        };
        let every = steps(BURST) / SHOTS;
        let shot = self.now - since;
        if shot >= every * SHOTS {
            driver.shoots = None;
            driver.next = self.now + steps(RESTS);
            return;
        }
        if !shot.is_multiple_of(every) {
            return;
        }
        let ahead = DVec3::new(-left.sin() * up.cos(), left.cos() * up.cos(), up.sin());
        let ahead = place.transform_vector3(ahead);
        let muzzle = gun + ahead * BARREL;
        self.tell(car, Event::Plays(FIRES.to_owned()));
        let now = crate::seconds(self.now);
        if let Some(object) = self.objects.get_mut(&car) {
            object.told.shot = Some(now);
        }
        let way = self.scatter(ahead, SPREAD);
        self.without(car, |game| {
            game.fly_bullet(id, enemy, [muzzle, way], HARM, player);
        });
    }

    /// A rocket for his foe, or for what the map wants to be hit while it is there.
    fn launch_from_apc(&mut self, car: Id, foe: Id, there: DVec3) {
        let place = self.objects[&car].place;
        let from = place.transform_point3(LAUNCHES_FROM);
        let ahead = place.transform_vector3(DVec3::Y).with_z(0.0);
        let velocity = ahead.normalize_or(DVec3::Y) * RISES + DVec3::Z * RISES;
        let Some(id) = self.make_marked(MISSILE, crate::rockets::flying(from, velocity)) else {
            return;
        };
        let (foe, there) = match self.hinted(car, there) {
            Some(target) => (target, self.objects[&target].place.translation),
            None => (foe, there),
        };
        self.set_solid(id, false);
        if let Some(object) = self.objects.get_mut(&id) {
            debug_assert_eq!(object.class, ROCKET);
            object.kind = Kind::Rocket(Rocket::of_apc(
                car,
                velocity,
                self.now,
                Seeks::new(foe, there),
            ));
        }
        self.acting.insert(id);
        self.tell(car, Event::Plays(LAUNCHES.to_owned()));
    }

    /// `info_apc_missile_hint`: what a rocket has to hit if its foe is inside of that brush.
    fn hinted(&self, car: Id, there: DVec3) -> Option<Id> {
        let name = self.entities[self.objects[&car].entity].name("missilehint");
        let hints = self.find(&name).into_iter().filter(|_| !name.is_empty());
        let mut targets = hints.filter_map(|hint| {
            let object = &self.objects[&hint];
            let [min, max] = self.world.bounds(object.mover?);
            let is_inside = there.cmpge(min).all() && there.cmple(max).all();
            let target = self.entities[object.entity].name("target");
            self.find(&target).first().copied().filter(|_| is_inside)
        });
        targets.next()
    }
}
