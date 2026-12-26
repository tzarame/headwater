//! What the logic of a map has to know from other files: how long scenes and movements take.
//! `docs/behaviour/map-logic.md`, sections 5.3 and 6; `docs/formats/animation.md`, 4.5.

use headwater_files::Game;
use headwater_formats::bsp::Entity;
use headwater_test_game::rig::{
    FALL_SECONDS, FALL_SPEED, PUPPET, PUPPET_MOVES, TORSO, WAVE_SECONDS, puppet_moves,
};
use headwater_test_game::scenes::{SCENES, scene, scenes_image};
use headwater_test_game::{GAME, MAP, TempDir, map, temporary, write_file};
use headwater_world::charging::{CHARGES, ENDS, PALMS, STARTS, beam, chest, glow};
use headwater_world::effects::starts_on;
use headwater_world::items::add_patterns;
use headwater_world::models::Models;
use headwater_world::objects::{LOADS, RUN, SWING, WALK};
use headwater_world::occupations::find;
use headwater_world::talk::{add_scenes, is_answer};
use headwater_world::timing::{Pace, Timing};

const ENTITIES: &str = r#"{
"classname" "logic_choreographed_scene"
"SceneFile" "scenes/Yard/door.vcd"
}
{
"classname" "Logic_Choreographed_Scene"
"SceneFile" "scenes/none.vcd"
}
{
"classname" "npc_citizen"
"targetname" "Ann"
"model" "PUPPET"
}
{
"classname" "npc_barney"
"model" "PUPPET"
}
{
"classname" "npc_citizen"
"targetname" "idle"
"model" "PUPPET"
}
{
"classname" "scripted_sequence"
"m_iszEntity" "ann"
"m_iszPlay" "Fall"
"m_iszPostIdle" "wave"
}
{
"classname" "scripted_sequence"
"m_iszEntity" "npc_barney"
}
{
"classname" "logic_auto"
"OnMapSpawn" "ann,SetAnimation,rare,0,-1"
}
"#;

/// Three people of whom the map wants something without any script.
const BUSY: &str = r#"{
"classname" "npc_citizen"
"targetname" "line_1"
"model" "PUPPET"
}
{
"classname" "npc_metropolice"
"targetname" "guard"
"model" "PUPPET"
}
{
"classname" "npc_barney"
"model" "PUPPET"
}
{
"classname" "ai_goal_actbusy_queue"
"actor" "Line*"
"node02" "Place"
}
{
"classname" "info_node_hint"
"targetname" "place"
"hintactivity" "Wave"
}
{
"classname" "info_node_hint"
"targetname" "other"
"hintactivity" "Fall"
}
{
"classname" "aiscripted_schedule"
"m_iszEntity" "npc_barney"
"schedule" "4"
}
{
"classname" "logic_auto"
"OnMapSpawn" "guard,SetPoliceGoal,post,0,-1"
}
"#;

/// The timing of the test map with these things, and the number of the first of them.
fn load(dir: &TempDir) -> (Timing, usize) {
    load_with(dir, ENTITIES)
}

/// Writes the test map with these things, and opens the game.
fn open_with(dir: &TempDir, entities: &str) -> Game {
    let mut file = map();
    file.lumps[0].pop();
    let entities = entities.replace("PUPPET", PUPPET);
    file.lumps[0].extend(entities.bytes().chain([0]));
    let path = format!("{GAME}/maps/{MAP}.bsp");
    write_file(&dir.path().join(path), file.encode());
    Game::open(dir.path(), GAME).unwrap()
}

fn load_with(dir: &TempDir, entities: &str) -> (Timing, usize) {
    let mut game = open_with(dir, entities);
    let map = game.open_map(MAP.as_ref()).unwrap();
    assert_eq!(map.name, MAP);
    let models = Models::load(&game, &map);
    let timing = Timing::load(&game, &map, &models);
    (timing, map.entities.len() - 8)
}

fn write_scenes(dir: &TempDir, data: Vec<u8>) {
    write_file(&dir.path().join(GAME).join(SCENES), data);
}

