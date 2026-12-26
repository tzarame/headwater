//! What people say when the player speaks to them or pushes them. `docs/behaviour/talk.md`.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::talker::{Rule, Rules, What};

use crate::items::PATTERN;
use crate::timing::SCENE;

/// Something happens to somebody: the player uses them, or walks against them.
pub const USE: &str = "tlk_use";
pub const PUSH: &str = "tlk_plpush";
/// The state of the game in which nobody knows the player yet.
pub const UNKNOWN: &str = "gordon_precriminal";

/// In the folder `scripts`, like all that it includes.
const FILE: &str = "talker/response_rules.txt";
const LARGEST: u64 = 1 << 20;
const SPEAKER: &[u8] = b"env_speaker";
/// Marks the scenes of answers.
const ANSWER: &str = "answer";
const GENDER: &str = "$gender01";
/// Whoever can have something to say.
/// shortcut: only those of the map itself. Alyx comes along from another one without her words, until a map
/// is found where she follows the player so.
pub const SPEAKERS: [&str; 7] = [
    "npc_citizen",
    "npc_alyx",
    "npc_barney",
    "npc_kleiner",
    "npc_eli",
    "npc_mossman",
    "npc_vortigaunt",
];
/// What the engine knows about everybody. All other keys are given by a map (`responsecontext`).
const LIVE: [&str; 11] = [
    "concept",
    "classname",
    "name",
    "map",
    "npcstate",
    "distancetoplayer",
    "seeplayer",
    "seenbyplayer",
    "timesincecombat",
    "playerhealth",
    UNKNOWN,
];

pub(crate) fn load(game: &Game) -> Rules {
    read(game, FILE)
}

/// A game without the file has no rules.
fn read(game: &Game, file: &str) -> Rules {
    let read = |name: &str| {
        let path = GamePath::new(format!("scripts/{name}")).ok()?;
        let file = crate::models::read(game, &path, LARGEST).ok()?;
        file.map(|file| file.data)
    };
    if read(file).is_none() {
        return Rules::default();
    }
    Rules::read(file, read)
}

/// The rules of everything of the class `env_speaker`, by number of its entity.
pub(crate) fn speakers(game: &Game, map: &Map) -> HashMap<usize, Rc<Rules>> {
    let mut files: HashMap<String, Rc<Rules>> = HashMap::new();
    let all = map.entities.iter().enumerate();
    let own = all.filter(|(_, own)| own.class().eq_ignore_ascii_case(SPEAKER));
    let rules = own.map(|(number, own)| {
        let file = String::from_utf8_lossy(own.get("rulescript").unwrap_or_default());
        let file = file.trim().replace('\\', "/").to_ascii_lowercase();
        let file = file.strip_prefix("scripts/").unwrap_or(&file).to_owned();
        let rules = files
            .entry(file)
            .or_insert_with_key(|file| Rc::new(read(game, file)));
        (number, rules.clone())
    });
    rules.collect()
}

/// Adds a scene for every answer that somebody in the map can give, so that it is loaded with the map. To be
/// called after `items::add_patterns`.
pub fn add_scenes(game: &Game, map: &mut Map) {
    let rules = load(game);
    let mut scenes = BTreeSet::new();
    for class in SPEAKERS {
        let own = map.entities.iter();
        let own = own.filter(|own| own.class().eq_ignore_ascii_case(class.as_bytes()));
        let genders: BTreeSet<_> = own.map(gender).collect();
        for rule in &rules.rules {
            if genders.is_empty() || !can_come(rule, class, map) {
                continue;
            }
            for line in rules.lines(&rule.answers) {
                if let What::Scene(scene) = &line.what {
                    scenes.extend(genders.iter().map(|own| (class, spoken_by(scene, own))));
                }
            }
        }
    }
    for (number, rules) in speakers(game, map) {
        let concept = map.entities[number].get("concept").unwrap_or_default();
        let concept = String::from_utf8_lossy(concept);
        for rule in &rules.rules {
            let mut asked = rule.criteria.iter().filter(|own| own.key == "concept");
            if asked.all(|own| own.is_right(Some(&concept))) {
                let lines = rules.lines(&rule.answers).into_iter();
                scenes.extend(lines.filter_map(|line| match &line.what {
                    // Such a scene names all who act in it.
                    What::Scene(scene) => Some(("", scene.clone())),
                    _ => None,
                }));
            }
        }
    }
    let entity = |(class, scene): (&str, String)| {
        let pairs = [
            ("classname", SCENE),
            ("SceneFile", &scene),
            // For the loader: all of them need the movements.
            ("target1", class),
            (PATTERN, ANSWER),
        ];
        Entity {
            pairs: pairs.map(|(key, value)| (key.into(), value.into())).into(),
            model: None,
        }
    };
    map.entities.extend(scenes.into_iter().map(entity));
}

/// Whose voice somebody has (`docs/behaviour/acting.md`, 6.1).
pub fn gender(entity: &Entity) -> &'static str {
    let model = entity.get("model").unwrap_or_default();
    let model = String::from_utf8_lossy(model).to_ascii_lowercase();
    if model.contains("female") {
        "female01"
    } else {
        "male01"
    }
}

/// The scene of an answer as somebody with this voice plays it.
pub fn spoken_by(scene: &str, gender: &str) -> String {
    scene.replace(GENDER, gender)
}

/// Whether this is the scene of an answer.
pub fn is_answer(entity: &Entity) -> bool {
    entity.get(PATTERN) == Some(ANSWER.as_bytes())
}

/// Whether a rule could ever count for somebody of this class in the map.
fn can_come(rule: &Rule, class: &str, map: &Map) -> bool {
    rule.criteria
        .iter()
        .filter(|own| own.is_required)
        .all(|own| {
            let is = |value: &str| own.is_right(Some(value));
            let names = || map.entities.iter().filter_map(|own| own.get("targetname"));
            match own.key.as_str() {
                "concept" => is(USE) || is(PUSH),
                "classname" => is(class),
                "map" => is(&map.name),
                "name" => names().any(|name| is(&String::from_utf8_lossy(name))),
                key if LIVE.contains(&key) => true,
                key => {
                    let key = key.strip_prefix("world").unwrap_or(key);
                    let given = format!("{key}:");
                    let mut pairs = map.entities.iter().flat_map(|own| &own.pairs);
                    pairs.any(|(_, value)| {
                        let value = String::from_utf8_lossy(value).to_ascii_lowercase();
                        value.contains(&given)
                    })
                }
            }
        })
}
