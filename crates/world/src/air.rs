//! Fog, and how the map wants a thing to be shown apart from its material.
//! Rules: `docs/formats/materials.md`, 9.1, 10.9 and 10.10.

use glam::Vec3;
use headwater_formats::bsp::{Entity, Map};

use crate::keep;
use crate::placement;
use crate::sky::leaf_at;

/// `rendermode`, as far as maps use it for brushes and models. What the numbers mean was read from
/// the maps.
const FADED: [f32; 2] = [1.0, 2.0];
const ADDED: f32 = 5.0;

/// Leaves that are full of water or slime.
const WATER: u32 = 0x20 | 0x10;

/// How a thing is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    /// Multiplies the color of its textures. Brushes ignore it.
    pub color: [f32; 3],
    /// 0: it is not seen at all.
    pub opacity: f32,
    /// Added to what is behind it.
    pub is_added: bool,
}

impl Paint {
    pub const PLAIN: Self = Self {
        color: [1.0; 3],
        opacity: 1.0,
        is_added: false,
    };

    /// `color` and `opacity` are what signals have made of the keys, from 0 to 1.
    pub fn new(entity: &Entity, color: Option<[f32; 3]>, opacity: Option<f32>) -> Self {
        let [mode] = entity.numbers("rendermode").unwrap_or_default();
        // Without a mode the opacity means nothing: shelves have 0 there and are seen.
        let is_faded = FADED.contains(&mode) || mode == ADDED;
        Self {
            color: color
                .or_else(|| color_of(entity, "rendercolor"))
                .unwrap_or([1.0; 3]),
            opacity: if is_faded {
                opacity.unwrap_or_else(|| amount(entity))
            } else {
                1.0
            },
            is_added: mode == ADDED,
        }
    }
}

/// `renderamt` from 0 to 1.
pub(crate) fn amount(entity: &Entity) -> f32 {
    let amount = entity.numbers::<1>("renderamt");
    amount.map_or(1.0, |[amount]| (amount / 255.0).clamp(0.0, 1.0))
}

/// Three numbers from 0 to 255 as numbers from 0 to 1.
pub(crate) fn color_of(entity: &Entity, key: &str) -> Option<[f32; 3]> {
    let color = entity.numbers::<3>(key)?;
    Some(color.map(|value| (value / 255.0).clamp(0.0, 1.0)))
}

/// The keys of `env_fog_controller`, which `sky_camera` has too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fog {
    pub is_on: bool,
    /// As the screen shows it.
    pub color: [f32; 3],
    /// Seen instead when one looks against `toward`.
    pub other: Option<[f32; 3]>,
    pub toward: Vec3,
    pub start: f32,
    pub end: f32,
    /// How much of the color of a thing the fog takes at most.
    pub most: f32,
    /// Whether distances count from the eyes, and not from the plane through them.
    pub is_radial: bool,
}
keep!(struct Fog { is_on, color, other, toward, start, end, most, is_radial });

/// Fog in one direction, for the renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haze {
    pub color: [f32; 3],
    pub start: f32,
    pub end: f32,
    pub most: f32,
    pub is_radial: bool,
    /// Whether nothing is seen of the sky either.
    pub covers_sky: bool,
}

impl Fog {
    pub fn new(entity: &Entity) -> Self {
        let number = |key: &str| entity.numbers::<1>(key).map(|[number]| number);
        let is_set = |key: &str| number(key) == Some(1.0);
        let by_angles = || entity.numbers::<3>("angles").map(Self::toward);
        let by_direction = || entity.numbers::<3>("fogdir").map(Vec3::from);
        let toward = if is_set("use_angles") {
            by_angles()
        } else {
            by_direction()
        };
        Self {
            is_on: is_set("fogenable"),
            color: color_of(entity, "fogcolor").unwrap_or([1.0; 3]),
            other: color_of(entity, "fogcolor2").filter(|_| is_set("fogblend")),
            toward: toward.unwrap_or(Vec3::X).normalize_or_zero(),
            start: number("fogstart").unwrap_or(0.0),
            end: number("fogend").unwrap_or(0.0),
            most: number("fogmaxdensity").unwrap_or(1.0).clamp(0.0, 1.0),
            is_radial: is_set("fogradial"),
        }
    }

