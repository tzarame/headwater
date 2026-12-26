//! Things that go along into the next map: `docs/behaviour/map-transition.md`, section 3.

mod common;

use std::collections::HashMap;

use glam::{DVec3, dvec3};
use headwater_files::Game;
use headwater_formats::bsp::Entity;
use headwater_game::{Blow, Entrance, Event, Exit, PLAYER, add_company, harm};
use headwater_test_game::{CRATE, GAME, TempDir, crate_model, map_of_boxes, temporary, write_file};
use headwater_world::models::Models;
use headwater_world::sky::leaf_at;
use headwater_world::solid::Solids;
use headwater_world::vehicles::AIRBOAT;

use common::{Boxes, Play, assert_close, assert_near, floor, look, text, walk};

type Pairs<'a> = &'a [(&'a str, &'a str)];

const SHIFT: DVec3 = dvec3(-1000.0, 500.0, 64.0);
const LANDMARK: Pairs = &[
    ("classname", "info_landmark"),
    ("targetname", "between"),
    ("origin", "300 0 1"),
];
const LANDMARK_THERE: Pairs = &[
    ("classname", "info_landmark"),
    ("targetname", "between"),
    ("origin", "-700 500 65"),
];
const EXIT: Pairs = &[
    ("classname", "trigger_changelevel"),
    ("model", "*1"),
    ("map", "second"),
    ("landmark", "between"),
];
const VOLUME: Pairs = &[
    ("classname", "trigger_transition"),
    ("targetname", "Between"),
    ("model", "*2"),
];

/// A game with a crate of 20 kg and maps that can be opened.
fn game() -> TempDir {
    let dir = temporary();
    let mut model = crate_model();
    model.matter = Some((20.0, String::new()));
    model.write(dir.path(), CRATE);
    dir
}

fn open(
    dir: &TempDir,
    name: &str,
    boxes: &[Boxes],
    entities: &[Pairs],
) -> headwater_formats::bsp::Map {
    let mut file = map_of_boxes(boxes, &text(entities));
    // Each cluster sees only itself, and everything is in the first one until `hide`.
    let count = i32::from_le_bytes(*file.lumps[4].first_chunk().unwrap()).min(8);
    let start = |n: i32| (4 + 8 * count + n).to_le_bytes();
    let mut sets = count.to_le_bytes().to_vec();
    (0..count).for_each(|n| sets.extend([start(n), start(n)].as_flattened()));
    sets.extend((0..count).map(|n| 1 << n));
    file.lumps[4] = sets;
    write_file(
        &dir.path().join(format!("{GAME}/maps/{name}.bsp")),
        file.encode(),
    );
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let mut map = game.open_map(name.as_ref()).unwrap();
    assert!(count > 1 && map.visibility.is_some());
    // Walls have none.
    for leaf in &mut map.leaves {
        leaf.cluster = (leaf.contents & 1 == 0).then_some(0);
    }
    map
}

/// Nobody sees this place from elsewhere.
fn hide(map: &mut headwater_formats::bsp::Map, place: [f32; 3]) {
    let leaf = leaf_at(map, place.into());
    map.leaves[leaf].cluster = Some(1);
}

/// The next map with whoever has come along, at once or from a save, and what its texts say.
fn travel(dir: &TempDir, play: &Play, next: impl Fn() -> headwater_formats::bsp::Map) -> [Play; 2] {
    travel_by("between", dir, play, next)
}

fn travel_by(
    landmark: &str,
    dir: &TempDir,
    play: &Play,
    next: impl Fn() -> headwater_formats::bsp::Map,
) -> [Play; 2] {
    let exit = Exit {
        map: "second".to_owned(),
        landmark: landmark.to_owned(),
    };
    [false, true].map(|is_saved| {
        let mut map = next();
        let mut luggage = play.game.pack(&exit, &mut map).unwrap();
        let mut player = play.player.clone();
        if is_saved {
            let entrance = Entrance::new(&luggage, &player);
            map = next();
            (luggage, player) = entrance.repeat(&mut map).unwrap();
        }
        let solids = load(dir, &map);
        let game = headwater_game::Game::arrive(map.into(), solids, &luggage, &mut player);
        Play::in_game(game, player)
    })
}

