//! From one map to the next. `docs/behaviour/map-transition.md`, section 7; scenario "Из вокзала на
//! площадь" of `openspec/changes/living-map/specs/map-transition/spec.md`.

mod common;

use glam::{DVec3, dvec3};
use headwater_formats::bsp::Map;
use headwater_game::{Entrance, Exit, Game, Luggage};
use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_test_game::map_of_boxes;
use headwater_world::models::Models;
use headwater_world::solid::Solids;

use common::{Boxes, IDLE, Play, assert_close, assert_near, floor, text, walk};

type Pairs<'a> = &'a [(&'a str, &'a str)];

/// The landmark of the first map is here, that of the second one at `THERE`.
const HERE: &str = "300 0 0";
const THERE: &str = "-700 500 64";
const SHIFT: DVec3 = dvec3(-1000.0, 500.0, 64.0);

/// What stands where the player comes in: the floor is higher in the second map.
const UPSTAIRS: [[f64; 3]; 2] = [[-1500.0, 0.0, 0.0], [0.0, 1000.0, 64.0]];
/// Around the landmark of the first map, and the same place in the second one.
const DOORWAY: [[f64; 3]; 2] = [[250.0, -50.0, 0.0], [350.0, 50.0, 100.0]];
const DOORWAY_THERE: [[f64; 3]; 2] = [[-750.0, 450.0, 64.0], [-650.0, 550.0, 164.0]];

const LANDMARK: Pairs = &[
    ("classname", "info_landmark"),
    ("targetname", "Between"),
    ("origin", HERE),
];
const LANDMARK_THERE: Pairs = &[
    ("classname", "info_landmark"),
    ("targetname", "between"),
    ("origin", THERE),
];
const EXIT: Pairs = &[
    ("classname", "trigger_changelevel"),
    ("model", "*1"),
    ("map", "Second"),
    ("landmark", "between"),
];
const WAY_BACK: Pairs = &[
    ("classname", "trigger_changelevel"),
    ("targetname", "back"),
    ("model", "*1"),
    ("map", "first"),
    ("landmark", "between"),
];

fn built(name: &str, walls: Boxes, models: &[Boxes], entities: &[Pairs]) -> Map {
    let mut all = vec![walls];
    all[0].push(floor());
    all.extend(models.iter().cloned());
    let file = map_of_boxes(&all, &text(entities));
    let mut map = Map::read(&file.encode()).unwrap();
    map.name = name.to_owned();
    map
}

fn first(models: &[Boxes], entities: &[Pairs]) -> Play {
    let mut all = vec![vec![DOORWAY]];
    all.extend(models.iter().cloned());
    let map = built("first", Vec::new(), &all, entities);
    Play::with_map(map, [0.0; 3], common::people, true)
}

fn second(models: &[Boxes], entities: &[Pairs]) -> Map {
    let mut all = vec![vec![DOORWAY_THERE]];
    all.extend(models.iter().cloned());
    built("second", vec![UPSTAIRS], &all, entities)
}

/// Goes on until the player leaves the map.
fn leave(play: &mut Play, controls: Controls) {
    for _ in 0..500 {
        if play.game.exit.is_some() {
            return;
        }
        play.step(controls, false);
    }
    panic!("no exit at {}", play.player.feet());
}

#[test]
fn the_player_goes_on_at_the_same_place_in_the_same_way() {
    // On foot, and crouched in the air.
    let jump = Controls {
        crouch: true,
        jump: true,
        is_fast: true,
        ..walk(0.0)
    };
    for controls in [walk(0.0), jump] {
        let mut play = first(&[], &[LANDMARK, EXIT]);
        play.run(controls, 0.3);
        leave(&mut play, controls);
        let exit = play.game.exit.clone();
        let expected = Exit {
            map: "second".to_owned(),
            landmark: "between".to_owned(),
        };
        assert_eq!(exit, Some(expected));
        let (feet, velocity) = (play.player.feet(), play.player.velocity());
        let (body, eyes) = (play.player.body(), play.player.eyes());
        assert!(velocity.x > 50.0);
        if controls.jump {
            assert!(body.height == PLACEHOLDERS.crouched_height && !play.player.is_on_floor());
        }

        play.go_on(second(&[], &[LANDMARK_THERE])).unwrap();
        assert_close(play.player.feet(), (feet + SHIFT).to_array(), 1e-9);
        assert_eq!(play.player.velocity(), velocity);
        assert_eq!(play.player.body(), body);
        assert_close(play.player.eyes(), (eyes + SHIFT).to_array(), 1e-9);
        // And there is no jerk at the first step.
        play.step(controls, false);
        let way = (play.player.feet() - feet - SHIFT).truncate().length();
        assert_near(way, velocity.x * 0.01, 0.2);
    }
}

