//! What a vortigaunt needs who charges the suit of the player: movements, and lights that nobody has
//! put into the map. `docs/behaviour/acting.md`, 7.10.

use headwater_formats::bsp::{Entity, Map};

use crate::objects::is_meant;

/// The class, in lower case.
pub const CHARGER: &str = "npc_vortigaunt";
/// The signals, in lower case: to charge somebody, and to do it from now on when the player asks.
pub const CHARGE: &str = "chargetarget";
pub const ALLOW: &str = "enablearmorrecharge";
/// To get bait out of a body (`docs/behaviour/enemies.md`, 13.6). That looks the same.
pub const EXTRACT: &str = "extractbugbait";

/// The movements: at the start, again and again meanwhile, and at the end.
pub const STARTS: &str = "act_vortigaunt_start_heal";
pub const CHARGES: &str = "act_vortigaunt_heal_loop";
pub const ENDS: &str = "act_vortigaunt_end_heal";
pub(crate) const MOVEMENTS: [&str; 3] = [STARTS, CHARGES, ENDS];

/// Points of the model from which the beams come.
pub const PALMS: [&str; 2] = ["leftclaw", "rightclaw"];

/// The looks are those that `d1_canals_01` has for the same hands a little earlier.
/// shortcut: beams and glows in place of the particles of the game, until these are described.
const BEAM: [(&str, &str); 5] = [
    ("classname", "env_beam"),
    ("texture", "sprites/laserbeam.spr"),
    ("TextureScroll", "35"),
    ("rendercolor", "70 255 255"),
    ("BoltWidth", "2"),
];
const GLOW: [(&str, &str); 6] = [
    ("classname", "env_sprite"),
    ("model", "sprites/glow01.spr"),
    ("rendermode", "5"),
    ("rendercolor", "125 255 255"),
    ("scale", ".4"),
    ("GlowProxySize", "2.0"),
];

/// Names of the glow and the beam in a palm of the entity with this number, and of the place on the
/// player where its beams end.
pub fn glow(entity: usize, palm: &str) -> String {
    format!("headwater glow {entity} {palm}")
}

pub fn beam(entity: usize, palm: &str) -> String {
    format!("headwater beam {entity} {palm}")
}

pub fn chest(entity: usize) -> String {
    format!("headwater chest {entity}")
}

/// Whether this is somebody whom the player can ask for it from the start.
pub fn can_be_asked(entity: &Entity) -> bool {
    entity.class().eq_ignore_ascii_case(CHARGER.as_bytes())
        && entity.numbers("ArmorRechargeEnabled") == Some([1.0])
}

/// Whether this signal can make somebody charge the suit, or do what looks like that.
pub(crate) fn is_charge(input: &[u8]) -> bool {
    [CHARGE, ALLOW, EXTRACT]
        .iter()
        .any(|own| input.eq_ignore_ascii_case(own.as_bytes()))
}

/// Texts for the lights of everybody who can charge the suit. They are off until then.
pub(crate) fn patterns(map: &Map) -> Vec<Entity> {
    let pairs = map.entities.iter().flat_map(|entity| &entity.pairs);
    let charges = pairs.filter_map(|(_, value)| {
        let mut fields = value.split(|byte| *byte == b',');
        let target = fields.next()?;
        is_charge(fields.next()?).then_some(target)
    });
    let told: Vec<_> = charges.collect();
    let can_charge = |entity: &Entity| {
        entity.class().eq_ignore_ascii_case(CHARGER.as_bytes())
            && told.iter().any(|told| is_meant(told, entity))
            || can_be_asked(entity)
    };
    let mut result = Vec::new();
    for (number, entity) in map.entities.iter().enumerate() {
        if !can_charge(entity) {
            continue;
        }
        let mut add = |look: &[(&str, &str)], more: &[(&str, String)]| {
            let look = look.iter().map(|(key, value)| (*key, (*value).to_owned()));
            let pairs = look.chain(more.iter().cloned());
            let pairs = pairs.map(|(key, value)| (key.into(), value.into()));
            result.push(Entity {
                pairs: pairs.collect(),
                model: None,
            });
        };
        let end = chest(number);
        add(
            &[("classname", "info_target")],
            &[("targetname", end.clone())],
        );
        for palm in PALMS {
            let start = glow(number, palm);
            let ends = [
                ("targetname", beam(number, palm)),
                ("LightningStart", start.clone()),
                ("LightningEnd", end.clone()),
            ];
            add(&GLOW, &[("targetname", start)]);
            add(&BEAM, &ends);
        }
    }
    result
}
