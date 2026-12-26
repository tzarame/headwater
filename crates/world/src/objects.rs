//! Props and people that the map places and that can move: which file each shows, how it stands,
//! and what signals can make of it later. Which of them are there at a time only the logic of the
//! map knows.
//! Rules: `docs/formats/animation.md`, sections 1, 5 and 6.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use glam::{Affine3A, Mat3, Vec3};
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::scenes::{Action, Scene};
use headwater_formats::{GamePath, printable};

use crate::acting::{Acts, Dial};
use crate::arms::Arsenal;
use crate::occupations::{self, Occupation, Occupations};
use crate::{charging, citizens, enemies, items, placement, sand, vehicles};

// Choices of the engine, not facts about the game. All of them wait for a comparison with it.

/// The activity, in lower case, that people without a pose of their own show: they stand calmly.
/// Their first sequence often stretches the arms.
pub(crate) const CALM: &[u8] = b"act_idle";

/// The activity of the walk that people show on their way to a place where a script wants them. In
/// [`Object::movements`] the walk has this name.
pub const WALK: &str = "act_walk";
/// The same for those who are in a hurry.
pub const RUN: &str = "act_run";
/// How Dog takes a thing, holds it, throws it and catches it (`docs/behaviour/way-eli-town.md`, 3).
pub const FETCH: &str = "fetch";
pub const HOLDING: &str = "idle_holding";
pub const THROW: &str = "throw";
pub const CATCH: &str = "catch";
/// What guards show who warn the player (`docs/behaviour/acting.md`, 7.4).
pub const SHOVE: &str = "pushplayer";
/// The weapon of cops who strike, and how they do it (7.5).
pub const BATON: &str = "weapon_stunstick";
pub const SWING: &str = "act_melee_attack_swing";
/// What somebody gets who opens a package (7.7).
pub const PACKAGE: &str = "weapon_citizenpackage";
/// Things that change how somebody walks and stands with them, and how that is.
pub const LOADS: [(&str, &str, &str); 2] = [
    (
        "weapon_citizensuitcase",
        "act_walk_suitcase",
        "act_idle_suitcase",
    ),
    (PACKAGE, "act_walk_package", "act_idle_package"),
];
/// Keys of a queue that name its places, the front first (7.3).
pub const QUEUE_PLACES: [&str; 14] = [
    "node01", "node02", "node03", "node04", "node05", "node06", "node07", "node08", "node09",
    "node10", "node11", "node12", "node13", "node14",
];

/// How people stand who hold a weapon, if they can: otherwise it would point out of a hand that
/// hangs down.
const ARMED: &[(&str, &str)] = &[
    ("weapon_smg1", "act_idle_smg1"),
    ("weapon_ar2", "act_idle_smg1"),
    ("weapon_annabelle", "act_idle_smg1"),
    ("weapon_shotgun", "act_idle_smg1"),
    ("weapon_pistol", "act_idle_pistol"),
    ("weapon_alyxgun", "act_idle_pistol"),
    ("weapon_rpg", "act_idle_rpg"),
];

/// A scanner on maps where it has one.
const SHIELD: &[u8] = b"models/shield_scanner.mdl";

