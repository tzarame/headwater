//! The crossbow: one bolt at a time, a new one comes by itself, and the other key looks through its sight.
//! `docs/behaviour/weapons.md`, section 4.11.

use glam::FloatExt;
use headwater_movement::{Player, TICK};
use headwater_world::decisions::{BULLET_RANGE, CROSSBOW_FIRES, LEAVES_HAND, SIGHT_TIME};

use super::{BULLET, State};
use crate::Game;
use crate::enemies::Noise;
use crate::hands::ahead;

pub(super) const CLASS: &str = "weapon_crossbow";

impl Game {
    /// `(held, pressed)` tells about the attack key, `looks` whether the other one was pressed just now.
    pub(super) fn work_crossbow(
        &mut self,
        number: usize,
        player: &Player,
        look: [f32; 2],
        (is_held, is_pressed): (bool, bool),
        looks: bool,
    ) {
        self.hands.is_zoomed ^= looks;
        if self.hands.state != State::Ready {
            return;
        }
        let weapon = &self.arms.weapons[number];
        let (class, rounds) = (weapon.class.clone(), self.rounds(weapon));
        if rounds == 0 {
            // Without any left it stays empty.
            self.reload();
            if self.hands.state == State::Ready && is_pressed {
                self.sound(number, "empty");
            }
        } else if is_held {
            self.kit.weapons.insert(class, rounds - 1);
            self.sound(number, "single_shot");
            self.make_noise(Noise::Bolt, player.feet());
            let time = self.move_hands("act_vm_primaryattack", CROSSBOW_FIRES);
            self.enter(State::Strikes, time);
            let ahead = ahead(look);
            let out = ahead * LEAVES_HAND;
            let hit = self.trace(BULLET, player.eyes(), out);
            // Before a wall it begins at the eyes.
            let from = if hit.is_some() {
                player.eyes()
            } else {
                player.eyes() + out
            };
            let way = self.aimed(from, ahead * BULLET_RANGE);
            self.launch_bolt(from, way.normalize());
        }
    }

    /// One step of the sight. Only the crossbow has one, and only while the hands do nothing else.
    pub(super) fn move_sight(&mut self, has_crossbow: bool) {
        let keeps = matches!(self.hands.state, State::Ready | State::Strikes);
        self.hands.is_zoomed &= has_crossbow && keeps && self.hands.next.is_none();
        let step = TICK.as_secs_f64() / SIGHT_TIME;
        let now = self.hands.zoom[1];
        let next = if self.hands.is_zoomed {
            now + step
        } else {
            now - step
        };
        self.hands.zoom = [now, next.clamp(0.0, 1.0)];
    }

    /// Whether it is before the eyes, or was a moment ago.
    pub(crate) fn has_sight(&self) -> bool {
        self.hands.zoom != [0.0; 2]
    }

    /// How far the player looks through the sight, from 0 to 1, `share` of the way from the step before to the
    /// last one.
    pub(crate) fn sight(&self, share: f64) -> f64 {
        self.hands.zoom[0].lerp(self.hands.zoom[1], share)
    }
}