/// `docs/behaviour/talk.md`: every answer that somebody in the map can give has a scene of its own there, for
/// the voices that are there, and nothing else has.
#[test]
fn a_map_gets_the_scenes_of_the_answers_that_can_come() {
    const RULES: &str = r#"
        criterion Use concept TLK_USE required
        criterion Citizen classname npc_citizen required
        criterion Bench on_bench 1 required
        criterion Bus on_bus 1 required
        criterion NoOther name nobody required
        #include "talker/more.txt"
        response Both { scene "scenes/$gender01/both.vcd" }
        rule Both {
            criteria Use Citizen Bench
            response Both More
        }
        rule Never {
            criteria Use Citizen Bus
            response Never
        }
        rule Named {
            criteria Use NoOther
            response Never
        }
        rule Vort {
            criteria Use
            classname npc_vortigaunt required
            response Never
        }
        rule Hello {
            criteria Citizen
            concept TLK_HELLO required
            response Never
        }
        response Never { scene "scenes/never.vcd" }
    "#;
    const MORE: &str = "response More { scene \"scenes/more.vcd\" }";
    let entities = "{\n\"classname\" \"npc_citizen\"\n\"model\" \"models/female_01.mdl\"\n}\n\
                    {\n\"classname\" \"trigger_once\"\n\"OnTrigger\" \"ann,AddContext,On_Bench:1,0,-1\"\n}\n";
    let dir = temporary();
    let talker = dir.path().join(GAME).join("scripts/talker");
    let scenes = || {
        let mut game = open_with(&dir, entities);
        let mut map = game.open_map(MAP.as_ref()).unwrap();
        add_scenes(&game, &mut map);
        let own = map.entities.iter().filter(|own| is_answer(own));
        let own =
            own.map(|own| String::from_utf8_lossy(own.get("SceneFile").unwrap()).into_owned());
        own.collect::<Vec<_>>()
    };
    // Without the file nobody has anything to say.
    assert_eq!(scenes(), [""; 0]);
    write_file(&talker.join("response_rules.txt"), RULES);
    write_file(&talker.join("more.txt"), MORE);
    assert_eq!(scenes(), ["scenes/female01/both.vcd", "scenes/more.vcd"]);
    // Reminders have their own files, and two rules can have the same name.
    let nags = "criterion In concept GetIn required\ncriterion Out concept GetOut required\n\
                response In { scene \"scenes/in.vcd\" }\nresponse Out { scene \"scenes/out.vcd\" }\n\
                rule Nag {\ncriteria In\nresponse In\n}\nrule Nag {\ncriteria Out\nresponse Out\n}\n";
    write_file(&talker.join("nags.txt"), nags);
    let speaker = "{\n\"classname\" \"env_speaker\"\n\"concept\" \"GETIN\"\n\
                   \"rulescript\" \"scripts/talker/nags.txt\"\n}\n";
    let mut game = open_with(&dir, speaker);
    let mut map = game.open_map(MAP.as_ref()).unwrap();
    add_scenes(&game, &mut map);
    let own = map.entities.iter().filter(|own| is_answer(own));
    let own: Vec<_> = own.map(|own| own.get("SceneFile").unwrap()).collect();
    assert_eq!(own, [b"scenes/in.vcd"]);
    let timing = Timing::load(&game, &map, &Models::load(&game, &map));
    let rules: Vec<_> = timing
        .speakers
        .values()
        .map(|own| own.rules.len())
        .collect();
    assert_eq!(rules, [2]);
}

#[test]
fn scenes_of_the_map_are_found_in_the_file_of_the_game() {
    let dir = temporary();
    let door = scene("scenes\\yard\\door.vcd", 2500, &[(0.5, 3)], None);
    write_scenes(&dir, scenes_image(&[door]));
    let (timing, first) = load(&dir);
    let scene = &timing.scenes[&first];
    let signals: Vec<_> = scene.signals().collect();
    assert_eq!((scene.length, &signals[..]), (2.5, &[(0.5, 3)][..]));
    assert_eq!(timing.scenes.len(), 1);
    let [warning] = &timing.warnings[..] else {
        panic!("{:?}", timing.warnings);
    };
    assert!(warning.contains("scenes/none.vcd") && warning.contains("not found"));

    // Without a usable file there is one warning for all.
    write_scenes(&dir, b"VSIF".to_vec());
    let (timing, _) = load(&dir);
    assert_eq!((timing.scenes.len(), timing.warnings.len()), (0, 1));
    std::fs::remove_file(dir.path().join(GAME).join(SCENES)).unwrap();
    let (timing, _) = load(&dir);
    assert!(
        timing.warnings[0].contains("not found"),
        "{:?}",
        timing.warnings
    );
}

