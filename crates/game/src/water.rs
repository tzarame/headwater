//! Where water is, and what it does to the player: `docs/behaviour/movement.md`, 13.4 and 13.5. How one
//! swims in it is in `headwater_movement`.

use glam::DVec3;
use headwater_movement::{PLACEHOLDERS, Player, TICK, Water};
use headwater_world::sky::{leaf_at, leaf_below};

use crate::decisions::{SLIME_DENSITY, SPLASHES_FROM, WATER_DENSITY};
use crate::object::{Id, Kind, PLAYER};
use crate::{Event, Game};

/// Contents of leaves: slime and water, and what lets nothing through.
const SLIME: u32 = 0x10;
const WATER: u32 = SLIME | 0x20;
const SOLID: u32 = 0x1;

/// The surface is looked for in strides of this length, up to this height.
const STRIDE: f64 = 8.0;
const DEEPEST: f64 = 256.0;

const SPLASH: &str = "Physics.WaterSplash";
const BELOW: &str = "Player.AmbientUnderWater";
pub const SOUNDS: [&str; 2] = [SPLASH, BELOW];

/// Something has met the surface of water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splash {
    /// On the surface.
    pub place: DVec3,
    pub is_slime: bool,
    pub is_bullet: bool,
    /// 1 for something as wide as a person.
    pub size: f32,
}

impl Game {
    /// Whether there is water at a place: that of the map, or some that moves.
    pub fn is_wet(&self, place: DVec3) -> bool {
        let leaf = leaf_at(&self.map, place.as_vec3());
        self.map.leaves[leaf].contents & WATER != 0 || self.is_in_pool(place)
    }

    fn is_in_pool(&self, place: DVec3) -> bool {
        self.pools.iter().any(|id| {
            let object = &self.objects[id];
            let model = self.entities[object.entity].model;
            object.is_visible
                && model.is_some_and(|model| {
                    let own = object.place.inverse().transform_point3(place);
                    let root = self.map.models[model].root;
                    let leaf = leaf_below(&self.map, root, own.as_vec3());
                    self.map.leaves[leaf].contents & WATER != 0
                })
        })
    }

    /// The water at a place, `None` in the air.
    pub fn water_at(&self, place: DVec3) -> Option<Water> {
        // The map tells it for the water that does not move.
        let leaf = &self.map.leaves[leaf_at(&self.map, place.as_vec3())];
        let own = leaf.water.filter(|_| leaf.contents & WATER != 0);
        let own = own.and_then(|number| self.map.leaf_water.get(number));
        let surface = own.map(|[a, b, c, d, ..]| f32::from_le_bytes([*a, *b, *c, *d]).into());
        if let Some(surface) =
            surface.filter(|height: &f64| height.is_finite() && *height >= place.z)
        {
            return Some(Water {
                surface,
                flow: DVec3::ZERO,
            });
        }
        if !self.is_wet(place) {
            return None;
        }
        let is_wet = |height: f64| self.is_wet(place + DVec3::Z * height);
        let heights = (1..=(DEEPEST / STRIDE) as u32).map(|n| f64::from(n) * STRIDE);
        let above = heights.clone().find(|height| !is_wet(*height));
        let surface = above.map_or(f64::INFINITY, |mut dry| {
            let leaf = leaf_at(&self.map, (place + DVec3::Z * dry).as_vec3());
            if self.map.leaves[leaf].contents & SOLID != 0 {
                return f64::INFINITY;
            }
            let mut wet = dry - STRIDE;
            for _ in 0..14 {
                let middle = wet.midpoint(dry);
                *if is_wet(middle) { &mut wet } else { &mut dry } = middle;
            }
            place.z + wet.midpoint(dry)
        });
        // All water that moves is taken for one: no map has more of it in one place.
        let moves = self.pools.iter().filter(|_| self.is_in_pool(place));
        let flow = moves.map(|id| {
            let object = &self.objects[id];
            (object.place.translation - object.before.translation) / TICK.as_secs_f64()
        });
        Some(Water {
            surface,
            flow: flow.sum(),
        })
    }