fn load(dir: &TempDir, map: &headwater_formats::bsp::Map) -> Solids {
    let models = Models::load(&Game::open(dir.path(), GAME).unwrap(), map);
    Solids::new(map, &models)
}

/// The floor of the next map.
fn there() -> [Boxes; 1] {
    [vec![[[-1500.0, -2500.0, 0.0], [2000.0, 2500.0, 64.0]]]]
}

fn crate_at<'a>(name: &'a str, origin: &'a str, more: Pairs<'a>) -> Vec<(&'a str, &'a str)> {
    let mut pairs = vec![
        ("classname", "prop_physics"),
        ("model", CRATE),
        ("targetname", name),
        ("origin", origin),
    ];
    pairs.extend(more);
    pairs
}

fn place(play: &Play, name: &str) -> Option<DVec3> {
    let id = *play.game.find(name).first()?;
    let [min, max] = play.game.whereabouts(id)?.bounds;
    Some(min.midpoint(max))
}

/// Whether a shot moves it.
fn is_loose(play: &mut Play, name: &str) -> bool {
    let (id, middle) = (play.game.find(name)[0], place(play, name).unwrap());
    let blow = Blow {
        amount: 60.0,
        kind: harm::BULLET,
        from: Some(middle + 50.0 * DVec3::Y),
        at: Some(middle),
        by: PLAYER,
    };
    play.game.hurt(id, blow);
    play.wait(0.2);
    place(play, name).unwrap().distance(middle) > 1.0
}

/// Carries a crate into the exit. Returns the first map as it is then, and the second one, into which
/// the player comes at once or from a save.
fn carry(with_volume: bool, is_saved: bool) -> (Play, Play) {
    let dir = game();
    let things = [
        crate_at("Held", "60 0 0", &[]),
        crate_at("near", "300 90 0", &[("angles", "0 30 0")]),
        // Freed in the meantime.
        crate_at("board", "400 90 40", &[("spawnflags", "9")]),
        crate_at("walled", "400 -90 0", &[]),
        crate_at("far", "0 -300 0", &[]),
        // These stand on both maps, and only their state goes along.
        crate_at(
            "freed",
            "0 -400 0",
            &[("globalname", "plank"), ("spawnflags", "8")],
        ),
        crate_at(
            "fixed",
            "0 -450 50",
            &[("globalname", "Beam"), ("spawnflags", "8")],
        ),
    ];
    let auto: Pairs = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "board,EnableMotion,,0.1,-1"),
        ("OnMapSpawn", "freed,EnableMotion,,0.1,-1"),
    ];
    let mut entities = vec![LANDMARK, EXIT, auto];
    entities.extend(things.iter().map(Vec::as_slice));
    entities.extend(with_volume.then_some(VOLUME));
    let boxes = [
        vec![floor()],
        vec![[[250.0, -50.0, 0.0], [350.0, 50.0, 100.0]]],
        vec![[[200.0, -130.0, 0.0], [450.0, 130.0, 150.0]]],
    ];
    let map = open(&dir, "first", &boxes, &entities);
    let load = |map: &headwater_formats::bsp::Map| {
        let models = Models::load(&Game::open(dir.path(), GAME).unwrap(), map);
        Solids::new(map, &models)
    };
    let solids = load(&map);
    let mut play = Play::of_solids(map, solids, [0.0; 3]);
    play.press(50.0, 0.0);
    assert!(play.game.is_holding());
    // Lifted before it is carried on.
    play.run(look(0.0, 0.0, 0.0), 0.5);
    for _ in 0..500 {
        if play.game.exit.is_none() {
            play.step(walk(0.0), false);
        }
    }

    // The same floor, but a wall where one of the crates would be.
    let there = [vec![
        [[-1500.0, 0.0, 0.0], [0.0, 1000.0, 64.0]],
        [[-650.0, 370.0, 64.0], [-550.0, 450.0, 200.0]],
    ]];
    let twins = [
        crate_at(
            "freed",
            "-300 900 200",
            &[("globalname", "Plank"), ("spawnflags", "8")],
        ),
        crate_at("fixed", "-300 700 200", &[("globalname", "beam")]),
    ];
    let mut entities = vec![LANDMARK_THERE];
    entities.extend(twins.iter().map(Vec::as_slice));
    let mut next = open(&dir, "second", &there, &entities);
    let exit: Exit = play.game.exit.clone().expect("the player is in the exit");
    let mut luggage = play.game.pack(&exit, &mut next).unwrap();
    let mut player = play.player.clone();
    if is_saved {
        let entrance = Entrance::new(&luggage, &player);
        next = open(&dir, "second", &there, &entities);
        (luggage, player) = entrance.repeat(&mut next).unwrap();
    }
    let solids = load(&next);
    let game = headwater_game::Game::arrive(next.into(), solids, &luggage, &mut player);
    let other = Play::in_game(game, player);
    (play, other)
}