#[test]
fn people_whom_a_script_wants_can_walk_and_perform() {
    let dir = temporary();
    let mut moves = puppet_moves();
    let rig = moves.rig.as_mut().unwrap();
    // The walk straight ahead: 60 units in a circle of half a second.
    let walk = &mut rig.animations[4];
    (walk.rate, walk.frames) = (20.0, 11);
    walk.way = vec![[30.0, 0.0, 0.0], [60.0, 0.0, 0.0]];
    rig.sequences[4].flags = 0x1;
    write_file(&dir.path().join(GAME).join(PUPPET_MOVES), moves.mdl());
    let (timing, first) = load(&dir);
    let ann = &timing.movements[&(first + 2)];
    let is_near = |pace: &Pace, seconds: f64, loops, speed: f64| {
        (pace.seconds - seconds).abs() < 1e-6
            && pace.loops == loops
            && (pace.speed - speed).abs() < 1e-3
    };
    assert!(is_near(&ann["fall"], FALL_SECONDS, false, 0.0), "{ann:?}");
    assert!(is_near(&ann["wave"], WAVE_SECONDS, true, 0.0), "{ann:?}");
    assert!(is_near(&ann[WALK], 0.5, true, 120.0), "{ann:?}");
    assert!(is_near(&ann["rare"], 0.0, false, 0.0), "{ann:?}");
    assert_eq!(ann.len(), 4);
    // When she has fallen, her bodies lie lower. What goes on for ever keeps them.
    let top = |pace: &Pace| {
        let corners = pace
            .bodies
            .iter()
            .flat_map(|bodies| bodies.iter().flatten());
        corners.map(|corner| corner.z).reduce(f64::max)
    };
    let fallen = 20.0 + TORSO[1][2] - FALL_SPEED * FALL_SECONDS;
    assert!(
        (top(&ann["fall"]).unwrap() - fallen).abs() < 1e-3,
        "{ann:?}"
    );
    assert_eq!((top(&ann["wave"]), top(&ann[WALK])), (None, None));
    // A single frame is a pose too.
    assert!((top(&ann["rare"]).unwrap() - 20.0 - TORSO[1][2]).abs() < 1e-3);
    // Scripts can name a class too. Nobody wants anything of the last one.
    let barney = &timing.movements[&(first + 3)];
    assert_eq!(barney.keys().collect::<Vec<_>>(), [WALK]);
    assert!(!timing.movements.contains_key(&(first + 4)));
}

#[test]
fn whoever_queues_guards_or_follows_a_path_can_do_so() {
    let dir = temporary();
    write_file(
        &dir.path().join(GAME).join(PUPPET_MOVES),
        puppet_moves().mdl(),
    );
    let (timing, first) = load_with(&dir, BUSY);
    let can = |person: usize| {
        let mut names: Vec<_> = timing.movements[&(first + person)].keys().collect();
        names.sort_unstable();
        names
    };
    assert_eq!(can(0), [WALK, "wave"]);
    assert_eq!(can(1), [WALK]);
    assert_eq!(can(2), [WALK]);
}