/// Kinds of people for which maps name no model, and what they look like. The files are chosen by
/// their names.
const LOOKS: &[(&str, &str)] = &[
    ("combine_mine", "models/props_combine/combine_mine01.mdl"),
    (
        "env_headcrabcanister",
        "models/props_combine/headcrabcannister01b.mdl",
    ),
    ("npc_alyx", "models/alyx.mdl"),
    ("npc_antlion", "models/antlion.mdl"),
    ("npc_antlionguard", "models/antlion_guard.mdl"),
    ("npc_barnacle", "models/barnacle.mdl"),
    ("npc_barney", "models/barney.mdl"),
    (
        "npc_combine_camera",
        "models/combine_camera/combine_camera.mdl",
    ),
    ("npc_combinedropship", "models/combine_dropship.mdl"),
    ("npc_combinegunship", "models/gunship.mdl"),
    ("npc_crow", "models/crow.mdl"),
    ("npc_cscanner", "models/combine_scanner.mdl"),
    ("npc_dog", "models/dog.mdl"),
    ("npc_fastzombie", "models/zombie/fast.mdl"),
    ("npc_gman", "models/gman.mdl"),
    ("npc_headcrab", "models/headcrabclassic.mdl"),
    ("npc_headcrab_black", "models/headcrabblack.mdl"),
    ("npc_headcrab_fast", "models/headcrab.mdl"),
    ("npc_headcrab_poison", "models/headcrabblack.mdl"),
    ("npc_helicopter", "models/combine_helicopter.mdl"),
    ("npc_ichthyosaur", "models/ichthyosaur.mdl"),
    ("npc_manhack", "models/manhack.mdl"),
    ("npc_metropolice", "models/police.mdl"),
    ("npc_monk", "models/monk.mdl"),
    ("npc_mossman", "models/mossman.mdl"),
    ("npc_pigeon", "models/pigeon.mdl"),
    ("npc_poisonzombie", "models/zombie/poison.mdl"),
    ("npc_rollermine", "models/roller.mdl"),
    ("npc_seagull", "models/seagull.mdl"),
    ("npc_stalker", "models/stalker.mdl"),
    ("npc_strider", "models/combine_strider.mdl"),
    (
        "npc_turret_ceiling",
        "models/combine_turrets/ceiling_turret.mdl",
    ),
    (
        "npc_turret_floor",
        "models/combine_turrets/floor_turret.mdl",
    ),
    (
        "npc_turret_ground",
        "models/combine_turrets/ground_turret.mdl",
    ),
    ("npc_zombie", "models/zombie/classic.mdl"),
    ("npc_zombie_torso", "models/zombie/classic_torso.mdl"),
];

/// Not people, whatever their class starts with: nothing is missing if they are not seen.
const UNSEEN: &[&[u8]] = &[
    b"npc_antlion_template_maker",
    b"npc_apcdriver",
    b"npc_bullseye",
    b"npc_enemyfinder",
    b"npc_heli_avoidbox",
    b"npc_heli_avoidsphere",
    b"npc_heli_nobomb",
    b"npc_helicoptersensor",
    b"npc_launcher",
    b"npc_maker",
    b"npc_template_maker",
    b"npc_vehicledriver",
];

/// People whose place in the map is meant exactly. Maps hold all others up to 64 units above the
/// floor, so the engine puts them down.
const HANG: &[&[u8]] = &[
    b"npc_barnacle",
    b"npc_combine_camera",
    b"npc_combinedropship",
    b"npc_combinegunship",
    b"npc_cscanner",
    b"npc_furniture",
    b"npc_helicopter",
    b"npc_ichthyosaur",
    b"npc_manhack",
    b"npc_strider",
    b"npc_turret_ceiling",
    b"npc_turret_ground",
];

/// How far the floor may lie below those who are put down, and above them.
pub const FALL: f32 = 128.0;
pub const RISE: f32 = 8.0;

/// Classes that start like this have a model that is an effect and not a thing.
const EFFECTS: &[u8] = b"env_";

/// Entities whose name stands in a key that starts like this are made later by a `point_template`.
const PATTERN_KEYS: &[u8] = b"template0";
const MORE_PATTERN_KEYS: &[u8] = b"template1";

/// Tells people where to go and what to do there.
const SCRIPT: &[u8] = b"scripted_sequence";

/// Without the key `solid` an object is as solid as the bodies of its model.
pub(crate) const SOLID_BODIES: u8 = 6;

/// Classes that show people, in lower case. All of them stand calmly, others show their first
/// sequence.
pub fn is_person(class: &[u8]) -> bool {
    let others: [&[u8]; 3] = [b"generic_actor", b"cycler_actor", b"monster_generic"];
    (class.starts_with(b"npc_") || others.contains(&class)) && !UNSEEN.contains(&class)
}

/// Which sequence a model shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Choice {
    /// The first one, at rest.
    First,
    /// The first of these activities that the model has, at rest.
    Calm(Vec<&'static [u8]>),
    /// See [`WALK`]. It plays.
    Walk,
    /// The map names it, in lower case, or gives its number. It plays.
    Named(Vec<u8>),
}

/// Bodies that the map itself puts there.
pub const LIES: &[u8] = b"prop_ragdoll";

/// How a model has to look, apart from its skin. What is alike is loaded once.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Shown {
    /// File name in lower case.
    pub file: Vec<u8>,
    pub body: usize,
    pub choice: Choice,
    /// `angleOverride`, raw: turns of single solids.
    pub turns: Vec<u8>,
    /// It can act, so even who stands calmly moves a little.
    pub acts: bool,
    /// It has fallen, and its parts move one by one.
    pub is_limp: bool,
}

