//! Entries of sound scripts. `docs/formats/sound.md`, section 6.

use super::{LOWEST_PITCH, USUAL_LEVEL};
use crate::keyvalues::{self, Pair, Value, find_block, find_text};

const USUAL_PITCH: f64 = 100.0;

/// Loudness falls with the distance as fast as the attenuation says. The files of the game pair
/// levels with attenuations.
const ATTENUATIONS: [(f64, f64); 12] = [
    (50.0, 3.9),
    (55.0, 3.0),
    (60.0, 2.0),
    (65.0, 1.5),
    (66.0, 1.25),
    (70.0, 1.0),
    (75.0, 0.8),
    (80.0, 0.7),
    (85.0, 0.6),
    (90.0, 0.5),
    (100.0, 0.4),
    (140.0, 0.2),
];

/// The attenuation of a level. 0 for a level of 0: such a sound is as loud everywhere.
pub fn attenuation(level: f64) -> f64 {
    let last = ATTENUATIONS[ATTENUATIONS.len() - 1];
    if level <= 0.0 {
        return 0.0;
    }
    match ATTENUATIONS.iter().position(|(known, _)| *known >= level) {
        Some(0) => ATTENUATIONS[0].1,
        Some(next) => {
            let ((a, from), (b, to)) = (ATTENUATIONS[next - 1], ATTENUATIONS[next]);
            from + (to - from) * (level - a) / (b - a)
        }
        None => last.1,
    }
}

/// Each time a sound starts it takes another number between the two.
pub type Range = [f64; 2];

/// The place of a sound at the thing that makes it. A new sound cuts off the one in the same place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Whatever is here sounds together: `CHAN_AUTO`, `CHAN_STATIC` and what is not known.
    Shared,
    /// The number of any other channel.
    Single(u8),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// File names as written. One of them is chosen each time.
    pub waves: Vec<String>,
    pub volume: Range,
    /// 100 is the pitch of the file.
    pub pitch: Range,
    /// 0 if it is heard everywhere.
    pub attenuation: f64,
    pub channel: Channel,
}

/// By name, in the order of the text.
pub type Entries = Vec<(String, Entry)>;

/// All entries of a text, and what is odd about them.
pub fn read_entries(data: &[u8]) -> Result<(Entries, Vec<String>), String> {
    let document = keyvalues::parse(data)?;
    let mut warnings = document.warnings;
    let mut entries = Vec::new();
    for Pair { key, value, line } in document.pairs {
        match value {
            Value::Block(pairs) => {
                let mut entry = Entry::read(&pairs);
                if entry.pitch[0] < LOWEST_PITCH {
                    let pitch = entry.pitch[0];
                    warnings.push(format!("{key}: a pitch of {pitch} is taken for 100"));
                    entry.pitch = [USUAL_PITCH; 2];
                }
                entries.push((key, entry));
            }
            Value::Text(_) => warnings.push(format!("line {line}: {key} is not an entry")),
        }
    }
    Ok((entries, warnings))
}

impl Entry {
    fn read(pairs: &[Pair]) -> Self {
        let one = || range(pairs, "volume", 1.0);
        let level = find_text(pairs, "soundlevel").and_then(level);
        Self {
            waves: waves(pairs),
            volume: one(),
            pitch: range(pairs, "pitch", USUAL_PITCH),
            attenuation: attenuation(level.unwrap_or(USUAL_LEVEL)),
            channel: find_text(pairs, "channel").map_or(Channel::Shared, channel),
        }
    }
}

/// The files of `wave` and `rndwave`.
pub fn waves(pairs: &[Pair]) -> Vec<String> {
    let random = find_block(pairs, "rndwave").unwrap_or_default();
    let all = pairs.iter().chain(random);
    all.filter_map(|pair| match &pair.value {
        Value::Text(name) if pair.key.eq_ignore_ascii_case("wave") => Some(name.clone()),
        _ => None,
    })
    .collect()
}

/// `"0.5"`, `"95,105"` or a word. Anything else is the usual number.
pub fn range(pairs: &[Pair], key: &str, usual: f64) -> Range {
    let Some(text) = find_text(pairs, key) else {
        return [usual; 2];
    };
    let mut numbers = text.split(',').map(number);
    let first = numbers.next().flatten().unwrap_or(usual);
    let second = numbers.next().flatten().unwrap_or(first);
    [first.min(second), first.max(second)]
}

fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let word = |word: &str| text.eq_ignore_ascii_case(word);
    if word("VOL_NORM") {
        return Some(1.0);
    } else if word("PITCH_NORM") {
        return Some(USUAL_PITCH);
    }
    let number: f64 = text.parse().ok()?;
    (number.is_finite() && number >= 0.0).then_some(number)
}

/// `SNDLVL_75dB`, a word or a number.
pub fn level(text: &str) -> Option<f64> {
    let text = text.trim().to_ascii_lowercase();
    let word = text.strip_prefix("sndlvl_").unwrap_or(&text);
    Some(match word {
        "none" => 0.0,
        "idle" | "talking" => 60.0,
        "static" => 66.0,
        "norm" => 75.0,
        "gunfire" => 140.0,
        _ => number(word.strip_suffix("db").unwrap_or(word))?,
    })
}

fn channel(text: &str) -> Channel {
    let text = text.trim().to_ascii_lowercase();
    match text.strip_prefix("chan_").unwrap_or(&text) {
        "weapon" | "1" => Channel::Single(1),
        "voice" | "2" => Channel::Single(2),
        "item" | "3" => Channel::Single(3),
        "body" | "4" => Channel::Single(4),
        "stream" | "5" => Channel::Single(5),
        _ => Channel::Shared,
    }
}
