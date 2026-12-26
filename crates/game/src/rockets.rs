//! The rocket of the launcher: it lights a moment after it has left, turns to where the laser of the player
//! points, and explodes at the first touch. `docs/behaviour/weapons.md`, section 4.10.
//!
//! What it leaves open is decided here: in water it goes out like one that was shot down, and falls.

use glam::{DAffine3, DQuat, DVec3};
use headwater_movement::{PLACEHOLDERS, Player, TICK};
use headwater_world::decisions::{
    LEAVES_HAND, ROCKET_FORGETS, ROCKET_GETS_FAST, ROCKET_LIGHTS, ROCKET_LIVES, ROCKET_REACH,
    ROCKET_ROOM, ROCKET_SPEEDS, ROCKET_TURNS,
};
use headwater_world::items::ROCKET;
use headwater_world::keep;
use headwater_world::particles::{self, Source};

use crate::Game;
use crate::bolts::turned;
use crate::damage::{Blow, harm};
use crate::enemies::crosses;
use crate::grenades::{Charge, EXPLODES};
use crate::kit::number;
use crate::object::{Id, Kind, PLAYER};
use crate::signals::steps;
use crate::sounds::Event;
use crate::weapons::BULLET;

const LIGHTS: &str = "Missile.Ignite";
const FLIES: &str = "Missile.Accelerate";
const FALLS: &str = "Missile.ShotDown";
pub const SOUNDS: [&str; 3] = [LIGHTS, FLIES, FALLS];

#[derive(Default)]
pub struct Rocket {
    pub velocity: DVec3,
    since: u64,
    pub by: Id,
    /// It does not burn any more and only falls.
    is_out: bool,
    /// One of an APC looks for its way by itself.
    seeks: Option<Seeks>,
    /// One of an `npc_launcher` has its way.
    course: Option<Course>,
}
keep!(struct Rocket { velocity, since, by, is_out, seeks, course });

/// How a rocket of an `npc_launcher` flies (`docs/behaviour/enemies.md`, 5.2): from point to point, and at the last
/// one it explodes.
pub struct Course {
    /// The next one is the last here.
    pub points: Vec<DVec3>,
    pub speed: f64,
    pub harm: f64,
    pub reach: f64,
    pub smokes: bool,
}
keep!(struct Course { points, speed, harm, reach, smokes });

/// Whom a rocket of an APC follows (`docs/behaviour/helicopter.md`, 6.3 and 6.5).
#[derive(Clone, Copy)]
pub struct Seeks {
    foe: Id,
    /// A wall has once been in between. Then it flies to where its foe was before.
    is_lost: bool,
    there: DVec3,
    /// A bullet has met it.
    is_struck: bool,
}
keep!(struct Seeks { foe, is_lost, there, is_struck });

impl Seeks {
    pub fn new(foe: Id, there: DVec3) -> Self {
        Self {
            foe,
            is_lost: false,
            there,
            is_struck: false,
        }
    }
}

/// It rises for so long, flies on as fast as this then, turns by so many degrees in a second and explodes in the
/// end. Its harm reaches this far.
const RISES_FOR: f64 = 1.0;
const SEEKS_WITH: f64 = 700.0;
const SEEKS_TURNS: f64 = 120.0;
const SEEKS_FOR: f64 = 8.0;
const SEEKS_REACH: f64 = 200.0;
/// Our own: a bullet that passes as near as this has met it. It is twice as thick as its model, for it is fast.
const IS_MET: f64 = 8.0;

/// The place of something that flies there with its nose ahead.
pub fn flying(place: DVec3, velocity: DVec3) -> DAffine3 {
    DAffine3 {
        matrix3: turned(velocity),
        translation: place,
    }
}

impl Rocket {
    pub fn of_apc(by: Id, velocity: DVec3, since: u64, seeks: Seeks) -> Self {
        Self {
            velocity,
            since,
            by,
            seeks: Some(seeks),
            ..Self::default()
        }
    }

