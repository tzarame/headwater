//! What is left when something breaks. `docs/behaviour/map-physics.md`, 2.8 and 2.10.
//!
//! Every piece that something of a map can break into gets a text of its own at the end of the map, like
//! other things that may appear later. So it is loaded with the map, and its keys say how it is made.
//!
//! shortcut: a piece whose parts hang together, like a crumpled box, is as stiff as any other, and the bone
//! where a piece of a strider begins is not looked for. Do that when somebody can break those.

use std::collections::{BTreeMap, BTreeSet};

use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::keyvalues::{self, Pair, Value, find_block};
use headwater_formats::model::{Break, breaks};

use crate::items::{self, PATTERN};
use crate::models;
use crate::panes;
use crate::toughness::KINDS;

/// What breaks into it: the file of a model in lower case, or the name of [`Chunks`].
pub const OF: &str = "headwater_piece_of";
/// In seconds.
pub const FADES: &str = "headwater_fades";
pub const OFFSET: &str = "headwater_offset";
pub const BURST: &str = "headwater_burst";
const IS_PIECE: &str = "piece";

const LARGEST_FILE: u64 = 16 << 20;
/// Pieces break into pieces: so often, the first time included.
const DEEPEST: usize = 3;
/// All pieces of a map. The largest map of the game has less than half of it.
const MOST: usize = 2048;

/// Pieces for whatever has none of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Chunks {
    Wood,
    Glass,
    Concrete,
    Metal,
}

impl Chunks {
    /// As in `scripts/propdata.txt`, in lower case.
    pub fn name(self) -> &'static str {
        match self {
            Self::Wood => "woodchunks",
            Self::Glass => "glasschunks",
            Self::Concrete => "concretechunks",
            Self::Metal => "metalchunks",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        let all = [Self::Wood, Self::Glass, Self::Concrete, Self::Metal];
        all.into_iter()
            .find(|own| own.name().eq_ignore_ascii_case(name))
    }

    /// Seconds.
    fn fades(self) -> f64 {
        match self {
            Self::Glass => 5.0,
            Self::Wood | Self::Concrete => 10.0,
            Self::Metal => 30.0,
        }
    }

    /// Of a brush, by its key `material`. `None`: it leaves nothing.
    pub fn of_brush(entity: &Entity) -> Option<Self> {
        let material = entity.numbers::<1>("material").map_or(0.0, |[own]| own);
        match material as i32 {
            0 => Some(Self::Glass),
            1 => Some(Self::Wood),
            2 => Some(Self::Metal),
            4 | 8 => Some(Self::Concrete),
            _ => None,
        }
    }
}

/// Sounds of a brush that can break: for a blow that leaves it whole, and for its end. `None` for everything
/// else and for a `material` that no map has.
pub fn brush_sounds(entity: &Entity) -> Option<[&'static str; 2]> {
    let class = entity.class().to_ascii_lowercase();
    // Panes that break cell by cell sound like their glass.
    if class != b"func_breakable" && !class.starts_with(b"func_physbox") {
        return None;
    }
    Some(match Chunks::of_brush(entity)? {
        Chunks::Glass => ["Breakable.MatGlass", "Breakable.Glass"],
        Chunks::Wood => ["Breakable.MatWood", "Breakable.Crate"],
        Chunks::Metal => ["Breakable.MatMetal", "Breakable.Metal"],
        Chunks::Concrete => ["Breakable.MatConcrete", "Breakable.Concrete"],
    })
}

/// The file of the model of a thing that can break, as [`OF`] has it. `None` for brushes.
pub fn whole(entity: &Entity) -> Option<String> {
    let class = entity.class().to_ascii_lowercase();
    let class = String::from_utf8_lossy(&class);
    let own = || entity.get("model").map(String::from_utf8_lossy);
    let file = match &*class {
        "prop_physics" | "prop_physics_override" => own()?.into_owned(),
        "item_item_crate" => items::look(&class, entity)?.to_owned(),
        _ => return None,
    };
    let file = file.to_ascii_lowercase().replace('\\', "/");
    file.ends_with(".mdl").then_some(file)
}

const SHOOTER: &str = "env_shooter";
/// The same, but the wind of a helicopter does it.
pub const ROTOR_SHOOTER: &str = "env_rotorshooter";

