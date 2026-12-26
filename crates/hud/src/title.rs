//! The title of a chapter, over the middle of the picture while its first map begins
//! (`docs/behaviour/menu-saves.md`, 1.3).

use headwater_files::Game;

use crate::Texts;
use crate::scheme::Color;

const FILE: &str = "scripts/titles.txt";
/// The upper side of the line, as a share of the height.
pub const PLACE: f32 = 0.58;
/// Of the letters, in units. The files do not name one.
pub const SIZE: f32 = 24.0;
/// All in seconds: from one letter to the next, until a letter has its last color, how long all of
/// them stay and how long they fade.
const STEP: f64 = 0.01;
const SHINE: f64 = 0.25;
const STAY: f64 = 3.5;
const FADE: f64 = 1.5;
const FIRST: [f32; 3] = [240.0, 110.0, 0.0];
const LAST: [f32; 3] = [100.0, 100.0, 100.0];

/// What the title with this name says.
pub fn read(game: &Game, texts: &Texts, name: &str) -> Option<String> {
    let data = crate::read(game, FILE).ok()?;
    let text = find(&String::from_utf8_lossy(&data), name)?;
    let text = match text.strip_prefix('#') {
        Some(key) => texts.get(key)?.to_owned(),
        None => text,
    };
    Some(text).filter(|text| !text.is_empty())
}

/// The lines between the braces after a name.
// shortcut: the time, the place and the colors above are those of all titles of chapters in Half-Life 2;
// read the `$` lines too when a game with other ones is supported.
fn find(file: &str, name: &str) -> Option<String> {
    let mut lines = file.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.find(|line| line.eq_ignore_ascii_case(name))?;
    lines.next().filter(|line| *line == "{")?;
    let text: Vec<_> = lines.take_while(|line| *line != "}").collect();
    Some(text.join(" "))
}

/// The color of a letter so many seconds after the title began. Before and after its time it is clear.
pub fn color(number: usize, count: usize, time: f64) -> Color {
    let end = STEP * count as f64 + STAY;
    let age = time - STEP * number as f64;
    let share = (age / SHINE).clamp(0.0, 1.0) as f32;
    let left = (1.0 - (time - end) / FADE).clamp(0.0, 1.0) as f32;
    let alpha = if age < 0.0 { 0.0 } else { 255.0 * left };
    let [r, g, b] = [0, 1, 2].map(|n| FIRST[n] + (LAST[n] - FIRST[n]) * share);
    [r, g, b, alpha]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_found_by_its_name() {
        let file = "// ONE\n$color 1 2 3\n\nONE\n{\n#A_Key\n}\ntwo\r\n{\r\nplain words\r\n\
                    and more\r\n}\nTHREE\nFOUR\n{\nno end";
        assert_eq!(find(file, "one").as_deref(), Some("#A_Key"));
        assert_eq!(find(file, "TWO").as_deref(), Some("plain words and more"));
        assert_eq!(find(file, "three"), None);
        assert_eq!(find(file, "four").as_deref(), Some("no end"));
        assert_eq!(find(file, "five"), None);
    }
}
