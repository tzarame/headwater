//! Places, colors and fonts of the panels, as the files of the game tell them.
//! `docs/behaviour/hud.md`, section 1.

use std::collections::HashMap;

use headwater_files::Game;
use headwater_formats::keyvalues::{Pair, Value, find_block, find_text};

const LAYOUT: &str = "scripts/hudlayout.res";
const SCHEME: &str = "resource/clientscheme.res";
const MOST_PANELS: usize = 256;

/// The height for which all sizes are given.
pub const HEIGHT: f32 = 480.0;

/// Red, green, blue and how much it covers, from 0 to 255.
pub type Color = [f32; 4];

/// Colors for a game that does not name them.
const COLORS: [(&str, Color); 6] = [
    ("fgcolor", [255.0, 220.0, 0.0, 100.0]),
    ("brightfg", [255.0, 220.0, 0.0, 255.0]),
    ("bgcolor", [0.0, 0.0, 0.0, 76.0]),
    ("damagedfg", [180.0, 0.0, 0.0, 230.0]),
    ("brightdamagedfg", [255.0, 0.0, 0.0, 255.0]),
    ("damagedbg", [180.0, 0.0, 0.0, 200.0]),
];

/// A place that counts from the left or upper side, from the middle or from the other side: which
/// share of the width or height it starts from, and how many units it goes on from there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub share: f32,
    pub shift: f32,
}

impl Place {
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let (share, sign, number) = match text.as_bytes().first()? {
            b'r' | b'R' => (1.0, -1.0, &text[1..]),
            b'c' | b'C' => (0.5, 1.0, &text[1..]),
            _ => (0.0, 1.0, text),
        };
        let shift: f32 = number.parse().ok()?;
        (shift.abs() < 1e5).then_some(Self {
            share,
            shift: sign * shift,
        })
    }

    /// In units, for a screen that is so many units wide or high.
    pub fn on(self, side: f32) -> f32 {
        self.share * side + self.shift
    }
}

pub struct Scheme {
    /// By name in lower case.
    colors: HashMap<String, Color>,
    fonts: HashMap<String, Vec<Font>>,
    panels: HashMap<String, Vec<Pair>>,
}

/// One size of a font.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    /// Which file has its letters.
    pub face: Face,
    /// In pixels.
    pub size: f32,
    pub is_bold: bool,
    /// In pixels.
    pub blur: f32,
    /// Every second group of so many rows is darker, 0 for none.
    pub rows: f32,
    /// Heights of the screen for which it is meant. Then its sizes are given in pixels.
    pub range: Option<[f32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// Numbers and signs of the game.
    Signs,
    /// Only what lies around the crosshair.
    Crosshairs,
    /// Letters: the game has no file for them, so the engine brings its own.
    Letters,
    /// Only the name of the game in its menu.
    Title,
}

fn read(game: &Game, name: &str, warnings: &mut Vec<String>) -> Vec<Pair> {
    match game.load_pairs(name, crate::LARGEST_FILE) {
        Ok(document) => {
            let own = document.warnings.iter();
            warnings.extend(own.map(|warning| format!("{name}: {warning}")));
            document.pairs
        }
        Err(reason) => {
            warnings.push(format!("{name}: {reason}"));
            Vec::new()
        }
    }
}

fn blocks(pairs: &[Pair]) -> impl Iterator<Item = (String, &[Pair])> {
    pairs.iter().filter_map(|pair| match &pair.value {
        Value::Block(block) => Some((pair.key.to_ascii_lowercase(), &block[..])),
        Value::Text(_) => None,
    })
}

/// Of those with the same name the first one counts.
fn by_name<T>(all: impl Iterator<Item = (String, T)>) -> HashMap<String, T> {
    let mut known = HashMap::new();
    for (name, own) in all {
        known.entry(name).or_insert(own);
    }
    known
}

pub fn color(text: &str) -> Option<Color> {
    let numbers = text
        .split_whitespace()
        .map(|number| number.parse::<f32>().ok());
    let numbers: Option<Vec<_>> = numbers.collect();
    let numbers: Color = numbers?.try_into().ok()?;
    Some(numbers.map(|number| number.clamp(0.0, 255.0)))
}

/// The file with the letters for the name of the game: the one that is called like the font.
pub fn title_font(game: &Game) -> Option<String> {
    let scheme = read(game, SCHEME, &mut Vec::new());
    let (_, scheme) = blocks(&scheme).next()?;
    let sizes = find_block(find_block(scheme, "Fonts")?, "ClientTitleFont")?;
    let name = find_text(blocks(sizes).next()?.1, "name")?;
    let mut files = find_block(scheme, "CustomFontFiles")?.iter();
    files.find_map(|pair| match &pair.value {
        Value::Text(file) => {
            let own = file.rsplit(['/', '\\']).next()?.split('.').next()?;
            own.eq_ignore_ascii_case(name).then(|| file.clone())
        }
        Value::Block(_) => None,
    })
}

