//! The baked light of all faces in one picture. Rules: `docs/formats/bsp-v20.md`, section 11.

use std::cmp::Reverse;

use headwater_formats::bsp::{Entity, FaceLight, Map, Sample};

/// Two to the power of the exponent of a sample.
fn scale(exponent: i32) -> f32 {
    // Not `exp2`, which is slow, and in `f64`, which holds the lowest one as it is.
    f64::from_bits(((exponent + 1023) as u64) << 52) as f32
}

/// Red, green and blue of a sample in one common scale. How bright that is, the renderer decides.
pub fn colors([r, g, b, exponent]: Sample) -> [f32; 3] {
    let scale = scale(i32::from(exponent as i8));
    [r, g, b].map(|value| f32::from(value) * scale)
}

/// Where a sample lies inside its pixel, along both sides: in the middle.
pub const SAMPLE_CENTER: f32 = 0.5;

/// The style of light that never changes.
const CONSTANT_STYLE: u8 = 0;

/// `spawnflags` bit of a lamp that is dark until something switches it on.
const STARTS_DARK: u32 = 0x1;

/// How bright the light of each style is now, from 0 to 1. The map stores it for 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Styles([f32; 256]);

impl Styles {
    /// When the map starts.
    /// shortcut: lamps that flicker without a name shine steadily, until the engine plays their
    /// patterns.
    pub fn at_start(map: &Map) -> Self {
        let mut styles = Self([0.0; 256]);
        styles.0[usize::from(CONSTANT_STYLE)] = 1.0;
        let is_lamp = |entity: &&Entity| {
            let class = entity.class();
            [&b"light"[..], b"light_spot"]
                .iter()
                .any(|name| class.eq_ignore_ascii_case(name))
        };
        for lamp in map.entities.iter().filter(is_lamp) {
            let [flags] = lamp.numbers::<1>("spawnflags").unwrap_or_default();
            let [style] = lamp.numbers::<1>("style").unwrap_or_default();
            let is_on = flags as u32 & STARTS_DARK == 0;
            let own = brightness(is_on, lamp.get("pattern").unwrap_or_default());
            if let Some(known) = styles.0.get_mut(style as usize) {
                *known = known.max(own);
            }
        }
        styles
    }

    /// Of a style as lamps name it.
    pub fn of(&self, style: i32) -> f32 {
        let style = usize::try_from(style).ok();
        let known = style.and_then(|style| self.0.get(style));
        known.copied().unwrap_or(0.0)
    }

    pub fn set(&mut self, style: u8, is_on: bool, pattern: &str) {
        self.0[usize::from(style)] = brightness(is_on, pattern.as_bytes());
    }
}

/// How bright a lamp is that shines or not. Letters of its pattern go from `a`, dark, to `z`,
/// bright. How fast they follow each other and how bright those between are is not described, so
/// they count evenly and all at once.
/// shortcut: a pattern does not flicker, play it when its speed is known.
fn brightness(is_on: bool, pattern: &[u8]) -> f32 {
    let letters = pattern.iter().filter(|letter| letter.is_ascii_lowercase());
    let letters: Vec<_> = letters.map(|letter| f32::from(letter - b'a')).collect();
    match (is_on, letters.len()) {
        (false, _) => 0.0,
        (true, 0) => 1.0,
        (true, count) => letters.iter().sum::<f32>() / count as f32 / f32::from(b'z' - b'a'),
    }
}

/// Every device can read a picture of this size. All the light that the game allows in one map
/// takes about half of it.
/// shortcut: only one picture, use several if a real map has more light than that.
const MAX_SIDE: usize = 4096;
/// Repeated samples around each face, so that smoothing never reaches the light of another one.
pub(crate) const BORDER: usize = 1;

/// Place of a sample in `Map::light`. `style` is a number in the list of the face. `map` is 0 for
/// light without a direction and 1 to 3 for the three directions.
fn sample_place(light: &FaceLight, style: usize, map: usize, [s, t]: [usize; 2]) -> usize {
    let [width, height] = light.size;
    let maps_before = style * light.maps + map;
    let samples_before = maps_before * width * height + t * width + s;
    light.offset + size_of::<Sample>() * samples_before
}

/// Light that a face needs.
#[derive(Clone, Copy)]
pub struct Wanted<'a> {
    pub light: &'a FaceLight,
    /// 4 with the three directions, 1 without.
    maps: usize,
}

