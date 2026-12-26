//! Things that the map leaves for the player: what they look like, and those that only appear
//! later. `docs/behaviour/weapons.md`, section 3.

use std::collections::BTreeSet;

use headwater_formats::bsp::{Entity, Map};

use crate::objects::{CATCH, FETCH, HOLDING, RUN, THROW};
use crate::{charging, enemies, ropes, searchlights};

/// The files are chosen by their names, a guess of the description. Those of weapons are in their
/// scripts.
const LOOKS: [(&str, &str); 27] = [
    ("item_healthkit", "models/items/healthkit.mdl"),
    ("item_healthvial", "models/healthvial.mdl"),
    ("item_battery", "models/items/battery.mdl"),
    ("item_ammo_pistol", "models/items/boxsrounds.mdl"),
    ("item_ammo_pistol_large", "models/items/boxsrounds.mdl"),
    ("item_box_srounds", "models/items/boxsrounds.mdl"),
    ("item_ammo_smg1", "models/items/boxmrounds.mdl"),
    ("item_ammo_smg1_large", "models/items/boxmrounds.mdl"),
    ("item_box_mrounds", "models/items/boxmrounds.mdl"),
    ("item_ammo_smg1_grenade", "models/items/ar2_grenade.mdl"),
    ("item_ar2_grenade", "models/items/ar2_grenade.mdl"),
    ("item_ammo_357", "models/items/357ammo.mdl"),
    ("item_ammo_357_large", "models/items/357ammobox.mdl"),
    // The description names no model for this one, but the game has only one of this name.
    ("item_box_buckshot", "models/items/boxbuckshot.mdl"),
    (
        "item_ammo_ar2",
        "models/items/combine_rifle_cartridge01.mdl",
    ),
    (
        "item_ammo_ar2_large",
        "models/items/combine_rifle_cartridge01.mdl",
    ),
    (
        "item_ammo_ar2_altfire",
        "models/items/combine_rifle_ammo01.mdl",
    ),
    // The game has only one of this name, too.
    ("item_ammo_crossbow", "models/items/crossbowrounds.mdl"),
    ("item_rpg_round", "models/weapons/w_missile_closed.mdl"),
    ("item_suit", "models/items/hevsuit.mdl"),
    (
        "item_healthcharger",
        "models/props_combine/health_charger001.mdl",
    ),
    (
        "item_suitcharger",
        "models/props_combine/suit_charger001.mdl",
    ),
    ("item_item_crate", "models/items/item_item_crate.mdl"),
    // By the key `AmmoType` of `item_ammo_crate`.
    ("1", "models/items/ammocrate_smg1.mdl"),
    ("2", "models/items/ammocrate_ar2.mdl"),
    ("3", "models/items/ammocrate_rockets.mdl"),
    ("5", "models/items/ammocrate_grenade.mdl"),
];

/// What flies through the air: grenades from the hand and from a barrel, the ball of the AR2, the bolt
/// of a crossbow and a rocket. No map has such classes. That the first looks like this is a guess of the description,
/// and for the second our own.
pub const GRENADE: &str = "headwater_grenade";
pub const SHELL: &str = "headwater_shell";
pub const BALL: &str = "headwater_ball";
pub const BOLT: &str = "headwater_bolt";
pub const ROCKET: &str = "headwater_rocket";
/// Bait for antlions that somebody has thrown (`docs/behaviour/weapons.md`, 4.8).
pub const BAIT: &str = "headwater_bait";
const IN_THE_AIR: [(&str, &str); 6] = [
    (BAIT, "models/weapons/w_bugbait.mdl"),
    (GRENADE, "models/weapons/w_grenade.mdl"),
    (SHELL, "models/items/ar2_grenade.mdl"),
    (BALL, "models/effects/combineball.mdl"),
    (BOLT, "models/crossbow_bolt.mdl"),
    (ROCKET, "models/weapons/w_missile.mdl"),
];

/// Of an ammunition crate of any other kind: the description names none for them.
const OTHER_CRATE: &str = "models/items/ammocrate_smg1.mdl";

/// Those that stay where the map puts them.
const FIXTURES: [&str; 5] = [
    "item_healthcharger",
    "item_suitcharger",
    "item_item_crate",
    "item_ammo_crate",
    RESUPPLY,
];

pub const RESUPPLY: &str = "item_dynamic_resupply";
/// What such a thing can turn into.
pub const SUPPLIES: [&str; 12] = [
    "item_healthkit",
    "item_healthvial",
    "item_battery",
    "item_ammo_pistol",
    "item_ammo_smg1",
    "item_ammo_smg1_grenade",
    "item_ammo_357",
    "item_box_buckshot",
    "item_ammo_ar2",
    "item_rpg_round",
    "item_ammo_crossbow",
    "weapon_frag",
];

