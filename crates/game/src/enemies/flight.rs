//! Flying, as manhacks and scanners do. `docs/behaviour/enemies.md`, sections 7 and 8.

use glam::{DQuat, DVec3};
use headwater_movement::{Body, TICK};
use headwater_world::keep;

use super::numbers::*;
use crate::Game;
use crate::object::Id;
use crate::signals::steps;

#[derive(Default)]
pub struct Wings {
    pub velocity: DVec3,
    /// Corners of the way to its goal, the last one first, and the step from which on it can look for
    /// another way.
    way: Vec<DVec3>,
    seeks: u64,
    /// It has just found none.
    pub is_lost: bool,
}
keep!(struct Wings { velocity, way, seeks, is_lost });

impl Game {
    /// Where it flies now to get to its goal: there, or to the next corner of a way around what is in
    /// between, over the nodes of the map. For `above_ground` see [`Self::way_through_air`].
    pub(super) fn next_corner(
        &mut self,
        body: Body,
        wings: &mut Wings,
        middle: DVec3,
        goal: DVec3,
        above_ground: Option<f64>,
    ) -> DVec3 {
        let is_near = |corner: &DVec3| middle.distance(*corner) < CORNER_REACH;
        while wings.way.last().is_some_and(is_near) {
            wings.way.pop();
        }
        // All of them look for a way seldom, and only one of them at once.
        if self.now >= wings.seeks && self.searched != self.now {
            self.searched = self.now;
            wings.seeks = self.now + steps(SEEKS_IN_VAIN);
            wings.way.clear();
            wings.is_lost = false;
            if !self.can_fly(body, middle, goal) {
                let way = self.way_through_air(body, middle, goal, above_ground);
                wings.is_lost = way.is_none();
                wings.way = way.unwrap_or_default();
                wings.way.reverse();
            }
        }
        wings.way.last().copied().unwrap_or(goal)
    }

    /// Changes the speed towards the wanted one, by so much at most, and away from the others.
    pub(super) fn steer(&self, id: Id, wings: &mut Wings, wanted: DVec3) {
        let own = self.objects[&id].place.translation;
        let class = &self.objects[&id].class;
        let others = self.people.iter().filter(|other| **other != id);
        let others = others.map(|other| &self.objects[other]);
        let others = others.filter(|other| other.class == *class);
        let away = others.map(|other| {
            let way = own - other.place.translation;
            let missing = 1.0 - way.length() / FLIGHT_ROOM;
            // Two in the same place go to different sides.
            let way = way.try_normalize().unwrap_or(DVec3::X);
            way * missing.max(0.0) * FLIGHT_SPEED
        });
        let wanted = wanted + away.sum::<DVec3>();
        let time = TICK.as_secs_f64();
        let speed = wings.velocity.length();
        if speed < 1.0 || wanted.length() < 1.0 {
            let change = wanted - wings.velocity;
            wings.velocity += change.clamp_length_max(FLIGHT_GAINS * time);
            return;
        }
        // It turns slowly.
        let turn = wings.velocity.angle_between(wanted);
        let share = (FLIGHT_TURNS.to_radians() * time / turn.max(1e-9)).min(1.0);
        let arc = DQuat::from_rotation_arc(wings.velocity / speed, wanted.normalize());
        let ahead = DQuat::IDENTITY.slerp(arc, share) * (wings.velocity / speed);
        let change = (wanted.length() - speed).clamp(-FLIGHT_GAINS * time, FLIGHT_GAINS * time);
        wings.velocity = ahead.normalize_or_zero() * (speed + change);
    }
}
