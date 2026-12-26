//! What citizens wear: the map tells the face, and the game puts the clothes on by kind and place.
//! `docs/behaviour/enemies.md`, 15.1.

use headwater_formats::bsp::Entity;

const CLASS: &[u8] = b"npc_citizen";
/// `spawnflags`.
const MEDIC: u32 = 131_072;
const ANY_FACE: u32 = 262_144;
const ANY_MAN: u32 = 4_194_304;
const ANY_WOMAN: u32 = 8_388_608;

/// `citizentype`, and the folder of the clothes.
const USUAL: i32 = 1;
const REFUGEE: i32 = 2;
const REBEL: i32 = 3;
const AS_THE_MAP_SAYS: i32 = 4;
const FIRST: &str = "group01";

/// All that the game has. The fifth woman is missing.
const FACES: [&str; 15] = [
    "male_01",
    "male_02",
    "male_03",
    "male_04",
    "male_05",
    "male_06",
    "male_07",
    "male_08",
    "male_09",
    "female_01",
    "female_02",
    "female_03",
    "female_04",
    "female_06",
    "female_07",
];
const MEN: usize = 9;

fn whole(entity: &Entity, key: &str) -> Option<i64> {
    std::str::from_utf8(entity.get(key)?)
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// The file of the model of a citizen. `number` is that of the entity, and `has` tells whether the game has
/// a file. `None` for everybody else, and if the map alone decides.
pub(crate) fn look(
    map: &str,
    number: usize,
    entity: &Entity,
    has: impl Fn(&str) -> bool,
) -> Option<String> {
    if !entity.class().eq_ignore_ascii_case(CLASS) {
        return None;
    }
    // Most have a word there, which means the same as 0.
    let kind = match whole(entity, "citizentype") {
        Some(kind @ 1..=4) => kind as i32,
        _ => {
            let map = map.to_ascii_lowercase();
            if ["canals", "town", "coast"]
                .iter()
                .any(|own| map.contains(own))
            {
                REFUGEE
            } else if map.contains("c17") {
                REBEL
            } else {
                USUAL
            }
        }
    };
    if kind == AS_THE_MAP_SAYS {
        return None;
    }
    let flags = whole(entity, "spawnflags").unwrap_or_default() as u32;
    let faces = match flags {
        _ if flags & ANY_MAN != 0 => &FACES[..MEN],
        _ if flags & ANY_WOMAN != 0 => &FACES[MEN..],
        _ if flags & ANY_FACE != 0 => &FACES[..],
        _ => &[],
    };
    let named = || {
        let file = String::from_utf8_lossy(entity.get("model")?).to_ascii_lowercase();
        let file = file.rsplit(['/', '\\']).next()?.strip_suffix(".mdl")?;
        Some(file.to_owned())
    };
    // The same one each time, also for somebody who comes along into another map.
    let own = whole(entity, "hammerid").map_or(number, |own| own as usize);
    let face = faces.get(own % faces.len().max(1));
    let face = face.map(|face| (*face).to_owned()).or_else(named)?;
    let folder = match kind {
        USUAL => FIRST,
        REFUGEE => "group02",
        _ if flags & MEDIC != 0 => "group03m",
        _ => "group03",
    };
    let files = [folder, FIRST].map(|folder| format!("models/humans/{folder}/{face}.mdl"));
    files.into_iter().find(|file| has(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wears(map: &str, keys: &[(&str, &str)]) -> Option<String> {
        let mut pairs = vec![("classname".into(), "npc_citizen".into())];
        pairs.extend(
            keys.iter()
                .map(|(key, value)| ((*key).into(), (*value).into())),
        );
        let entity = Entity { pairs, model: None };
        let has = |file: &str| !file.contains("cheaple") || file.contains("group01");
        let file = look(map, 7, &entity, has)?;
        let file = file.strip_prefix("models/humans/")?.strip_suffix(".mdl")?;
        Some(file.to_owned())
    }

    #[test]
    fn the_clothes_come_from_the_kind_or_from_the_map() {
        let face = ("model", "models/Humans/Group01/Male_04.mdl");
        for (map, kind, expected) in [
            ("d1_trainstation_02", "Default", "group01/male_04"),
            ("background06", "0", "group01/male_04"),
            ("D1_Canals_01", "Default", "group02/male_04"),
            ("d1_town_05", "nonsense", "group02/male_04"),
            ("d2_coast_03", "0", "group02/male_04"),
            ("d3_c17_05", "Default", "group03/male_04"),
            ("d3_c17_05", "1", "group01/male_04"),
            ("d1_eli_01", "3", "group03/male_04"),
        ] {
            let own = wears(map, &[("citizentype", kind), face]);
            assert_eq!(own.as_deref(), Some(expected), "{map} {kind}");
        }
        assert_eq!(wears("d3_c17_05", &[("citizentype", "4"), face]), None);
        let medic = [("spawnflags", "131072"), face];
        assert_eq!(wears("d3_c17_05", &medic).unwrap(), "group03m/male_04");
        assert_eq!(wears("d1_town_05", &medic).unwrap(), "group02/male_04");
        // A name that no folder has, as on the map behind the menu, and one that only the first has.
        let lost = [("model", "models/humans/male_01.mdl")];
        assert_eq!(wears("background06", &lost).unwrap(), "group01/male_01");
        let rare = [("model", "models/humans/group01/male_cheaple.mdl")];
        assert_eq!(wears("d3_c17_06b", &rare).unwrap(), "group01/male_cheaple");
        assert_eq!(wears("d3_c17_06b", &[]), None);
    }

    #[test]
    fn some_get_any_face_and_keep_it() {
        let face = |flags: u32, id: usize| {
            let (flags, id) = (flags.to_string(), id.to_string());
            wears("d3_c17_05", &[("spawnflags", &flags), ("hammerid", &id)]).unwrap()
        };
        let all = |flags| {
            (0..90)
                .map(|id| face(flags, id))
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(
            [ANY_FACE, ANY_MAN, ANY_WOMAN].map(|own| all(own).len()),
            [15, 9, 6]
        );
        assert!(all(ANY_WOMAN).iter().all(|file| file.contains("female")));
        assert_eq!(face(ANY_FACE, 1234), face(ANY_FACE, 1234));
    }
}
