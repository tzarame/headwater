//! How a material, and what the map asks for beyond it, is told to the shaders.

use headwater_world::air::Paint;
use headwater_world::materials::{Kind, Mask, Material, Normals, Screen, Second};

use crate::color;

/// Whether the alpha of the texture weakens a color that is added to what is behind it.
/// Unknown for materials with both `$additive` and `$translucent`.
const IS_ADDITIVE_WEAKENED_BY_TEXTURE: bool = false;

/// How a surface mixes with what is behind it, in the order of drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mixing {
    /// Covers everything drawn before and is behind everything drawn later.
    Backdrop,
    /// Has no colors and only keeps out what is behind it.
    Window,
    Solid,
    Cutout,
    Over,
    /// The same, but its color comes multiplied by its alpha, so that it can be brighter than white before.
    Covering,
    Added,
    Modulated,
    ModulatedTwice,
}

impl Mixing {
    pub fn new(kind: Kind) -> Self {
        match kind {
            Kind::Cutout { .. } => Self::Cutout,
            Kind::Water => Self::Over,
            Kind::Transparent {
                is_additive: true, ..
            } => Self::Added,
            Kind::Transparent { .. } => Self::Over,
            Kind::Modulated { is_doubled: false } => Self::Modulated,
            Kind::Modulated { is_doubled: true } => Self::ModulatedTwice,
            Kind::Sky { .. } => Self::Window,
            Kind::Opaque | Kind::NotDrawn => Self::Solid,
        }
    }

    pub fn is_see_through(self) -> bool {
        self >= Self::Over
    }

    /// `MIXING` in `surface.glsl`, which knows only what matters there.
    pub fn number(self) -> u32 {
        match self {
            Self::Backdrop | Self::Window | Self::Solid | Self::Over => 0,
            Self::Cutout => 1,
            Self::Added => 2,
            Self::Modulated => 3,
            Self::ModulatedTwice => 4,
            Self::Covering => 5,
        }
    }
}

/// Bits of [`Look::flags`]. Must match `surface.glsl`, where they are explained, and `map.frag`.
mod flag {
    pub const IS_LIT: u32 = 0x1;
    pub const USES_TEXTURE_ALPHA: u32 = 0x2;
    pub const IS_SOFT: u32 = 0x4;
    pub const GLOWS: u32 = 0x8;
    pub const HAS_FOG: u32 = 0x10;
    pub const REFLECTS: u32 = 0x20;
    pub const BASE_IS_MASK: u32 = 0x40;
    pub const NORMALS_ARE_MASK: u32 = 0x80;
    pub const HAS_MASK: u32 = 0x100;
    pub const HAS_DIRECTIONS: u32 = 0x200;
    pub const HAS_SHARES: u32 = 0x400;
    pub const COVERS: u32 = 0x800;
    pub const MULTIPLIES: u32 = 0x1000;
    pub const IRIS: u32 = 0x2000;
    pub const GLOW_ALPHA: u32 = 0x4000;
    pub const GLOW_COLOR: u32 = 0x8000;
    pub const FADES: u32 = 0x10000;
    pub const TAKES_BEAM: u32 = 0x20000;
    pub const IS_LIT_EVENLY: u32 = 0x40000;
    pub const TRACES: u32 = 0x80000;
    pub const IS_SCREEN: u32 = 0x100000;
}

/// The part of the constants that depends on the material. Must match `Draw` in `draw.glsl`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Look {
    pub color: [f32; 4],
    /// The fourth number is the saturation of reflections.
    pub glow: [f32; 4],
    /// The fourth number is their contrast.
    reflection: [f32; 4],
    pub threshold: f32,
    detail_scale: f32,
    detail_strength: f32,
    pub flags: u32,
}