#[test]
fn what_is_in_the_volume_of_the_exit_crosses_with_the_player() {
    crosses(false);
}

/// "Вышел и вернулся": whoever came along is there again.
#[test]
fn it_crosses_again_from_a_save() {
    crosses(true);
}

fn crosses(is_saved: bool) {
    let (before, mut after) = carry(true, is_saved);
    for name in ["held", "near", "board"] {
        let [old, new] = [&before, &after].map(|play| place(play, name));
        let way = new.unwrap_or_else(|| panic!("{name} is lost")) - old.unwrap();
        assert_close(way, SHIFT.to_array(), 1.0);
    }
    for name in ["walled", "far"] {
        assert!(place(&before, name).is_some() && place(&after, name).is_none());
    }
    // It is still in the hands, as it was, and follows the look.
    assert!(after.game.is_holding());
    after.run(look(0.0, 0.0, 0.0), 1.0);
    assert!(after.game.is_holding());
    let way = place(&after, "held").unwrap() - after.player.eyes();
    assert!(way.x > 24.0 && way.length() < 60.0, "{way}");
    // What nothing holds any more is loose there too.
    let board = place(&after, "board").unwrap();
    assert_near(board.z, 64.0 + 16.0, 0.5);
    assert!(is_loose(&mut after, "board"));
    let turned = after.game.find("near")[0];
    let seen = after.game.placed(1.0).find(|thing| thing.id == turned);
    let ahead = seen.unwrap().turn * DVec3::X;
    assert_near(ahead.y.atan2(ahead.x).to_degrees(), 30.0, 0.5);
}

/// What is loose and is seen from the landmark comes along then.
#[test]
fn without_such_a_volume_what_is_seen_from_the_landmark_crosses() {
    for is_saved in [false, true] {
        let (before, mut after) = carry(false, is_saved);
        assert!(before.game.is_holding() && after.game.is_holding());
        for name in ["held", "near", "board", "far"] {
            let [old, new] = [&before, &after].map(|play| place(play, name));
            let way = new.unwrap_or_else(|| panic!("{name} is lost")) - old.unwrap();
            assert_close(way, SHIFT.to_array(), 1.0);
        }
        assert!(place(&after, "walled").is_none());
        // Two are on both maps, and only their places cross.
        assert_eq!(after.game.loose_things()[0], 6);
        for name in ["freed", "fixed"] {
            let [old, new] = [&before, &after].map(|play| place(play, name).unwrap());
            assert_close(new - old, SHIFT.to_array(), 0.1);
        }
        // One can be carried away, the other one hangs where it was.
        assert_eq!(
            [is_loose(&mut after, "freed"), is_loose(&mut after, "fixed")],
            [true, false]
        );
    }
}