impl Scheme {
    pub fn load(game: &Game, warnings: &mut Vec<String>) -> Self {
        let layout = read(game, LAYOUT, warnings);
        let scheme = read(game, SCHEME, warnings);
        let first = |pairs: &'_ [Pair]| blocks(pairs).next().map(|(_, block)| block.to_vec());
        let scheme = first(&scheme).unwrap_or_default();
        let own = find_block(&scheme, "BaseSettings").unwrap_or_default();
        let own = own.iter().filter_map(|pair| match &pair.value {
            Value::Text(text) => Some((pair.key.to_ascii_lowercase(), color(text)?)),
            Value::Block(_) => None,
        });
        let usual = COLORS.map(|(name, color)| (name.to_owned(), color));
        let fonts = blocks(find_block(&scheme, "Fonts").unwrap_or_default());
        let fonts = fonts.map(|(name, sizes)| {
            let sizes = blocks(sizes).filter_map(|(_, size)| Font::read(size));
            (name, sizes.collect())
        });
        let panels = first(&layout).unwrap_or_default();
        let panels = blocks(&panels).take(MOST_PANELS);
        Self {
            colors: by_name(own.chain(usual)),
            fonts: by_name(fonts),
            panels: by_name(panels.map(|(name, keys)| (name, keys.to_vec()))),
        }
    }

    /// A color by its name or its numbers.
    pub fn color(&self, text: &str) -> Option<Color> {
        let known = self.colors.get(&text.trim().to_ascii_lowercase()).copied();
        known.or_else(|| color(text))
    }

    /// The size of a font for a screen of this height in pixels.
    pub fn font(&self, name: &str, height: f32) -> Option<Font> {
        let sizes = self.fonts.get(&name.to_ascii_lowercase())?;
        let fits = |font: &&Font| font.range.is_none_or(|[a, b]| (a..=b).contains(&height));
        let font = sizes.iter().find(fits).or(sizes.last())?.clone();
        let scale = if font.range.is_some() {
            1.0
        } else {
            height / HEIGHT
        };
        Some(Font {
            size: font.size * scale,
            blur: font.blur * scale,
            rows: if font.rows > 0.0 { scale.max(1.0) } else { 0.0 },
            ..font
        })
    }

    pub fn has(&self, panel: &str) -> bool {
        self.panels.contains_key(&panel.to_ascii_lowercase())
    }

    pub fn text(&self, panel: &str, key: &str) -> Option<&str> {
        find_text(self.panels.get(&panel.to_ascii_lowercase())?, key)
    }

    pub fn place(&self, panel: &str, key: &str) -> Place {
        self.text(panel, key)
            .and_then(Place::read)
            .unwrap_or_default()
    }

    /// A number of a panel, `usual` if it has none.
    pub fn number(&self, panel: &str, key: &str, usual: f32) -> f32 {
        let number = self
            .text(panel, key)
            .and_then(|text| text.trim().parse().ok());
        number
            .filter(|number: &f32| number.abs() < 1e5)
            .unwrap_or(usual)
    }
}

impl Font {
    fn read(pairs: &[Pair]) -> Option<Self> {
        let number = |key: &str| find_text(pairs, key)?.trim().parse::<f32>().ok();
        let size = number("tall").filter(|size| (1.0..=512.0).contains(size))?;
        let range = find_text(pairs, "yres").and_then(|text| {
            let mut numbers = text.split_whitespace().map(|number| number.parse().ok());
            Some([numbers.next()??, numbers.next()??])
        });
        let small = |key: &str| number(key).unwrap_or_default().clamp(0.0, 16.0);
        Some(Self {
            face: match &find_text(pairs, "name")?.to_ascii_lowercase()[..] {
                "halflife2" => Face::Signs,
                "hl2cross" => Face::Crosshairs,
                _ => Face::Letters,
            },
            size,
            is_bold: number("weight").unwrap_or_default() >= 700.0,
            blur: small("blur"),
            rows: small("scanlines"),
            range,
        })
    }
}

#[cfg(test)]
mod tests {
    use headwater_test_game::{GAME, temporary, write_file};

    use super::*;

    #[test]
    fn places_count_from_three_sides() {
        let on = |text: &str| Place::read(text).map(|place| place.on(853.0));
        assert_eq!(on("16"), Some(16.0));
        assert_eq!(on("r150"), Some(703.0));
        assert_eq!(on("c-250"), Some(176.5));
        for text in ["", "r", "x5", "nan", "c1e30"] {
            assert_eq!(on(text), None, "{text}");
        }
    }

    /// `docs/formats/game-content.md`, 1.1.
    #[test]
    fn the_first_panel_font_and_color_count() {
        let dir = temporary();
        let write = |name: &str, text: &str| {
            write_file(&dir.path().join(format!("{GAME}/{name}")), text);
        };
        write(
            LAYOUT,
            "x { HudA [$DECK] { wide 1 } HudA { wide 2 } huda { wide 3 } }",
        );
        write(
            SCHEME,
            "x { BaseSettings { FgColor \"1 1 1 1\" fgcolor \"2 2 2 2\" }
                Fonts { F { 1 { name y tall 7 } } f { 1 { name y tall 8 } } } }",
        );
        let mut warnings = Vec::new();
        let scheme = Scheme::load(&Game::open(dir.path(), GAME).unwrap(), &mut warnings);
        assert_eq!(warnings, [""; 0]);
        assert_eq!(scheme.number("HudA", "wide", 0.0), 2.0);
        assert_eq!(scheme.color("FgColor"), Some([1.0; 4]));
        assert_eq!(scheme.font("F", HEIGHT).unwrap().size, 7.0);
    }
}