    pub fn of_launcher(by: Id, since: u64, course: Course) -> Self {
        Self {
            since,
            by,
            course: Some(course),
            ..Self::default()
        }
    }

    pub fn burns(&self) -> bool {
        !self.is_out
    }

    /// What it leaves behind itself while it burns.
    pub(crate) fn trail(&self, id: Id, place: DAffine3, now: u64) -> Option<Source<'static>> {
        let lights = if self.course.is_some() {
            0.0
        } else {
            ROCKET_LIGHTS
        };
        let since = self.since + steps(lights);
        let smokes = self.course.as_ref().is_none_or(|own| own.smokes);
        (self.burns() && smokes && now >= since).then(|| Source {
            id: u64::from(id),
            ..Source::new(particles::ROCKET, place, crate::seconds(since))
        })
    }
}

impl Game {
    /// A rocket leaves from before these eyes. `None` if there was no room and it has exploded at once.
    pub(crate) fn launch_rocket(
        &mut self,
        by: Id,
        eyes: DVec3,
        ahead: DVec3,
        player: &Player,
    ) -> Option<Id> {
        let velocity = ahead * ROCKET_SPEEDS[0];
        if let Some(strike) = self.trace(BULLET, eyes, ahead * ROCKET_ROOM) {
            let own = Rocket {
                velocity,
                by,
                ..Rocket::default()
            };
            self.blow_up(&own, strike.place, strike.thing.map(|own| own.0), player);
            return None;
        }
        let place = flying(eyes + ahead * LEAVES_HAND, velocity);
        let id = self.make(ROCKET, place)?;
        self.set_solid(id, false);
        if let Some(object) = self.objects.get_mut(&id) {
            object.kind = Kind::Rocket(Rocket {
                velocity,
                since: self.now,
                by,
                ..Rocket::default()
            });
        }
        self.acting.insert(id);
        Some(id)
    }

    /// One step of the flight of one that an APC has launched.
    fn fly_missile(&mut self, id: Id, rocket: &mut Rocket, mut seeks: Seeks, player: &Player) {
        let from = self.objects[&id].place.translation;
        let age = crate::seconds(self.now - rocket.since);
        if self.now == rocket.since + 1 {
            self.tell(id, Event::Plays(LIGHTS.to_owned()));
            self.tell(id, Event::Hums(FLIES.to_owned()));
        }
        if age >= SEEKS_FOR || seeks.is_struck || self.is_wet(from) {
            self.remove(id, false);
            self.blow_up(rocket, from, None, player);
            return;
        }
        // It begins inside of its car.
        let car = rocket.by;
        let has_car = self.objects.contains_key(&car);
        if !seeks.is_lost && self.objects.contains_key(&seeks.foe) {
            let [min, max] = self.box_around(seeks.foe, player);
            let there = min.midpoint(max);
            let is_seen = if has_car {
                self.without(car, |game| game.is_visible(from, there))
            } else {
                self.is_visible(from, there)
            };
            if is_seen {
                seeks.there = there;
            }
            seeks.is_lost = !is_seen;
        }
        rocket.seeks = Some(seeks);
        if age >= RISES_FOR {
            let time = TICK.as_secs_f64();
            let ahead = rocket.velocity.normalize_or(DVec3::X);
            let ahead = steer(ahead, seeks.there - from, SEEKS_TURNS * time);
            rocket.velocity = ahead * SEEKS_WITH;
        }
        let way = rocket.velocity * TICK.as_secs_f64();
        let met = if has_car {
            self.without(car, |game| game.trace(BULLET, from, way))
        } else {
            self.trace(BULLET, from, way)
        };
        // Neither the player nor a point that somebody shall shoot at is a wall.
        let is_target = self.targets.contains(&seeks.foe);
        let own = self.box_around(if is_target { seeks.foe } else { PLAYER }, player);
        let at_foe = crosses(own, from, way).filter(|_| is_target || !player.is_flying());
        let is_nearer = |share: f64| {
            let far = met.map_or(f64::INFINITY, |met| met.place.distance(from));
            share * way.length() < far
        };
        if let Some(share) = at_foe.filter(|share| is_nearer(*share)) {
            self.remove(id, false);
            self.blow_up(rocket, from + way * share, None, player);
        } else if let Some(met) = met {
            self.remove(id, false);
            self.blow_up(rocket, met.place, met.thing.map(|own| own.0), player);
        } else {
            self.put(id, flying(from + way, rocket.velocity));
        }
    }