/// `docs/behaviour/map-transition.md`, 3: hidden, held, made of brushes or outside of the next map it stays,
/// and what the next map has in the same place is not there twice.
#[test]
fn nothing_crosses_that_should_not_or_twice() {
    let dir = game();
    let things = [
        crate_at("seen", "300 200 0", &[]),
        crate_at("hidden", "700 0 0", &[]),
        crate_at("held", "300 300 0", &[("spawnflags", "8")]),
        crate_at("outside", "-600 0 0", &[]),
        crate_at("double", "300 -300 0", &[]),
        crate_at("moved", "300 -500 0", &[]),
        crate_at("model", "300 500 0", &[]),
    ];
    let brush: Pairs = &[
        ("classname", "func_physbox"),
        ("model", "*1"),
        ("targetname", "brush"),
    ];
    let mut entities = vec![LANDMARK, brush];
    entities.extend(things.iter().map(Vec::as_slice));
    let boxes = [
        vec![floor(), [[500.0, -200.0, 0.0], [510.0, 200.0, 300.0]]],
        vec![[[200.0, 0.0, 0.0], [210.0, 10.0, 10.0]]],
    ];
    let mut map = open(&dir, "first", &boxes, &entities);
    hide(&mut map, [700.0, 0.0, 16.0]);
    let solids = load(&dir, &map);
    let mut play = Play::of_solids(map, solids, [0.0; 3]);
    play.wait(0.5);
    let id = play.game.find("moved")[0];
    let blow = Blow {
        amount: 60.0,
        kind: harm::BULLET,
        from: Some(dvec3(300.0, -600.0, 16.0)),
        at: Some(dvec3(300.0, -516.0, 16.0)),
        by: PLAYER,
    };
    play.game.hurt(id, blow);
    play.wait(2.0);
    let pushed = place(&play, "moved").unwrap();
    assert!(pushed.y > -490.0, "{pushed}");

    // The same places, seen from the landmark there.
    let twins = [
        crate_at("double", "-700 200 64", &[]),
        crate_at("other", "-695 0 64", &[]),
        // Only there for whoever begins in that map.
        crate_at("model", "-700 1000 64", &[]),
    ];
    let template: Pairs = &[
        ("classname", "point_template"),
        ("Template01", "model"),
        ("targetname", "start"),
    ];
    let mut entities = vec![LANDMARK_THERE, template];
    entities.extend(twins.iter().map(Vec::as_slice));
    let mut there = there();
    there[0].push([[-1700.0, 400.0, 64.0], [-1500.0, 600.0, 200.0]]);
    for mut after in travel(&dir, &play, || open(&dir, "second", &there, &entities)) {
        let count = |name: &str| after.game.find(name).len();
        assert_eq!(["seen", "double", "other", "model"].map(count), [1; 4]);
        for name in ["hidden", "held", "outside", "brush", "moved"] {
            assert_eq!(count(name), 0, "{name}");
        }
        // The one of the next map has moved instead, and keeps its name.
        let other = place(&after, "other").unwrap();
        assert_close(other, (pushed + SHIFT).to_array(), 0.5);
        after.wait(1.0);
        assert_close(place(&after, "other").unwrap(), other.to_array(), 0.5);
        assert_eq!(after.game.loose_things(), [4, 0]);
    }
}

/// Any distance is right for what is seen. If the map does not tell what that is, 1343 is.
#[test]
fn what_is_far_away_crosses_only_if_it_is_known_to_be_seen() {
    let dir = game();
    let things = [
        crate_at("near", "300 -1300 0", &[]),
        crate_at("far", "300 -1400 0", &[]),
    ];
    let entities = [LANDMARK, &things[0], &things[1]];
    for is_known in [true, false] {
        let mut map = open(&dir, "first", &[vec![floor()]], &entities);
        map.visibility.take_if(|_| !is_known);
        let solids = load(&dir, &map);
        let play = Play::of_solids(map, solids, [0.0; 3]);
        for after in travel(&dir, &play, || {
            open(&dir, "second", &there(), &[LANDMARK_THERE])
        }) {
            let count = |name: &str| after.game.find(name).len();
            assert_eq!(["near", "far"].map(count), [1, usize::from(is_known)]);
        }
    }
}