impl Shown {
    /// What the map only names, by the file name in lower case.
    pub fn of(file: Vec<u8>) -> Self {
        Self {
            file,
            body: 0,
            choice: Choice::First,
            turns: Vec::new(),
            acts: false,
            is_limp: false,
        }
    }

    pub fn plain(name: &GamePath) -> Self {
        Self::of(name.lowercase().to_owned())
    }
}

/// An entity that shows a model whenever it is there.
#[derive(Clone)]
pub struct Object {
    /// Number of the entity in the map.
    pub entity: usize,
    /// Number in [`Models::models`](crate::models::Models::models).
    pub model: usize,
    /// The same for each movement that signals and scripts can ask for, by its name in lower case.
    pub movements: Vec<(Vec<u8>, usize)>,
    /// For people in place of `movements`, if their model lets them act.
    pub(crate) acts: Option<Rc<Acts>>,
    /// What [`Placed::dials`](crate::figures::Placed::dials) turns.
    pub(crate) dials: Rc<Vec<Dial>>,
    /// As in the map: there may be no such skin.
    pub skin: i32,
    /// Those that signals can ask for.
    pub skins: Vec<i32>,
    pub turn: Mat3,
    pub origin: Vec3,
    /// As `Solid` of props that never move. That the numbers mean the same is a HYPOTHESIS.
    pub solid: u8,
    /// The floor below has to be looked for, see [`FALL`].
    pub stands: bool,
    /// What somebody has or can get into the hand: the class in lower case, and how it is held.
    pub held: Vec<(String, Held)>,
}

/// A weapon in the hand of someone. `docs/formats/animation.md`, 7.1.
#[derive(Clone, Debug)]
pub struct Held {
    /// Number in [`Models::models`](crate::models::Models::models).
    pub model: usize,
    /// The bone of the holder that the weapon has too.
    pub bone: usize,
    /// From the space of this bone to that of the model of the weapon.
    pub grip: Affine3A,
}

/// What became of the objects of one class.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub shown: usize,
    /// Switched off when the map starts, or never seen.
    pub hidden: usize,
    /// Patterns for what the map makes later.
    pub later: usize,
    /// The engine does not know their model.
    pub skipped: usize,
}

/// The objects of a map whose models are not loaded yet.
#[derive(Default)]
pub(crate) struct Found {
    pub objects: Vec<(GamePath, Shown, Object, Vec<Wish>)>,
    pub counts: BTreeMap<String, Counts>,
    pub warnings: Vec<String>,
}

