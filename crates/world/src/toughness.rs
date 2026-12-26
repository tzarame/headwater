//! How much it takes to break a thing. `docs/behaviour/map-physics.md`, sections 1.3 and 2.5.

use std::collections::{HashMap, HashSet};

use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::bsp::Entity;
use headwater_formats::keyvalues::{self, Pair, find_text};
use headwater_formats::model::{Fuel, Strength};

use crate::models;
use crate::pieces::{Chunks, is_piece};

pub(crate) const KINDS: &str = "scripts/propdata.txt";
const LARGEST_SCRIPT: u64 = 4 << 20;

/// The key `propdata` of brushes: a number in place of a name, counted from 1. The description names
/// no kind for 9 to 11.
const NUMBERED: [&str; 24] = [
    "wooden.tiny",
    "wooden.small",
    "wooden.medium",
    "wooden.large",
    "wooden.huge",
    "metal.small",
    "metal.medium",
    "metal.large",
    "",
    "",
    "",
    "stone.small",
    "stone.medium",
    "stone.large",
    "stone.huge",
    "glass.small",
    "plastic.small",
    "plastic.medium",
    "plastic.large",
    "pottery.small",
    "pottery.medium",
    "pottery.large",
    "pottery.huge",
    "glass.window",
];

/// What a thing withstands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Toughness {
    /// 0: nothing breaks it.
    pub health: f64,
    /// Damage from these counts so many times.
    pub club: f64,
    pub bullet: f64,
    pub blast: f64,
    /// Damage and radius of its own explosion when it breaks, 0 without one.
    pub bursts: [f64; 2],
    pub fuel: Fuel,
    /// Glass and pottery: to hit something harms it sooner.
    pub is_brittle: bool,
    /// What it leaves if it has no pieces of its own, and how many.
    pub chunks: Option<(Chunks, u32)>,
}

impl Default for Toughness {
    fn default() -> Self {
        Self {
            health: 0.0,
            club: 1.0,
            bullet: 1.0,
            blast: 1.0,
            bursts: [0.0; 2],
            fuel: Fuel::default(),
            is_brittle: false,
            chunks: None,
        }
    }
}

/// `scripts/propdata.txt`.
#[derive(Default)]
pub(crate) struct Kinds(HashMap<String, Toughness>);

impl Kinds {
    /// A game without the file is one where only the map says what breaks.
    pub fn load(game: &Game, warnings: &mut Vec<String>) -> Self {
        let file = GamePath::new(KINDS).and_then(|path| models::read(game, &path, LARGEST_SCRIPT));
        let document = match file {
            Ok(None) => return Self::default(),
            Ok(Some(file)) => keyvalues::parse(&file.data),
            Err(reason) => Err(reason),
        };
        match document {
            Ok(document) => {
                let first = document.pairs.first();
                Self::new(first.map(Pair::inside).unwrap_or_default())
            }
            Err(reason) => {
                warnings.push(format!("{KINDS}: {reason}"));
                Self::default()
            }
        }
    }

    fn new(pairs: &[Pair]) -> Self {
        let blocks = pairs
            .iter()
            .map(|p| (p.key.to_ascii_lowercase(), p.inside()));
        let blocks: HashMap<_, _> = blocks.collect();
        // A kind can name another one that names it back.
        let text = |name: &str, key: &str| {
            let mut name = name.to_owned();
            let mut seen = HashSet::new();
            while seen.insert(name.clone()) {
                let kind = blocks.get(&name)?;
                if let Some(text) = find_text(kind, key) {
                    return Some(text.trim());
                }
                name = find_text(kind, "base")?.to_ascii_lowercase();
            }
            None
        };
        let find = |name: &str, key: &str| {
            let number: Option<f64> = text(name, key)?.parse().ok();
            number.filter(|n| n.is_finite() && *n >= 0.0)
        };
        let kinds = blocks.keys().map(|name| {
            let toughness = Toughness {
                health: find(name, "health").unwrap_or_default(),
                club: find(name, "dmg.club").unwrap_or(1.0),
                bullet: find(name, "dmg.bullets").unwrap_or(1.0),
                blast: find(name, "dmg.explosive").unwrap_or(1.0),
                is_brittle: text(name, "damage_table")
                    .is_some_and(|table| table.eq_ignore_ascii_case("glass")),
                chunks: text(name, "breakable_model").and_then(|model| {
                    let count = find(name, "breakable_count").unwrap_or_default();
                    Some((Chunks::named(model)?, count as u32))
                }),
                ..Toughness::default()
            };
            (name.clone(), toughness)
        });
        Self(kinds.collect())
    }