    /// One step of one of a launcher. Its end is at the last point or before what is in its way.
    fn follow_course(&mut self, id: Id, rocket: &mut Rocket, player: &Player) {
        let Some(course) = &mut rocket.course else {
            return;
        };
        let mut place = self.objects[&id].place.translation;
        let mut left = course.speed * TICK.as_secs_f64();
        // It begins within the gun on which its launcher sits.
        let stand = self.objects.get(&rocket.by).and_then(|own| own.parent);
        let stand = stand
            .map(|(id, _)| id)
            .filter(|id| self.objects.contains_key(id));
        while let Some(next) = course.points.last().copied() {
            let way = (next - place).clamp_length_max(left);
            let met = match stand {
                Some(stand) => self.without(stand, |game| game.trace(BULLET, place, way)),
                None => self.trace(BULLET, place, way),
            };
            rocket.velocity = way.normalize_or(rocket.velocity) * course.speed;
            if let Some(met) = met {
                course.points.clear();
                place = met.place;
                break;
            }
            left -= way.length();
            place += way;
            if place.distance(next) > 0.01 {
                break;
            }
            course.points.pop();
        }
        if !course.points.is_empty() {
            self.put(id, flying(place, rocket.velocity));
            return;
        }
        let charge = Charge {
            amount: course.harm,
            radius: course.reach,
            by: rocket.by,
            without: 0,
            kind: harm::BLAST,
        };
        self.remove(id, false);
        self.explode(
            place - rocket.velocity.normalize_or_zero(),
            charge,
            EXPLODES,
            player,
        );
    }

    /// Bullets of the player let rockets of an APC explode where they are.
    pub(crate) fn shoot_missiles(&mut self, from: DVec3, to: DVec3) {
        for id in self.acting.clone() {
            let place = self.objects[&id].place.translation;
            let way = to - from;
            let share = (place - from).dot(way) / way.length_squared().max(1.0);
            if from.lerp(to, share.clamp(0.0, 1.0)).distance(place) > IS_MET {
                continue;
            }
            self.with_kind(id, |_, kind| {
                if let Kind::Rocket(rocket) = kind
                    && let Some(seeks) = &mut rocket.seeks
                {
                    seeks.is_struck = true;
                }
            });
        }
    }

