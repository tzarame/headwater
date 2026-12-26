//! The beams of scanners. `docs/behaviour/enemies.md`, section 8.

use headwater_formats::bsp::{Entity, Map};

use crate::items::PATTERN;

const CLASS: &[u8] = b"npc_cscanner";
/// How long and how wide the beam is, the same as those of the lamps of the maps.
const SIZES: [(&str, &str); 2] = [("spotlightlength", "500"), ("spotlightwidth", "50")];

/// The name of the pattern for the lamp of the entity with this number.
fn name(entity: usize) -> String {
    format!("headwater searchlight {entity}")
}

pub fn is_for(entity: &Entity, scanner: usize) -> bool {
    entity.get(PATTERN) == Some(name(scanner).as_bytes())
}

/// A lamp for each scanner whom the map does not deny one.
pub(crate) fn patterns(map: &Map) -> Vec<Entity> {
    let all = map.entities.iter().enumerate();
    let own = all.filter(|(_, entity)| {
        let is_off = entity.numbers("spotlightdisabled") == Some([1.0]);
        entity.class().eq_ignore_ascii_case(CLASS) && !is_off
    });
    let lamp = |(number, entity): (usize, &Entity)| {
        let sizes = SIZES.map(|(key, usual)| {
            let size = entity.get(key).unwrap_or(usual.as_bytes());
            (key.into(), size.to_owned())
        });
        // Not described: white, and as strong as lamps in fog.
        let more = [
            ("classname", "point_spotlight".to_owned()),
            (PATTERN, name(number)),
            ("rendercolor", "255 255 255".to_owned()),
            ("renderamt", "255".to_owned()),
            ("spawnflags", "1".to_owned()),
        ];
        let more = more.map(|(key, value)| (key.into(), value.into()));
        Entity {
            pairs: sizes.into_iter().chain(more).collect(),
            model: None,
        }
    };
    own.map(lamp).collect()
}
