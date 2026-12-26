//! Which key does what, at the right side of the picture: `docs/behaviour/hud.md`, 5.1.

use headwater_files::Game;
use headwater_formats::keyvalues::parse_words_of_pads;

use crate::Texts;

pub const PANEL: &str = "HudHintKeyDisplay";
pub const COMES: &str = "KeyHintMessageShow";
/// The words are not wider than this, in units.
pub const WIDEST: f32 = 200.0;

/// A key and what it does.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Empty if nothing has this command.
    pub key: String,
    pub words: String,
}

/// The rows of a hint. A command stands between two `%`, and its words after it, or before it if the text
/// begins with words. `key` gives the name of what a command has.
pub fn rows(text: &str, key: impl Fn(&str) -> Option<String>) -> Vec<Row> {
    let mut parts = text.split('%');
    let mut before = parts.next().unwrap_or_default();
    let comes_first = before.trim().is_empty();
    let mut rows = Vec::new();
    while let Some(command) = parts.next() {
        let after = parts.next().unwrap_or_default();
        let words = if comes_first { after } else { before };
        rows.push(Row {
            key: key(command).unwrap_or_default(),
            words: words.trim().to_owned(),
        });
        before = after;
    }
    if rows.is_empty() {
        rows.push(Row {
            key: String::new(),
            words: before.trim().to_owned(),
        });
    }
    rows
}

/// The texts as they are for whoever plays with a gamepad.
pub fn texts_of_pads(game: &Game, files: &[&str], languages: &[&str]) -> Texts {
    Texts::load_with(game, files, languages, parse_words_of_pads)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(command: &str) -> Option<String> {
        let keys = [("+use", "E"), ("+forward", "W"), ("+back", "S")];
        let own = keys.iter().find(|(own, _)| *own == command);
        own.map(|(_, key)| (*key).to_owned())
    }

    #[test]
    fn every_key_stands_beside_its_words() {
        let row = |key: &str, words: &str| Row {
            key: key.to_owned(),
            words: words.to_owned(),
        };
        // The ways to write of the files of the game, with other words.
        let after = rows("%+use% - take\nit %+back% go", key);
        assert_eq!(after, [row("E", "- take\nit"), row("S", "go")]);
        let before = rows("ahead %+forward%back %+back%", key);
        assert_eq!(before, [row("W", "ahead"), row("S", "back")]);
        assert_eq!(rows("%no such%fly", key), [row("", "fly")]);
        assert_eq!(rows(" only words", key), [row("", "only words")]);
        assert_eq!(rows("%+use", key), [row("E", "")]);
    }
}
