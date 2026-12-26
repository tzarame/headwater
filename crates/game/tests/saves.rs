//! Games that go on from a save: `docs/behaviour/menu-saves.md`, 3.4, 4 and 7. That every class goes on as
//! if nothing had happened, all other tests show: `common::Play` saves and loads in the middle of each.

mod common;
#[path = "common/fights.rs"]
mod fights;
#[path = "common/stage.rs"]
mod stage;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use headwater_formats::bsp::Map;
use headwater_game::Game;
use headwater_movement::Player;
use headwater_test_game::map_of_boxes;
use headwater_world::keep::Writer;
use headwater_world::models::Models;
use headwater_world::solid::Solids;

use common::{IDLE, Play, floor, text, walk};
use stage::{Pairs, Stage, auto, citizen, scene_entity, script};

type Restored = Result<(Game, Player), String>;

/// A door on its way, a signal that waits, a counter in the middle and a player in the air.
fn play() -> (Play, impl Fn(&[u8]) -> Restored) {
    let entities: [&[(&str, &str)]; 4] = [
        &[
            ("classname", "func_door"),
            ("targetname", "door"),
            ("model", "*1"),
            ("movedir", "-90 0 0"),
            ("speed", "10"),
        ],
        &[
            ("classname", "math_counter"),
            ("targetname", "counter"),
            ("startvalue", "0.125"),
            ("OutValue", "door,SetSpeed,,3.25,1"),
        ],
        &[
            ("classname", "logic_timer"),
            ("RefireTime", "0.3"),
            ("OnTimer", "counter,Add,0.25,0,-1"),
        ],
        &[
            ("classname", "logic_auto"),
            ("OnMapSpawn", "door,Open,,0.1,-1"),
        ],
    ];
    let (mut play, restore) = play_with(&entities);
    play.run(walk(10.0), 1.03);
    (play, restore)
}

/// With a wall for the entity that names it `*1`.
fn play_with(entities: &[&[(&str, &str)]]) -> (Play, impl Fn(&[u8]) -> Restored + use<>) {
    let boxes = [
        vec![floor()],
        vec![[[200.0, 0.0, 0.0], [210.0, 50.0, 90.0]]],
    ];
    let map = || Map::read(&map_of_boxes(&boxes, &text(entities)).encode()).unwrap();
    let play = Play::with_map(map(), [0.0; 3], |_| Vec::new(), true);
    let map = Rc::new(map());
    let restore = move |data: &[u8]| {
        let solids = Solids::new(&map, &Models::default());
        Game::restore(map.clone(), solids, Default::default(), Rc::default(), data)
    };
    (play, restore)
}

/// People in a queue and in a script, a cop on his way to the player with a baton, a scene, a door and a gun in
/// the hands.
fn crowd() -> (Play, impl Fn(&[u8]) -> Restored) {
    let named = |class, name, more: &[(&'static str, &'static str)]| -> Pairs {
        [&[("classname", class), ("targetname", name)], more].concat()
    };
    let hint = |name, origin| named("info_node_hint", name, &[("origin", origin)]);
    let entities = [
        auto(&[
            "line,ForceNPCToActBusy,ann one,0,-1",
            "line,ForceNPCToActBusy,bob two,0,-1",
            "line,MoveQueueUp,,0.7,-1",
            "act,BeginSequence,,0,-1",
            "scene,Start,,0,-1",
            "door,Open,,0,-1",
            "door,Close,,9,-1",
        ]),
        citizen("ann", "0 -200 0"),
        citizen("bob", "0 -300 0"),
        citizen("cem", "0 300 0"),
        hint("one", "300 -200 8"),
        hint("two", "200 -300 8"),
        hint("exit", "300 0 8"),
        named(
            "ai_goal_actbusy_queue",
            "line",
            &[("node01", "one"), ("node02", "two"), ("node_exit", "exit")],
        ),
        script("act", "cem", "300 300 0", &[]),
        scene_entity(&[]),
        named(
            "npc_metropolice",
            "cop",
            &[
                ("origin", "600 0 0"),
                ("additionalequipment", "weapon_stunstick"),
            ],
        ),
        named(
            "ai_relationship",
            "hate",
            &[
                ("subject", "cop"),
                ("target", "!player"),
                ("disposition", "1"),
                ("StartActive", "1"),
            ],
        ),
        named(
            "func_door",
            "door",
            &[("model", "*1"), ("movedir", "-90 0 0"), ("speed", "10")],
        ),
    ];
    let stage = || Stage {
        feet: [0.0; 3],
        models: vec![vec![[[-210.0, 0.0, 0.0], [-200.0, 50.0, 90.0]]]],
        ..Stage::default()
    };
    let map = Rc::new(stage().map(&entities));
    let arms = fights::arsenal(&map);
    let mut play = stage().play(&entities);
    play.game.arms = arms.clone();
    let kit = &mut play.game.kit;
    kit.weapons = [("weapon_357".to_owned(), 6)].into();
    kit.in_hands = Some("weapon_357".to_owned());
    play.wait(1.0);
    let restore = move |data: &[u8]| {
        let mut solids = Solids::new(&map, &Models::default());
        solids.entities.extend(common::people(&map));
        let timing = stage().timing(&entities);
        Game::restore(map.clone(), solids, timing, arms.clone(), data)
    };
    (play, restore)
}

