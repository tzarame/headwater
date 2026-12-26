//! Letters and signs, drawn from font files into one sheet for the graphics card.

use std::collections::HashMap;
use std::rc::Rc;

use fontdue::{Font as Outlines, FontSettings};
use headwater_files::Game;
use headwater_world::attempt::attempt;
use headwater_world::overlay::Sheet;

use crate::scheme::{Face, Font, title_font};

const FILES: [(Face, &str); 2] = [
    (Face::Signs, "resource/halflife2.ttf"),
    (Face::Crosshairs, "resource/hl2crosshairs.ttf"),
];
/// PT Sans Caption Bold by ParaType, SIL Open Font License 1.1. The license lies next to it.
const LETTERS: &[u8] = include_bytes!("../../../assets/fonts/PTSansCaption-Bold.ttf");

/// Every device takes a texture of this size.
const WIDEST: usize = 4096;
/// More rows are not made: a sign that finds no room is not shown.
const HIGHEST: usize = 4096;
/// Free pixels around each sign, so that none is seen at the edge of another.
const GAP: usize = 1;
/// No sign is larger, in pixels.
const LARGEST: f32 = 600.0;
/// The side of a square that is covered completely.
const FULL: usize = 4;

/// The outlines of all faces. `None` for a file that the game does not have.
pub struct Faces(HashMap<Face, Outlines>);

/// A sign on the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glyph {
    /// Upper left corner on the sheet and size, in pixels.
    pub corner: [f32; 2],
    pub size: [f32; 2],
    /// From the pen to the left side, and from the base line up to the upper side.
    pub offset: [f32; 2],
    /// How far the pen goes on.
    pub step: f32,
}

/// What tells two signs apart: face, letter, size and blur in quarters of a pixel, and whether it is
/// bold.
type Key = (Face, char, u32, u32, bool);

fn key(font: &Font, letter: char) -> Key {
    let quarters = |value: f32| (value * 4.0).round() as u32;
    let is_bold = font.is_bold && font.face != Face::Letters;
    (
        font.face,
        letter,
        quarters(font.size),
        quarters(font.blur),
        is_bold,
    )
}

impl Faces {
    pub fn load(game: &Game, warnings: &mut Vec<String>) -> Self {
        let mut faces = HashMap::new();
        for (face, name) in FILES {
            let outlines = crate::read(game, name).and_then(|data| outlines(&data));
            match outlines {
                Ok(outlines) => {
                    faces.insert(face, outlines);
                }
                Err(reason) => warnings.push(format!("{name}: {reason}; its signs are not shown")),
            }
        }
        let own = outlines(LETTERS).expect("the font of the engine is good");
        faces.insert(Face::Letters, own);
        Self(faces)
    }

    /// Only letters, and those of the name of the game if it has some.
    pub fn for_menu(game: &Game) -> Self {
        let own = outlines(LETTERS).expect("the font of the engine is good");
        let mut faces = HashMap::from([(Face::Letters, own)]);
        let title = || outlines(&crate::read(game, &title_font(game)?).ok()?).ok();
        let title = title();
        faces.extend(title.map(|title| (Face::Title, title)));
        Self(faces)
    }

    /// Whether every letter of a text can be shown.
    pub fn can_show(&self, face: Face, text: &str) -> bool {
        let is_known = |own: &Outlines, letter: char| {
            letter.is_whitespace() || own.lookup_glyph_index(letter) != 0
        };
        let own = self.0.get(&face);
        own.is_some_and(|own| text.chars().all(|letter| is_known(own, letter)))
    }

    pub fn has(&self, face: Face) -> bool {
        self.0.contains_key(&face)
    }

    /// From the upper side of a line to its base line, in pixels.
    pub fn ascent(&self, font: &Font) -> f32 {
        let lines = self.0.get(&font.face);
        let lines = lines.and_then(|own| own.horizontal_line_metrics(font.size));
        lines.map_or(font.size, |lines| lines.ascent)
    }

    /// How wide a text is, in pixels.
    pub fn width(&self, font: &Font, text: &str) -> f32 {
        let own = self.0.get(&font.face);
        let step = |letter| own.map_or(0.0, |own| own.metrics(letter, font.size).advance_width);
        text.chars().map(step).sum()
    }

    /// Lines that are no wider than so many pixels, unless a single word is.
    pub fn wrapped(&self, text: &str, font: &Font, room: f32) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.lines() {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                let longer = format!("{line} {word}");
                if line.is_empty() {
                    line = word.to_owned();
                } else if self.width(font, &longer) <= room {
                    line = longer;
                } else {
                    lines.push(std::mem::replace(&mut line, word.to_owned()));
                }
            }
            lines.push(line);
        }
        lines
    }
}