/// `docs/behaviour/acting.md`, 7.10. Nothing in the map names the movements, and nobody has put the
/// lights there.
#[test]
fn whoever_charges_the_suit_has_movements_and_lights() {
    let dir = temporary();
    let mut moves = puppet_moves();
    let sequences = &mut moves.rig.as_mut().unwrap().sequences;
    for (own, name) in sequences.iter_mut().zip([STARTS, CHARGES, ENDS]) {
        (own.activity, own.weight) = (name.to_uppercase(), 1);
    }
    write_file(&dir.path().join(GAME).join(PUPPET_MOVES), moves.mdl());
    let vort = |name: &str| {
        format!(
            "{{\n\"classname\" \"npc_vortigaunt\"\n\"targetname\" \"{name}\"\n\"model\" \"PUPPET\"\n}}\n"
        )
    };
    let signal = "\"classname\" \"logic_auto\"\n\"OnMapSpawn\" \"vort,ChargeTarget,!player,0,-1\"";
    let asked =
        "\"classname\" \"npc_vortigaunt\"\n\"ArmorRechargeEnabled\" \"1\"\n\"model\" \"PUPPET\"";
    let allowed =
        "\"classname\" \"logic_auto\"\n\"OnMapSpawn\" \"later,EnableArmorRecharge,,0,-1\"";
    let more = format!("{}{{\n{asked}\n}}\n{{\n{allowed}\n}}\n", vort("later"));
    let entities = format!("{}{}{{\n{signal}\n}}\n{more}", vort("other"), vort("Vort"));
    let (timing, _) = load_with(&dir, &entities);
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let mut map = game.open_map(MAP.as_ref()).unwrap();
    let first = map.entities.len() - 6;
    assert!(!timing.movements.contains_key(&first));
    // Told to do it, allowed to later, and allowed to from the start.
    let charge = [first + 1, first + 3, first + 4];
    for own in charge {
        let mut names: Vec<_> = timing.movements[&own].keys().collect();
        names.sort_unstable();
        assert_eq!(names, [ENDS, CHARGES, STARTS]);
    }

    add_patterns(&mut map);
    let added = &map.entities[first + 6..];
    let named = |name: &str| {
        let has_it = |entity: &&Entity| entity.get("targetname") == Some(name.as_bytes());
        let found: Vec<_> = added.iter().filter(has_it).collect();
        assert_eq!(found.len(), 1, "{name}");
        found[0]
    };
    let lights = charge.iter().flat_map(|own| PALMS.map(|palm| (*own, palm)));
    for (own, palm) in lights {
        assert_eq!(named(&glow(own, palm)).class(), b"env_sprite");
        let beam = named(&beam(own, palm));
        let ends = [glow(own, palm), chest(own)];
        let own = ["LightningStart", "LightningEnd"].map(|key| beam.get(key).unwrap());
        assert_eq!(own, [ends[0].as_bytes(), ends[1].as_bytes()]);
        assert!(!starts_on(beam) && !starts_on(named(&ends[0])));
    }
    // The others have no names: they are for everybody.
    let named = added.iter().filter(|own| own.get("targetname").is_some());
    assert_eq!(named.count(), 15);
}

/// `docs/behaviour/acting.md`, 7.7: whoever gets a suitcase or a package walks and stands with it.
#[test]
fn whoever_gets_something_into_the_hand_can_carry_it() {
    let dir = temporary();
    let mut moves = puppet_moves();
    let sequences = &mut moves.rig.as_mut().unwrap().sequences;
    let names = LOADS.iter().flat_map(|(_, walk, idle)| [*walk, *idle]);
    for (own, name) in sequences.iter_mut().zip(names) {
        (own.activity, own.weight) = (name.to_uppercase(), 1);
    }
    write_file(&dir.path().join(GAME).join(PUPPET_MOVES), moves.mdl());
    let text = r#""ActBusy.txt" { "desk" { "busy_sequence" "Fall" "exit_sequence" "Fall" } }"#;
    write_file(&dir.path().join(GAME).join("scripts/actbusy.txt"), text);
    let entities = r#"{
"classname" "npc_citizen"
"targetname" "ann"
"model" "PUPPET"
}
{
"classname" "npc_citizen"
"targetname" "line_1"
"model" "PUPPET"
}
{
"classname" "ai_goal_actbusy_queue"
"actor" "line*"
"node01" "place"
}
{
"classname" "info_node_hint"
"targetname" "place"
"hintactivity" "Desk"
}
{
"classname" "logic_auto"
"OnMapSpawn" "ann,GiveWeapon,Weapon_CitizenSuitcase,0,-1"
}
"#;
    let (timing, last) = load_with(&dir, entities);
    // `load_with` counts eight things, and here are five.
    let first = last + 3;
    let can = |person: usize, load: usize| {
        let own = &timing.movements[&(first + person)];
        let (_, walk, idle) = LOADS[load];
        [walk, idle].map(|name| own.contains_key(name))
    };
    assert_eq!([can(0, 0), can(0, 1)], [[true; 2], [false; 2]]);
    assert_eq!([can(1, 0), can(1, 1)], [[false; 2], [true; 2]]);
}

