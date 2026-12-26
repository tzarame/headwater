//! The words that the game shows, in the language of the user.

use std::collections::HashMap;

use headwater_files::Game;
use headwater_formats::keyvalues::{self, Document, Pair, Value};

/// By key, in lower case.
#[derive(Default)]
pub struct Texts(HashMap<String, String>);

impl Texts {
    /// Reads `resource/<file>_<language>.txt` for all of these. Later ones win over earlier ones, and
    /// files that are not there are left out.
    pub fn load(game: &Game, files: &[&str], languages: &[&str]) -> Self {
        Self::load_with(game, files, languages, keyvalues::parse_words)
    }

    pub(crate) fn load_with(
        game: &Game,
        files: &[&str],
        languages: &[&str],
        parse: fn(&[u8]) -> Result<Document, String>,
    ) -> Self {
        let mut all = HashMap::new();
        for language in languages {
            for file in files {
                let data = crate::read(game, &format!("resource/{file}_{language}.txt"));
                if let Ok(document) = data.and_then(|data| parse(&data)) {
                    let mut own = HashMap::new();
                    add(document.pairs, &mut own);
                    all.extend(own);
                }
            }
        }
        Self(all)
    }

    /// The text with this key, which may begin with a `#` as in other files.
    pub fn get(&self, key: &str) -> Option<&str> {
        let key = key.trim_start_matches('#').to_ascii_lowercase();
        self.0.get(&key).map(String::as_str)
    }

    /// Keys in lower case and their texts, in no order.
    pub fn all(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(key, text)| (&key[..], &text[..]))
    }
}

/// All texts of a file, whichever block they are in. The first one with a key counts.
fn add(pairs: Vec<Pair>, all: &mut HashMap<String, String>) {
    for Pair { key, value, .. } in pairs {
        match value {
            Value::Text(text) => {
                all.entry(key.to_ascii_lowercase()).or_insert(text);
            }
            Value::Block(pairs) => add(pairs, all),
        }
    }
}

#[cfg(test)]
mod tests {
    use headwater_test_game::{GAME, temporary, write_file};

    use super::*;

    #[test]
    fn the_first_text_of_the_last_file_counts() {
        let dir = temporary();
        let write = |name: &str, text: &str| {
            let name = format!("{GAME}/resource/{name}.txt");
            write_file(&dir.path().join(name), text);
        };
        let first = r#"lang { Language x Tokens { "A_Title" "one\ntwo" "b" "1" } }"#;
        write("some_x", first);
        write("other_x", r#"lang { Tokens { "B" "2" "c" "\"" "b" "3" } }"#);
        let game = Game::open(dir.path(), GAME).unwrap();
        let texts = Texts::load(&game, &["some", "absent", "other"], &["x"]);
        let seen = ["#a_title", "b", "C", "d"].map(|key| texts.get(key));
        assert_eq!(seen, [Some("one\ntwo"), Some("2"), Some("\""), None]);
    }
}