/// A damaged file must not take the engine down, whatever the library makes of it.
fn outlines(data: &[u8]) -> Result<Outlines, String> {
    match attempt(|| Outlines::from_bytes(data, FontSettings::default())) {
        Some(outlines) => outlines.map_err(str::to_owned),
        None => Err("the file is damaged".to_owned()),
    }
}

/// All signs that a screen of one size needs.
#[derive(Default)]
pub struct Glyphs {
    pub sheet: Rc<Sheet>,
    glyphs: HashMap<Key, Glyph>,
    /// Quarters of a disc, by their radius.
    corners: HashMap<u32, Glyph>,
}

impl Glyphs {
    /// `wanted` are fonts with the letters that are needed of each, `radii` those of round corners.
    pub fn new(faces: &Faces, wanted: &[(Font, String)], radii: &[u32]) -> Self {
        let mut drawn: Vec<(Result<Key, u32>, Glyph, Vec<u8>)> = Vec::new();
        for (font, text) in wanted {
            for letter in text.chars() {
                let key = key(font, letter);
                if !drawn.iter().any(|(own, ..)| *own == Ok(key))
                    && let Some((glyph, pixels)) = draw(faces, font, letter)
                {
                    drawn.push((Ok(key), glyph, pixels));
                }
            }
        }
        for &radius in radii {
            let (glyph, pixels) = quarter(radius as usize);
            drawn.push((Err(radius), glyph, pixels));
        }
        // The highest first: then little room is lost.
        drawn.sort_by(|(_, a, _), (_, b, _)| b.size[1].total_cmp(&a.size[1]));

        let mut result = Self::default();
        let mut cover = vec![0; WIDEST * FULL];
        for line in cover.chunks_mut(WIDEST) {
            line[..FULL].fill(255);
        }
        let (mut x, mut y, mut row) = (FULL + GAP, 0, FULL);
        for (key, mut glyph, pixels) in drawn {
            let [width, height] = glyph.size.map(|side| side as usize);
            if x + width > WIDEST {
                (x, y, row) = (0, y + row + GAP, 0);
            }
            if width > WIDEST || y + height > HIGHEST {
                continue;
            }
            row = row.max(height);
            cover.resize(cover.len().max(WIDEST * (y + row + GAP)), 0);
            for (line, own) in pixels.chunks(width.max(1)).enumerate() {
                cover[(y + line) * WIDEST + x..][..own.len()].copy_from_slice(own);
            }
            glyph.corner = [x as f32, y as f32];
            match key {
                Ok(key) => result.glyphs.insert(key, glyph),
                Err(radius) => result.corners.insert(radius, glyph),
            };
            x += width + GAP;
        }
        let size = [WIDEST as u32, (cover.len() / WIDEST) as u32];
        result.sheet = Rc::new(Sheet { size, cover });
        result
    }

    pub fn get(&self, font: &Font, letter: char) -> Option<&Glyph> {
        self.glyphs.get(&key(font, letter))
    }

    /// The upper left quarter of a disc.
    pub fn corner(&self, radius: u32) -> Option<&Glyph> {
        self.corners.get(&radius)
    }

    /// A point of the sheet that is covered completely.
    pub fn full(&self) -> [f32; 2] {
        [FULL as f32 / 2.0; 2]
    }
}

fn draw(faces: &Faces, font: &Font, letter: char) -> Option<(Glyph, Vec<u8>)> {
    let outlines = faces.0.get(&font.face)?;
    let number = outlines.lookup_glyph_index(letter);
    if number == 0 && font.face != Face::Letters {
        return None;
    }
    let size = font.size.clamp(1.0, LARGEST);
    let expected = outlines.metrics_indexed(number, size);
    if expected.width.max(expected.height) > 2 * LARGEST as usize {
        return None;
    }
    let (metrics, pixels) = outlines.rasterize_indexed(number, size);
    let mut glyph = Glyph {
        corner: [0.0; 2],
        size: [metrics.width as f32, metrics.height as f32],
        offset: [
            metrics.xmin as f32,
            (metrics.ymin + metrics.height as i32) as f32,
        ],
        step: metrics.advance_width,
    };
    let mut pixels = Pixels {
        width: metrics.width,
        cover: pixels,
    };
    if font.is_bold && font.face != Face::Letters {
        // The file has only thin ones.
        let more = (size / 24.0).round().max(1.0) as usize;
        pixels = pixels.wider(more);
        glyph.size[0] += more as f32;
    }
    if font.blur > 0.0 {
        let reach = font.blur.ceil() as usize;
        pixels = pixels.blurred(reach);
        let more = reach as f32;
        glyph.size = glyph.size.map(|side| side + 2.0 * more);
        glyph.offset = [glyph.offset[0] - more, glyph.offset[1] + more];
        if font.rows > 0.0 {
            let rows = font.rows.round().max(1.0) as usize;
            let width = pixels.width.max(1);
            let lines = pixels.cover.chunks_mut(width).enumerate();
            for (_, line) in lines.filter(|(number, _)| number / rows % 2 == 1) {
                line.iter_mut().for_each(|cover| *cover /= 2);
            }
        }
    }
    Some((glyph, pixels.cover))
}

