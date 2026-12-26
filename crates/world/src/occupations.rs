//! What people can be busy with. `docs/behaviour/acting.md`, 7.2.

use std::collections::HashMap;

use headwater_files::Game;
use headwater_formats::keyvalues::{Pair, Value, find_text, parse};

const FILE: &str = "scripts/actbusy.txt";
const LARGEST: u64 = 1 << 20;

/// Names of movements or of what they show, all in lower case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Occupation {
    pub enter: Option<String>,
    pub stay: Option<String>,
    pub leave: Option<String>,
    /// The shortest and the longest time, in seconds. 0 for ever.
    pub seconds: [f64; 2],
}
crate::keep!(struct Occupation { enter, stay, leave, seconds });

/// By name in lower case.
pub type Occupations = HashMap<String, Occupation>;

pub(crate) fn load(game: &Game, warnings: &mut Vec<String>) -> Occupations {
    let document = match game.load(FILE, LARGEST).and_then(|data| parse(&data)) {
        Ok(document) => document,
        Err(reason) => {
            warnings.push(format!(
                "{FILE}: {reason}; people only stand in their places"
            ));
            return Occupations::new();
        }
    };
    let blocks = document
        .pairs
        .iter()
        .filter_map(block)
        .flat_map(|(_, all)| all);
    let read = |(name, keys): (&str, &[Pair])| {
        let text = |key: &str| {
            let text = find_text(keys, key).filter(|text| !text.is_empty());
            text.map(str::to_ascii_lowercase)
        };
        let either = |part: &str| {
            text(&format!("{part}_sequence")).or_else(|| text(&format!("{part}_anim")))
        };
        let time = |key: &str| {
            let time = text(key).and_then(|text| text.trim().parse().ok());
            time.filter(|time: &f64| (0.0..=3600.0).contains(time))
        };
        let [least, most] = ["min_time", "max_time"].map(|key| time(key).unwrap_or(0.0));
        let occupation = Occupation {
            enter: either("entry"),
            stay: either("busy"),
            leave: either("exit"),
            seconds: [least.min(most), most],
        };
        (name.to_ascii_lowercase(), occupation)
    };
    blocks.filter_map(block).map(read).collect()
}

fn block(pair: &Pair) -> Option<(&str, &[Pair])> {
    match &pair.value {
        Value::Block(block) => Some((&pair.key, block)),
        Value::Text(_) => None,
    }
}

/// What to do in a place whose key `hintactivity` says this, and whether to be there at once.
pub fn find(all: &Occupations, name: &str) -> (Occupation, bool) {
    let name = name.trim().to_ascii_lowercase();
    let (name, is_at_once) = match name.strip_suffix(" teleport") {
        Some(name) => (name.trim_end().to_owned(), true),
        None => (name, false),
    };
    let own = all.get(&name).cloned();
    // A few names are not in the file. Some movements have them.
    let own = own.unwrap_or_else(|| Occupation {
        stay: Some(name).filter(|name| !name.is_empty()),
        ..Occupation::default()
    });
    (own, is_at_once)
}