/// The way back lies under the feet of whoever arrives.
#[test]
fn nobody_is_sent_back_at_once() {
    let off = [WAY_BACK, &[("StartDisabled", "1")]].concat();
    let auto: Pairs = &[
        ("classname", "logic_auto"),
        ("OnMapTransition", "back,Enable,,0.1,-1"),
    ];
    for entities in [
        vec![LANDMARK_THERE, WAY_BACK],
        // Even if it only opens when the player is there.
        vec![LANDMARK_THERE, &off, auto],
    ] {
        let mut play = first(&[], &[LANDMARK, EXIT]);
        leave(&mut play, walk(0.0));
        play.go_on(second(&[], &entities)).unwrap();
        play.wait(1.0);
        assert_eq!(play.game.exit, None);
        // Out of it on the near side, and in again.
        play.run(walk(180.0), 1.0);
        assert_eq!(play.game.exit, None);
        leave(&mut play, walk(0.0));
        assert_eq!(play.game.exit.as_ref().unwrap().map, "first");
    }
}

#[test]
fn some_exits_wait_for_a_signal() {
    let quiet = [EXIT, &[("targetname", "exit"), ("spawnflags", "2")]].concat();
    let mut play = first(&[], &[LANDMARK, &quiet]);
    play.run(walk(0.0), 4.0);
    assert!(play.player.feet().x > 400.0);
    assert_eq!(play.game.exit, None);

    let auto: Pairs = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "exit,ChangeLevel,,0.5,-1"),
        // Nobody hears it: the map is left by then.
        ("OnMapSpawn", "exit,FireUser1,,0.6,-1"),
    ];
    let mut play = first(&[], &[LANDMARK, &quiet, auto]);
    play.wait(1.0);
    assert!(play.game.exit.is_some());
    assert_eq!(play.count("exit.fireuser1()"), 0);
    // If it was not possible to go, the map goes on.
    play.game.exit = None;
    play.wait(0.1);
    assert_eq!(play.count("exit.fireuser1()"), 1);

    // Exits to their own map are there for something else.
    let mut own = quiet;
    own[2] = ("map", "FIRST");
    let mut play = first(&[], &[LANDMARK, &own, auto]);
    play.wait(1.0);
    assert_eq!(play.game.exit, None);
    assert_eq!(play.count("exit.changelevel()"), 1);
}

