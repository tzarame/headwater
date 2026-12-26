//! `light_dynamic`: lamps that move, or that are switched without the lamps of the walls. Rules:
//! `docs/behaviour/opening.md`, 4.2.

use glam::DVec3;
use headwater_world::figures::Shine;

use crate::Game;
use crate::object::{Id, Keys, Kind, number};

/// `spawnflags`: it does not light the map, or models.
const NOT_ON_MAP: u32 = 1;
const NOT_ON_MODELS: u32 = 2;
/// `brightness` is a power of two, up to this.
const BRIGHTEST: f64 = 5.0;

impl Game {
    /// Lamps that shine at the moment of [`Game::time`].
    pub fn shines(&self, share: f64) -> impl Iterator<Item = Shine> {
        let lamps = self.objects.iter();
        let lamps = lamps.filter(|(_, object)| matches!(object.kind, Kind::Shine(true)));
        lamps.map(move |(id, _)| self.lamp_seen(*id, share))
    }

    /// How dense the stars are that fly past the eyes, if there are any.
    pub fn stars(&self) -> Option<f32> {
        self.objects.values().find_map(|object| match object.kind {
            Kind::Stars(true, density) => Some(density),
            _ => None,
        })
    }

    fn lamp_seen(&self, id: Id, share: f64) -> Shine {
        let object = &self.objects[&id];
        let entity = &self.entities[object.entity];
        let place = object.place_at(share);
        let from = place.translation;
        // The fourth number means nothing here.
        let color = (entity.numbers::<4>("_light").map(|[r, g, b, _]| [r, g, b]))
            .or_else(|| entity.numbers::<3>("_light"));
        let bright = entity.number("brightness").unwrap_or_default();
        let wide = entity.number("_cone").unwrap_or_default();
        let target = self.find(&entity.name("target")).first().copied();
        let toward = target.map_or(place.transform_vector3(DVec3::X), |target| {
            self.seen_at(target).translation - from
        });
        let flags = entity.flags();
        Shine {
            place: from.as_vec3(),
            reach: entity.number("distance").unwrap_or_default() as f32,
            color: color.unwrap_or([255.0; 3]).map(|part| part / 255.0),
            strength: bright.min(BRIGHTEST).exp2() as f32,
            style: entity.whole("style") as i32,
            cone: (wide > 0.0).then(|| (toward.normalize_or(DVec3::X).as_vec3(), wide as f32)),
            lights: [NOT_ON_MAP, NOT_ON_MODELS].map(|bit| flags & bit == 0),
        }
    }
}

/// `is_on` is that of the lamp. Returns `false` for an input that is not known.
pub(crate) fn tell(is_on: &mut bool, input: &str) -> bool {
    *is_on = match input {
        "turnon" => true,
        "turnoff" => false,
        "toggle" => !*is_on,
        _ => return false,
    };
    true
}

/// The same for `env_starfield`.
pub(crate) fn tell_stars(
    is_on: &mut bool,
    density: &mut f32,
    input: &str,
    parameter: &str,
) -> bool {
    match input {
        "turnon" => *is_on = true,
        "turnoff" => *is_on = false,
        "setdensity" => *density = number(parameter).unwrap_or_default().clamp(0.0, 1.0) as f32,
        _ => return false,
    }
    true
}
