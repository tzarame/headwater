//! How policemen come down on ropes. `docs/behaviour/enemies.md`, 3.8.

use glam::{DAffine3, DVec3};
use headwater_movement::{Player, TICK};
use headwater_world::keep;
use headwater_world::ropes;

use super::numbers::*;
use super::police::Officer;
use super::{Enemy, HUMAN};
use crate::Game;
use crate::decisions::GRAVITY;
use crate::object::Id;
use crate::signals::steps;
use crate::weapons::BULLET;

/// Whoever hangs in the air until a signal, or slides down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rope {
    Hangs,
    Slides,
}
keep!(
    enum Rope {
        Hangs,
        Slides,
    }
);

/// A rope that nobody holds any more. It falls down and is gone.
pub struct Loose {
    entity: usize,
    since: u64,
    hook: DVec3,
}
keep!(struct Loose { entity, since, hook });

impl Game {
    /// Whoever hangs on a rope does nothing but come down, once the signal is there, and shoot.
    pub(super) fn slide_down(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &mut Player,
    ) {
        if enemy.shows != "rappelloop" {
            self.show_anew(enemy, "rappelloop");
            self.act_like(id, enemy.shows);
        }
        if officer.rope != Some(Rope::Slides) {
            return;
        }
        let mut place = self.objects[&id].place;
        let entity = self.objects[&id].entity;
        if officer.hook.is_none() {
            let hook = place.translation + DVec3::Z * HOOK_ABOVE;
            officer.hook = Some(hook);
            // The next one takes the rope that has just been let go.
            self.ropes.retain(|rope| rope.entity != entity);
            self.move_rope(&ropes::parts(entity)[0], hook);
            self.show_rope(entity, [true; 2]);
        }
        let below = |game: &mut Self, far: f64| {
            let way = DVec3::NEG_Z * far;
            let hit = game.without(id, |game| {
                game.without_people(|game| game.world.sweep(HUMAN, place.translation, way))
            });
            hit.map(|hit| hit.share * far)
        };
        let left = below(self, ROPE_BRAKES).unwrap_or(ROPE_BRAKES);
        let speed = ROPE_ENDS_WITH + (ROPE_SPEED - ROPE_ENDS_WITH) * left / ROPE_BRAKES;
        let step = speed * TICK.as_secs_f64();
        let is_down = left <= step;
        place.translation.z -= left.min(step);
        let is_lost = |bottom: f64| place.translation.z < bottom;
        if self.world.bottom().is_none_or(is_lost) {
            enemy.is_lost = true;
            self.let_rope_fall(id, officer);
            return;
        }
        let is_free = self.shift_past(id, place, player);
        self.follow_rope(id);
        if is_down && is_free {
            officer.rope = None;
            self.let_rope_fall(id, officer);
            self.show_anew(enemy, "rappelland");
            self.act_like(id, enemy.shows);
            enemy.stunned = self.now + self.length_of(id, "rappelland", ROPE_LANDS);
            self.fire(id, "OnRappelTouchdown", "", id);
            self.step_aside(id, enemy, officer);
            return;
        }
        self.sense(id, enemy, player);
        if officer.is_drawn()
            && let Some(foe) = enemy.senses.foe.filter(|foe| foe.is_seen)
        {
            let to = self.target(enemy, player).unwrap_or(foe.place);
            self.shoot_on_the_way(id, enemy, officer, to, player);
        }
        self.point_gun(id, enemy, officer, player);
    }

    /// Where he holds it, and its loose end below him.
    fn follow_rope(&mut self, id: Id) {
        let object = &self.objects[&id];
        let (entity, place) = (object.entity, object.place);
        let seconds = self.time(1.0) - crate::seconds(object.born);
        let stance = self.stance(id, 1.0);
        let body = self.timing.bodies.get(&entity);
        let belt = body.and_then(|body| body.point(ropes::HOLDS, place, seconds, stance.as_ref()));
        let belt = belt.map_or(place.translation + DVec3::Z * HOOK_ABOVE, |own| {
            own.translation
        });
        let way = DVec3::NEG_Z * ROPE_HANGS;
        let floor = self.without(id, |game| game.trace(BULLET, belt, way));
        let end = floor.map_or(belt + way, |strike| strike.place);
        let [_, below] = ropes::parts(entity);
        let ends = ropes::ends(entity);
        for (name, place) in [(&ends[0], belt), (&below, belt), (&ends[1], end)] {
            self.move_rope(name, place);
        }
    }

    /// He has cut it, or he is dead.
    pub(super) fn let_rope_fall(&mut self, id: Id, officer: &mut Officer) {
        if let Some(hook) = officer.hook.take() {
            let entity = self.objects[&id].entity;
            self.show_rope(entity, [true, false]);
            self.ropes.push(Loose {
                entity,
                since: self.now,
                hook,
            });
        }
    }

    pub(crate) fn drop_ropes(&mut self) {
        let mut ropes = std::mem::take(&mut self.ropes);
        ropes.retain(|rope| {
            let passed = crate::seconds(self.now - rope.since) - ROPE_HOLDS;
            if self.now >= rope.since + steps(ROPE_GOES) {
                self.show_rope(rope.entity, [false; 2]);
                return false;
            }
            let belt = self.find(&ropes::ends(rope.entity)[0]);
            let belt = belt
                .first()
                .map(|belt| self.objects[belt].place.translation);
            let fallen = GRAVITY * passed.max(0.0).powi(2) / 2.0;
            let lowest = belt.map_or(rope.hook.z, |belt| belt.z);
            let height = (rope.hook.z - fallen).max(lowest);
            self.move_rope(&ropes::parts(rope.entity)[0], rope.hook.with_z(height));
            true
        });
        self.ropes.extend(ropes);
    }

    fn move_rope(&mut self, name: &str, place: DVec3) {
        for id in self.find(name) {
            self.put(id, DAffine3::from_translation(place));
        }
    }

    fn show_rope(&mut self, entity: usize, parts: [bool; 2]) {
        for (name, is_seen) in ropes::parts(entity).iter().zip(parts) {
            for id in self.find(name) {
                if let Some(rope) = self.objects.get_mut(&id) {
                    rope.is_visible = is_seen;
                }
            }
        }
    }
}