/// Whatever flies through the exit flies on, and a door stands as far open as it did.
#[test]
fn things_fly_on_and_doors_stay_open() {
    let dir = game();
    let door: Pairs = &[
        ("classname", "prop_door_rotating"),
        ("model", CRATE),
        ("targetname", "door"),
        ("origin", "300 200 0"),
        ("distance", "90"),
        ("speed", "200"),
        ("returndelay", "-1"),
    ];
    let thrown = crate_at("thrown", "300 -200 300", &[]);
    let entities = [LANDMARK, door, &thrown];
    let map = open(&dir, "first", &[vec![floor()]], &entities);
    let solids = load(&dir, &map);
    let mut play = Play::of_solids(map, solids, [0.0; 3]);
    let id = play.game.find("thrown")[0];
    let blow = Blow {
        amount: 60.0,
        kind: harm::BULLET,
        from: Some(dvec3(300.0, -400.0, 16.0)),
        at: None,
        by: PLAYER,
    };
    play.game.signal("door", "Open");
    play.wait(1.5);
    let turned = play.yaw(2);
    assert_near(turned.abs(), 90.0, 1.0);
    // It lies on the floor by now.
    play.game.hurt(id, blow);
    play.wait(0.05);
    let [first, second] = [0.0, 0.02].map(|time| {
        play.wait(time);
        place(&play, "thrown").unwrap()
    });
    let speed = (second - first) / 0.02;
    assert!(speed.length() > 20.0, "{speed}");
    let entities = [LANDMARK_THERE];
    for mut after in travel(&dir, &play, || open(&dir, "second", &there(), &entities)) {
        let first = place(&after, "thrown").unwrap();
        assert_close(first - second, SHIFT.to_array(), 0.5);
        after.wait(0.02);
        let goes = (place(&after, "thrown").unwrap() - first) / 0.02;
        assert!(
            goes.dot(speed) > 0.5 * speed.length_squared(),
            "{goes} {speed}"
        );
        let yaw = |play: &Play| {
            let id = play.game.find("door")[0];
            let mut placed = play.game.placed(1.0);
            let ahead = placed.find(|own| own.id == id).unwrap().turn * DVec3::X;
            ahead.y.atan2(ahead.x).to_degrees()
        };
        assert_near(yaw(&after), turned, 0.5);
        after.game.signal("door", "Close");
        after.wait(1.5);
        assert_near(yaw(&after), 0.0, 0.5);
    }
}

/// They come along by themselves, but the player can have carried them away. Four are needed.
#[test]
fn blocks_of_the_see_saw_that_are_missing_are_put_there() {
    let dir = game();
    let boxes = [
        vec![floor()],
        vec![[[250.0, -50.0, 0.0], [350.0, 50.0, 100.0]]],
    ];
    let named = "global_newgame_spawner_suit";
    let blocks = ["-500 700 64", "-400 700 64"].map(|origin| crate_at(named, origin, &[]));
    let by = "canals_trans_01a02";
    let more: [Pairs; 3] = [
        &[
            ("classname", "info_landmark"),
            ("targetname", by),
            ("origin", "-700 500 64"),
        ],
        &[
            ("classname", "point_template"),
            ("targetname", "start"),
            ("Template01", "global_newgame_spawner_suit"),
            ("spawnflags", "2"),
        ],
        &[
            ("classname", "logic_auto"),
            ("OnNewGame", "start,ForceSpawn,,0,-1"),
        ],
    ];
    let there = [vec![[[-1500.0, 0.0, 0.0], [0.0, 1000.0, 64.0]]]];
    let entities: Vec<Pairs> = more
        .into_iter()
        .chain(blocks.iter().map(Vec::as_slice))
        .collect();
    // In the place of the first one of the next map, and with another name than those there.
    let block = crate_at("other", "500 200 0", &[]);
    let count = |map: &str, comes: bool| {
        let landmark: Pairs = &[
            ("classname", "info_landmark"),
            ("targetname", by),
            ("origin", "300 0 0"),
        ];
        let mut old = vec![landmark, EXIT];
        old.extend(comes.then_some(&block[..]));
        let first = open(&dir, "first", &boxes, &old);
        let solids = load(&dir, &first);
        let play = Play::of_solids(first, solids, [200.0, 0.0, 0.0]);
        let [mut after, _] = travel_by(by, &dir, &play, || open(&dir, map, &there, &entities));
        after.wait(1.0);
        let mut found = after.game.find(named).to_vec();
        found.extend(after.game.find("other"));
        let mut places: Vec<_> = found
            .iter()
            .map(|id| after.game.whereabouts(*id).unwrap().bounds[0])
            .collect();
        places.sort_by(|a, b| a.x.total_cmp(&b.x));
        for (place, x) in places.iter().zip([-516.0, -416.0]) {
            assert_close(*place, [x, 684.0, 64.0], 1.0);
        }
        found.len()
    };
    assert_eq!(
        [count("d1_canals_02", false), count("second", false)],
        [2, 0]
    );
    assert_eq!([count("d1_canals_02", true), count("second", true)], [2, 1]);
    // Whoever begins there gets them once.
    let map = open(&dir, "d1_canals_02", &there, &entities);
    let solids = load(&dir, &map);
    let mut play = Play::of_solids(map, solids, [-700.0, 500.0, 64.0]);
    play.wait(1.0);
    assert_eq!(play.game.find(named).len(), 2);
}

