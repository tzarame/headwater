//! Who made the game, as its file tells: `docs/behaviour/way-citadel.md`, 4, and `docs/behaviour/opening.md`, 3.2.

use headwater_files::Game;
use headwater_formats::keyvalues::{self, Pair, Value};

const FILE: &str = "scripts/credits.txt";
/// That of the game has 15 kB.
const LARGEST: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Only spaces for an empty one.
    pub text: String,
    /// The name of its font in the scheme.
    pub font: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Credits {
    pub logo: String,
    /// Those that come and go in groups, and those of the end, which go up.
    pub names: Vec<Line>,
    pub end: Vec<Line>,
    /// Red, green, blue and how opaque, up to 255.
    pub color: [f32; 4],
    /// Seconds until it is there, for how long it stays, and until it is gone.
    pub logo_times: [f64; 3],
    /// The same for each group of names, and then how long nothing is there.
    pub name_times: [f64; 4],
    /// So much later than the one before each name of a group begins to come.
    pub next_name: f64,
    /// Left and upper side of a group, on a screen that is 480 high.
    pub place: [f32; 2],
    /// Seconds for all lines of the end, and what is between two of them.
    pub scroll: f64,
    pub separation: f32,
}

/// The list of the game is made for that: its first three are a sign and two empty lines.
pub const NAMES_AT_ONCE: usize = 3;

impl Credits {
    /// Seconds from one group of names to the next.
    pub fn period(&self) -> f64 {
        (NAMES_AT_ONCE - 1) as f64 * self.next_name + self.name_times.iter().sum::<f64>()
    }

    /// `None` if the game has none.
    pub fn load(game: &Game) -> Option<Self> {
        Self::read(&game.load(FILE, LARGEST).ok()?)
    }

    pub fn read(data: &[u8]) -> Option<Self> {
        let document = keyvalues::parse(data).ok()?;
        let params = block(&document.pairs, "CreditsParams")?;
        let text = |key: &str| {
            params.iter().find_map(|pair| match &pair.value {
                Value::Text(text) if pair.key.eq_ignore_ascii_case(key) => Some(text.as_str()),
                _ => None,
            })
        };
        let number = |key: &str| {
            let number = text(key).and_then(|text| text.trim().parse::<f64>().ok());
            let number = number.filter(|number| number.is_finite());
            number.unwrap_or_default().max(0.0)
        };
        let color = text("color").and_then(|text| {
            let parts = text.split_whitespace().map(|part| part.parse::<f32>().ok());
            <[f32; 4]>::try_from(parts.collect::<Option<Vec<_>>>()?).ok()
        });
        let lines = |name: &str| {
            let pairs = block(&document.pairs, name).unwrap_or_default().iter();
            let lines = pairs.filter_map(|pair| match &pair.value {
                Value::Text(font) => Some(Line {
                    text: pair.key.clone(),
                    font: font.clone(),
                }),
                Value::Block(_) => None,
            });
            lines.collect()
        };
        let [comes, goes] = ["fadeintime", "fadeouttime"].map(number);
        Some(Self {
            logo: text("logo").unwrap_or_default().to_owned(),
            names: lines("IntroCreditsNames"),
            end: lines("OutroCreditsNames"),
            color: color.unwrap_or([255.0; 4]),
            logo_times: [comes, number("logotime"), goes],
            name_times: [
                comes,
                number("fadeholdtime"),
                goes,
                number("pausebetweenwaves"),
            ],
            next_name: number("nextfadetime"),
            place: ["posx", "posy"].map(|key| number(key) as f32),
            scroll: number("scrolltime"),
            separation: number("separation") as f32,
        })
    }
}

/// The one with this name, also inside of another one.
fn block<'a>(pairs: &'a [Pair], name: &str) -> Option<&'a [Pair]> {
    pairs.iter().find_map(|pair| match &pair.value {
        Value::Block(own) if pair.key.eq_ignore_ascii_case(name) => Some(&own[..]),
        Value::Block(own) => block(own, name),
        Value::Text(_) => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_has_names_in_their_order() {
        let file = r#""credits.txt" {
            "OutroCreditsNames" { "GAME" "Big" " " "Small" "One" "Small" " " "Small" }
            "IntroCreditsNames" { "Two" "Small" }
            "CreditsParams" { "logo" "GAME'" "fadeintime" "2.5" "fadeouttime" "1" "fadeholdtime" "3"
                "pausebetweenwaves" "nonsense" "nextfadetime" "2" "logotime" "4" "posx" "96" "color" "255 255 0 128"
                "scrolltime" "158" "separation" "10" }
        }"#;
        let credits = Credits::read(file.as_bytes()).unwrap();
        let texts: Vec<_> = credits.end.iter().map(|line| &line.text[..]).collect();
        assert_eq!(texts, ["GAME", " ", "One", " "]);
        assert_eq!((&credits.end[0].font[..], credits.names.len()), ("Big", 1));
        assert_eq!(credits.logo, "GAME'");
        assert_eq!(credits.logo_times, [2.5, 4.0, 1.0]);
        assert_eq!(credits.name_times, [2.5, 3.0, 1.0, 0.0]);
        assert_eq!(credits.period(), 10.5);
        assert_eq!((credits.place, credits.color[3]), ([96.0, 0.0], 128.0));
        assert_eq!((credits.scroll, credits.separation), (158.0, 10.0));
        assert_eq!(Credits::read(b"\"Other\" { }"), None);
    }
}