/// `docs/behaviour/map-transition.md`, section 3.
#[test]
fn people_in_the_volume_of_the_exit_come_along() {
    let volume: Pairs = &[
        ("classname", "trigger_transition"),
        ("targetname", "Between"),
        ("model", "*2"),
    ];
    let someone = |name: &'static str, origin: &'static str, flags: &'static str| {
        vec![
            ("classname", "npc_citizen"),
            ("targetname", name),
            ("origin", origin),
            ("angles", "0 30 0"),
            ("spawnflags", flags),
        ]
    };
    let (ann, bob) = (
        someone("ann", "300 90 0", "4"),
        someone("Bob", "0 -300 0", ""),
    );
    // One stands on both maps, one is only a pattern there, and one was made after a pattern here.
    let (eve, kim) = (
        someone("eve", "350 90 0", ""),
        someone("kim", "400 90 0", ""),
    );
    let joe = someone("joe", "300 -90 0", "2048");
    let maker: Pairs = &[
        ("classname", "npc_template_maker"),
        ("TemplateName", "joe"),
        ("targetname", "maker"),
        ("origin", "300 -90 0"),
        ("StartDisabled", "1"),
        ("MaxNPCCount", "1"),
    ];
    let auto: Pairs = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "maker,Spawn,,0,-1"),
    ];
    let around = vec![[[200.0, -130.0, 0.0], [450.0, 130.0, 150.0]]];
    let here = [
        LANDMARK, EXIT, volume, &ann, &bob, &eve, &kim, &joe, maker, auto,
    ];
    let mut play = first(&[around], &here);
    let place = |play: &Play, name: &str| {
        let id = *play.game.find(name).first()?;
        let seen = play.game.placed(1.0).find(|thing| thing.id == id)?;
        Some((seen.origin, seen.turn * DVec3::X))
    };
    play.wait(0.5);
    let before = ["ann", "kim", "joe"].map(|name| place(&play, name).unwrap());
    leave(&mut play, walk(0.0));
    let there = [
        LANDMARK_THERE,
        &someone("eve", "-1500 500 64", ""),
        &someone("kim", "-1500 600 64", "2048"),
    ];
    // Whoever begins the second map again finds the same people there.
    // So does whoever comes from a save.
    let mut maps = [(); 3].map(|()| second(&[], &there));
    let own = maps[1].entities.len();
    let exit = play.game.exit.clone().unwrap();
    let luggage = play.game.pack(&exit, &mut maps[0]).unwrap();
    luggage.unpack(&mut maps[1]);
    let entrance = Entrance::new(&luggage, &play.player);
    let (again, player) = entrance.repeat(&mut maps[2]).unwrap();
    assert_eq!(Entrance::new(&again, &player), entrance);
    let texts = maps.map(|map| {
        map.entities
            .into_iter()
            .map(|own| own.pairs)
            .collect::<Vec<_>>()
    });
    assert_eq!((texts[1].len(), &texts[0]), (own + 3, &texts[1]));
    assert_eq!(texts[2], texts[1]);

    play.go_on(second(&[], &there)).unwrap();
    play.wait(0.1);
    for (name, (origin, ahead)) in ["ann", "kim", "joe"].into_iter().zip(before) {
        assert_eq!(play.game.find(name).len(), 1, "{name}");
        let (now, looks) = place(&play, name).unwrap_or_else(|| panic!("{name} is not seen"));
        assert_close(now - origin, SHIFT.to_array(), 0.2);
        assert!(looks.distance(ahead) < 1e-3, "{name}");
    }
    assert!(place(&play, "bob").is_none());
    assert_eq!(play.game.find("eve").len(), 1);
    assert_near(place(&play, "eve").unwrap().0.x, -1500.0, 0.1);
}

/// Scenario "Следующей карты нет".
#[test]
fn without_a_landmark_the_player_stays() {
    let other: Pairs = &[("classname", "info_target"), ("targetname", "between")];
    for (here, there) in [(LANDMARK, other), (other, LANDMARK_THERE)] {
        let mut play = first(&[], &[here, EXIT]);
        leave(&mut play, walk(0.0));
        let feet = play.player.feet();
        let error = play.go_on(second(&[], &[there])).unwrap_err();
        assert!(error.contains("no landmark between"), "{error}");
        assert_eq!(play.player.feet(), feet);
        // The exit is not tried again until the player comes back to it.
        play.run(walk(0.0), 0.3).wait(0.5);
        assert_eq!(play.game.exit, None);
        play.run(walk(180.0), 1.0);
        assert_eq!(play.game.exit, None);
        leave(&mut play, walk(0.0));
    }
}

#[test]
fn a_map_is_told_how_the_player_came() {
    let hears = |name| [("classname", "logic_auto"), ("globalstate", name)];
    let news = [
        ("OnMapSpawn", "log,Spawn,,0,-1"),
        ("OnNewGame", "log,New,,0,-1"),
        ("OnMapTransition", "log,Transition,,0,-1"),
    ];
    let any = [&hears(""), &news[..]].concat();
    let count = |play: &Play| {
        ["log.spawn()", "log.new()", "log.transition()"].map(|signal| play.count(signal))
    };
    let state: Pairs = &[
        ("classname", "env_global"),
        ("targetname", "state"),
        ("globalstate", "Wanted"),
    ];
    // The next map would begin with the state off.
    let state_there = [state, &[("spawnflags", "1"), ("initialstate", "0")]].concat();
    let turns_on: Pairs = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "state,TurnOn,,0,-1"),
    ];
    let mut play = first(&[], &[LANDMARK, EXIT, &any, state, turns_on]);
    leave(&mut play, walk(0.0));
    assert_eq!(count(&play), [1, 1, 0]);

    let wanted = [&hears("wanted"), &[("OnMapSpawn", "log,Wanted,,0,-1")][..]].concat();
    let map = || second(&[], &[LANDMARK_THERE, &state_there, &any, &wanted]);
    play.go_on(map()).unwrap();
    play.wait(0.1);
    assert_eq!(count(&play), [1, 0, 1]);
    assert_eq!(play.count("log.wanted()"), 1);
    // Whoever opens this map first finds the state off.
    let mut play = Play::with_map(map(), [0.0; 3], common::people, true);
    play.wait(0.1);
    assert_eq!(play.count("log.wanted()"), 0);
}