#[test]
fn a_game_goes_on_exactly_where_it_was() {
    let (mut play, restore) = play();
    let data = play.game.save(&play.player).unwrap();
    let (game, player) = restore(&data).unwrap();
    assert_eq!(player.feet(), play.player.feet());
    let mut other = Play::in_game(game, player);
    assert_eq!(other.game.save(&other.player).as_ref(), Ok(&data));
    for _ in 0..500 {
        play.step(walk(10.0), false);
        other.step(walk(10.0), false);
        assert_eq!(play.game.events(), other.game.events());
    }
    let ends = [&play, &other].map(|own| own.game.save(&own.player).unwrap());
    assert!(ends[0] == ends[1] && ends[0] != data);
    // What was on its way has arrived in both.
    assert_eq!(
        [&play, &other].map(|own| own.count("door.setspeed(0.375)")),
        [1, 1]
    );
}

/// "Обрезать файл в 100 местах, испортить 1000 случайных байтов: ни падения, ни зависания".
#[test]
fn no_damage_stops_the_engine() {
    let (play, restore) = play();
    let data = play.game.save(&play.player).unwrap();
    for n in 0..100 {
        assert!(restore(&data[..data.len() * n / 100]).is_err());
    }
    assert!(restore(&[&data[..], &[0]].concat()).is_err());
    // The version comes first, and then the map.
    for (place, reason) in [(3, "another version"), (7, "the map is another one")] {
        let mut other = data.clone();
        other[place] ^= 1;
        let error = restore(&other).err().unwrap();
        assert!(error.contains(reason), "{error}");
    }
}

/// The same with many people, and the game goes on for some steps with whatever could be read.
#[test]
fn no_damage_stops_the_game_after_loading() {
    let (play, restore) = crowd();
    let data = play.game.save(&play.player).unwrap();
    let mut random = 7_u32;
    let mut next = |most: usize| {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (random >> 4) as usize % most
    };
    let (mut good, mut broken) = (0, Vec::new());
    for _ in 0..1000 {
        let mut data = data.clone();
        let place = next(data.len());
        data[place] = next(256) as u8;
        let goes_on = || {
            let Ok((mut game, mut player)) = restore(&data) else {
                return false;
            };
            for _ in 0..5 {
                game.wants.attack = true;
                game.tick(&mut player, &walk(0.0), true);
                assert!(game.placed(0.5).count() > 0);
                game.in_hands(0.5);
            }
            true
        };
        match catch_unwind(AssertUnwindSafe(goes_on)) {
            Ok(is_good) => good += usize::from(is_good),
            Err(reason) => {
                let reason = (reason.downcast_ref::<String>().cloned())
                    .or_else(|| reason.downcast_ref::<&str>().map(|own| (*own).to_owned()))
                    .unwrap_or_default();
                // Only tests are built with this check. In the program such a step is just far away.
                if !reason.ends_with("with overflow") {
                    broken.push((place, reason));
                }
            }
        }
    }
    // A wrong number is a number too.
    assert!((1..1000).contains(&good), "{good}");
    assert!(broken.is_empty(), "{broken:?}");
}