pub(crate) fn find(
    map: &Map,
    scenes: &HashMap<usize, Rc<Scene>>,
    arsenal: &Arsenal,
    occupations: &Occupations,
    has: impl Fn(&str) -> bool,
) -> Found {
    let mut result = Found::default();
    let names_in = |is_wanted: fn(&[u8]) -> bool| -> HashSet<Vec<u8>> {
        let pairs = map.entities.iter().flat_map(|entity| &entity.pairs);
        let pairs = pairs.filter(|(key, _)| is_wanted(&key.to_ascii_lowercase()));
        pairs.map(|(_, name)| name.to_ascii_lowercase()).collect()
    };
    let later = names_in(|key| key.starts_with(PATTERN_KEYS) || key.starts_with(MORE_PATTERN_KEYS));
    let mut wishes = wishes(map, occupations);
    wishes.extend(roles(map, scenes));
    wishes.extend(busy(map, occupations));

    for (place, entity) in map.entities.iter().enumerate() {
        let class = entity.class().to_ascii_lowercase();
        let of_citizen = citizens::look(&map.name, place, entity, &has);
        let model = of_citizen.as_deref().map(str::as_bytes);
        let model = model
            .or(entity.get("model"))
            .filter(|model| !model.is_empty());
        let is_file = model.is_some_and(|m| m.to_ascii_lowercase().ends_with(b".mdl"));
        let is_named = is_file && !class.starts_with(EFFECTS);
        let of_item = item_look(entity, &class, arsenal).filter(|_| model.is_none());
        let is_mine = [enemies::HOPPER, enemies::CANISTER]
            .map(str::as_bytes)
            .contains(&&class[..]);
        let is_known =
            of_item.is_some() || is_person(&class) || is_mine || class.starts_with(b"prop_");
        let lacks_name = model.is_none() && is_known;
        if !is_named && !(lacks_name && !UNSEEN.contains(&&class[..])) {
            continue;
        }
        let shown_class = printable(&class);
        let counts = result.counts.entry(shown_class.clone()).or_default();
        let name = entity.get("targetname").unwrap_or_default();
        let name = name.to_ascii_lowercase();
        if is_unseen(entity) {
            counts.hidden += 1;
            continue;
        }
        let known = LOOKS.iter().find(|(kind, _)| kind.as_bytes() == class);
        let file = model.or(known.map(|(_, file)| file.as_bytes()));
        let file = file.or(of_item.map(str::as_bytes));
        let is_shielded = class == b"npc_cscanner" && enemies::has_shields(&map.name);
        let file = file.map(|file| if is_shielded { SHIELD } else { file });
        let file = file.ok_or_else(|| "the map names no model for it".to_owned());
        let file = match file.and_then(GamePath::new) {
            Ok(file) => file,
            Err(reason) => {
                counts.skipped += 1;
                if counts.skipped == 1 {
                    let warning = format!("{shown_class} is not shown: {reason}");
                    result.warnings.push(warning);
                }
                continue;
            }
        };
        let is_later = later.contains(&name) && !name.is_empty();
        *if is_later || enemies::is_sample(entity) || items::is_pattern(entity) {
            &mut counts.later
        } else if is_switched_off(entity) {
            &mut counts.hidden
        } else {
            &mut counts.shown
        } += 1;
        let own_body = vehicles::body(&class).unwrap_or(enemies::body(entity, &class));
        let shown = Shown {
            file: file.lowercase().to_owned(),
            body: number(entity, body_key(&class)).unwrap_or(own_body),
            choice: choice(entity, &class),
            turns: entity.get("angleOverride").unwrap_or_default().to_owned(),
            acts: false,
            is_limp: class == LIES,
        };
        let (turn, origin) = placement::of_entity(entity);
        let object = Object {
            entity: place,
            model: usize::MAX,
            movements: Vec::new(),
            acts: None,
            dials: Rc::default(),
            skins: Vec::new(),
            skin: number(entity, "skin").unwrap_or(enemies::skin(entity)),
            turn,
            origin,
            solid: number(entity, "solid").unwrap_or(SOLID_BODIES),
            stands: class.starts_with(b"npc_") && !HANG.contains(&&class[..]),
            held: Vec::new(),
        };
        let is_wanted = |target: &[u8]| is_target(target, &name) || target == class;
        let wanted = wishes.iter().filter(|(target, _)| is_wanted(target));
        let charges = charging::MOVEMENTS.iter();
        let charges = charges.filter(|_| charging::can_be_asked(entity));
        let own = items::movements(&class).iter().chain(charges);
        let own = own.map(|name| Wish::Movement(name.as_bytes().to_owned()));
        let weapon = weapon(entity).map(Wish::Hold);
        let wanted = wanted.map(|(_, wish)| wish.clone());
        let wanted = wanted.chain(own).chain(enemies::wishes(entity));
        let wanted = wanted.chain(vehicles::wishes(&class));
        let wanted = wanted.chain(sand::wishes(&class));
        let wanted = wanted.chain(weapon).collect();
        result.objects.push((file, shown, object, wanted));
    }
    result
}

/// The file of a thing for the player, `None` for all others.
fn item_look<'a>(entity: &Entity, class: &[u8], arsenal: &'a Arsenal) -> Option<&'a str> {
    let class = std::str::from_utf8(class).ok()?;
    // Nobody throws what the game does not have.
    match class {
        items::GRENADE => _ = arsenal.weapon("weapon_frag")?,
        items::SHELL => _ = arsenal.weapon("weapon_smg1")?,
        items::BALL => _ = arsenal.weapon("weapon_ar2")?,
        items::BOLT => _ = arsenal.weapon("weapon_crossbow")?,
        items::ROCKET => _ = arsenal.weapon("weapon_rpg")?,
        items::BAIT => _ = arsenal.weapon("weapon_bugbait")?,
        _ => {}
    }
    let of_weapon = || {
        let file = &arsenal.weapon(class)?.script.world_model;
        (!file.is_empty()).then_some(file.as_str())
    };
    items::look(class, entity).or_else(of_weapon)
}