struct Pixels {
    width: usize,
    cover: Vec<u8>,
}

impl Pixels {
    /// The same with so many more columns, each of them as covered as any to its left.
    fn wider(&self, more: usize) -> Self {
        let mut cover = Vec::new();
        for line in self.cover.chunks(self.width.max(1)) {
            cover.extend((0..self.width + more).map(|x| {
                let own = x.saturating_sub(more)..(x + 1).min(line.len());
                line[own].iter().copied().max().unwrap_or(0)
            }));
        }
        Self {
            width: self.width + more,
            cover,
        }
    }

    /// Spreads every pixel this far to all sides.
    fn blurred(&self, reach: usize) -> Self {
        let width = self.width + 2 * reach;
        let height = self.cover.len() / self.width.max(1) + 2 * reach;
        let mut wide = vec![0.0; width * height];
        for (y, line) in self.cover.chunks(self.width.max(1)).enumerate() {
            for (x, cover) in line.iter().enumerate() {
                wide[(y + reach) * width + x + reach] = f32::from(*cover);
            }
        }
        // Twice half as far gives a soft edge.
        for step in [reach.div_ceil(2), reach / 2]
            .into_iter()
            .filter(|step| *step > 0)
        {
            wide = spread(&wide, width, height, 1, step);
            wide = spread(&wide, width, height, width, step);
        }
        Self {
            width,
            cover: wide.iter().map(|cover| cover.round() as u8).collect(),
        }
    }
}

/// The mean of each pixel with its neighbours up to `reach` away, along rows (`stride` 1) or columns.
fn spread(pixels: &[f32], width: usize, height: usize, stride: usize, reach: usize) -> Vec<f32> {
    let (count, lines, next) = if stride == 1 {
        (width, height, width)
    } else {
        (height, width, 1)
    };
    let mut result = vec![0.0; pixels.len()];
    for line in 0..lines {
        let at = |n: usize| line * next + n * stride;
        let mut sum: f32 = (0..reach.min(count)).map(|n| pixels[at(n)]).sum();
        for n in 0..count {
            sum += if n + reach < count {
                pixels[at(n + reach)]
            } else {
                0.0
            };
            sum -= if n > reach {
                pixels[at(n - reach - 1)]
            } else {
                0.0
            };
            result[at(n)] = sum.max(0.0) / (2 * reach + 1) as f32;
        }
    }
    result
}

fn quarter(radius: usize) -> (Glyph, Vec<u8>) {
    let side = radius as f32;
    let cover = |n: usize| {
        let [x, y] = [n % radius, n / radius].map(|n| side - n as f32 - 0.5);
        let inside = side - (x * x + y * y).sqrt() + 0.5;
        (inside.clamp(0.0, 1.0) * 255.0) as u8
    };
    let glyph = Glyph {
        size: [side; 2],
        ..Glyph::default()
    };
    (glyph, (0..radius * radius).map(cover).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blurring_keeps_the_sum_and_stays_in_its_place() {
        let mut cover = vec![0; 15];
        cover[7] = 240;
        let one = Pixels { width: 5, cover };
        let wide = one.blurred(4);
        assert_eq!((wide.width, wide.cover.len()), (13, 13 * 11));
        let sum: u32 = wide.cover.iter().map(|cover| u32::from(*cover)).sum();
        assert!((180..=300).contains(&sum), "{sum}");
        let middle = wide.cover[5 * 13 + 6];
        assert_eq!(wide.cover.iter().max(), Some(&middle));
        assert_eq!(wide.cover[5 * 13 + 2], wide.cover[5 * 13 + 10]);
        assert_eq!(wide.cover[13 + 6], wide.cover[9 * 13 + 6]);
    }
}
