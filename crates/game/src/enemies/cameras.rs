//! The camera of the Combine: it turns to the player who comes near, and tells the map.
//! `docs/behaviour/enemies.md`, section 8, and `docs/behaviour/helicopter.md`, 16.3.
//!
//! What it leaves open is decided here:
//! - `OnFoundPlayer` comes for everybody, `OnFoundEnemy` only if it hates the player.
//! - It tells that again when it has not seen the player for as long as a turret goes on.
//! - It looks at the thing that `defaulttarget` or a signal names while nobody is near.
//!
//! shortcut: it takes no pictures, and its lights stay as they are. Add both when they have numbers.

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::enemies::CAMERA;
use headwater_world::keep;

use super::breed;
use super::senses::Feeling;
use crate::Game;
use crate::object::{Id, Keys, PLAYER};
use crate::people::shortest;
use crate::signals::steps;

/// Bit of `spawnflags`: a signal switches it on.
const IS_OFF: u32 = 128;
/// Its lens, below the ceiling, and how fast it turns, in degrees in a second.
const EYES: DVec3 = DVec3::new(0.0, 0.0, -65.0);
const TURNS: f64 = 120.0;
/// The player has to be in sight for so long, and is lost after so long.
const FINDS_AFTER: f64 = 0.5;
const LOSES: f64 = 3.0;

pub struct Camera {
    is_on: bool,
    /// Whom a signal has named.
    target: Option<Id>,
    /// Since when it sees the player, and when it has seen the player last.
    sees: Option<u64>,
    seen: u64,
    has_told: bool,
    /// Lost all of its health.
    is_dead: bool,
    /// It hangs down from its base.
    is_open: bool,
    /// To the left and up, in degrees, a step ago and now.
    aims: [[f64; 2]; 2],
}
keep!(struct Camera { is_on, target, sees, seen, has_told, is_dead, is_open, aims });

impl Camera {
    pub fn new(entity: &Entity) -> Self {
        Self {
            is_on: entity.flags() & IS_OFF == 0,
            target: None,
            sees: None,
            seen: 0,
            has_told: false,
            is_dead: false,
            is_open: false,
            aims: [[0.0; 2]; 2],
        }
    }

    pub fn dials(&self, share: f64) -> Vec<(&'static str, f64)> {
        let [before, now] = self.aims;
        let [left, up] = [0, 1].map(|n| before[n] + shortest(now[n] - before[n]) * share);
        vec![("aim_yaw", left), ("aim_pitch", -up)]
    }
}

impl Game {
    pub(crate) fn tell_camera_of_combine(&mut self, id: Id, input: &str, parameter: &str) -> bool {
        let target = self.find(parameter).first().copied();
        let Some(camera) = self.cameras.get_mut(&id) else {
            return false;
        };
        match input {
            "enable" => camera.is_on = true,
            "disable" => camera.is_on = false,
            "toggle" => camera.is_on = !camera.is_on,
            "settargetentity" => camera.target = target,
            "sethealth" => {
                camera.is_dead = parameter.trim().parse().is_ok_and(|left: f64| left <= 0.0)
            }
            "setrelationship" => self.relate(id, parameter),
            // Its lights are not there yet.
            "setangry" | "setidle" => {}
            _ => return false,
        }
        true
    }

    /// One step of all of them.
    pub(crate) fn work_cameras(&mut self, player: &Player) {
        for id in self.cameras.keys().copied().collect::<Vec<_>>() {
            let Some(mut camera) = self.cameras.remove(&id) else {
                continue;
            };
            if !self.objects.contains_key(&id) {
                continue;
            }
            camera.aims[0] = camera.aims[1];
            let is_open = camera.is_on && !camera.is_dead;
            if is_open != std::mem::replace(&mut camera.is_open, is_open) {
                self.act_like(id, if is_open { "idlealert" } else { "" });
            }
            if is_open {
                self.watch_from(id, &mut camera, player);
            }
            self.cameras.insert(id, camera);
        }
    }

    fn watch_from(&mut self, id: Id, camera: &mut Camera, player: &Player) {
        let object = &self.objects[&id];
        let place = object.place;
        let entity = self.entities[object.entity].clone();
        let eyes = place.transform_point3(EYES);
        let reach = entity.number("innerradius").unwrap_or_default();
        let is_near = player.eyes().distance(eyes) < reach;
        let is_there = is_near && !player.is_flying() && !self.is_dead();
        let sees = is_there && self.without(id, |game| game.is_visible(eyes, player.eyes()));
        if sees {
            camera.seen = self.now;
            camera.sees.get_or_insert(self.now);
        } else {
            camera.sees = None;
            camera.has_told &= self.now < camera.seen + steps(LOSES);
        }
        let is_found = |since: u64| self.now >= since + steps(FINDS_AFTER);
        if camera.sees.is_some_and(is_found) && !std::mem::replace(&mut camera.has_told, true) {
            self.fire(id, "OnFoundPlayer", "", PLAYER);
            let breed = breed(CAMERA);
            if breed.is_some_and(|breed| self.feels(id, breed, PLAYER) == Feeling::Hates) {
                self.fire(id, "OnFoundEnemy", "", PLAYER);
            }
        }
        let usual = entity.name("defaulttarget");
        let usual = self
            .find(&usual)
            .first()
            .copied()
            .filter(|_| !usual.is_empty());
        let target = camera.target.or(usual);
        let target = target.and_then(|target| match target {
            PLAYER => Some(player.eyes()),
            _ => Some(self.objects.get(&target)?.place.translation),
        });
        let Some(target) = sees.then(|| player.eyes()).or(target) else {
            return;
        };
        let way = place.inverse().transform_vector3(target - eyes);
        let wanted = [way.y.atan2(way.x), way.z.atan2(way.truncate().length())];
        let most = TURNS * TICK.as_secs_f64();
        for (aim, wanted) in camera.aims[1].iter_mut().zip(wanted) {
            let off = shortest(wanted.to_degrees() - *aim);
            *aim = shortest(*aim + off.clamp(-most, most));
        }
    }
}
