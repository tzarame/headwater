//! Soundscapes: what one hears in a place all the time. `docs/formats/sound.md`, section 10.

use std::collections::{BTreeMap, HashMap};

use super::scripts::{self, Range, attenuation, range, waves};
use super::{MOST_IN_A_ROW, MOST_IN_SCAPE, USUAL_LEVEL};
use crate::keyvalues::{self, Pair, Value, find_text};

/// Where a sound comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// From everywhere.
    Around,
    /// The thing that the map names in the key `position0` and so on.
    Numbered(usize),
    /// Another direction each time.
    Random,
}

/// Goes on for as long as the soundscape.
#[derive(Clone, Debug, PartialEq)]
pub struct ScapeLoop {
    pub waves: Vec<String>,
    pub volume: Range,
    pub pitch: Range,
    pub place: Place,
    /// Only counts for a numbered place.
    pub attenuation: f64,
}

/// Sounds again and again.
#[derive(Clone, Debug, PartialEq)]
pub struct ScapeRandom {
    pub sound: ScapeLoop,
    /// Seconds from one start to the next.
    pub time: Range,
}

/// A soundscape together with all those that it contains.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scape {
    pub loops: Vec<ScapeLoop>,
    pub randoms: Vec<ScapeRandom>,
}

/// What is known while the soundscapes inside each other are followed.
struct Found<'a> {
    scape: Scape,
    /// What the soundscape asks for in vain, and why.
    missing: BTreeMap<String, &'static str>,
    /// Those that contain each other, down to the one that is read.
    path: Vec<&'a str>,
    /// How many sounds and soundscapes may still come. Without a sound in them, soundscapes could go
    /// on forever.
    left: usize,
}

/// By name in lower case.
#[derive(Default)]
pub struct Scapes(HashMap<String, Vec<Pair>>);

impl Scapes {
    /// Adds a text. A name that is already there means the new one.
    pub fn add(&mut self, data: &[u8]) -> Result<Vec<String>, String> {
        let document = keyvalues::parse(data)?;
        for Pair { key, value, .. } in document.pairs {
            if let Value::Block(pairs) = value {
                self.0.insert(key.to_ascii_lowercase(), pairs);
            }
        }
        Ok(document.warnings)
    }

    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.0.keys()
    }

    /// `None` if there is no such soundscape. What it asks for in vain is told in `warnings`.
    pub fn get(&self, name: &str, warnings: &mut Vec<String>) -> Option<Scape> {
        let name = name.to_ascii_lowercase();
        let pairs = self.0.get(&name)?;
        let mut found = Found {
            scape: Scape::default(),
            missing: BTreeMap::new(),
            path: vec![&name],
            left: MOST_IN_SCAPE,
        };
        self.collect(pairs, 1.0, None, &mut found);
        for (other, reason) in found.missing {
            warnings.push(format!("soundscape {name}: {other} {reason}"));
        }
        Some(found.scape)
    }

    fn collect<'a>(
        &'a self,
        pairs: &'a [Pair],
        volume: f64,
        place: Option<Place>,
        found: &mut Found<'a>,
    ) {
        for Pair { key, value, .. } in pairs {
            let Value::Block(pairs) = value else {
                continue;
            };
            if found.left == 0 {
                let what = "one of its sounds".to_owned();
                found.missing.insert(what, "is one too many");
                return;
            }
            found.left -= 1;
            match key.to_ascii_lowercase().as_str() {
                "playlooping" => {
                    let sound = ScapeLoop::read(pairs, volume, place);
                    found.scape.loops.push(sound);
                }
                "playrandom" => found.scape.randoms.push(ScapeRandom {
                    sound: ScapeLoop::read(pairs, volume, place),
                    time: range(pairs, "time", 0.0),
                }),
                "playsoundscape" => {
                    let name = find_text(pairs, "name").unwrap_or_default();
                    let Some((name, inner)) = self.0.get_key_value(&name.to_ascii_lowercase())
                    else {
                        found
                            .missing
                            .insert(name.to_owned(), "is not described anywhere");
                        continue;
                    };
                    if found.path.len() >= MOST_IN_A_ROW || found.path.contains(&name.as_str()) {
                        found.missing.insert(name.clone(), "contains itself");
                        continue;
                    }
                    let volume = volume * middle(range(pairs, "volume", 1.0));
                    let own = find_text(pairs, "positionoverride").and_then(numbered);
                    found.path.push(name);
                    self.collect(inner, volume, place.or(own), found);
                    found.path.pop();
                }
                _ => {}
            }
        }
    }
}

impl ScapeLoop {
    fn read(pairs: &[Pair], volume: f64, place: Option<Place>) -> Self {
        let own = find_text(pairs, "position").and_then(|text| {
            if text.trim().eq_ignore_ascii_case("random") {
                Some(Place::Random)
            } else {
                numbered(text)
            }
        });
        let level = find_text(pairs, "soundlevel").and_then(scripts::level);
        let given = find_text(pairs, "attenuation").and_then(|text| {
            // The word stands for 2.
            let is_idle = text.trim().eq_ignore_ascii_case("ATTN_IDLE");
            let number = text.split(',').next()?.trim().parse::<f64>().ok();
            let number = number.filter(|number| number.is_finite() && *number >= 0.0);
            number.or(is_idle.then_some(2.0))
        });
        let level = || attenuation(level.unwrap_or(USUAL_LEVEL));
        Self {
            waves: waves(pairs),
            volume: range(pairs, "volume", 1.0).map(|number| number * volume),
            pitch: range(pairs, "pitch", 100.0),
            place: place.or(own).unwrap_or(Place::Around),
            attenuation: given.unwrap_or_else(level),
        }
    }
}

fn numbered(text: &str) -> Option<Place> {
    let number: usize = text.trim().parse().ok()?;
    (number < 8).then_some(Place::Numbered(number))
}

fn middle([low, high]: Range) -> f64 {
    (low + high) / 2.0
}