/// What the pieces of an `env_shooter` are of: `docs/behaviour/map-physics.md`, 2.13. `None` for all others.
pub fn of_shooter(entity: &Entity) -> Option<String> {
    let is_it = [SHOOTER, ROTOR_SHOOTER]
        .iter()
        .any(|own| entity.class().eq_ignore_ascii_case(own.as_bytes()));
    let model = entity.get("shootmodel").filter(|_| is_it)?;
    let model = String::from_utf8_lossy(model).to_ascii_lowercase();
    let is_whole = falls_as_a_whole(entity);
    Some(format!("{SHOOTER} {is_whole} {}", model.replace('\\', "/")))
}

/// Whether it throws somebody, not something.
fn falls_as_a_whole(shooter: &Entity) -> bool {
    shooter.numbers::<1>("simulation") == Some([2.0])
}

pub fn is_piece(entity: &Entity) -> bool {
    entity.get(PATTERN) == Some(IS_PIECE.as_bytes())
}

/// Adds a text for every piece. To be called as soon as the map is read. Returns warnings.
pub fn add_patterns(game: &Game, map: &mut Map) -> Vec<String> {
    let mut warnings = BTreeSet::new();
    let mut found = Vec::new();
    let wholes = map.entities.iter().filter_map(whole);
    let mut wanted: BTreeSet<String> = wholes.collect();
    let is_brush = |entity: &&Entity| {
        let class = entity.class().to_ascii_lowercase();
        class.starts_with(b"func_breakable") || class == b"func_physbox"
    };
    let brushes = map.entities.iter().filter(is_brush);
    let mut kinds: BTreeSet<_> = brushes.filter_map(Chunks::of_brush).collect();
    if !wanted.is_empty() || !kinds.is_empty() {
        // The kind of a thing or a brush can say so, whatever it is made of.
        kinds.insert(Chunks::Wood);
    }
    for (kind, files) in chunks(game, &mut warnings) {
        for model in files.into_iter().filter(|_| kinds.contains(&kind)) {
            let piece = Break {
                model,
                offset: [0.0; 3],
                fades: kind.fades(),
                health: 0.0,
                burst: 0.0,
                is_debris: true,
            };
            found.push(pattern(kind.name(), &piece));
        }
    }

    let mut known = wanted.clone();
    for _ in 0..DEEPEST {
        let mut next = BTreeSet::new();
        for file in std::mem::take(&mut wanted) {
            for piece in pieces(game, &file, &mut warnings) {
                let text = pattern(&file, &piece);
                next.extend(whole(&text).filter(|_| piece.health > 0.0));
                found.push(text);
            }
        }
        wanted = next
            .into_iter()
            .filter(|own| known.insert(own.clone()))
            .collect();
    }
    let is_pane = |entity: &Entity| entity.class().eq_ignore_ascii_case(panes::CLASS.as_bytes());
    let has_piece = || GamePath::new(panes::PIECE).is_ok_and(|path| game.find(&path).is_some());
    if map.entities.iter().any(is_pane) && has_piece() {
        for kind in 0..panes::PIECE_KINDS {
            let piece = Break {
                model: panes::PIECE.to_owned(),
                offset: [0.0; 3],
                fades: Chunks::Glass.fades(),
                health: 0.0,
                burst: 0.0,
                is_debris: true,
            };
            let mut text = pattern(panes::CLASS, &piece);
            // It has no body of its own, so its box is one.
            let more = [("solid", "2".to_owned()), ("body", kind.to_string())];
            let more = more.map(|(key, value)| (key.into(), value.into()));
            text.pairs.extend(more);
            found.push(text);
        }
    }
    let shooters = map.entities.iter();
    let shooters = shooters.filter_map(|entity| Some((of_shooter(entity)?, entity)));
    for (of, shooter) in shooters.collect::<BTreeMap<_, _>>() {
        let model = shooter.get("shootmodel").unwrap_or_default();
        let piece = Break {
            model: String::from_utf8_lossy(model).into_owned(),
            offset: [0.0; 3],
            // Each piece gets a time of its own.
            fades: 1.0,
            health: 0.0,
            burst: 0.0,
            is_debris: true,
        };
        let mut text = pattern(&of, &piece);
        let name = String::from_utf8_lossy(text.get("model").unwrap_or_default()).into_owned();
        let has = |name: &str| GamePath::new(name).is_ok_and(|path| game.find(&path).is_some());
        if !has(&name) {
            warnings.insert(format!("there is nothing to throw: {}", piece.model));
            continue;
        }
        if falls_as_a_whole(shooter) {
            text.pairs[0].1 = "prop_ragdoll".into();
        } else if !has(&name.replace(".mdl", ".phy")) {
            // It has no body of its own, so its box is one.
            text.pairs.push(("solid".into(), "2".into()));
        }
        found.push(text);
    }
    if found.len() > MOST {
        warnings.insert(format!("only {MOST} of {} pieces are there", found.len()));
        found.truncate(MOST);
    }
    map.entities.extend(found);
    warnings.into_iter().collect()
}

