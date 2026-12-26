//! What signals do to fog, to lights in the air, to stickers with a name and to the color of things.
//! Rules: `docs/formats/materials.md`, 10.9 to 10.11, and `docs/formats/bsp-v20.md`, 17.1.

use glam::{DVec3, Vec3};
use headwater_formats::bsp::Entity;
use headwater_movement::Body;
use headwater_world::air::Fog;
use headwater_world::effects;

use crate::Game;
use crate::object::{Id, Kind, number};

/// `None` for things that have nothing to do with this.
pub fn kind_of(class: &str, entity: &Entity) -> Option<Kind> {
    match class {
        "env_fog_controller" => Some(Kind::Fog(Fog::new(entity))),
        "infodecal" => Some(Kind::Air),
        _ => effects::is_effect(class.as_bytes()).then_some(Kind::Air),
    }
}

/// The same by the class alone.
pub fn is_known(class: &[u8]) -> bool {
    let others: [&[u8]; 3] = [b"env_fog_controller", b"env_sun", b"infodecal"];
    let is_other = |other: &&[u8]| class.eq_ignore_ascii_case(other);
    effects::is_effect(class) || others.iter().any(is_other)
}

/// Numbers in the parameter of a signal.
fn numbers<const N: usize>(parameter: &str) -> Option<[f32; N]> {
    let numbers: Option<Vec<_>> = parameter.split_whitespace().map(number).collect();
    let numbers: [f64; N] = numbers?.try_into().ok()?;
    Some(numbers.map(|number| number as f32))
}

/// From 0 to 1.
fn color(parameter: &str) -> Option<[f32; 3]> {
    numbers(parameter).map(|color: [f32; 3]| color.map(|value| (value / 255.0).clamp(0.0, 1.0)))
}

/// Returns `false` for an input that is not known.
pub fn tell_fog(fog: &mut Fog, input: &str, parameter: &str) -> bool {
    let value = || numbers(parameter).map(|[value]| value);
    match input {
        "turnon" => fog.is_on = true,
        "turnoff" => fog.is_on = false,
        "setstartdist" => fog.start = value().unwrap_or(fog.start),
        "setenddist" => fog.end = value().unwrap_or(fog.end),
        "setcolor" => fog.color = color(parameter).unwrap_or(fog.color),
        // Without `fogblend` there is only one color.
        "setcolorsecondary" => fog.other = fog.other.and_then(|old| color(parameter).or(Some(old))),
        // For screens that show more than white. All colors here are the others.
        "setcolorhdr" => {}
        "setangles" => fog.toward = numbers(parameter).map_or(fog.toward, Fog::toward),
        _ => return false,
    }
    true
}

impl Game {
    /// The fog of the map now: of several the first one that is on.
    pub fn fog(&self) -> Option<&Fog> {
        self.objects.values().find_map(|object| match &object.kind {
            Kind::Fog(fog) if fog.is_on => Some(fog),
            _ => None,
        })
    }

    /// Whether a door, a prop or somebody is between the eyes and a lamp. What is as near to the lamp as
    /// `near` carries it. Glass is only in what can break, and hides nothing.
    /// shortcut: a grate that moves hides lamps like a wall.
    pub fn hides(&self, eyes: Vec3, lamp: Vec3, near: f32) -> bool {
        // Something as small as a ray, see `Collision::meet`.
        const RAY: Body = Body {
            width: 1.0,
            height: 1.0,
        };
        let (eyes, lamp) = (eyes.as_dvec3(), lamp.as_dvec3());
        let way = lamp - eyes;
        let feet = eyes - DVec3::Z * RAY.height / 2.0;
        self.objects.values().any(|object| {
            let is_hiding = object.is_visible && object.is_solid;
            let mover = object.mover.filter(|_| is_hiding);
            let Some(mover) = mover.filter(|_| !object.class.starts_with("func_breakable")) else {
                return false;
            };
            // Most are nowhere near.
            let [min, max] = self.world.bounds(mover);
            let [a, b] = [min, max].map(|corner| (corner - eyes) / way);
            let (enter, leave) = (a.min(b).max_element(), a.max(b).min_element());
            if !(enter <= leave && enter < 1.0 && leave > 0.0) {
                return false;
            }
            let hit = self.world.meet(mover, RAY, feet, way);
            hit.is_some_and(|share| (1.0 - share) * way.length() > f64::from(near))
        })
    }

    /// The color, the opacity and the size of something that is seen. Returns `false` for an input
    /// that is not known.
    pub(crate) fn paint(&mut self, id: Id, input: &str, parameter: &str) -> bool {
        let Some(object) = self.objects.get_mut(&id) else {
            return false;
        };
        let value = numbers(parameter).map(|[value]: [f32; 1]| value);
        let told = &mut object.told;
        match input {
            "color" => told.color = color(parameter).or(told.color),
            "alpha" => {
                let alpha = value.map(|value| (value / 255.0).clamp(0.0, 1.0));
                told.alpha = alpha.or(told.alpha);
            }
            "setscale" => told.scale = value.filter(|scale| *scale >= 0.0).or(told.scale),
            _ => return false,
        }
        true
    }

    /// Lights, ropes and stickers.
    pub(crate) fn tell_air(&mut self, id: Id, input: &str) -> bool {
        let Some(object) = self.objects.get_mut(&id) else {
            return false;
        };
        object.is_visible = match (object.class.as_str(), input) {
            ("env_sprite" | "env_glow", "showsprite") => true,
            ("env_sprite" | "env_glow", "hidesprite") => false,
            ("env_sprite" | "env_glow", "togglesprite") => !object.is_visible,
            ("point_spotlight", "lighton") => true,
            ("point_spotlight", "lightoff") => false,
            ("env_beam", "turnon") => true,
            ("env_beam", "turnoff") => false,
            ("env_beam", "toggle") => !object.is_visible,
            ("infodecal", "activate") => true,
            _ => return false,
        };
        true
    }
}
