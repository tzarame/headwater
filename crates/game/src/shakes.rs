//! The ground shakes, and the eyes of the player leave their place for a while. What the player hits and hears
//! still counts from where they belong. `docs/behaviour/map-logic.md`, 3.15.

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::keep;

use crate::Game;
use crate::decisions::GRAVITY;
use crate::object::{Id, Keys, number};
use crate::signals::steps;

// Bits of `env_shake`.
const EVERYWHERE: u32 = 1;
const IN_THE_AIR: u32 = 4;
const THINGS: u32 = 8;

/// All shakes together are no stronger.
const LARGEST: f64 = 16.0;
/// Seconds between two hops of a thing.
const HOPS_EVERY: f64 = 0.25;
/// The eyes stay so far inside of the body, or one would see through walls: a little more than the nearest
/// thing that is drawn.
const INSIDE: f64 = 3.0;

/// How the ground shakes.
#[derive(Clone, Copy)]
pub struct Shake {
    /// How far the eyes go, in units, how often in a second they turn to somewhere else, for how many
    /// seconds, and how far away it is felt.
    pub amplitude: f64,
    pub frequency: f64,
    pub duration: f64,
    pub radius: f64,
    pub flags: u32,
}
keep!(struct Shake { amplitude, frequency, duration, radius, flags });

/// One that goes on.
pub struct Quake {
    /// The thing that has begun it and that can change it.
    by: Option<Id>,
    place: DVec3,
    shake: Shake,
    begun: u64,
}
keep!(struct Quake { by, place, shake, begun });

impl Shake {
    /// `env_shake`.
    pub fn new(entity: &Entity) -> Self {
        let own = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        Self {
            amplitude: own("amplitude"),
            frequency: own("frequency"),
            duration: own("duration"),
            radius: own("radius"),
            flags: entity.flags(),
        }
    }

    /// That of an explosion that harms within this radius (`weapons.md`, 6.2).
    pub fn of_blast(radius: f64) -> Self {
        Self {
            amplitude: 12.0,
            frequency: 2.5,
            duration: 1.0,
            radius: 900.0 * radius / 250.0,
            flags: 0,
        }
    }

    /// How strong it still is so many seconds after its start and so far away.
    fn strength(&self, passed: f64, distance: f64) -> f64 {
        let near = if self.flags & EVERYWHERE != 0 {
            1.0
        } else {
            (1.0 - distance / self.radius.max(1.0)).max(0.0)
        };
        self.amplitude.min(LARGEST) * (1.0 - passed / self.duration).max(0.0) * near
    }
}

impl Quake {
    fn passed(&self, now: u64) -> f64 {
        crate::seconds(now - self.begun)
    }

    /// Where the eyes go, each number from -1 to 1. It begins and ends at rest and goes smoothly from one
    /// place to the next.
    fn way(&self, now: u64) -> DVec3 {
        let turns = self.passed(now) * self.shake.frequency;
        let share = turns.fract();
        let share = share * share * (3.0 - 2.0 * share);
        let place = |turn: f64| match turn as u64 {
            0 => DVec3::ZERO,
            turn => scattered(self.begun ^ (turn << 32)),
        };
        place(turns.floor()).lerp(place(turns.floor() + 1.0), share)
    }
}

/// Three numbers from -1 to 1 that belong to this one, always the same.
fn scattered(seed: u64) -> DVec3 {
    let mut state = seed;
    DVec3::from_array(std::array::from_fn(|_| {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut own = state;
        own = (own ^ (own >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        own = (own ^ (own >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((own ^ (own >> 31)) >> 11) as f64 / (1_u64 << 52) as f64 - 1.0
    }))
}

impl Game {
    pub(crate) fn shake(&mut self, by: Option<Id>, place: DVec3, shake: Shake) {
        // The same one begins anew.
        self.quakes.retain(|own| own.by.is_none() || own.by != by);
        let begun = self.now;
        self.quakes.push(Quake {
            by,
            place,
            shake,
            begun,
        });
    }

    pub(crate) fn tell_shaker(
        &mut self,
        id: Id,
        own: &mut Shake,
        input: &str,
        parameter: &str,
    ) -> bool {
        match input {
            "startshake" => {
                let place = self.objects[&id].place.translation;
                self.shake(Some(id), place, *own);
                return true;
            }
            "stopshake" => {
                self.quakes.retain(|quake| quake.by != Some(id));
                return true;
            }
            "amplitude" | "frequency" => {}
            _ => return false,
        }
        if let Some(value) = number(parameter) {
            let value = value.max(0.0);
            let running = self.quakes.iter_mut().filter(|own| own.by == Some(id));
            for shake in running.map(|own| &mut own.shake).chain([own]) {
                if input == "amplitude" {
                    shake.amplitude = value;
                } else {
                    shake.frequency = value;
                }
            }
        }
        true
    }

    /// One step, after the player has moved.
    pub(crate) fn shake_eyes(&mut self, player: &Player) {
        let now = self.now;
        self.quakes
            .retain(|own| now < own.begun + steps(own.shake.duration));
        let is_held = player.is_seated() || player.water.is_some() || player.is_on_ladder();
        let is_down = player.is_on_floor() || is_held;
        let (mut way, mut most) = (DVec3::ZERO, 0.0);
        for own in &self.quakes {
            if player.is_flying() || !is_down && own.shake.flags & IN_THE_AIR == 0 {
                continue;
            }
            let place = own.by.and_then(|by| self.objects.get(&by));
            let place = place.map_or(own.place, |by| by.place.translation);
            let distance = place.distance(player.feet());
            let strength = own.shake.strength(own.passed(now), distance);
            way += own.way(now) * strength;
            most += strength;
        }
        // Above the eyes there is less room than beside them.
        way *= DVec3::new(1.0, 1.0, 0.5) * (LARGEST / f64::max(most, LARGEST));
        let body = player.body();
        let aside = (body.width / 2.0 - INSIDE).max(0.0);
        let above = player.feet().z + body.height - player.eyes().z - INSIDE;
        let way = DVec3::new(
            way.x.clamp(-aside, aside),
            way.y.clamp(-aside, aside),
            way.z.min(above.max(0.0)),
        );
        // Whoever comes to rest does so at once.
        let [_, before] = self.shaken;
        self.shaken = if most > 0.0 {
            [before, way]
        } else {
            [DVec3::ZERO; 2]
        };
        self.shake_things();
    }

    /// Loose things that lie on something hop.
    fn shake_things(&mut self) {
        let now = self.now;
        let is_due = |own: &&Quake| {
            own.shake.flags & THINGS != 0 && (now - own.begun).is_multiple_of(steps(HOPS_EVERY))
        };
        let quakes: Vec<_> = self.quakes.iter().filter(is_due).collect();
        for quake in quakes {
            for id in &self.things {
                let Some(object) = self.objects.get(id) else {
                    continue;
                };
                let Some(body) = object.body.filter(|body| self.bodies.is_loose(*body)) else {
                    continue;
                };
                let distance = object.place.translation.distance(quake.place);
                let height = quake.shake.strength(quake.passed(now), distance);
                // What flies already does not hop.
                if height > 0.0 && self.bodies.velocity(body).z.abs() < 10.0 {
                    let up = DVec3::Z * (2.0 * GRAVITY * height).sqrt();
                    self.bodies.set_velocity(body, up, DVec3::ZERO);
                }
            }
        }
    }

    /// How far the eyes are from where they belong, `share` of the way from the step before to the last one.
    pub fn shaken(&self, share: f64) -> DVec3 {
        let [before, now] = self.shaken;
        before.lerp(now, share)
    }
}