    /// Water carries the loose things in it. One that sleeps does so until something moves it.
    pub(crate) fn float_things(&mut self) {
        let moves = |id: &Id| {
            let object = &self.objects[id];
            object.place != object.before
        };
        if self.pools.iter().any(moves) {
            for id in &self.things {
                let object = &self.objects[id];
                if let Some(body) = object.body
                    && self.is_in_pool(object.place.translation)
                {
                    self.bodies.wake(body);
                }
            }
        }
        let mut splashes = Vec::new();
        for (id, body) in self.bodies.awake() {
            // Boats have their own rule.
            if self
                .boats
                .get(&id)
                .is_some_and(|boat| boat.rolling.is_none())
            {
                continue;
            }
            let Some(object) = self.objects.get(&id) else {
                continue;
            };
            let Some(mover) = object.mover else {
                continue;
            };
            let [min, max] = self.world.bounds(mover);
            // shortcut: what reaches over an edge is in the water as a whole, or not at all. Cut it at
            // the edge when something has to rock there.
            let low = min.midpoint(max).with_z(min.z);
            // The floor can reach over the lower of these places, and the water not up to the other.
            let mut water = [1.0, 0.05]
                .into_iter()
                .map(|up| self.water_at(low + DVec3::Z * up));
            let Some(water) = water.find_map(|water| water) else {
                continue;
            };
            // Whether the last step has brought it below the surface.
            let falls = -self.bodies.velocity(body).z;
            let depth = water.surface - low.z;
            if falls > SPLASHES_FROM && (0.0..falls * TICK.as_secs_f64()).contains(&depth) {
                splashes.push((id, low.with_z(water.surface), (max - min).truncate()));
            }
            let clips = self.clips.get(&object.entity).copied().unwrap_or_default();
            let Kind::Thing(thing) = &object.kind else {
                continue;
            };
            let share = if self.is_slime(low + DVec3::Z) {
                SLIME_DENSITY
            } else {
                WATER_DENSITY
            } / thing.matter.density;
            if let Some(shape) = self.shapes.get(&object.entity) {
                let pieces = &shape.pieces[..shape.pieces.len().saturating_sub(clips)];
                self.bodies.float(body, pieces, water.surface, share);
            }
        }
        for (id, place, size) in splashes {
            // A small thing makes a small one, but it is still seen.
            let size = size.max_element() / PLACEHOLDERS.width;
            self.splash_at(id, place, size.clamp(0.25, 1.0) as f32);
        }
    }

    fn is_slime(&self, place: DVec3) -> bool {
        self.map.leaves[leaf_at(&self.map, place.as_vec3())].contents & SLIME != 0
    }

    /// Something has fallen into water at this place of its surface.
    fn splash_at(&mut self, id: Id, place: DVec3, size: f32) {
        self.tell(id, Event::Plays(SPLASH.to_owned()));
        // Under a ceiling there is no surface.
        if !place.is_finite() {
            return;
        }
        let splash = Splash {
            place,
            is_slime: self.is_slime(place - DVec3::Z),
            is_bullet: false,
            size,
        };
        self.tell(id, Event::Splashed(splash));
    }

    /// A bullet has come from the air to this place, maybe through the surface of water.
    pub(crate) fn wet_bullet(&mut self, from: DVec3, to: DVec3) {
        // The floor below the water is not in it any more, so a little before that.
        let way = to - from;
        let end = to - way.normalize_or_zero();
        let Some(water) = self.water_at(end).filter(|_| !self.is_wet(from)) else {
            return;
        };
        let share = (from.z - water.surface) / (from.z - to.z);
        if (0.0..=1.0).contains(&share) {
            let place = from + way * share;
            let splash = Splash {
                place,
                is_slime: self.is_slime(end),
                is_bullet: true,
                size: 0.5,
            };
            self.tell(PLAYER, Event::Splashed(splash));
        }
    }

    /// Tells the player about the water at its feet.
    pub(crate) fn wet(&mut self, player: &mut Player) {
        let was_dry = player.water.is_none();
        // A little above the floor, or rounding decides.
        player.water = self.water_at(player.feet() + DVec3::Z).map(|water| Water {
            flow: water.flow + self.current,
            ..water
        });
        if player.is_flying() {
            return;
        }
        if was_dry && player.water.is_some() && player.velocity().z < -SPLASHES_FROM {
            let surface = player.water.map_or(0.0, |water| water.surface);
            self.splash_at(PLAYER, player.feet().with_z(surface), 1.0);
        }
    }

    /// Whether the eyes of the player are below water.
    pub fn is_below_water(&self) -> bool {
        self.is_below
    }

    /// What one hears with the ears below water.
    pub(crate) fn listen_below(&mut self, player: &Player) {
        let is_below = !player.is_flying() && self.is_wet(player.eyes());
        if is_below != std::mem::replace(&mut self.is_below, is_below) {
            let name = BELOW.to_owned();
            let event = if is_below { Event::Hums } else { Event::Quiet };
            self.tell(PLAYER, event(name));
        }
    }
}