/// Whether nobody ever sees a thing, whatever happens in the map.
pub fn is_unseen(entity: &Entity) -> bool {
    entity.numbers("rendermode") == Some([10.0])
}

/// Whether a thing is not there until a signal switches it on.
pub fn is_switched_off(entity: &Entity) -> bool {
    entity.numbers("StartDisabled") == Some([1.0])
}

/// What a signal can ask of the look of a thing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Wish {
    Skin(i32),
    /// In lower case.
    Movement(Vec<u8>),
    /// See [`WALK`].
    Walk,
    /// Somebody plays in a scene and needs this for it: a way to walk, a sequence or a gesture.
    Act(String),
    /// Another choice of the parts of the model, under this name.
    Body(String, usize),
    /// The class of a weapon, in lower case.
    Hold(Vec<u8>),
}

/// All that somebody needs who gets something into the hand.
fn hold(class: &[u8]) -> impl Iterator<Item = Wish> + use<> {
    let load = LOADS.iter().find(|(own, ..)| own.as_bytes() == class);
    let movements = load.into_iter().flat_map(|(_, walk, idle)| [walk, idle]);
    let movements = movements.map(|name| Wish::Movement(name.as_bytes().to_owned()));
    movements.chain([Wish::Hold(class.to_owned())])
}

/// All that connections and scripts of the map ask for, so that it is loaded with the map: the name
/// of the receiver in lower case, and what it shall show.
fn wishes(map: &Map, occupations: &Occupations) -> Vec<(Vec<u8>, Wish)> {
    let pairs = map.entities.iter().flat_map(|entity| &entity.pairs);
    let connections = pairs.filter_map(|(_, value)| {
        let fields: Vec<_> = value.split(|byte| *byte == b',').collect();
        let [target, input, parameter, _, _] = fields[..] else {
            return None;
        };
        let parameter = parameter.trim_ascii();
        let wishes = match &input.to_ascii_lowercase()[..] {
            b"skin" => vec![Wish::Skin(
                std::str::from_utf8(parameter).ok()?.parse().ok()?,
            )],
            b"setbodygroup" => {
                let number = std::str::from_utf8(parameter).ok()?;
                vec![Wish::Body(group_name(number)?, number.trim().parse().ok()?)]
            }
            b"setanimation" | b"setdefaultanimation" if !parameter.is_empty() => {
                vec![Wish::Movement(parameter.to_ascii_lowercase())]
            }
            b"giveweapon" => hold(&parameter.to_ascii_lowercase()).collect(),
            input if charging::is_charge(input) => {
                let all = charging::MOVEMENTS;
                all.map(|name| Wish::Movement(name.into())).into()
            }
            b"setpolicegoal" => vec![Wish::Walk, Wish::Movement(SHOVE.as_bytes().to_owned())],
            _ => return None,
        };
        let who = target.to_ascii_lowercase();
        Some(wishes.into_iter().map(move |wish| (who.clone(), wish)))
    });
    let is_script = |entity: &&Entity| entity.class().eq_ignore_ascii_case(SCRIPT);
    let scripts = map.entities.iter().filter(is_script).flat_map(|script| {
        let name = |key: &str| script.get(key).unwrap_or_default().to_ascii_lowercase();
        let who = name("m_iszEntity");
        let movements = ["m_iszPlay", "m_iszPostIdle", "m_iszIdle", "m_iszCustomMove"];
        let runs = script.get("m_fMoveTo") == Some(b"2");
        let runs = runs.then(|| RUN.as_bytes().to_owned());
        let movements = movements.map(name).into_iter().chain(runs);
        let movements = movements.filter(|name| !name.is_empty());
        let wishes = movements.map(Wish::Movement).chain([Wish::Walk]);
        wishes.map(move |wish| (who.clone(), wish))
    });
    let others = map.entities.iter().flat_map(|entity| {
        let name = |key: &str| entity.get(key).unwrap_or_default().to_ascii_lowercase();
        let run = || Wish::Movement(RUN.as_bytes().to_owned());
        match (
            &entity.class().to_ascii_lowercase()[..],
            entity.get("schedule"),
        ) {
            (b"aiscripted_schedule", Some(b"1" | b"4")) => vec![(name("m_iszEntity"), Wish::Walk)],
            (b"aiscripted_schedule", Some(b"2" | b"5")) => vec![(name("m_iszEntity"), run())],
            (b"ai_goal_lead" | b"ai_goal_lead_weapon" | b"ai_goal_follow", _) => {
                vec![(name("actor"), Wish::Walk), (name("actor"), run())]
            }
            // Whoever hates the player runs there and strikes (7.5).
            (b"ai_relationship", _) if entity.get("disposition") == Some(b"1") => {
                let swing = Wish::Movement(SWING.as_bytes().to_owned());
                [run(), swing].map(|wish| (name("subject"), wish)).into()
            }
            (b"ai_goal_actbusy_queue", _) => {
                let places = QUEUE_PLACES.map(name);
                let hints = map.entities.iter().filter(|hint| {
                    let name = hint.get("targetname").unwrap_or_default();
                    !name.is_empty() && places.contains(&name.to_ascii_lowercase())
                });
                let how = hints.filter_map(|hint| hint.get("hintactivity"));
                let wishes = how.flat_map(|how| {
                    let how = String::from_utf8_lossy(how);
                    let (what, _) = occupations::find(occupations, &how);
                    // Whoever does something at the end of a queue gets something there.
                    let gets = what.leave.iter().flat_map(|_| hold(PACKAGE.as_bytes()));
                    let gets = gets.collect::<Vec<_>>();
                    movements_of(what).chain(gets)
                });
                let wishes = wishes.chain([Wish::Walk]);
                wishes.map(|wish| (name("actor"), wish)).collect()
            }
            _ => Vec::new(),
        }
    });
    let mut wishes = Vec::new();
    for connection in connections.flatten().chain(scripts).chain(others) {
        if !wishes.contains(&connection) {
            wishes.push(connection);
        }
    }
    wishes
}