#[test]
fn things_that_both_maps_share_keep_their_state() {
    let door = |more: &[(&'static str, &'static str)]| {
        let mut pairs = vec![
            ("classname", "func_door_rotating"),
            ("targetname", "door"),
            ("model", "*2"),
            ("globalname", "Shared door"),
            ("wait", "-1"),
            ("distance", "90"),
        ];
        pairs.extend(more);
        pairs
    };
    let pane: Pairs = &[
        ("classname", "func_breakable"),
        ("targetname", "pane"),
        ("model", "*3"),
        ("globalname", "pane"),
        ("health", "10"),
    ];
    let models = [
        vec![[[0.0, 200.0, 0.0], [50.0, 204.0, 100.0]]],
        vec![[[0.0, -204.0, 0.0], [50.0, -200.0, 100.0]]],
    ];
    let run = |signals: &[(&str, &str)], there: &[(&'static str, &'static str)]| {
        let auto = [&[("classname", "logic_auto")], signals].concat();
        let mut play = first(&models, &[LANDMARK, EXIT, &auto, &door(&[]), pane]);
        leave(&mut play, walk(0.0));
        let here = play.seen(4)[0].turn;
        let opens: Pairs = &[
            ("classname", "logic_auto"),
            ("OnMapTransition", "door,Open,,0.1,-1"),
        ];
        let entities = [LANDMARK_THERE, &door(there), pane, opens];
        play.go_on(second(&models, &entities)).unwrap();
        // Before anything there has moved.
        (here, play)
    };
    let (_, untouched) = run(&[], &[]);
    assert_near(untouched.yaw(2), 0.0, 1e-6);
    assert_eq!(untouched.seen(3).len(), 1);

    let (here, mut open) = run(
        &[
            ("OnMapSpawn", "door,Open,,0,-1"),
            ("OnMapSpawn", "pane,Break,,0,-1"),
        ],
        &[],
    );
    assert_near((here * DVec3::X).angle_between(DVec3::Y), 0.0, 1e-6);
    assert_near(open.yaw(2), 90.0, 1e-6);
    assert_eq!(open.seen(3).len(), 0);
    open.wait(1.0);
    assert_near(open.yaw(2), 90.0, 1e-6);

    // It was on its way when the player left, so it has arrived.
    let (here, moving) = run(&[("OnMapSpawn", "door,Open,,1.2,-1")], &[]);
    let way = (here * DVec3::X).angle_between(DVec3::X).to_degrees();
    assert!((1.0..89.0).contains(&way), "{way}");
    assert_near(moving.yaw(2), 90.0, 1e-6);

    let (_, mut locked) = run(&[("OnMapSpawn", "door,Lock,,0,-1")], &[]);
    let (_, mut closed) = run(&[], &[("spawnflags", "2049")]);
    for (play, end) in [(&mut locked, 0.0), (&mut closed, 90.0)] {
        // The second one is open and locked according to its own map.
        assert_near(play.yaw(2), 0.0, 1e-6);
        play.wait(1.5);
        assert_near(play.yaw(2), end, 1e-6);
    }
}

