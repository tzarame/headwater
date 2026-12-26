//! Kinds of surfaces. `docs/formats/sound.md`, section 7, and `docs/behaviour/map-physics.md`, 2.3.

use std::collections::HashMap;

use crate::keyvalues::{self, Pair, Value, find_text};

const DEFAULT: &str = "default";

/// What is read of a kind.
const KEYS: [&str; 17] = [
    // Names of entries of sound scripts: for the left and the right foot, for a bullet and for the end of a
    // thing.
    "stepleft",
    "stepright",
    "bulletimpact",
    "break",
    // For a thing that hits or scrapes something hard, soft, rough or smooth.
    "impacthard",
    "impactsoft",
    "scraperough",
    "scrapesmooth",
    // How hard and rough it is for others, and from where on others are hard and rough for it.
    "audiohardnessfactor",
    "audioroughnessfactor",
    "impacthardthreshold",
    "scraperoughthreshold",
    "audiohardminvelocity",
    // Which marks it gets.
    "gamematerial",
    // What the physics has to know.
    "friction",
    "elasticity",
    "density",
];

/// By name in lower case, each with those of [`KEYS`] that it has.
#[derive(Default)]
pub struct Surfaces(HashMap<String, HashMap<&'static str, String>>);

impl Surfaces {
    /// Adds a text. A kind that is there already changes only in what the text says of it. `base` stands
    /// for all that the text or those before it have said of that kind so far.
    pub fn add(&mut self, data: &[u8]) -> Result<Vec<String>, String> {
        let document = keyvalues::parse(data)?;
        let mut warnings = document.warnings;
        for Pair { key, value, .. } in document.pairs {
            let Value::Block(pairs) = value else {
                continue;
            };
            let name = key.to_ascii_lowercase();
            let mut kind = match find_text(&pairs, "base").map(str::to_ascii_lowercase) {
                Some(base) => self.0.get(&base).cloned().unwrap_or_else(|| {
                    warnings.push(format!("{key}: its base {base} does not come before it"));
                    HashMap::new()
                }),
                None => self.0.remove(&name).unwrap_or_default(),
            };
            for key in KEYS {
                if let Some(text) = find_text(&pairs, key) {
                    kind.insert(key, text.to_owned());
                }
            }
            self.0.insert(name, kind);
        }
        Ok(warnings)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(&name.to_ascii_lowercase())
    }

    /// The entry for a step with the left (0) or the right (1) foot. An unknown kind is `default`.
    pub fn step(&self, name: &str, foot: usize) -> Option<&str> {
        self.text(name, ["stepleft", "stepright"][foot])
    }

    /// The entry for a bullet that hits it.
    pub fn impact(&self, name: &str) -> Option<&str> {
        self.text(name, "bulletimpact")
    }

    /// The entry for something made of it that breaks. Most kinds have none.
    pub fn breaks(&self, name: &str) -> Option<&str> {
        self.text(name, "break")
    }

    /// The letter that stands for the marks on it.
    pub fn letter(&self, name: &str) -> Option<&str> {
        self.text(name, "gamematerial")
    }

    /// One of the numbers of [`KEYS`]. `None` if it is no number either.
    pub fn number(&self, name: &str, key: &str) -> Option<f64> {
        let number: f64 = self.text(name, key)?.trim().parse().ok()?;
        number.is_finite().then_some(number)
    }

    /// One of [`KEYS`] of a kind, or that of `default`.
    pub fn text(&self, name: &str, key: &str) -> Option<&str> {
        let own = self.0.get(&name.to_ascii_lowercase());
        let own = own.and_then(|kind| kind.get(key));
        Some(own.or_else(|| self.0.get(DEFAULT)?.get(key))?)
    }
}