impl Look {
    /// `has_cube` tells whether there is anything to reflect. `reflects` switches off all reflections
    /// but those of water.
    pub fn new(material: &Material, kind: Kind, has_cube: bool, reflects: bool) -> Self {
        let is_water = kind == Kind::Water;
        let reflection = material.reflection;
        let shown = reflection.filter(|_| has_cube && (is_water || reflects));
        let is_dull = material.is_mirror && shown.is_none();
        let mut color = material.color;
        if is_dull {
            // It takes the light of its place instead of a picture of it.
            color = reflection.map_or([1.0; 3], |reflection| reflection.tint);
        }
        if is_water && color::IS_WATER_STORED_LIKE_TEXTURES {
            color = color::factor(color);
        }
        let [r, g, b] = color;
        let [glow_r, glow_g, glow_b] = material.glow.unwrap_or_default();
        let uses_texture_alpha = match kind {
            Kind::Transparent {
                uses_texture_alpha,
                is_additive,
            } => uses_texture_alpha && (!is_additive || IS_ADDITIVE_WEAKENED_BY_TEXTURE),
            _ => false,
        };
        let reflection = shown;
        let is_light = Mixing::new(kind) == Mixing::Added;
        let mut flags = 0;
        for (flag, is_set) in [
            (flag::IS_LIT, material.is_lit || is_dull),
            (flag::USES_TEXTURE_ALPHA, uses_texture_alpha),
            (flag::IS_SOFT, material.is_softly_lit),
            (flag::GLOWS, material.glow.is_some()),
            (flag::HAS_FOG, material.has_fog),
            (flag::REFLECTS, reflection.is_some()),
            (flag::IS_SCREEN, material.screen.is_some()),
            (
                flag::TAKES_BEAM,
                (material.is_lit || is_dull) && !is_light || material.takes_beam,
            ),
            (flag::IS_LIT_EVENLY, material.is_lit_evenly),
        ] {
            flags |= if is_set { flag } else { 0 };
        }
        flags |= match reflection.map(|reflection| reflection.mask) {
            None | Some(Mask::None) => 0,
            Some(Mask::Base) => flag::BASE_IS_MASK,
            Some(Mask::Normals) => flag::NORMALS_ARE_MASK,
            Some(Mask::Texture) => flag::HAS_MASK,
        };
        flags |= match (material.normals, material.normals_hold) {
            (None, _) => 0,
            (Some(_), Normals::Directions) => flag::HAS_DIRECTIONS,
            (Some(_), Normals::Shares) => flag::HAS_SHARES,
        };
        flags |= match (material.second, material.second_does) {
            (None, _) => 0,
            (_, Second::Covers) => flag::COVERS,
            (_, Second::Multiplies) => flag::MULTIPLIES,
            (_, Second::Iris) => flag::IRIS,
            (_, Second::GlowAlpha) => flag::GLOW_ALPHA,
            (_, Second::GlowColor) => flag::GLOW_COLOR,
        };
        let strength = if material.is_mirror {
            1.0
        } else {
            color::REFLECTIONS
        };
        let [tint_r, tint_g, tint_b] = reflection.map_or([0.0; 3], |reflection| {
            reflection.tint.map(|value| value * strength)
        });
        let (contrast, saturation) = reflection.map_or((0.0, 1.0), |reflection| {
            (reflection.contrast, reflection.saturation)
        });
        let look = Self {
            color: [r, g, b, material.opacity],
            glow: [glow_r, glow_g, glow_b, saturation],
            reflection: [tint_r, tint_g, tint_b, contrast],
            threshold: match kind {
                Kind::Cutout { threshold } => threshold,
                _ => 0.0,
            },
            detail_scale: material.detail_scale,
            detail_strength: material.detail.map_or(0.0, |_| material.detail_strength),
            flags,
        };
        if is_water {
            look.of_water(material)
        } else {
            look
        }
    }

    /// For water: what else it needs stands in place of what only other things have. Must match
    /// `water.frag`.
    fn of_water(self, material: &Material) -> Self {
        let waves = material.waves;
        let [[u, v], [second_u, second_v], [third_u, third_v]] = waves.shifts;
        let [start, end] = material.murk.unwrap_or_default();
        Self {
            glow: [waves.rate, waves.bends_mirrored, waves.bends_seen, start],
            reflection: [u, v, second_u, second_v],
            threshold: end,
            detail_scale: third_u,
            detail_strength: third_v,
            // Not its surface but what swims in it, and that faces no side.
            flags: self.flags | flag::TAKES_BEAM | flag::IS_LIT_EVENLY,
            ..self
        }
    }

    /// The same for something that shows its own surroundings and not a picture of something else.
    /// Water needs no picture for that.
    pub fn tracing(mut self, is_water: bool) -> Self {
        if is_water || self.flags & flag::REFLECTS != 0 {
            self.flags |= flag::TRACES;
        }
        self
    }