/// Scenario "Вышел и вернулся" of `openspec/changes/menu-saves/specs/saves/spec.md`.
#[test]
fn what_a_save_keeps_of_the_way_in_is_enough_to_come_in_again() {
    let door: Pairs = &[
        ("classname", "func_door_rotating"),
        ("model", "*2"),
        ("globalname", "Shared door"),
        ("targetname", "door"),
        ("wait", "-1"),
        ("distance", "90"),
    ];
    let pane: Pairs = &[
        ("classname", "func_breakable"),
        ("targetname", "pane"),
        ("model", "*3"),
        ("globalname", "pane"),
        ("health", "10"),
    ];
    let state: Pairs = &[
        ("classname", "env_global"),
        ("targetname", "state"),
        ("globalstate", "wanted"),
    ];
    let auto: Pairs = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "door,Open,,0,-1"),
        ("OnMapSpawn", "pane,Break,,0,-1"),
        ("OnMapSpawn", "state,TurnOn,,0,-1"),
    ];
    let models = [
        vec![[[0.0, 200.0, 0.0], [50.0, 204.0, 100.0]]],
        vec![[[0.0, -204.0, 0.0], [50.0, -200.0, 100.0]]],
    ];
    let mut play = first(&models, &[LANDMARK, EXIT, auto, door, pane, state]);
    play.game.kit.health = 40.0;
    play.game.kit.weapons = [("weapon_pistol".to_owned(), 7)].into();
    play.game.kit.ammo = [("pistol".to_owned(), 30)].into();
    let crouched = Controls {
        crouch: true,
        ..walk(0.0)
    };
    leave(&mut play, crouched);
    let exit = play.game.exit.clone().unwrap();
    let map = || second(&models, &[LANDMARK_THERE, door, pane, state]);
    let luggage = play.game.pack(&exit, &mut map()).unwrap();
    let entrance = Entrance::new(&luggage, &play.player);
    assert!(entrance.is_crouched && entrance.velocity.length() > 10.0);

    let come = |luggage: &Luggage, mut player: Player| {
        let map = map();
        let solids = Solids::new(&map, &Models::default());
        let game = Game::arrive(map.into(), solids, luggage, &mut player);
        Play::in_game(game, player)
    };
    let mut ways = vec![come(&luggage, play.player.clone())];
    let (repeated, player) = entrance.repeat(&mut map()).unwrap();
    // A save of somebody who comes from a save is the same one.
    assert_eq!(Entrance::new(&repeated, &player), entrance);
    ways.push(come(&repeated, player));
    for way in &mut ways {
        assert_eq!(way.game.kit, play.game.kit);
        assert_near(way.yaw(2), 90.0, 1e-6);
        assert_eq!(way.seen(3).len(), 0);
        way.run(crouched, 0.5);
    }
    let [a, b] = &ways[..] else { unreachable!() };
    assert_close(a.player.feet(), b.player.feet().to_array(), 1e-6);
    assert_eq!(a.player.body(), b.player.body());

    // A save can hold anything.
    let wrong = |change: &dyn Fn(&mut Entrance)| {
        let mut own = entrance.clone();
        change(&mut own);
        own.repeat(&mut map()).is_err()
    };
    assert!(wrong(&|own| own.landmark = "elsewhere".to_owned()));
    assert!(wrong(&|own| own.place.x = 1e9));
    assert!(wrong(&|own| own.place.z = f64::NAN));
    assert!(wrong(&|own| own.velocity.y = f64::INFINITY));
}

#[test]
fn a_way_back_is_a_wall_for_whoever_did_not_come_from_there() {
    let back = [WAY_BACK, &[("spawnflags", "4")]].concat();
    let map = || second(&[], &[LANDMARK_THERE, &back]);
    let start = [-900.0, 500.0, 64.0];
    for is_new in [true, false] {
        let mut play = Play::with_map(map(), start, common::people, is_new);
        play.run(walk(0.0), 3.0);
        assert_eq!(play.game.exit, None);
        assert_near(play.player.feet().x, -750.0 - PLACEHOLDERS.width / 2.0, 0.1);
    }
    let mut play = first(&[], &[LANDMARK, EXIT]);
    leave(&mut play, walk(0.0));
    play.go_on(map()).unwrap();
    play.run(walk(0.0), 1.5);
    assert!(play.player.feet().x > -600.0);
    leave(&mut play, walk(180.0));
}