/// Key of texts that no map has: one that only shows what a thing looks like that may appear.
pub const PATTERN: &str = "headwater_pattern";
const PLAIN: &str = "1";

/// What signals can ask of a charger or an ammunition crate, by the name in lower case.
pub const FULL: &str = "idle";
pub const EMPTY: &str = "empty";
pub const OPEN: &str = "open";
pub const CLOSE: &str = "close";

/// The file for a class of an item, `None` for all others.
pub fn look(class: &str, entity: &Entity) -> Option<&'static str> {
    let find = |name: &str| {
        LOOKS
            .iter()
            .chain(&IN_THE_AIR)
            .find(|(own, _)| *own == name)
            .map(|(_, file)| *file)
    };
    if class == "item_ammo_crate" {
        let kind = String::from_utf8_lossy(entity.get("AmmoType").unwrap_or_default());
        return Some(find(kind.trim()).unwrap_or(OTHER_CRATE));
    }
    find(class)
}

/// Whether things of a class (in lower case) lie around until somebody takes them.
pub fn is_item(class: &str) -> bool {
    let is_thing = class.starts_with("item_") || class.starts_with("weapon_");
    is_thing && !FIXTURES.contains(&class)
}

/// Movements that a class needs whatever the map asks for.
pub(crate) fn movements(class: &[u8]) -> &'static [&'static str] {
    match class {
        b"item_healthcharger" | b"item_suitcharger" => &[FULL, EMPTY],
        b"item_ammo_crate" => &[OPEN, CLOSE],
        b"npc_dog" => &[FETCH, HOLDING, THROW, CATCH, RUN],
        _ => &[],
    }
}

/// Adds a text for everything that crates and [`RESUPPLY`] can turn into, that enemies can leave
/// behind, that makers can create and that is seen while somebody charges the suit, so that it is
/// loaded with the map. To be called as soon as the map is read.
pub fn add_patterns(map: &mut Map) {
    // The player may bring some along.
    let mut wanted: BTreeSet<_> = IN_THE_AIR.map(|(class, _)| class.to_owned()).into();
    for entity in &map.entities {
        wanted.extend(given(entity).filter(|class| is_item(class)));
        let class = entity.class().to_ascii_lowercase();
        let class = String::from_utf8_lossy(&class);
        let made = match &*class {
            "item_item_crate" => entity.get("ItemClass").unwrap_or_default(),
            RESUPPLY => RESUPPLY.as_bytes(),
            _ => continue,
        };
        let made = String::from_utf8_lossy(made).trim().to_ascii_lowercase();
        if made == RESUPPLY {
            wanted.extend(SUPPLIES.map(str::to_owned));
        } else if is_item(&made) {
            wanted.insert(made);
        }
    }
    let is_extracted = |entity: &Entity| {
        let mut values = entity.pairs.iter().map(|(_, value)| value);
        values.any(|value| {
            let input = value.split(|byte| *byte == b',').nth(1);
            input.is_some_and(|input| input.eq_ignore_ascii_case(charging::EXTRACT.as_bytes()))
        })
    };
    if map.entities.iter().any(is_extracted) {
        wanted.insert("weapon_bugbait".to_owned());
    }
    let (left, made) = enemies::patterns(map);
    wanted.extend(left);
    map.entities.extend(made);
    map.entities.extend(charging::patterns(map));
    map.entities.extend(ropes::patterns(map));
    map.entities.extend(searchlights::patterns(map));
    let pattern = |class: String| Entity {
        pairs: [("classname", class), (PATTERN, PLAIN.to_owned())]
            .map(|(key, value)| (key.into(), value.into()))
            .into(),
        model: None,
    };
    map.entities.extend(wanted.into_iter().map(pattern));
}

pub fn is_pattern(entity: &Entity) -> bool {
    entity.get(PATTERN).is_some()
}

/// What the signals of an entity give the player through the console: `target,Command,give class,…`.
fn given(entity: &Entity) -> impl Iterator<Item = String> {
    entity.pairs.iter().filter_map(|(_, value)| {
        let value = String::from_utf8_lossy(value).to_ascii_lowercase();
        let mut parts = value.split([',', '\u{1b}']).skip(1);
        let command = parts.next().filter(|input| input.trim() == "command");
        let class = command.and(parts.next())?.trim().strip_prefix("give ")?;
        Some(class.trim().to_owned())
    })
}

/// Whether it stands for all things of its class.
pub fn is_plain_pattern(entity: &Entity) -> bool {
    entity.get(PATTERN) == Some(PLAIN.as_bytes())
}