    /// Whether it shows what a camera sees.
    pub fn is_screen(&self) -> bool {
        self.flags & flag::IS_SCREEN != 0
    }

    /// The same at a moment. What it needs besides stands in place of what only shiny things have.
    pub fn at(mut self, screen: &Screen, seconds: f32) -> Self {
        let [r, g, b] = screen.color(seconds.into());
        let [u, v] = screen.place(seconds.into());
        self.color = [r, g, b, self.color[3]];
        self.glow[3] = screen.saturation;
        self.reflection = [u, v, 0.0, 0.0];
        self
    }

    /// Whether its second texture covers the first one here and there.
    pub fn is_blend(&self) -> bool {
        self.flags & flag::COVERS != 0
    }

    /// Whether rays can tell what it reflects.
    pub fn is_traced(&self) -> bool {
        self.flags & flag::TRACES != 0
    }

    /// The same, but less of it.
    pub fn faded(mut self, opacity: f32) -> Self {
        self.color[3] *= opacity;
        self
    }

    /// For a strip in the air. `color` multiplies the texture as the screen shows it, and the alpha of the
    /// texture counts if it `has_alpha`. It has no normals: colors stand in their place.
    pub fn of_strip(self, color: [f32; 3], opacity: f32, has_alpha: bool) -> Self {
        let [r, g, b] = color::factor(color);
        let alpha = if has_alpha {
            flag::USES_TEXTURE_ALPHA
        } else {
            0
        };
        Self {
            color: [r, g, b, opacity],
            flags: self.flags & !(flag::IS_LIT | flag::TAKES_BEAM) | flag::FADES | alpha,
            ..self
        }
    }

    /// What becomes of it, and of the way it is mixed, if the map asks to show it so.
    pub fn painted(mut self, mixing: Mixing, paint: Paint) -> (Self, Mixing) {
        let is_light = mixing == Mixing::Added;
        // The color of light in the air counts as the screen shows it.
        let color = if is_light {
            color::factor(paint.color)
        } else {
            paint.color
        };
        for (own, color) in self.color.iter_mut().zip(color) {
            *own *= color;
        }
        // Such light also ignores the opacity: the beams under the roof of the station have next to
        // none, and nobody would have put them there to be unseen. A conclusion from the maps.
        if is_light || (paint.opacity >= 1.0 && !paint.is_added) {
            return (self, mixing);
        }
        self.color[3] *= paint.opacity;
        if mixing == Mixing::Cutout {
            self.flags |= flag::USES_TEXTURE_ALPHA;
        }
        match (paint.is_added, mixing.is_see_through()) {
            (true, _) => {
                self.flags &= !flag::TAKES_BEAM;
                (self, Mixing::Added)
            }
            (false, true) => (self, mixing),
            (false, false) => (self, Mixing::Over),
        }
    }
}

#[cfg(test)]
mod tests {
    use headwater_world::materials::{Outcome, Reflection};

    use super::*;

    #[test]
    fn a_mirror_shows_its_surroundings_or_else_their_light() {
        let mut glass = Material::plain("glass".to_owned(), Outcome::Resolved, Kind::Opaque);
        glass.color = [0.0; 3];
        glass.reflection = Some(Reflection {
            tint: [0.5, 0.25, 1.0],
            ..Reflection::PLAIN
        });
        let look = |glass: &Material, has_cube, reflects| {
            let look = Look::new(glass, Kind::Opaque, has_cube, reflects);
            let [color, reflection] = [look.color, look.reflection].map(|[r, g, b, _]| [r, g, b]);
            (color, reflection, look.flags & flag::IS_LIT != 0)
        };
        let weak = [0.5, 0.25, 1.0].map(|tint| tint * color::REFLECTIONS);
        assert_eq!(look(&glass, true, true), ([0.0; 3], weak, false));
        glass.is_mirror = true;
        assert_eq!(
            look(&glass, true, true),
            ([0.0; 3], [0.5, 0.25, 1.0], false)
        );
        for (has_cube, reflects) in [(false, true), (true, false)] {
            assert_eq!(
                look(&glass, has_cube, reflects),
                ([0.5, 0.25, 1.0], [0.0; 3], true)
            );
        }
    }
}