impl<'a> Wanted<'a> {
    /// The directions only matter for a material with normals.
    pub fn new(light: &'a FaceLight, has_normals: bool) -> Self {
        let has_room = light.maps * (light.size[0] + 2 * BORDER) <= MAX_SIDE;
        let maps = if has_normals && has_room {
            light.maps
        } else {
            1
        };
        Self { light, maps }
    }

    /// How far to the right the light for the next direction lies, in samples. 0 without them.
    pub fn step(self) -> usize {
        match self.maps {
            1 => 0,
            _ => self.light.size[0] + 2 * BORDER,
        }
    }

    /// Of all its maps next to each other, each with its own border.
    fn area(self) -> [usize; 2] {
        let [width, height] = self.light.size.map(|side| side + 2 * BORDER);
        [self.maps * width, height]
    }

    /// Everything in this area, row by row. `light` is `Map::light`.
    fn samples(self, light: &[u8], styles: &Styles) -> Vec<Sample> {
        let face = self.light;
        let shining = (0..face.style_count).map(|n| (n, styles.of(face.styles[n].into())));
        let shining: Vec<_> = shining
            .filter(|(_, brightness)| *brightness > 0.0)
            .collect();
        let [width, height] = self.area();
        let own_width = width / self.maps;
        let mut samples = Vec::with_capacity(width * height);
        for (y, x) in (0..height).flat_map(|y| (0..width).map(move |x| (y, x))) {
            let inside =
                |at: usize, side: usize| at.saturating_sub(BORDER).min(face.size[side] - 1);
            let place = [inside(x % own_width, 0), inside(y, 1)];
            let stored = |style: usize| -> Sample {
                let from = sample_place(face, style, x / own_width, place);
                *light[from..].first_chunk().expect("the map checked it")
            };
            samples.push(match shining[..] {
                // Without any the face stays black.
                [] => Sample::default(),
                [(style, 1.0)] => stored(style),
                _ => sum(shining.iter().map(|&(style, share)| (stored(style), share))),
            });
        }
        samples
    }

    /// How to find it again when lamps are switched, `None` if none can change it. `place` is that
    /// of its first sample.
    pub fn changing(self, face: usize, place: [usize; 2]) -> Option<Changing> {
        let mut styles = self.light.styles[..self.light.style_count].iter();
        styles
            .any(|style| *style != CONSTANT_STYLE)
            .then(|| Changing {
                face,
                maps: self.maps,
                corner: place.map(|side| side - BORDER),
            })
    }
}

/// A face whose light depends on lamps that can be switched.
#[derive(Clone, Debug)]
pub struct Changing {
    face: usize,
    maps: usize,
    /// Of its area in the atlas.
    corner: [usize; 2],
}

/// A part of the atlas that looks different now.
#[derive(Debug)]
pub struct Area {
    pub corner: [usize; 2],
    pub size: [usize; 2],
    /// Row by row.
    pub samples: Vec<Sample>,
}

impl Changing {
    /// `None` if it is the same in both lights.
    pub fn area(&self, map: &Map, before: &Styles, now: &Styles) -> Option<Area> {
        let light = map.faces[self.face].light.as_ref()?;
        let mut styles = light.styles[..light.style_count].iter();
        let is_changed = |&style: &u8| before.of(style.into()) != now.of(style.into());
        styles.any(is_changed).then(|| {
            let wanted = Wanted {
                light,
                maps: self.maps,
            };
            Area {
                corner: self.corner,
                size: wanted.area(),
                samples: wanted.samples(&map.light, now),
            }
        })
    }
}

/// Light of many faces next to each other, as the map stores it. s goes to the right, t down.
#[derive(Debug, Default)]
pub struct Atlas {
    /// Never zero, except in the default value.
    pub size: [usize; 2],
    /// Row by row.
    pub samples: Vec<Sample>,
    /// Filled by whoever knows the numbers of the faces.
    pub changing: Vec<Changing>,
    /// The same: the number of each face, and where its light begins.
    pub places: Vec<(usize, [usize; 2])>,
}

