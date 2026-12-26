//! Dust that flies up from the ground, and the spores of bait. `docs/behaviour/enemies.md`, 13.9, and
//! `docs/behaviour/map-logic.md`, 3.15.

use glam::{DAffine3, DVec3, Vec3};
use headwater_formats::bsp::Entity;
use headwater_world::particles::{BAIT_FALLS, PUFFS, THUMPS};

use crate::object::{Id, Keys};
use crate::weapons::{BULLET, Strike};
use crate::{Event, Game};

/// How far above and below a place its floor may be.
const FLOOR_WITHIN: f64 = 48.0;
/// The clouds around the hammer of a thumper, and how far a large one is felt.
const AROUND_HAMMER: u32 = 32;
const LARGE: f32 = 256.0;
/// The scale of an `env_dustpuff` whose size is 1. One that is so many times as fast as it is large is fast.
const SCALE: f64 = 100.0;
const IS_FAST: f64 = 0.4;

/// One cloud, or several that appear together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dust {
    /// The name of its particles in [`headwater_world::particles`].
    pub effect: &'static str,
    pub place: DAffine3,
    pub size: f32,
    pub color: Vec3,
    /// It takes the color of this floor too.
    pub floor: Option<Strike>,
}

impl Dust {
    /// The color is that of the bait.
    pub(crate) fn of_bait(place: DVec3) -> Self {
        Self {
            effect: BAIT_FALLS,
            place: DAffine3::from_translation(place),
            size: 1.0,
            color: Vec3::new(135.0, 121.0, 95.0) / 255.0,
            floor: None,
        }
    }
}

impl Game {
    /// Dust from the floor under this place, which something raises that is no floor itself.
    pub(crate) fn raise_dust(&mut self, id: Id, effect: &'static str, place: DVec3, size: f32) {
        let own = self.objects[&id].entity;
        let up = DVec3::Z * FLOOR_WITHIN;
        let floor = self.trace_past(BULLET, place + up, -2.0 * up, |entity| entity == Some(own));
        let place = floor.map_or(place, |floor| floor.place);
        let ring = if effect == THUMPS { AROUND_HAMMER } else { 1 };
        for number in 0..ring {
            let angle = std::f64::consts::TAU * f64::from(number) / f64::from(ring);
            let turn = DAffine3::from_rotation_z(angle);
            let dust = Dust {
                effect,
                place: DAffine3::from_translation(place) * turn,
                size,
                color: Vec3::ONE,
                floor,
            };
            self.tell(id, Event::Dusts(dust));
        }
    }

    /// A thumper hits the ground.
    pub(crate) fn thump_dust(&mut self, id: Id, is_large: bool) {
        let hammer = self.point_on(id, "hammer");
        let hammer = hammer.unwrap_or(self.objects[&id].place).translation;
        // The numbers are those of a large one.
        let size = if is_large { 1.0 } else { 128.0 / LARGE };
        self.raise_dust(id, THUMPS, hammer, size);
    }

    /// `SpawnDust` of an `env_dustpuff`.
    pub(crate) fn puff(&mut self, id: Id) {
        let object = &self.objects[&id];
        let entity: &Entity = &self.entities[object.entity];
        let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        let [scale, speed] = ["scale", "speed"].map(number);
        let color = entity
            .numbers("color")
            .map_or(Vec3::splat(128.0), Vec3::from_array);
        let dust = Dust {
            effect: PUFFS[usize::from(speed > IS_FAST * scale)],
            place: object.place,
            size: (scale / SCALE) as f32,
            color: color / 255.0,
            floor: None,
        };
        self.tell(id, Event::Dusts(dust));
    }
}