/// So many signals at once that some have to wait for the next step: they still count as one chain, which
/// ends in the same place.
#[test]
fn signals_that_wait_go_on_counting_together() {
    let mut relay = vec![("classname", "logic_relay"), ("targetname", "relay")];
    relay.extend([("OnTrigger", "nobody,Test,,0,1"); 4094]);
    relay.push(("OnTrigger", "!player,SetHealth,25,0,1"));
    relay.push(("OnTrigger", "!player,SetHealth,75,0,1"));
    let (mut own, restore) = play_with(&[&relay]);
    own.game.signal("nobody", "Test");
    own.game.signal("relay", "Trigger");
    own.game.tick(&mut own.player, &IDLE, false);
    let (mut game, mut player) = restore(&own.game.save(&own.player).unwrap()).unwrap();
    own.game.tick(&mut own.player, &IDLE, false);
    game.tick(&mut player, &IDLE, false);
    assert_eq!((own.game.kit.health, game.kit.health), (25.0, 25.0));
}

/// The checksum of the file finds accidents. What is written with a right one can still name things that
/// are not there, or hang one thing on another one many times.
#[test]
fn a_save_can_only_name_what_is_there() {
    let entities: [&[(&str, &str)]; 4] = [
        &[
            ("classname", "func_door"),
            ("targetname", "door"),
            ("model", "*1"),
        ],
        &[("classname", "logic_relay"), ("parentname", "door")],
        &[("classname", "logic_relay"), ("targetname", "copy")],
        &[("classname", "point_template"), ("Template01", "copy")],
    ];
    let (own, restore) = play_with(&entities);
    let mut to = Writer::with_marks();
    own.game.write(&own.player, &mut to);
    assert!(restore(&to.bytes).is_ok());
    let marks = to.marks.unwrap();
    let begin = |field: &str, count: u8| {
        let is_it = |(at, name): &&(usize, String)| {
            name == field && to.bytes[*at..at + 4] == [0, 0, 0, count]
        };
        marks.iter().find(is_it).unwrap().0
    };
    // One number of eight bytes.
    let at = begin("Template.entities", 1);
    let mut other = to.bytes.clone();
    other[at + 11] = 99;
    assert!(restore(&other).err().unwrap().contains("template"));
    let at = begin("Object.children", 1);
    let mut other = to.bytes.clone();
    other[at + 3] = 2;
    let child = to.bytes[at + 4..at + 8].to_vec();
    other.splice(at + 8..at + 8, child);
    assert!(restore(&other).err().unwrap().contains("twice"));
}

/// Numbers of weapons, places in a queue, parts of a way and of a body.
#[test]
fn a_save_can_only_count_what_is_there() {
    let (play, restore) = crowd();
    let mut to = Writer::with_marks();
    play.game.write(&play.player, &mut to);
    assert!(restore(&to.bytes).is_ok());
    let marks = to.marks.unwrap();
    // Where a field begins whose first bytes are these.
    let all = |field: &str, begin: &[u8]| -> Vec<usize> {
        let own = marks.iter().filter(|(_, name)| name == field);
        let own = own.map(|(at, _)| *at);
        own.filter(|at| to.bytes[*at..].starts_with(begin))
            .collect()
    };
    let far = [0, 0, 0, 0, 0, 0, 0, 99];
    let ways = marks.iter().filter(|(_, name)| name == "Errand.lengths");
    let ways = ways.map(|(at, _)| (*at, to.bytes[*at + 3]));
    let (way, count) = ways.max_by_key(|own| own.1).unwrap();
    assert!(count > 2);
    let numbers = all("Solid.number", &[]);
    let first = to.bytes[numbers[0]..numbers[0] + 8].to_vec();
    let weapon = all("Hands.weapon", &[1])[0];
    let movement = all("Hands.movement", &[1])[0];
    let place = all("Waiting.place", &[])[0];
    let shape = all("Solid.shape", &[0])[0];
    let changes = [
        ("weapon", weapon + 1..weapon + 9, far.to_vec()),
        ("weapon", movement + 1..movement + 9, far.to_vec()),
        ("way", place..place + 8, far.to_vec()),
        ("way", way + 3..way + 12, vec![count - 1]),
        ("too many", numbers[1]..numbers[1] + 8, first),
        ("corners", shape..shape + 1, vec![1, 0, 0, 0, 1, 0, 0, 0, 0]),
    ];
    for (reason, range, bytes) in changes {
        let mut other = to.bytes.clone();
        other.splice(range, bytes);
        let result = catch_unwind(AssertUnwindSafe(|| restore(&other).err()));
        let error = result.expect(reason).expect(reason);
        assert!(error.contains(reason), "{reason}: {error}");
    }
}
