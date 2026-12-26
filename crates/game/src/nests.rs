//! `func_combine_ball_spawner`: a box in which balls of the Combine fly, until the gravity gun takes one out.
//! Fields of the maps hang on that. `docs/behaviour/map-logic.md`, 3.9.2.
//!
//! What it leaves open is decided here: a ball whose box is gone goes with it, unless the gun holds it.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::TICK;
use headwater_world::items::BALL;
use headwater_world::keep;

use crate::Game;
use crate::balls::Ball;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::signals::steps;

pub const NEST: &str = "func_combine_ball_spawner";

/// Bits of `spawnflags`.
const IS_OFF: u32 = 4096;
const FLIES_ABOUT: u32 = 8192;
/// Damaged maps ask for any number.
const MOST_BALLS: i64 = 32;

pub struct Nest {
    is_on: bool,
    /// All balls that it has made, wherever they are now.
    own: Vec<Id>,
    /// From this step on it makes the next one.
    next: u64,
}
keep!(struct Nest { is_on, own, next });

impl Nest {
    pub fn new(entity: &Entity) -> Self {
        Self {
            is_on: entity.flags() & IS_OFF == 0,
            own: Vec::new(),
            next: 0,
        }
    }
}

impl Game {
    pub(crate) fn tell_nest(&mut self, id: Id, input: &str) -> bool {
        let Some(nest) = self.nests.get_mut(&id) else {
            return false;
        };
        match input {
            "enable" => nest.is_on = true,
            "disable" => nest.is_on = false,
            _ => return false,
        }
        true
    }

    /// The box in which the middle of a ball can be, by how far its walls are from the middle of the box.
    fn room_of_nest(&self, id: Id) -> Option<[DVec3; 2]> {
        let object = self.objects.get(&id)?;
        let radius = self.entities[object.entity].number("ballradius");
        let radius = radius.unwrap_or_default().clamp(0.0, 1000.0);
        let [min, max] = self.world.bounds(object.mover?);
        let middle = min.midpoint(max);
        let half = ((max - min) / 2.0 - radius).max(DVec3::ZERO);
        Some([middle, half])
    }

    fn speeds_of_nest(&self, id: Id) -> [f64; 2] {
        let entity = &self.entities[self.objects[&id].entity];
        ["minspeed", "maxspeed"]
            .map(|key| entity.number(key).unwrap_or_default().clamp(0.0, 3000.0))
    }

    /// How many are inside.
    fn balls_in(&self, nest: Id) -> usize {
        let all = self.acting.iter().filter_map(|id| self.objects.get(id));
        let inside =
            all.filter(|own| matches!(&own.kind, Kind::Ball(ball) if ball.nest == Some(nest)));
        inside.count()
    }

    fn count_of_nest(&self, id: Id) -> usize {
        let entity = &self.entities[self.objects[&id].entity];
        entity.whole("ballcount").clamp(0, MOST_BALLS) as usize
    }

    /// One step of all of them: they make their balls.
    pub(crate) fn work_nests(&mut self) {
        for id in self.nests.keys().copied().collect::<Vec<_>>() {
            let Some(mut nest) = self.nests.remove(&id) else {
                continue;
            };
            if !self.objects.contains_key(&id) {
                continue;
            }
            let count = self.count_of_nest(id);
            let before = nest.own.len();
            nest.own.retain(|own| self.objects.contains_key(own));
            let entity = &self.entities[self.objects[&id].entity];
            let pause = entity.number("ballrespawntime").unwrap_or(-1.0);
            if nest.own.len() < before {
                // Only what has exploded or is lost comes again, and not everywhere.
                nest.next = if pause < 0.0 {
                    u64::MAX
                } else {
                    self.now + steps(pause)
                };
            }
            while nest.is_on && nest.own.len() < count && self.now >= nest.next {
                let Some(ball) = self.make_in_nest(id) else {
                    break;
                };
                nest.own.push(ball);
            }
            self.nests.insert(id, nest);
        }
    }

    fn make_in_nest(&mut self, id: Id) -> Option<Id> {
        let [middle, half] = self.room_of_nest(id)?;
        let place = middle + half * self.anywhere();
        let [slow, fast] = self.speeds_of_nest(id);
        let entity = &self.entities[self.objects[&id].entity];
        let way = if entity.flags() & FLIES_ABOUT != 0 {
            self.anywhere().normalize_or(DVec3::Z)
        } else {
            DVec3::Z
        };
        let speed = slow + (fast - slow) * self.random();
        let ball = self.make(BALL, DAffine3::from_translation(place))?;
        self.set_solid(ball, false);
        if let Some(object) = self.objects.get_mut(&ball) {
            object.kind = Kind::Ball(Ball::in_nest(id, way * speed));
        }
        self.acting.insert(ball);
        Some(ball)
    }

    /// A point of the cube from -1 to 1.
    fn anywhere(&mut self) -> DVec3 {
        DVec3::from([(); 3].map(|()| self.random() * 2.0 - 1.0))
    }

    /// One step of a ball inside. It bounces off the walls of the box, whatever else is there.
    pub(crate) fn hover_ball(&mut self, id: Id, ball: &mut Ball, nest: Id) {
        let Some([middle, half]) = self.room_of_nest(nest) else {
            self.remove(id, false);
            return;
        };
        let place = self.objects[&id].place.translation;
        let mut way = place + ball.velocity * TICK.as_secs_f64() - middle;
        for axis in 0..3 {
            if way[axis].abs() > half[axis] {
                way[axis] = way[axis].clamp(-half[axis], half[axis]);
                ball.velocity[axis] = -ball.velocity[axis].abs() * way[axis].signum();
            }
        }
        self.put_ball(id, middle + way);
    }

    /// The gravity gun has taken a ball out.
    pub(crate) fn leave_nest(&mut self, nest: Id) {
        if self.objects.contains_key(&nest) {
            self.fire(nest, "OnBallGrabbed", "", PLAYER);
            if self.balls_in(nest) == 0 {
                self.fire(nest, "OnLastBallGrabbed", "", PLAYER);
            }
        }
    }

    /// A ball that has flown into a box with room for it stays there.
    pub(crate) fn enter_nest(&mut self, ball: &mut Ball, place: DVec3) {
        let is_inside = |id: &Id| {
            let room = self.room_of_nest(*id);
            room.is_some_and(|[middle, half]| (place - middle).abs().cmple(half).all())
        };
        let on = self.nests.iter().filter(|(_, nest)| nest.is_on);
        let Some(nest) = on.map(|(id, _)| *id).find(is_inside) else {
            return;
        };
        let count = self.balls_in(nest);
        if count >= self.count_of_nest(nest) {
            return;
        }
        let [_, fast] = self.speeds_of_nest(nest);
        *ball = Ball::in_nest(nest, ball.velocity.clamp_length_max(fast));
        self.fire(nest, "OnBallReinserted", "", PLAYER);
        if count == 0 {
            self.fire(nest, "OnFirstBallReinserted", "", PLAYER);
        }
    }
}