    /// `None` for what no blow breaks. `strength` is what the file of its model tells.
    pub fn of(&self, entity: &Entity, strength: Option<&Strength>) -> Option<Toughness> {
        let number = |key: &str| entity.numbers::<1>(key).map(|[number]| f64::from(number));
        let own = number("health").filter(|health| *health > 0.0);
        let kind = |name: &str| self.0.get(name).copied();
        let of_brush = || {
            let kind = number("propdata").unwrap_or_default() as usize;
            self.0.get(*NUMBERED.get(kind.wrapping_sub(1))?).copied()
        };
        let of_model = || {
            let strength = strength?;
            let kind = kind(&strength.kind).unwrap_or_default();
            let health = strength.health.unwrap_or(kind.health);
            Some(Toughness {
                health,
                bursts: strength.blast,
                fuel: strength.fuel,
                ..kind
            })
        };
        let toughness = match &entity.class().to_ascii_lowercase()[..] {
            // The second is a pane of glass (`docs/behaviour/way-prison.md`, 5).
            b"func_breakable" | b"func_breakable_surf" => Toughness {
                health: own?,
                ..of_brush().unwrap_or_default()
            },
            b"func_physbox" => {
                let kind = of_brush().unwrap_or_default();
                let health = own.unwrap_or(kind.health);
                Toughness { health, ..kind }
            }
            // A piece without health does not break further.
            b"prop_physics_override" if own.is_none() && is_piece(entity) => return None,
            b"prop_physics_override" => {
                let kind = of_model().unwrap_or_default();
                let health = own.unwrap_or(kind.health);
                Toughness { health, ..kind }
            }
            b"prop_physics" | b"item_item_crate" => of_model()?,
            _ => return None,
        };
        // The map can fill it with something else (`docs/behaviour/map-physics.md`, 1.3).
        let own = ["explodedamage", "exploderadius"].map(|key| number(key).unwrap_or_default());
        let is_filled = own.iter().all(|number| *number > 0.0);
        let bursts = if is_filled { own } else { toughness.bursts };
        (toughness.health > 0.0).then_some(Toughness {
            bursts,
            ..toughness
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#""PropData.txt" {
        "Plank.Base" { "dmg.bullets" "0.6" "dmg.club" "2.5" "breakable_model" "WoodChunks" }
        "Wooden.Small" { "base" "Plank.Base" "health" "24" "breakable_count" "2" }
        "Loop.A" { "base" "Loop.B" }
        "Loop.B" { "base" "loop.a" "health" "nan" }
        "Glass.Window" { "health" "11" "dmg.bullets" "0.4" "damage_table" "glass" }
    }"#;

    fn entity(pairs: &[(&str, &str)]) -> Entity {
        let pair = |(key, value): &(&str, &str)| ((*key).into(), (*value).into());
        Entity {
            pairs: pairs.iter().map(pair).collect(),
            model: None,
        }
    }

    #[test]
    fn health_comes_from_the_map_or_from_the_kind_of_the_model() {
        let document = keyvalues::parse(TEXT.as_bytes()).unwrap();
        let kinds = Kinds::new(document.pairs[0].inside());
        let wood = Strength {
            kind: "wooden.small".to_owned(),
            ..Strength::default()
        };
        let of = |pairs: &[(&str, &str)], strength| kinds.of(&entity(pairs), strength);
        let prop = of(&[("classname", "prop_physics")], Some(&wood)).unwrap();
        assert_eq!((prop.health, prop.club, prop.bullet), (24.0, 2.5, 0.6));
        assert!(!prop.is_brittle);
        assert_eq!(prop.chunks, Some((Chunks::Wood, 2)));
        // The map cannot change that of an ordinary prop, only that of the other class.
        let keys = [("classname", "prop_physics"), ("health", "7")];
        assert_eq!(of(&keys, Some(&wood)).unwrap().health, 24.0);
        let keys = [("classname", "prop_physics_override"), ("health", "7")];
        assert_eq!(of(&keys, Some(&wood)).unwrap().health, 7.0);
        let keys = [
            ("classname", "func_breakable"),
            ("health", "9"),
            ("propdata", "24"),
        ];
        let glass = of(&keys, None).unwrap();
        assert_eq!(
            (glass.health, glass.bullet, glass.is_brittle),
            (9.0, 0.4, true)
        );
        let pane = [&[("classname", "func_breakable_surf")][..], &keys[1..]].concat();
        assert_eq!(of(&pane, None), Some(glass));
        assert_eq!(of(&keys[..1], None), None);
        // Its file says that it does not break.
        let hard = Strength {
            health: Some(0.0),
            ..wood.clone()
        };
        assert_eq!(of(&[("classname", "prop_physics")], Some(&hard)), None);
        assert_eq!(kinds.0["loop.a"].health, 0.0);

        let barrel = Strength {
            health: Some(20.0),
            blast: [120.0, 256.0],
            ..wood.clone()
        };
        let bursts = |damage, radius| {
            let keys = [("explodedamage", damage), ("exploderadius", radius)];
            let keys = [&[("classname", "prop_physics")][..], &keys].concat();
            of(&keys, Some(&barrel)).unwrap().bursts
        };
        assert_eq!(bursts("0", "0"), [120.0, 256.0]);
        assert_eq!(bursts("40", "90"), [40.0, 90.0]);
    }
}