#[test]
fn whoever_does_not_fit_is_put_somewhere_else() {
    let start: Pairs = &[
        ("classname", "info_player_start"),
        ("origin", "-200 200 64"),
    ];
    // Around the place where the player comes in, this high above the floor.
    let arrive = |height: f64| {
        let mut play = first(&[], &[LANDMARK, EXIT]);
        leave(&mut play, walk(0.0));
        let feet = play.player.feet() + SHIFT;
        let block = [[-900.0, 400.0, 64.0], [-650.0, 600.0, 64.0 + height]];
        let walls = vec![UPSTAIRS, block];
        let models = [vec![DOORWAY_THERE]];
        let map = built("second", walls, &models, &[LANDMARK_THERE, start]);
        play.go_on(map).unwrap();
        (play.player.feet(), feet, play.game.warnings)
    };
    let (there, feet, warnings) = arrive(PLACEHOLDERS.step_height - 1.0);
    let raised = feet + DVec3::Z * PLACEHOLDERS.step_height;
    assert_close(there, raised.to_array(), 1e-9);
    assert_eq!(warnings, [""; 0]);
    let (there, _, warnings) = arrive(200.0);
    assert_close(there, [-200.0, 200.0, 64.0], 1e-9);
    assert!(
        warnings.len() == 1 && warnings[0].contains("second"),
        "{warnings:?}"
    );
}

#[test]
fn somebody_at_the_arrival_lets_the_player_out() {
    let arrive = |entities: &[Pairs]| {
        let mut play = first(&[], &[LANDMARK, EXIT]);
        leave(&mut play, walk(0.0));
        play.go_on(second(&[], entities)).unwrap();
        let feet = play.player.feet();
        play.wait(0.5);
        (play, feet)
    };
    let (alone, feet) = arrive(&[LANDMARK_THERE]);
    let person = feet.x + 5.0;
    let place = format!("{person} {} 64", feet.y);
    let person_there: Pairs = &[("classname", "npc_citizen"), ("origin", &place)];
    let (mut play, _) = arrive(&[LANDMARK_THERE, person_there]);
    // Nothing pushes the player away.
    assert_eq!(play.player.feet(), alone.player.feet());
    play.run(walk(180.0), 1.0);
    assert!(feet.x - play.player.feet().x > 100.0);
    // From outside it is as solid as ever.
    play.run(walk(0.0), 1.5);
    let before = person - 8.0 - PLACEHOLDERS.width / 2.0;
    assert_near(play.player.feet().x, before, 0.5);
}

#[test]
fn the_same_way_leads_to_the_same_place() {
    let play = || {
        let mut play = first(&[], &[LANDMARK, EXIT]);
        play.run(walk(3.0), 0.7);
        leave(&mut play, walk(-2.0));
        play.go_on(second(&[], &[LANDMARK_THERE])).unwrap();
        play.run(walk(33.0), 1.3).run(IDLE, 0.2);
        play.player.feet()
    };
    assert_eq!(play(), play());
}