/// `docs/behaviour/acting.md`, 7.2: what one does in a place is in a file of the game.
#[test]
fn people_can_do_what_their_places_ask_of_them() {
    let entities = r#"{
"classname" "npc_citizen"
"targetname" "cit_1"
"model" "PUPPET"
}
{
"classname" "npc_citizen"
"targetname" "ann"
"model" "PUPPET"
}
{
"classname" "npc_metropolice"
"targetname" "cop"
"model" "PUPPET"
}
{
"classname" "ai_goal_actbusy"
"targetname" "goal"
"actor" "cit_*"
}
{
"classname" "info_node_hint"
"hinttype" "12"
"hintactivity" "Bench teleport"
}
{
"classname" "info_node_hint"
"targetname" "Window"
"hinttype" "12"
"hintactivity" "Rare"
"StartHintDisabled" "1"
}
{
"classname" "ai_relationship"
"subject" "cop"
"target" "!player"
"disposition" "1"
}
{
"classname" "logic_auto"
"OnMapSpawn" "goal,ForceNPCToActBusy,ann window $act_walk 0,0,-1"
}
"#;
    let dir = temporary();
    let file = dir.path().join(GAME).join("scripts/actbusy.txt");
    // As in the file of the game, a sequence counts more than an activity.
    let text = r#"// "busy_anim" "Activity"
"ActBusy.txt" {
    "BENCH" {
        "busy_anim" "ACT_NONE" "busy_sequence" "Wave" "entry_anim" "Fall"
        "min_time" "20.0" "max_time" "30.0"
    }
    "odd" { "exit_sequence" "Fall" "min_time" "9" "max_time" "x" }
}"#;
    write_file(&file, text);
    write_file(
        &dir.path().join(GAME).join(PUPPET_MOVES),
        puppet_moves().mdl(),
    );
    let (timing, first) = load_with(&dir, entities);
    let bench = &timing.occupations["bench"];
    let names = [&bench.enter, &bench.stay, &bench.leave].map(|name| name.as_deref());
    assert_eq!(names, [Some("fall"), Some("wave"), None]);
    assert_eq!(bench.seconds, [20.0, 30.0]);
    // A time that is not one has no end.
    assert_eq!(timing.occupations["odd"].seconds, [0.0; 2]);
    let (own, is_at_once) = find(&timing.occupations, "Bench teleport");
    assert!(own == *bench && is_at_once);
    let (own, is_at_once) = find(&timing.occupations, "Rare");
    assert_eq!((own.stay.as_deref(), is_at_once), (Some("rare"), false));

    let can = |person: usize| {
        let mut names: Vec<_> = timing.movements[&(first + person)].keys().collect();
        names.sort_unstable();
        names
    };
    // Those who choose need all places that are open, others only the one that they are sent to.
    assert_eq!(can(0), [WALK, "fall", "wave"]);
    assert_eq!(can(1), [WALK, "rare"]);
    // A place that a signal opens can be chosen as well.
    let signal = "ann window $act_walk 0,0,-1\"\n\"OnNewGame\" \"window,EnableHint,,0,-1";
    let opened = entities.replace("ann window $act_walk 0,0,-1", signal);
    let (later, first) = load_with(&dir, &opened);
    assert!(later.movements[&first].contains_key("rare"));
    // The puppet cannot strike, and runs nowhere.
    let cop = timing.movements.get(&(first + 2));
    let has = |name: &str| cop.is_some_and(|movements| movements.contains_key(name));
    assert!(!has(SWING) && !has(RUN));

    // Without the file, or with a damaged one, the names have to do.
    for text in [None, Some("\"ActBusy.txt\" { \"bench\" {")] {
        std::fs::remove_file(&file).unwrap_or_default();
        if let Some(text) = text {
            write_file(&file, text);
        }
        let (timing, _) = load_with(&dir, entities);
        assert!(timing.occupations.is_empty());
    }
}