const BUSY: &[u8] = b"ai_goal_actbusy";

/// Whether people of a map are busy somewhere, also in a queue.
pub(crate) fn has_busy_people(map: &Map) -> bool {
    let mut classes = map.entities.iter().map(Entity::class);
    classes.any(|class| class.to_ascii_lowercase().starts_with(BUSY))
}

fn movements_of(what: Occupation) -> impl Iterator<Item = Wish> {
    let all = [what.enter, what.stay, what.leave].into_iter().flatten();
    all.map(|name| Wish::Movement(name.into_bytes()))
}

/// What people need to be busy in the places that signals name, or that they can choose
/// (`docs/behaviour/acting.md`, 7.2).
fn busy(map: &Map, occupations: &Occupations) -> HashSet<(Vec<u8>, Wish)> {
    if !has_busy_people(map) {
        return HashSet::new();
    }
    let name = |entity: &Entity, key: &str| {
        let name = entity.get(key).unwrap_or_default();
        String::from_utf8_lossy(name).to_ascii_lowercase()
    };
    let movements = |hint: &Entity| {
        let (what, _) = occupations::find(occupations, &name(hint, "hintactivity"));
        movements_of(what)
    };
    let places = map.entities.iter();
    let places = places.filter(|hint| name(hint, "hinttype") == "12");
    let values = || map.entities.iter().flat_map(|entity| &entity.pairs);
    let signals = values().filter_map(|(_, value)| {
        let text = String::from_utf8_lossy(value).to_ascii_lowercase();
        let (target, rest) = text.split_once(',')?;
        rest.starts_with("enablehint,").then(|| target.to_owned())
    });
    let opened: HashSet<_> = signals.collect();
    let is_free = |hint: &&Entity| {
        name(hint, "StartHintDisabled") != "1" || opened.contains(&name(hint, "targetname"))
    };
    let free = places.clone().filter(is_free).flat_map(movements);
    let free: Vec<_> = free.chain([Wish::Walk]).collect();

    let mut wishes = HashSet::new();
    let goals = map.entities.iter();
    for goal in goals.filter(|goal| goal.class().eq_ignore_ascii_case(BUSY)) {
        let who = name(goal, "actor").into_bytes();
        wishes.extend(free.iter().map(|wish| (who.clone(), wish.clone())));
    }
    for (_, value) in values() {
        let text = String::from_utf8_lossy(value).to_ascii_lowercase();
        let mut fields = text.split(',').skip(1);
        if fields.next() != Some("forcenpctoactbusy") {
            continue;
        }
        let mut words = fields.next().unwrap_or_default().split_whitespace();
        let who = words.next().unwrap_or_default();
        let mut add = |wish| wishes.insert((who.as_bytes().to_owned(), wish));
        add(Wish::Walk);
        for word in words {
            if let Some(how) = word.strip_prefix('$') {
                add(Wish::Movement(how.as_bytes().to_owned()));
            }
            let named = places
                .clone()
                .filter(|hint| name(hint, "targetname") == word);
            named.flat_map(movements).for_each(|wish| _ = add(wish));
        }
    }
    wishes
}

