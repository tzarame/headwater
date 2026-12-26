//! Scripts of weapons, and the numbers of the game for damage, health and ammunition.
//! `docs/behaviour/weapons.md`, sections 2.1 and 2.2.

use std::collections::HashMap;

use crate::keyvalues::{self, Value, find_block, find_text};

/// Of a script. More cannot be meant.
const LARGEST_CLIP: i64 = 1000;
/// Of all numbers of the game.
const LARGEST_NUMBER: f64 = 10_000.0;

/// `scripts/weapon_<name>.txt`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    /// In the hands of the player, and as others see it. Empty if there is none.
    pub view_model: String,
    pub world_model: String,
    /// `#` and the key of a text.
    pub title: String,
    /// Column and place in it among the weapons that one chooses from.
    pub slot: [u32; 2],
    /// Rounds in the magazine. `None`: it has none.
    pub clip: Option<u32>,
    /// Rounds that come with a new one.
    pub gift: u32,
    /// Kinds of ammunition in lower case. `None`: it needs none.
    pub ammo: [Option<String>; 2],
    /// Of two weapons the heavier one is the better one.
    pub weight: i64,
    /// Whether it is taken into the hands as soon as it is found.
    pub is_wanted: bool,
    /// Names of sounds, by what the script calls them, in lower case.
    pub sounds: HashMap<String, String>,
    /// Letters of the font of the game: name of the font and letter, by what the script calls them.
    pub glyphs: HashMap<String, (String, char)>,
}

impl Script {
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let document = keyvalues::parse(data)?;
        let data = find_block(&document.pairs, "WeaponData").ok_or("there is no WeaponData")?;
        let text = |key: &str| find_text(data, key).unwrap_or_default().trim().to_owned();
        let whole = |key: &str| text(key).parse::<i64>().ok();
        let slot = |key: &str| whole(key).map_or(0, |number| number.clamp(0, 9) as u32);
        let clip = whole("clip_size").unwrap_or(-1).clamp(-1, LARGEST_CLIP);
        // Without the key its magazine is full (a HYPOTHESIS of the description).
        let gift = whole("default_clip").unwrap_or(clip).clamp(0, LARGEST_CLIP);
        let ammo = |key: &str| {
            let kind = text(key).to_ascii_lowercase();
            (!kind.is_empty() && kind != "none").then_some(kind)
        };
        let block = |key: &str| find_block(data, key).unwrap_or_default();
        let sounds = block("SoundData").iter().filter_map(|pair| {
            let Value::Text(name) = &pair.value else {
                return None;
            };
            Some((pair.key.to_ascii_lowercase(), name.clone()))
        });
        let glyphs = block("TextureData").iter().filter_map(|pair| {
            let Value::Block(own) = &pair.value else {
                return None;
            };
            let letter = find_text(own, "character")?.chars().next()?;
            let glyph = (find_text(own, "font")?.to_owned(), letter);
            Some((pair.key.to_ascii_lowercase(), glyph))
        });
        Ok(Self {
            view_model: text("viewmodel"),
            world_model: text("playermodel"),
            title: text("printname"),
            slot: ["bucket", "bucket_position"].map(slot),
            // The script of the gravity gun names a magazine, but nothing that could be in it.
            clip: u32::try_from(clip)
                .ok()
                .filter(|clip| *clip > 0 && ammo("primary_ammo").is_some()),
            gift: gift as u32,
            ammo: ["primary_ammo", "secondary_ammo"].map(ammo),
            weight: whole("weight").unwrap_or_default(),
            is_wanted: whole("autoswitchto") != Some(0),
            sounds: sounds.collect(),
            glyphs: glyphs.collect(),
        })
    }
}

/// `cfg/skill.cfg`: a name and a number in each line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skill(HashMap<String, f64>);

impl Skill {
    pub fn read(data: &[u8]) -> Self {
        let text = String::from_utf8_lossy(data);
        let lines = text.lines().filter_map(|line| {
            let line = line.split("//").next()?.split('#').next()?;
            let (name, number) = line.trim().split_once(char::is_whitespace)?;
            let number = number.trim().trim_matches('"').trim();
            let number: f64 = number.parse().ok()?;
            let is_usable = (0.0..=LARGEST_NUMBER).contains(&number);
            is_usable.then(|| (name.to_ascii_lowercase(), number))
        });
        Self(lines.collect())
    }

    pub fn get(&self, name: &str) -> Option<f64> {
        self.0.get(name).copied()
    }
}