/// `docs/behaviour/menu-saves.md`, 5: there and back again. Everything is as the player has left it, and no
/// time has passed there. Only what both maps know is as in the one that the player comes from.
#[test]
fn a_map_remembers_how_it_was() {
    let door: Boxes = vec![[[0.0, 400.0, 0.0], [10.0, 500.0, 90.0]]];
    let field: Boxes = vec![[[0.0, 600.0, 0.0], [10.0, 700.0, 90.0]]];
    let gate: Boxes = vec![[[200.0, -900.0, 0.0], [400.0, -800.0, 90.0]]];
    let start = &[
        ("classname", "logic_auto"),
        ("spawnflags", "1"),
        ("OnMapSpawn", "door,Open,,0,-1"),
        ("OnMapSpawn", "once,Add,1,0,-1"),
        ("OnMapSpawn", "late,Trigger,,9,-1"),
    ];
    let each = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "each,Add,1,0,-1"),
        ("OnMapTransition", "way,Add,1,0,-1"),
    ];
    let counter = |name: &'static str| [("classname", "math_counter"), ("targetname", name)];
    let model = |class: &'static str, name: &'static str, number: &'static str| {
        [
            ("classname", class),
            ("targetname", name),
            ("model", number),
            ("globalname", name),
            ("spawnflags", "1"),
            ("OnTrigger", "gate,Passed,,0,-1"),
        ]
    };
    let entities: &[Pairs] = &[
        LANDMARK,
        EXIT,
        start,
        each,
        &counter("once"),
        &counter("each"),
        &counter("way"),
        &[
            ("classname", "func_door"),
            ("targetname", "door"),
            ("model", "*2"),
            ("movedir", "-90 0 0"),
            ("speed", "10"),
        ],
        &model("func_brush", "field", "*3"),
        &model("trigger_once", "gate", "*4"),
        &[
            ("classname", "logic_relay"),
            ("targetname", "late"),
            ("OnTrigger", "heard,It,,0,-1"),
        ],
    ];
    let models = [vec![DOORWAY], door, field.clone(), gate.clone()];
    let home = || built("first", Vec::new(), &models, entities);
    let mut play = Play::with_map(home(), [0.0; 3], |_| Vec::new(), true);
    play.run(walk(0.0), 0.4);
    leave(&mut play, walk(0.0));
    let (gone_for, height) = (play.game.time(1.0), play.shift(8).z);
    assert!(
        (2.0..80.0).contains(&height),
        "the door is on its way: {height}"
    );

    let away = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "field,Disable,,0,-1"),
        ("OnMapSpawn", "gate,Disable,,0,-1"),
    ];
    let there: &[Pairs] = &[
        LANDMARK_THERE,
        WAY_BACK,
        away,
        &model("func_brush", "field", "*2"),
        &model("trigger_once", "gate", "*3"),
    ];
    play.go_on(second(&[field, gate], there)).unwrap();
    play.run(walk(0.0), 3.0);
    leave(&mut play, walk(180.0));

    play.go_on(home()).unwrap();
    assert_close(play.player.feet(), [350.0 + 16.0, 0.0, 0.0], 20.0);
    assert_near(play.game.time(1.0), gone_for, 0.011);
    assert_near(play.shift(8).z, height, 0.2);
    play.wait(0.2);
    assert_eq!(play.count("once.add(1)"), 0);
    assert_eq!(play.count("each.add(1)"), 1);
    assert_eq!(play.count("way.add(1)"), 1);
    assert!(play.shift(8).z > height, "it goes on");
    // The field and the trigger were switched off in the other map.
    assert!(play.seen(9).is_empty());
    let inside = dvec3(300.0, -850.0, 0.1);
    play.player.teleport(inside, DVec3::ZERO, &play.game.world);
    play.wait(0.1);
    assert_eq!(play.count("gate.passed()"), 0);
    assert_eq!(play.count("heard.it()"), 0);
    play.wait(9.0 - gone_for);
    assert_eq!(play.count("heard.it()"), 1);
}

/// Somebody goes along there and back and there again, and is never in a map twice, nor left behind.
#[test]
fn whoever_comes_back_with_the_player_is_there_once() {
    let volume: Pairs = &[
        ("classname", "trigger_transition"),
        ("targetname", "between"),
        ("model", "*2"),
    ];
    let ann: Pairs = &[
        ("classname", "npc_citizen"),
        ("targetname", "ann"),
        ("origin", "300 90 0"),
        ("spawnflags", "4"),
    ];
    let around = vec![[[200.0, -130.0, 0.0], [450.0, 130.0, 150.0]]];
    let there = vec![[[-800.0, 370.0, 64.0], [-550.0, 630.0, 214.0]]];
    let home = || {
        let models = [vec![DOORWAY], around.clone()];
        built("first", Vec::new(), &models, &[LANDMARK, EXIT, volume, ann])
    };
    let away = || {
        second(
            std::slice::from_ref(&there),
            &[LANDMARK_THERE, WAY_BACK, volume],
        )
    };
    let shapes = |map: &Map| common::people(map);
    let mut play = Play::with_map(home(), [0.0; 3], shapes, true);
    play.wait(0.2);
    for (map, is_home) in [
        (away(), false),
        (home(), true),
        (away(), false),
        (home(), true),
    ] {
        let ahead = if is_home { 180.0 } else { 0.0 };
        play.run(walk(ahead + 180.0), 1.0);
        leave(&mut play, walk(ahead));
        play.go_on(map).unwrap();
        play.wait(0.1);
        let [id] = play.game.find("ann")[..] else {
            panic!("{:?}", play.game.find("ann"));
        };
        let place = play.game.placed(1.0).find(|own| own.id == id).unwrap();
        let expected = DVec3::new(300.0, 90.0, 0.0) + if is_home { DVec3::ZERO } else { SHIFT };
        assert!(place.origin.distance(expected) < 60.0, "{}", place.origin);
    }
}
