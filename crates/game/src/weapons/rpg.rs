//! The launcher of rockets: one rocket in the air at a time, and its laser shows that where to fly.
//! `docs/behaviour/weapons.md`, section 4.10. The rocket itself is in `rockets`.

use glam::DVec3;
use headwater_movement::Player;
use headwater_world::decisions::{BULLET_RANGE, RPG_FIRES, RPG_IS_EMPTY, RPG_LOADS};

use super::{BULLET, State};
use crate::Game;
use crate::enemies::Noise;
use crate::hands::ahead;
use crate::object::PLAYER;
use crate::signals::steps;
use crate::sounds::Event;

pub(super) const CLASS: &str = "weapon_rpg";
const LASER: [&str; 2] = ["Weapon_RPG.LaserOff", "Weapon_RPG.LaserOn"];
pub(crate) const SOUNDS: [&str; 2] = LASER;

impl Game {
    /// Where the laser of the player meets something.
    pub fn laser(&self) -> Option<DVec3> {
        self.laser
    }

    /// The laser shines while the launcher is in the hands of the player and not lowered.
    pub(crate) fn shine(&mut self, player: &Player, look: [f32; 2]) {
        let holds = self.hands.weapon.map(|number| &self.arms.weapons[number]);
        let is_raised = !matches!(self.hands.state, State::Draws | State::PutsAway);
        let are_busy = self.ride.is_some() || self.mans.is_some() || self.is_dead();
        let shines = is_raised && !are_busy && holds.is_some_and(|own| own.class == CLASS);
        let was = self.laser.take();
        if shines {
            let way = ahead(look) * BULLET_RANGE;
            let met = self.trace(BULLET, player.eyes(), way);
            self.laser = Some(met.map_or(player.eyes() + way, |strike| strike.place));
        }
        if was.is_some() != shines {
            let sound = LASER[usize::from(shines)];
            self.tell(PLAYER, Event::Plays(sound.to_owned()));
        }
    }

    /// `(held, pressed)` tells about the attack key.
    pub(super) fn work_rpg(
        &mut self,
        number: usize,
        player: &Player,
        look: [f32; 2],
        (is_held, is_pressed): (bool, bool),
    ) {
        if self.hands.state != State::Ready {
            return;
        }
        let rockets = self.arms.weapons[number].script.ammo[0].clone();
        let rockets = rockets.unwrap_or_default();
        let has_any = self.kit.ammo(&rockets) > 0;
        if let Some(rocket) = self.hands.rocket {
            if rocket.is_some_and(|id| self.objects.contains_key(&id)) {
                return;
            }
            self.hands.rocket = None;
            if has_any {
                let time = self.move_hands("act_vm_reload", RPG_LOADS);
                self.enter(State::Reloads, time);
            } else {
                self.hands.other = self.now + steps(RPG_IS_EMPTY);
            }
            return;
        }
        if has_any && is_held {
            *self.kit.ammo.entry(rockets).or_default() -= 1;
            self.sound(number, "single_shot");
            self.make_noise(Noise::Shot, player.feet());
            let time = self.move_hands("act_vm_primaryattack", RPG_FIRES);
            self.enter(State::Strikes, time);
            let rocket = self.launch_rocket(PLAYER, player.eyes(), ahead(look), player);
            self.hands.rocket = Some(rocket);
        } else if !has_any && self.now == self.hands.other {
            self.take_best();
        } else if !has_any && is_pressed {
            self.sound(number, "empty");
        }
    }
}
