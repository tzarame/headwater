//! What is seen of the ropes on which policemen come down and on which the magnets of cranes hang: lights in
//! the air have the right shape for that. `docs/behaviour/enemies.md`, 3.8, and `vehicles.md`, 15.10.

use headwater_formats::bsp::{Entity, Map};

use crate::vehicles::CRANE;

/// The class, in lower case, and the key of whoever hangs on a rope at the start.
const CLASS: &[u8] = b"npc_metropolice";
const HANGS: &str = "waitingtorappel";

/// The point of the model where the rope holds somebody.
pub const HOLDS: &str = "zipline";

const WIDTH: &str = "Width";
/// Most ropes of the maps look like this. It does not sag.
const LOOK: [(&str, &str); 5] = [
    ("classname", "keyframe_rope"),
    ("RopeMaterial", "cable/cable"),
    (WIDTH, "1"),
    ("Slack", "100"),
    (WAITS, "1"),
];
/// A key that no map has: the rope is not seen at the start.
pub(crate) const WAITS: &str = "headwater waits";

/// Names of the two parts of the rope of the entity with this number, above and below whoever hangs on it.
pub fn parts(entity: usize) -> [String; 2] {
    ["above", "below"].map(|part| format!("headwater rope {entity} {part}"))
}

/// Names of the places where these parts end.
pub fn ends(entity: usize) -> [String; 2] {
    ["belt", "end"].map(|end| format!("headwater rope {entity} {end}"))
}

/// Names of the cables of the crane with this number: to its magnet, and to the end of its boom.
pub fn cables(entity: usize) -> [String; 2] {
    ["magnet", "boom"].map(|end| format!("headwater cable {entity} {end}"))
}

pub fn hangs(entity: &Entity) -> bool {
    entity.class().eq_ignore_ascii_case(CLASS) && entity.numbers(HANGS) == Some([1.0])
}

/// shortcut: one rope for each text of the map. Several who are made from the same one and come down at
/// the same time share it.
pub(crate) fn patterns(map: &Map) -> Vec<Entity> {
    let hanging = map.entities.iter().enumerate();
    let hanging = hanging.filter(|(_, entity)| hangs(entity));
    let all = hanging.flat_map(|(number, _)| {
        let ends = ends(number);
        let targets = ends.clone().map(|name| {
            let class = "info_target".to_owned();
            vec![("classname", class), ("targetname", name)]
        });
        let parts = parts(number).into_iter().zip(ends);
        let parts = parts.map(|(name, end)| {
            let look = LOOK.map(|(key, value)| (key, value.to_owned()));
            let own = [("targetname", name), ("NextKey", end)];
            look.into_iter().chain(own).collect::<Vec<_>>()
        });
        targets.into_iter().chain(parts).collect::<Vec<_>>()
    });
    let cranes = map.entities.iter().enumerate();
    let cranes = cranes.filter(|(_, own)| own.class() == CRANE.as_bytes());
    let cables = cranes.flat_map(|(number, own)| {
        let magnet = String::from_utf8_lossy(own.get("magnetname").unwrap_or_default());
        let [to_magnet, to_boom] = cables(number);
        // The first one begins at the end of the boom.
        let both = [
            (to_magnet.clone(), magnet.into_owned()),
            (to_boom, to_magnet),
        ];
        both.map(|(name, end)| {
            let look = LOOK.map(|(key, value)| (key, value.to_owned()));
            let look = look
                .into_iter()
                .filter(|(key, _)| ![WIDTH, WAITS].contains(key));
            let own = [
                (WIDTH, "4".to_owned()),
                ("targetname", name),
                ("NextKey", end),
            ];
            look.chain(own).collect::<Vec<_>>()
        })
    });
    let all = all.chain(cables);
    let entity = |pairs: Vec<(&str, String)>| {
        let pairs = pairs
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()));
        Entity {
            pairs: pairs.collect(),
            model: None,
        }
    };
    all.map(entity).collect()
}