    /// One step of its flight.
    pub(crate) fn fly_rocket(&mut self, id: Id, rocket: &mut Rocket, player: &Player) {
        if let Some(seeks) = rocket.seeks {
            self.fly_missile(id, rocket, seeks, player);
            return;
        }
        if rocket.course.is_some() {
            self.follow_course(id, rocket, player);
            return;
        }
        let time = TICK.as_secs_f64();
        let mut place = self.objects[&id].place;
        let from = place.translation;
        if rocket.is_out {
            rocket.velocity.z -= PLACEHOLDERS.gravity * time;
        } else {
            let age = crate::seconds(self.now - rocket.since);
            if self.now == rocket.since + steps(ROCKET_LIGHTS) {
                self.tell(id, Event::Plays(LIGHTS.to_owned()));
                self.tell(id, Event::Hums(FLIES.to_owned()));
            }
            if age >= ROCKET_LIVES {
                self.remove(id, false);
                self.blow_up(rocket, from, None, player);
                return;
            }
            let [slow, fast] = ROCKET_SPEEDS;
            let share = ((age - ROCKET_LIGHTS) / ROCKET_GETS_FAST).clamp(0.0, 1.0);
            let ahead = rocket.velocity.normalize_or(DVec3::X);
            let goal = self.laser.filter(|_| rocket.by == PLAYER && share > 0.0);
            let ahead = goal.map_or(ahead, |goal| steer(ahead, goal - from, ROCKET_TURNS * time));
            rocket.velocity = ahead * (slow + (fast - slow) * share);
            if self.is_wet(from) {
                self.quench(id, rocket);
            }
        }
        let way = rocket.velocity * time;
        if let Some(strike) = self.trace(BULLET, from, way) {
            self.remove(id, false);
            if !rocket.is_out {
                self.blow_up(rocket, strike.place, strike.thing.map(|own| own.0), player);
            }
            return;
        }
        place.translation += way;
        place.matrix3 = turned(rocket.velocity);
        let bottom = self.world.bottom();
        if bottom.is_none_or(|bottom| place.translation.z < bottom) {
            self.remove(id, false);
        } else {
            self.put(id, place);
        }
    }

    /// It burns no more.
    pub(crate) fn quench(&mut self, id: Id, rocket: &mut Rocket) {
        rocket.is_out = true;
        self.tell(id, Event::Quiet(FLIES.to_owned()));
        self.tell(id, Event::Plays(FALLS.to_owned()));
    }

    /// Whoever it touches takes all of its harm, all others the less the farther away they are.
    fn blow_up(&mut self, rocket: &Rocket, place: DVec3, met: Option<Id>, player: &Player) {
        let name = if rocket.by == PLAYER {
            "sk_plr_dmg_rpg_round"
        } else {
            "sk_npc_dmg_rpg_round"
        };
        let charge = Charge {
            amount: number(&self.arms.skill, name),
            radius: if rocket.seeks.is_some() {
                SEEKS_REACH
            } else {
                ROCKET_REACH
            },
            by: rocket.by,
            without: 0,
            kind: harm::BLAST | harm::ROCKET,
        };
        // A little away from the wall, or that hides everybody.
        let place = place - rocket.velocity.normalize_or_zero();
        if let Some(met) = met.filter(|met| self.people.contains(met)) {
            let [min, max] = self.box_around(met, player);
            let lost = (min.midpoint(max).distance(place) / charge.radius).min(1.0);
            let blow = Blow {
                amount: charge.amount * lost,
                kind: harm::BLAST,
                from: Some(place),
                at: None,
                by: charge.by,
            };
            self.hurt(met, blow);
        }
        self.explode(place, charge, EXPLODES, player);
        let target = rocket.seeks.map(|seeks| seeks.foe);
        if let Some(target) = target.filter(|own| self.targets.contains(own)) {
            let far = self.objects[&target].place.translation.distance(place);
            let blow = Blow {
                amount: charge.amount * (1.0 - far / charge.radius),
                kind: harm::BLAST,
                from: Some(place),
                at: None,
                by: charge.by,
            };
            self.hurt(target, blow);
        }
    }
}

/// Turns a direction towards a way, by no more than so many degrees.
fn steer(ahead: DVec3, way: DVec3, most: f64) -> DVec3 {
    if way.length() < ROCKET_FORGETS && way.dot(ahead) <= 0.0 {
        return ahead;
    }
    let Some(wanted) = way.try_normalize() else {
        return ahead;
    };
    let angle = ahead.angle_between(wanted);
    let most = most.to_radians();
    if angle <= most {
        return wanted;
    }
    let axis = ahead.cross(wanted).try_normalize();
    let axis = axis.unwrap_or_else(|| ahead.any_orthonormal_vector());
    DQuat::from_axis_angle(axis, most) * ahead
}