fn pattern(whole: &str, piece: &Break) -> Entity {
    let name = piece.model.replace('\\', "/").to_ascii_lowercase();
    let name = name.strip_prefix("models/").unwrap_or(&name);
    let name = name.strip_suffix(".mdl").unwrap_or(name);
    let [x, y, z] = piece.offset;
    let pairs = [
        ("classname", "prop_physics_override".to_owned()),
        ("model", format!("models/{name}.mdl")),
        // The first is that of what the player goes through.
        (
            "spawnflags",
            if piece.is_debris { "4" } else { "0" }.to_owned(),
        ),
        ("health", piece.health.to_string()),
        // It can fade.
        ("rendermode", "1".to_owned()),
        ("renderamt", "255".to_owned()),
        (PATTERN, IS_PIECE.to_owned()),
        (OF, whole.to_owned()),
        (FADES, piece.fades.to_string()),
        (OFFSET, format!("{x} {y} {z}")),
        (BURST, piece.burst.to_string()),
    ];
    Entity {
        pairs: pairs.map(|(key, value)| (key.into(), value.into())).into(),
        model: None,
    }
}

/// Those that the file of a model names and that the game has.
fn pieces(game: &Game, file: &str, warnings: &mut BTreeSet<String>) -> Vec<Break> {
    let path = file.strip_suffix(".mdl").unwrap_or(file);
    let path = GamePath::new(format!("{path}.phy"));
    let read = path.and_then(|path| models::read(game, &path, LARGEST_FILE));
    let all = match read {
        // It cannot break then, or it is missing, and somebody else tells of that.
        Ok(None) => return Vec::new(),
        Ok(Some(own)) => breaks(&own.data),
        Err(reason) => Err(reason),
    };
    let mut all = all.unwrap_or_else(|reason| {
        warnings.insert(format!("the pieces of {file}: {reason}"));
        Vec::new()
    });
    all.retain(|piece| {
        let text = pattern(file, piece);
        let name = text.get("model").unwrap_or_default();
        let is_there = GamePath::new(name).is_ok_and(|path| game.find(&path).is_some());
        if !is_there {
            warnings.insert(format!(
                "{file} has a piece that is missing: {}",
                piece.model
            ));
        }
        is_there
    });
    all
}

/// The files of all pieces for those that have none of their own.
fn chunks(game: &Game, warnings: &mut BTreeSet<String>) -> BTreeMap<Chunks, Vec<String>> {
    let read = GamePath::new(KINDS).and_then(|path| models::read(game, &path, LARGEST_FILE));
    let document = match read {
        Ok(None) => return BTreeMap::new(),
        Ok(Some(file)) => keyvalues::parse(&file.data),
        Err(reason) => Err(reason),
    };
    let pairs = match document {
        Ok(document) => document.pairs,
        Err(reason) => {
            warnings.insert(format!("{KINDS}: {reason}"));
            return BTreeMap::new();
        }
    };
    let all = pairs.iter().find_map(|pair| match &pair.value {
        Value::Block(own) => find_block(own, "BreakableModels"),
        Value::Text(_) => None,
    });
    let kind = |pair: &Pair| {
        let Value::Block(files) = &pair.value else {
            return None;
        };
        let files = files.iter().map(|file| file.key.clone()).collect();
        Some((Chunks::named(&pair.key)?, files))
    };
    all.unwrap_or_default().iter().filter_map(kind).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_known_by_its_name_in_any_case() {
        let entity = |model: &str| Entity {
            pairs: [("classname", "prop_physics"), ("model", model)]
                .map(|(key, value)| (key.into(), value.into()))
                .into(),
            model: None,
        };
        let crate_file = whole(&entity(r"models\Props\Crate.MDL"));
        assert_eq!(crate_file.as_deref(), Some("models/props/crate.mdl"));
        assert_eq!(whole(&entity("*7")), None);
    }
}