/// The way to walk of a scene that names none (`docs/behaviour/acting.md`, 2.2).
pub const USUAL_WALK: &str = "walk";

/// What the scenes of a map ask of the people in them.
fn roles(map: &Map, scenes: &HashMap<usize, Rc<Scene>>) -> HashSet<(Vec<u8>, Wish)> {
    let mut roles = HashSet::new();
    for (number, scene) in scenes {
        let keys = &map.entities[*number];
        for event in &scene.events {
            let Some(actor) = event.actor.map(|actor| &scene.actors[actor][..]) else {
                continue;
            };
            // `!target1` stands for what that key of the scene names.
            let who = match actor.strip_prefix('!') {
                Some(key) => keys.get(key).unwrap_or_default().to_ascii_lowercase(),
                None => actor.as_bytes().to_owned(),
            };
            let name = match &event.action {
                Action::Walk { how, .. } if how.is_empty() => USUAL_WALK,
                Action::Walk { how: name, .. }
                | Action::Sequence(name)
                | Action::Gesture { name, .. } => name,
                _ => continue,
            };
            if !name.is_empty() {
                roles.insert((who, Wish::Act(name.to_owned())));
            }
        }
    }
    roles
}

/// What `SetBodyGroup` with this number is called among the movements of a thing.
pub fn group_name(number: &str) -> Option<String> {
    let number: usize = number.trim().parse().ok()?;
    Some(format!("{GROUP}{number}"))
}

const GROUP: &str = "bodygroup ";

/// Whether a movement is only that.
pub fn is_group(movement: &str) -> bool {
    movement.starts_with(GROUP)
}

/// Whether a signal to this target can reach an entity: it has the name, or it is of this class.
pub(crate) fn is_meant(target: &[u8], entity: &Entity) -> bool {
    let target = target.to_ascii_lowercase();
    let name = entity.get("targetname").unwrap_or_default();
    is_target(&target, &name.to_ascii_lowercase()) || entity.class().eq_ignore_ascii_case(&target)
}

/// `docs/behaviour/map-logic.md`, 2.2. Both in lower case.
fn is_target(target: &[u8], name: &[u8]) -> bool {
    match target.strip_suffix(b"*") {
        Some(start) => !name.is_empty() && name.starts_with(start),
        None => !name.is_empty() && name == target,
    }
}

/// The key with the number that chooses the parts of a model. A HYPOTHESIS for doors.
fn body_key(class: &[u8]) -> &'static str {
    match class {
        b"prop_door_rotating" => "hardware",
        class if class.starts_with(b"prop_") => "SetBodyGroup",
        _ => "body",
    }
}

fn choice(entity: &Entity, class: &[u8]) -> Choice {
    let named = ["DefaultAnim", "sequence"].into_iter();
    let named = named
        .filter_map(|key| entity.get(key))
        .find(|name| !name.is_empty());
    match named {
        Some(name) => Choice::Named(name.to_ascii_lowercase()),
        // It stands upright there: calmly it would crouch without the parameter for its height.
        None if class == b"npc_strider" => Choice::First,
        None if is_person(class) => {
            let weapon = weapon(entity).unwrap_or_default();
            let armed = ARMED.iter().find(|(name, _)| name.as_bytes() == weapon);
            let armed = armed.map(|(_, activity)| activity.as_bytes());
            Choice::Calm(armed.into_iter().chain([CALM]).collect())
        }
        None => Choice::First,
    }
}

/// The class of the weapon that someone holds, in lower case.
fn weapon(entity: &Entity) -> Option<Vec<u8>> {
    let name = entity.get("additionalequipment")?.to_ascii_lowercase();
    (!name.is_empty() && name != b"0").then_some(name)
}

fn number<T: std::str::FromStr>(entity: &Entity, key: &str) -> Option<T> {
    std::str::from_utf8(entity.get(key)?)
        .ok()?
        .trim()
        .parse()
        .ok()
}