impl Atlas {
    /// `light` is `Map::light`. Also returns the place of the first sample of each face, or `None`
    /// if there was no room for it.
    pub fn new(light: &[u8], faces: &[Wanted], styles: &Styles) -> (Self, Vec<Option<[usize; 2]>>) {
        let areas = faces.iter().map(|face| {
            let [width, height] = face.area();
            (width * height) as u64
        });
        let widest = faces.iter().map(|face| face.area()[0]).max();
        let width = (areas.sum::<u64>() as f64).sqrt() as usize;
        let width = width.max(widest.unwrap_or(1));
        let width = width.checked_next_power_of_two().unwrap_or(MAX_SIDE);
        let width = width.min(MAX_SIDE);

        // Rows of faces, the highest first, so that little space above the others is lost.
        let mut order: Vec<_> = (0..faces.len()).collect();
        order.sort_by_key(|&number| Reverse(faces[number].light.size[1]));
        let mut places = vec![None; faces.len()];
        let (mut x, mut y, mut row) = (0, 0, 0);
        for number in order {
            let size = faces[number].area();
            if x + size[0] > width {
                (x, y, row) = (0, y + row, 0);
            }
            if y + size[1] <= MAX_SIDE {
                places[number] = Some([x + BORDER, y + BORDER]);
                x += size[0];
                row = row.max(size[1]);
            }
        }

        let height = (y + row).max(1);
        let mut samples = vec![Sample::default(); width * height];
        for (wanted, place) in faces.iter().zip(&places) {
            let Some([left, top]) = place.map(|place| place.map(|side| side - BORDER)) else {
                continue;
            };
            let own = wanted.samples(light, styles);
            let own_width = wanted.area()[0];
            for (row, own) in own.chunks(own_width).enumerate() {
                let start = (top + row) * width + left;
                samples[start..start + own_width].copy_from_slice(own);
            }
        }
        let atlas = Self {
            size: [width, height],
            samples,
            changing: Vec::new(),
            places: Vec::new(),
        };
        (atlas, places)
    }
}

/// Samples together, each with a share of its light, as exact as a sample can hold it.
fn sum(samples: impl Iterator<Item = (Sample, f32)>) -> Sample {
    let mut sum = [0.0; 3];
    for (sample, share) in samples {
        let color = colors(sample);
        sum = [0, 1, 2].map(|channel| sum[channel] + color[channel] * share);
    }
    let largest = sum[0].max(sum[1]).max(sum[2]).min(f32::MAX) / 255.0;
    // The lowest power of two with which the largest color still fits into its byte.
    const FRACTION: u32 = 23;
    let whole = (largest.to_bits() >> FRACTION) as i32 - 127;
    let exponent = (whole + i32::from(largest > scale(whole))).clamp(-127, 127);
    let step = scale(-exponent);
    let [r, g, b] = sum.map(|value| (value * step + 0.5) as u8);
    [r, g, b, exponent as i8 as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_added_with_their_exponents() {
        let half = -1_i8 as u8;
        for (a, b, expected) in [
            ([10, 20, 30, 0], [1, 2, 3, 0], [11.0, 22.0, 33.0]),
            ([200, 0, 100, 0], [200, 100, 0, half], [300.0, 50.0, 100.0]),
            ([0; 4], [0; 4], [0.0; 3]),
            ([255, 1, 0, 5], [0; 4], [8160.0, 32.0, 0.0]),
        ] {
            let seen = colors(sum([(a, 1.0), (b, 1.0)].into_iter()));
            let largest = expected.iter().copied().fold(0.0, f32::max);
            for (seen, expected) in seen.iter().zip(expected) {
                let is_near = (seen - expected).abs() <= largest / 255.0;
                assert!(is_near, "{a:?} {b:?}: {seen}");
            }
        }
        // Half of a lamp, and everything that a damaged file can hold.
        assert_eq!(
            colors(sum([([200, 100, 0, 1], 0.5)].into_iter())),
            [200.0, 100.0, 0.0]
        );
        for exponent in 0..=255 {
            let same = [255, 128, 0, exponent];
            let twice = colors(sum([(same, 1.0), (same, 1.0)].into_iter()));
            let once = colors(same);
            if once[0] < f32::MAX / 2.0 {
                assert!(
                    (twice[0] - 2.0 * once[0]).abs() <= once[0] / 100.0,
                    "{exponent}"
                );
            }
        }
    }

    #[test]
    fn a_pattern_goes_from_dark_to_bright() {
        let seen = [&b""[..], b"z", b"a", b"az", b"1", b"za b"].map(|text| brightness(true, text));
        assert_eq!(&seen[..5], [1.0, 1.0, 0.0, 0.5, 1.0]);
        assert!((seen[5] - 26.0 / 75.0).abs() < 1e-6);
        assert_eq!(brightness(false, b"z"), 0.0);
    }
}