    /// Where the first color lies if `angles` tell it: opposite to where they point. Like those of the
    /// sun they say where light goes and not where it comes from; so it fits the sky of 8 maps of 9.
    pub fn toward(angles: [f32; 3]) -> Vec3 {
        placement::rotation(angles) * Vec3::NEG_X
    }

    /// For eyes that look along `ahead`. `None` if there is no fog.
    pub fn seen(&self, ahead: Vec3) -> Option<Haze> {
        // The shares change evenly with the cosine: of six ways this one fits the sky above the
        // horizon best, on twelve maps with two colors.
        let color = match self.other {
            Some(other) => {
                let share = 0.5 + 0.5 * ahead.dot(self.toward);
                Vec3::from(other).lerp(self.color.into(), share).into()
            }
            None => self.color,
        };
        (self.is_on && self.most > 0.0).then_some(Haze {
            color,
            start: self.start,
            end: self.end,
            most: self.most,
            is_radial: self.is_radial,
            covers_sky: false,
        })
    }
}

/// Water around the eyes: number of its TEXINFO. `None` in the air.
pub(crate) fn water_at(map: &Map, point: Vec3) -> Option<usize> {
    let leaf = &map.leaves[leaf_at(map, point)];
    let [.., low, high, _, _] = map.leaf_water.get(leaf.water?)?;
    let info = usize::from(u16::from_le_bytes([*low, *high]));
    (leaf.contents & WATER != 0 && info < map.texture_infos.len()).then_some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(keys: &[(&str, &str)]) -> Entity {
        let pairs = keys.iter();
        Entity {
            pairs: pairs
                .map(|(key, value)| (key.as_bytes().to_vec(), value.as_bytes().to_vec()))
                .collect(),
            model: None,
        }
    }

    /// `docs/formats/materials.md`, 10.9.
    #[test]
    fn modes_decide_whether_the_opacity_counts() {
        let paint = |mode: &str, amount: &str| {
            let keys = [("rendermode", mode), ("renderamt", amount)];
            Paint::new(&entity(&keys), None, None)
        };
        for (mode, amount, opacity, is_added) in [
            ("0", "0", 1.0, false),
            ("1", "0", 0.0, false),
            ("2", "51", 0.2, false),
            ("4", "0", 1.0, false),
            ("5", "255", 1.0, true),
            ("5", "51", 0.2, true),
            ("1", "999", 1.0, false),
            ("1", "none", 1.0, false),
        ] {
            let seen = paint(mode, amount);
            assert_eq!((seen.opacity, seen.is_added), (opacity, is_added), "{mode}");
        }
        let told = entity(&[("rendermode", "1"), ("rendercolor", "255 0 51")]);
        assert_eq!(Paint::new(&told, None, None).color, [1.0, 0.0, 0.2]);
        let paint = Paint::new(&told, Some([0.5; 3]), Some(0.25));
        assert_eq!((paint.color, paint.opacity), ([0.5; 3], 0.25));
    }

    #[test]
    fn fog_changes_its_color_with_the_way_one_looks() {
        let keys = [
            ("fogenable", "1"),
            ("fogblend", "1"),
            ("fogcolor", "255 255 255"),
            ("fogcolor2", "0 51 255"),
            ("fogstart", "-100"),
            ("fogend", "900"),
            ("fogdir", "0 2 0"),
            ("angles", "0 180 0"),
        ];
        let fog = Fog::new(&entity(&keys));
        let color = |ahead| fog.seen(ahead).unwrap().color;
        assert_eq!(color(Vec3::Y), [1.0; 3]);
        assert_eq!(color(Vec3::NEG_Y), [0.0, 0.2, 1.0]);
        assert!((color(Vec3::X)[0] - 0.5).abs() < 1e-6);
        let haze = fog.seen(Vec3::X).unwrap();
        assert_eq!((haze.start, haze.end, haze.most), (-100.0, 900.0, 1.0));
        assert!(!haze.is_radial);
        let turned = Fog::new(&entity(&[&keys[..], &[("use_angles", "1")]].concat()));
        // The angles look to -x, so the first color lies at +x.
        assert!(turned.toward.distance(Vec3::X) < 1e-6);
        let off = Fog {
            is_on: false,
            ..fog
        };
        assert_eq!(off.seen(Vec3::X), None);
    }
}