/// `docs/behaviour/vehicles.md`, 1.2. The boat looks like a crate here. Returns the maps after it, reached
/// after so many seconds of driving, or without it if there are none.
fn sail(origin: &str, drives: Option<f64>) -> (Play, [Play; 2]) {
    let dir = game();
    let name = "global_newgame_spawner_airboat";
    let boat: Pairs = &[
        ("classname", AIRBOAT),
        ("model", CRATE),
        ("targetname", name),
        ("origin", origin),
    ];
    // Nobody sees over there from the landmark.
    let walls = [
        [[-2000.0, -1010.0, 0.0], [2000.0, -1000.0, 300.0]],
        [[-1510.0, -2000.0, 0.0], [-1500.0, 2000.0, 300.0]],
    ];
    let boxes = [[&[floor()], &walls[..]].concat()];
    let mut map = open(&dir, "first", &boxes, &[LANDMARK, boat]);
    for place in [[300.0, -1500.0, 16.0], [-1900.0, -100.0, 16.0]] {
        hide(&mut map, place);
    }
    let solids = load(&dir, &map);
    let mut play = Play::of_solids(map, solids, [0.0; 3]);
    play.game.signal(name, "EnableGun");
    play.wait(0.5);
    if let Some(seconds) = drives {
        play.press(50.0, 0.0).wait(2.0);
        assert!(play.game.ridden().is_some());
        assert_eq!(fires(&mut play, 400), 400);
        play.run(look(0.0, 0.0, 1.0), seconds);
    }
    let start: Pairs = &[
        ("classname", "point_template"),
        ("Template01", name),
        ("Template02", "holds"),
        ("targetname", "start"),
    ];
    let holds: Pairs = &[
        ("classname", "phys_constraint"),
        ("targetname", "holds"),
        ("attach1", name),
        ("origin", "-700 -500 64"),
    ];
    let there_too: Pairs = &[
        ("classname", AIRBOAT),
        ("model", CRATE),
        ("targetname", name),
        ("origin", "-700 -500 64"),
    ];
    let entities = [LANDMARK_THERE, start, there_too, holds];
    let after = travel(&dir, &play, || open(&dir, "second", &there(), &entities));
    (play, after)
}

/// In how many of so many steps the gun of the boat fires while the key is held.
fn fires(play: &mut Play, steps: usize) -> usize {
    let shoots = (0..steps).filter(|_| {
        play.game.wants.attack = true;
        play.step(look(-30.0, 90.0, 0.0), false);
        play.game.engines().next().unwrap().1.fires
    });
    shoots.count()
}

fn boats(play: &Play) -> Vec<headwater_game::Placed<'_>> {
    let ids = play.game.find("global_newgame_spawner_airboat");
    let placed = play.game.placed(1.0);
    placed.filter(|own| ids.contains(&own.id)).collect()
}

