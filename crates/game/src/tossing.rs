//! What Dog and people take into a hand and throw to somebody. `docs/behaviour/way-eli-town.md`, 3, and
//! `docs/behaviour/way-ravenholm.md`, 3.1.

use glam::DVec3;
use headwater_movement::Body;

use crate::Game;
use crate::decisions::{GRAVITY, TOSS_TIME};
use crate::dog::BIG_HAND;
use crate::object::{Id, NOBODY, PLAYER};

/// Events in the movements of people: this thing gets into the hand, and what is there flies to that
/// place. The name follows the number.
const TAKES: &str = "2040 ";
const TOSSES: &str = "2041 ";
/// The right one.
const HAND: &str = "anim_attachment_rh";

impl Game {
    /// It hangs on a point of somebody, and is in nobody's way.
    pub(crate) fn put_into_hand_of(&mut self, id: Id, thing: Id, point: &str) {
        self.let_go_of(thing);
        self.thrown.remove(&thing);
        if self.attach(thing, id) {
            self.hang_on_point(thing, point);
        }
    }

    /// Throws what hangs on somebody. It gets to the goal in an arc after so many seconds.
    pub(crate) fn toss(&mut self, id: Id, thing: Id, goal: DVec3, seconds: f64) {
        // The hand can be in a wall. But a car is above the head, and the script knows what is around.
        let is_big = self.objects[&thing].point.as_deref() == Some(BIG_HAND);
        self.take_off(thing);
        if !is_big && self.is_stuck(thing) {
            let mut place = self.objects[&thing].place;
            place.translation += self.face_of(id) - self.middle_of(&self.objects[&thing]);
            self.put(thing, place);
        }
        let bodies = [id, thing].map(|id| self.objects[&id].body);
        let [own, Some(body)] = bodies else {
            return;
        };
        if let Some(own) = own {
            // It begins inside of whoever throws it.
            self.bodies.keep_apart([own, body]);
        }
        let way = goal - self.bodies.middle(body);
        let up = DVec3::Z * GRAVITY * seconds / 2.0;
        self.bodies.wake(body);
        self.bodies
            .set_velocity(body, way / seconds + up, DVec3::ZERO);
        self.let_fly(thing, id, false);
    }

    /// Whether somebody has thrown it who means no harm.
    pub(crate) fn is_gift(&self, by: Id) -> bool {
        let is_somebody = by != PLAYER && by != NOBODY && self.objects.contains_key(&by);
        is_somebody && !self.fights_player(by)
    }

    /// Something has happened in a movement of somebody.
    pub(crate) fn use_hand(&mut self, id: Id, event: &str) {
        if let Some(name) = event.strip_prefix(TAKES) {
            if let Some(thing) = self.find(name).first().copied() {
                self.put_into_hand_of(id, thing, HAND);
            }
        } else if let Some(name) = event.strip_prefix(TOSSES) {
            let children = self.objects[&id].children.iter().copied();
            let held: Vec<_> = children
                .filter(|child| self.objects[child].point.as_deref() == Some(HAND))
                .collect();
            let goal = self.find(name).first().copied();
            for thing in held {
                match goal {
                    Some(goal) => {
                        let goal = self.objects[&goal].place.translation;
                        self.toss(id, thing, goal, TOSS_TIME);
                    }
                    None => self.take_off(thing),
                }
            }
        }
    }

    /// Whether it is inside of something that stands there.
    fn is_stuck(&mut self, thing: Id) -> bool {
        let Some(mover) = self.objects[&thing].mover else {
            return false;
        };
        let [min, max] = self.world.bounds(mover);
        let size = max - min;
        let body = Body {
            width: size.truncate().max_element(),
            height: size.z,
        };
        let feet = min.midpoint(max).with_z(min.z);
        self.without_people(|game| {
            let was_solid = game.world.is_solid(mover);
            game.world.set_solid(mover, false);
            let is_free = game.world.is_free(body, feet);
            game.world.set_solid(mover, was_solid);
            !is_free
        })
    }
}