/// "Переход с катером без объёма": it is there, it is alone, it has its gun, and the player sits in it.
#[test]
fn the_boat_takes_the_player_into_the_next_map() {
    let (before, after) = sail("40 0 0", Some(1.0));
    let speed = before.player.velocity();
    // A crate slides badly.
    assert!(speed.length() > 40.0, "{speed}");
    for mut after in after {
        assert!(after.game.ridden().is_some() && after.player.is_seated());
        let way = after.player.eyes() - before.player.eyes();
        assert_close(way, SHIFT.to_array(), 2.0);
        let way = boats(&after)[0].origin - boats(&before)[0].origin;
        assert_close(way, SHIFT.to_array(), 0.1);
        // Its engine goes on and does not start again.
        after.run(look(0.0, 0.0, 1.0), 0.01);
        assert!(after.game.engines().next().unwrap().1.runs > Some(3.1));
        let starts =
            |event: &Event| matches!(event, Event::Plays(sound) if sound.contains("start"));
        assert!(!after.game.events().iter().any(|(_, event)| starts(event)));
        after.run(look(0.0, 0.0, 1.0), 0.04);
        assert!(after.player.velocity().length() > speed.length());
        assert!(boats(&after)[0].movement.unwrap().0.ends_with("with gun"));
        // The one for whoever begins there does not come too, nor what holds it.
        after.game.signal("start", "ForceSpawn");
        after.wait(0.5);
        assert_eq!(after.game.engines().count(), 1);
        after.run(look(0.0, 0.0, 1.0), 0.5);
        assert!(after.player.velocity().length() > 20.0);
        // What was fired in the map before is gone, but for a short rest.
        let left = fires(&mut after, 300);
        assert!((80..200).contains(&left), "{left}");
        after.press(0.0, 0.0).wait(1.5);
        assert!(!after.player.is_seated());
    }
}

/// Whoever walks out of the map finds it again if it was left near the exit, whatever is between them. Farther
/// away it has to be seen.
#[test]
fn a_boat_near_the_exit_comes_along() {
    for (origin, count) in [("300 -1500 0", 1), ("-1900 -100 0", 0)] {
        let (before, after) = sail(origin, None);
        for after in after {
            assert!(after.game.ridden().is_none());
            assert_eq!(boats(&after).len(), count, "{origin}");
            if count > 0 {
                let way = boats(&after)[0].origin - boats(&before)[0].origin;
                assert_close(way, SHIFT.to_array(), 0.1);
                assert_eq!(boats(&after)[0].movement.unwrap().0, "still with gun");
            }
        }
    }
}

/// A map that the player comes back to knows of whoever had come along when it was left, also of what has taken
/// the place of a thing there. The boat is in one map only, wherever the player goes in it.
#[test]
fn the_boat_goes_there_and_back_and_there_again() {
    let dir = game();
    let boat: Pairs = &[
        ("classname", AIRBOAT),
        ("model", CRATE),
        ("targetname", "boat"),
        ("origin", "40 0 0"),
    ];
    let [here, there_too, thrown] = [
        ("moved", "300 400 0"),
        ("other", "-700 900 64"),
        ("thrown", "300 -300 0"),
    ]
    .map(|(name, origin)| crate_at(name, origin, &[]));
    let open_one = |name: &str| match name {
        "first" => open(
            &dir,
            name,
            &[vec![floor()]],
            &[LANDMARK, boat, &here, &thrown],
        ),
        _ => {
            // Nobody sees behind the wall from the landmark, so what comes to rest there stays there.
            let mut there = there();
            there[0].push([[-1500.0, 300.0, 64.0], [2000.0, 310.0, 400.0]]);
            let mut map = open(&dir, name, &there, &[LANDMARK_THERE, &there_too]);
            hide(&mut map, [-700.0, 200.0, 80.0]);
            map
        }
    };
    let map = open_one("first");
    let solids = load(&dir, &map);
    let mut play = Play::of_solids(map, solids, [0.0; 3]);
    play.wait(0.5);
    play.press(50.0, 0.0).wait(2.0);
    assert!(play.game.ridden().is_some());
    // Who is there besides those of the file, and how it is there.
    let mut left: HashMap<String, (Vec<Entity>, Vec<u8>)> = HashMap::new();
    let mut company = Vec::new();
    let mut now = "first";
    // It flies there and stays where it comes to rest.
    let blow = Blow {
        amount: 60.0,
        kind: harm::BULLET,
        from: Some(dvec3(300.0, -400.0, 16.0)),
        at: None,
        by: PLAYER,
    };
    let id = play.game.find("thrown")[0];
    play.game.hurt(id, blow);
    play.wait(0.05);
    let mut rests = None;
    for next in ["second", "first", "second", "first"] {
        let mut map = open_one(next);
        let count = map.entities.len();
        let exit = Exit {
            map: next.to_owned(),
            landmark: "between".to_owned(),
        };
        let back = left.remove(next);
        let luggage = if let Some((before, state)) = &back {
            add_company(&mut map, before);
            assert!(headwater_game::Game::fits(&map, state), "{next}");
            play.game.pack_again(&exit, &mut map).unwrap()
        } else {
            play.game.pack(&exit, &mut map).unwrap()
        };
        let others = map.entities[count..].to_vec();
        let state = play.game.leave_behind(&luggage).unwrap();
        left.insert(
            now.to_owned(),
            (std::mem::replace(&mut company, others), state),
        );
        let solids = load(&dir, &map);
        let mut player = play.player.clone();
        let eyes = player.eyes();
        let map = map.into();
        let game = if let Some((_, state)) = &back {
            let (timing, arms) = Default::default();
            let own = headwater_game::Game::come_back(
                map, solids, timing, arms, state, &luggage, &player,
            );
            let (game, own) = own.unwrap();
            player = own;
            game
        } else {
            headwater_game::Game::arrive(map, solids, &luggage, &mut player)
        };
        play = Play::in_game(game, player);
        now = next;
        assert!(play.game.ridden().is_some(), "{next}");
        let shift = if next == "second" { SHIFT } else { -SHIFT };
        assert_close(play.player.eyes() - eyes, shift.to_array(), 2.0);
        assert_eq!(play.game.engines().count(), 1, "{next}");
        let crates = ["moved", "other"].map(|name| play.game.find(name).len());
        assert_eq!(crates.iter().sum::<usize>(), 1, "{next}: {crates:?}");
        if next == "second" {
            let came = place(&play, "thrown").unwrap();
            if let Some(rests) = rests {
                assert_close(came - rests, [0.0; 3], 0.01);
            }
            play.wait(2.0);
            let stays = place(&play, "thrown").unwrap();
            assert_eq!(
                stays.distance(came) > 1.0,
                rests.is_none(),
                "{came} {stays}"
            );
            rests = Some(stays);
        }
        play.wait(0.3);
    }
}

/// `docs/behaviour/map-logic.md`, 2.7: what a signal has added to a thing goes on with it, as often as is left.
#[test]
fn a_connection_that_was_added_crosses_with_its_thing() {
    let dir = game();
    let auto: Pairs = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "near,AddOutput,OnUser1 ear:Twice::0:2,0,-1"),
        (
            "OnMapSpawn",
            "near,AddOutput,OnUser1 !self:FireUser2::0.25:-1,0,-1",
        ),
        ("OnMapSpawn", "near,FireUser1,,0.1,-1"),
    ];
    let near = crate_at("near", "300 90 0", &[("OnUser2", "ear,Always,,0,-1")]);
    let map = open(&dir, "first", &[vec![floor()]], &[LANDMARK, auto, &near]);
    let solids = load(&dir, &map);
    let mut play = Play::of_solids(map, solids, [0.0; 3]);
    play.wait(0.5);
    let counts = |play: &Play| [play.count("ear.twice()"), play.count("ear.always()")];
    assert_eq!(counts(&play), [1, 1]);
    let use_it = |play: &mut Play| {
        for _ in 0..2 {
            play.game.signal("near", "FireUser1");
            play.wait(0.2);
        }
        // Its own delay comes along too.
        assert_eq!(play.count("ear.always()"), 1);
        play.wait(0.3);
    };
    for mut after in travel(&dir, &play, || {
        open(&dir, "second", &there(), &[LANDMARK_THERE])
    }) {
        use_it(&mut after);
        assert_eq!(counts(&after), [1, 2]);
        // And once more: what is used up does not come again.
        for mut last in travel(&dir, &after, || {
            open(&dir, "third", &[vec![floor()]], &[LANDMARK])
        }) {
            use_it(&mut last);
            assert_eq!(counts(&last), [0, 2]);
        }
    }
}
