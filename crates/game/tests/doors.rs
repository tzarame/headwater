//! Doors, buttons, wheels, walls that come and go, and the use key. `docs/behaviour/map-logic.md`,
//! sections 3.4 to 3.7, 3.10 and 7; scenarios "Дверь перед игроком" and "Дверь упёрлась в игрока".

mod common;

use common::{Boxes, IDLE, Play, assert_close, assert_near, floor, look, text, walk};
use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Map;
use headwater_movement::PLACEHOLDERS;
use headwater_test_game::map_of_boxes;
use headwater_world::placement;
use headwater_world::solid::EntityShape;

const HALF: f64 = PLACEHOLDERS.width / 2.0;
const DOOR: (&str, &str) = ("classname", "func_door");
const AUTO: (&str, &str) = ("classname", "logic_auto");
const MODEL: (&str, &str) = ("model", "*1");

/// All outputs of doors as signals to `a`.
const REPORTS: [(&str, &str); 6] = [
    ("OnOpen", "a,Open,,0,-1"),
    ("OnFullyOpen", "a,FullyOpen,,0,-1"),
    ("OnClose", "a,Close,,0,-1"),
    ("OnFullyClosed", "a,FullyClosed,,0,-1"),
    ("OnBlockedOpening", "a,BlockedOpening,,0,-1"),
    ("OnBlockedClosing", "a,BlockedClosing,,0,-1"),
];

/// A wall across the way with a gap from y = -32 to 32, closed by a door 10 thick.
fn wall() -> Boxes {
    vec![
        [[100.0, -400.0, 0.0], [110.0, -32.0, 200.0]],
        [[100.0, 32.0, 0.0], [110.0, 400.0, 200.0]],
        [[100.0, -32.0, 112.0], [110.0, 32.0, 200.0]],
    ]
}

fn leaf() -> Boxes {
    vec![[[100.0, -32.0, 0.0], [110.0, 32.0, 112.0]]]
}

type Pairs = Vec<(&'static str, &'static str)>;

fn door(pairs: &[(&'static str, &'static str)]) -> Pairs {
    let mut all = vec![DOOR, MODEL, ("targetname", "door"), ("movedir", "0 90 0")];
    all.retain(|(key, _)| !pairs.iter().any(|(other, _)| other == key));
    all.extend(pairs);
    all.extend(REPORTS);
    all
}

/// The door of the wall with these keys, and signals to it: input, parameter and time.
fn doorway(feet: [f64; 3], pairs: &[(&'static str, &'static str)], signals: &[&str]) -> Play {
    let told: Vec<_> = signals
        .iter()
        .map(|signal| format!("door,{signal},-1"))
        .collect();
    let mut auto = vec![AUTO];
    auto.extend(told.iter().map(|signal| ("OnMapSpawn", signal.as_str())));
    Play::new(feet, wall(), &[leaf()], &[&door(pairs), &auto])
}

fn told(play: &Play) -> [usize; 6] {
    [
        "open",
        "fullyopen",
        "close",
        "fullyclosed",
        "blockedopening",
        "blockedclosing",
    ]
    .map(|name| play.count(&format!("a.{name}()")))
}

/// Scenario "Дверь перед игроком".
#[test]
fn the_use_key_opens_a_door_and_the_way_is_free() {
    let mut play = doorway(
        [40.0, 0.0, 0.0],
        &[("spawnflags", "256"), ("wait", "2")],
        &[],
    );
    // Closed, it stops the player.
    play.run(walk(0.0), 1.0);
    assert_near(play.player.feet().x + HALF, 100.0, 0.1);
    // Too far to the side, then in front of it.
    play.press(0.0, 80.0);
    assert_eq!(told(&play), [0; 6]);
    play.press(0.0, 0.0).wait(0.3);
    assert_close(play.shift(1), [0.0, 31.0, 0.0], 1.1);
    play.wait(0.5);
    assert_eq!(told(&play), [1, 1, 0, 0, 0, 0]);
    assert_close(play.shift(1), [0.0, 64.0, 0.0], 1e-9);
    play.run(walk(0.0), 0.9);
    assert!(play.player.feet().x > 140.0, "{}", play.player.feet());
    // It closes by itself after two seconds, where it was at first.
    play.wait(2.5);
    assert_eq!(told(&play), [1, 1, 1, 1, 0, 0]);
    assert_close(play.shift(1), [0.0; 3], 1e-9);
}

#[test]
fn a_door_that_is_locked_or_not_made_for_hands_stays() {
    for (flags, signals) in [("2304", &[][..]), ("0", &[]), ("256", &["Lock,,0"])] {
        let mut play = doorway([70.0, 0.0, 0.0], &[("spawnflags", flags)], signals);
        play.wait(0.1).press(0.0, 0.0).wait(1.0);
        assert_eq!(told(&play), [0; 6], "{flags}");
    }
    // Neither do signals open it before it is unlocked. Then they do. They close it all the same.
    let signals = [
        "Open,,0",
        "Toggle,,0",
        "Unlock,,0.5",
        "Open,,0.6",
        "Lock,,2",
        "Toggle,,2.1",
        "Close,,2.5",
    ];
    let mut play = doorway(
        [0.0; 3],
        &[("spawnflags", "2048"), ("wait", "-1")],
        &signals,
    );
    play.wait(0.55);
    assert_eq!(told(&play), [0; 6]);
    play.wait(1.9);
    assert_eq!(told(&play), [1, 1, 0, 0, 0, 0]);
    play.wait(3.0);
    assert_eq!(told(&play), [1, 1, 1, 1, 0, 0]);
}

#[test]
fn doors_go_as_far_as_the_map_says() {
    // Direction, lip, where it goes.
    for (direction, lip, end) in [
        ("0 90 0", "0", [0.0, 64.0, 0.0]),
        ("0 90 0", "4", [0.0, 60.0, 0.0]),
        ("0 270 0", "-6", [0.0, -70.0, 0.0]),
        ("-90 0 0", "0", [0.0, 0.0, 112.0]),
        // More than its height: it goes the other way.
        ("90 0 0", "202", [0.0, 0.0, 90.0]),
    ] {
        let keys = [("movedir", direction), ("lip", lip), ("wait", "-1")];
        let mut play = doorway([0.0; 3], &keys, &["Open,,0"]);
        play.wait(3.0);
        assert_close(play.shift(1), end, 1e-6);
        assert_eq!(told(&play), [1, 1, 0, 0, 0, 0]);
    }
    // Bit 1: it begins open, and `Close` brings it to where the map has it. Then its ends have each
    // other's names.
    let keys = [("spawnflags", "1"), ("wait", "-1")];
    let mut play = doorway([0.0; 3], &keys, &["Close,,0.5"]);
    assert_close(play.shift(1), [0.0, 64.0, 0.0], 1e-9);
    play.wait(0.4);
    assert_eq!(told(&play), [0; 6]);
    play.wait(1.0);
    assert_close(play.shift(1), [0.0; 3], 1e-9);
    assert_eq!(told(&play), [0, 1, 1, 0, 0, 0]);
}

#[test]
fn speed_waiting_and_switching_follow_the_keys() {
    let keys = [("speed", "32"), ("wait", "0.5")];
    let mut play = doorway([0.0; 3], &keys, &["Open,,0", "SetSpeed,128,2.2"]);
    play.wait(6.0);
    let time = |play: &Play, name: &str| play.heard(&format!("a.{name}()"))[0];
    assert_near(time(&play, "fullyopen") - time(&play, "open"), 2.0, 0.02);
    assert_near(time(&play, "close") - time(&play, "fullyopen"), 0.5, 0.02);
    assert_near(time(&play, "fullyclosed") - time(&play, "close"), 0.5, 0.02);
    // Bit 32: does not close by itself, but with the key that opened it.
    let keys = [("spawnflags", "288"), ("wait", "0.5")];
    let mut play = doorway([70.0, 0.0, 0.0], &keys, &[]);
    play.press(0.0, 0.0).wait(3.0);
    assert_eq!(told(&play), [1, 1, 0, 0, 0, 0]);
    // Slid into the wall it can only be reached there, so with a signal.
    let mut play = doorway([0.0; 3], &keys, &["Toggle,,0", "Toggle,,1", "Close,,3"]);
    play.wait(4.0);
    assert_eq!(told(&play), [1, 1, 1, 1, 0, 0]);
    // Half open it turns around at once.
    let mut play = doorway([0.0; 3], &keys, &["Open,,0", "Close,,0.3", "Open,,0.5"]);
    play.wait(0.45);
    assert!((1.0..25.0).contains(&play.shift(1).y), "{}", play.shift(1));
    play.wait(2.0);
    assert_eq!(told(&play), [2, 1, 1, 0, 0, 0]);
}

#[test]
fn some_doors_open_when_touched_and_others_let_everybody_through() {
    let mut play = doorway([0.0; 3], &[("spawnflags", "1024"), ("wait", "-1")], &[]);
    play.run(walk(0.0), 2.5);
    assert_eq!(told(&play)[0], 1);
    assert!(play.player.feet().x > 130.0);
    for flags in ["4", "8"] {
        let mut play = doorway([0.0; 3], &[("spawnflags", flags)], &[]);
        play.run(walk(0.0), 1.5);
        assert!(play.player.feet().x > 130.0);
        assert_eq!(told(&play), [0; 6]);
        assert_eq!(play.seen(1).len(), 1);
    }
}

/// Scenario "Дверь упёрлась в игрока".
#[test]
fn a_closing_door_pushes_the_player_out_or_goes_back() {
    // In the gap, where the door presses against the frame.
    let keys = [("spawnflags", "1"), ("wait", "-1")];
    let mut play = doorway([105.0, 0.0, 0.0], &keys, &["Close,,0.5"]);
    play.wait(2.0);
    // It began open, so these two are the other way round.
    let [open, fully_closed, close, fully_open, _, blocked] = told(&play);
    assert_eq!(
        [open, fully_open, close, fully_closed, blocked],
        [1, 1, 1, 0, 1]
    );
    // A door goes in steps of one unit here, so there can be that much room.
    assert_near(play.player.feet().y - HALF, -31.5, 0.6);
    assert_close(play.shift(1), [0.0, 64.0, 0.0], 1e-9);
    // It tries again until the player has left, and says once that it is closed.
    play.wait(5.0);
    let [_, fully_closed, .., blocked] = told(&play);
    assert!(fully_closed == 0 && blocked >= 3, "{blocked}");
    play.run(walk(0.0), 1.0).wait(8.0);
    assert_eq!(told(&play)[1], 1);
    assert_close(play.shift(1), [0.0; 3], 1e-9);
    // One that is told to press on waits for the player to leave. It says so once.
    let keys = [
        ("spawnflags", "1"),
        ("wait", "-1"),
        ("forceclosed", "1"),
        ("dmg", "5"),
    ];
    let mut play = doorway([105.0, 0.0, 0.0], &keys, &["Close,,0.5"]);
    play.wait(2.0);
    assert_eq!(told(&play), [0, 0, 1, 0, 0, 1]);
    play.run(walk(0.0), 1.0);
    assert_eq!(told(&play), [0, 1, 1, 0, 0, 1]);
    assert_close(play.shift(1), [0.0; 3], 1e-9);

    // Somebody who stands freely is only moved aside.
    let slab: Boxes = vec![[[0.0, 0.0, 0.0], [40.0, 10.0, 100.0]]];
    let mut play = Play::new(
        [20.0, 40.0, 0.0],
        Vec::new(),
        &[slab],
        &[
            &door(&[("lip", "-90"), ("wait", "-1")]),
            &[AUTO, ("OnMapSpawn", "door,Open,,0,-1")],
        ],
    );
    play.wait(2.0);
    assert_eq!(told(&play), [1, 1, 0, 0, 0, 0]);
    assert_near(play.player.feet().y, 110.0 + HALF, 0.1);

    // A gate from above onto the head.
    let mut play = doorway(
        [105.0, 0.0, 0.0],
        &[("movedir", "-90 0 0"), ("spawnflags", "1"), ("wait", "-1")],
        &["Close,,0.1"],
    );
    play.wait(1.8);
    assert_eq!(told(&play), [1, 0, 1, 1, 0, 1]);
}

const ROTATING: (&str, &str) = ("classname", "func_door_rotating");

/// A leaf from the hinge at (100, -32) along y, 4 thick, in its own space.
fn swinging(feet: [f64; 3], pairs: &[(&'static str, &'static str)], signals: &[&str]) -> Play {
    let told: Vec<_> = signals
        .iter()
        .map(|signal| format!("door,{signal},-1"))
        .collect();
    let mut auto = vec![AUTO];
    auto.extend(told.iter().map(|signal| ("OnMapSpawn", signal.as_str())));
    let mut keys = door(&[ROTATING, ("origin", "100 -32 0"), ("wait", "-1")]);
    keys.retain(|(key, _)| !pairs.iter().any(|(other, _)| other == key));
    keys.extend(pairs);
    let leaf = vec![[[-2.0, 0.0, 0.0], [2.0, 64.0, 112.0]]];
    Play::new(feet, Vec::new(), &[leaf], &[&keys, &auto])
}

#[test]
fn a_swinging_door_opens_away_from_the_player() {
    let use_door = ("spawnflags", "256");
    // Around +90 degrees the leaf goes to -x, where the player of the first case stands.
    for (x, yaw, angle) in [(40.0, 0.0, -90.0), (160.0, 180.0, 90.0)] {
        let mut play = swinging([x, 0.0, 0.0], &[use_door], &[]);
        play.press(0.0, yaw).wait(2.0);
        assert_near(play.yaw(1), angle, 1e-6);
        assert_eq!(told(&play), [1, 1, 0, 0, 0, 0]);
        // Only in one direction with bit 16, in the other one with bit 2.
        for (flags, angle) in [("272", 90.0), ("274", -90.0)] {
            // Far enough to the side to be out of the way.
            let feet = [x, 20.0, 0.0];
            let mut play = swinging(feet, &[("spawnflags", flags)], &[]);
            play.press(0.0, yaw).wait(2.0);
            assert_near(play.yaw(1), angle, 1e-6);
        }
    }
    // A signal opens it to its usual side, wherever the player is.
    for x in [40.0, 160.0] {
        let keys = [("distance", "60"), ("speed", "30")];
        let mut play = swinging([x, 300.0, 0.0], &keys, &["Open,,0"]);
        play.wait(1.01);
        assert_near(play.yaw(1), 30.0, 0.4);
        play.wait(2.0);
        assert_near(play.yaw(1), 60.0, 1e-6);
    }
    // Around another axis.
    let mut play = swinging([300.0, 0.0, 0.0], &[("spawnflags", "64")], &["Open,,0"]);
    play.wait(2.0);
    let up = play.seen(1)[0].turn * DVec3::Y;
    assert_close(up, [0.0, 0.0, 1.0], 1e-6);
}

/// `prop_door_rotating` with a leaf 48 wide and 4 thick, given like that of a model.
fn model_door(feet: [f64; 3], pairs: &[(&'static str, &'static str)], signals: &[&str]) -> Play {
    let told: Vec<_> = signals
        .iter()
        .map(|signal| format!("door,{signal},-1"))
        .collect();
    let mut auto = vec![AUTO];
    auto.extend(told.iter().map(|signal| ("OnMapSpawn", signal.as_str())));
    let mut keys = vec![
        ("classname", "prop_door_rotating"),
        ("model", "models/leaf.mdl"),
        ("targetname", "door"),
        ("origin", "100 0 0"),
        ("returndelay", "-1"),
        ("distance", "0"),
    ];
    keys.retain(|(key, _)| !pairs.iter().any(|(other, _)| other == key));
    keys.extend(pairs);
    keys.extend(REPORTS);
    let shape = |map: &Map| {
        let corner = |n: usize| {
            let pick =
                |axis: usize, low: f64, high: f64| if n >> axis & 1 == 0 { low } else { high };
            DVec3::new(pick(0, -2.0, 2.0), pick(1, -48.0, 0.0), pick(2, 0.0, 108.0))
        };
        vec![EntityShape {
            entity: 1,
            pieces: vec![(0..8).map(corner).collect()],
            place: placement::exact(&map.entities[1]),
            is_solid: true,
            stands: false,
        }]
    };
    Play::with_shapes(feet, Vec::new(), &[], &[&keys, &auto], shape, true)
}

#[test]
fn a_door_that_is_a_model_opens_for_hands_and_signals() {
    for (x, yaw, angle) in [(50.0, 0.0, 90.0), (150.0, 180.0, -90.0)] {
        let feet = [x, -24.0, 0.0];
        let mut play = model_door(feet, &[], &[]);
        play.run(walk(yaw), 1.0);
        assert_near((play.player.feet().x - 100.0).abs(), 2.0 + HALF, 0.1);
        play.press(0.0, yaw).wait(2.0);
        assert_near(play.yaw(1), angle, 1e-6);
        assert_eq!(told(&play)[..4], [1, 1, 0, 0]);
        // Through the open door, and the key does not close it without bit 8192.
        play.press(0.0, yaw).wait(0.5);
        play.run(walk(yaw), 1.0);
        assert!((play.player.feet().x - x).abs() > 100.0);
        assert_eq!(told(&play)[..4], [1, 1, 0, 0]);
    }
    let shut = |flags: &'static str| {
        let mut play = model_door([60.0, -24.0, 0.0], &[("spawnflags", flags)], &[]);
        play.press(0.0, 0.0).wait(1.0);
        told(&play)[0]
    };
    assert_eq!([shut("0"), shut("2048"), shut("32768")], [1, 0, 0]);
    // With that bit it does.
    let mut play = model_door([60.0, -24.0, 0.0], &[("spawnflags", "8192")], &[]);
    play.press(0.0, 0.0).wait(1.5);
    play.press(0.0, 15.0).wait(1.5);
    assert_eq!(told(&play), [1, 1, 1, 1, 0, 0]);
    assert_near(play.yaw(1), 0.0, 1e-6);
}

#[test]
fn where_a_door_that_is_a_model_begins() {
    let yaw = |keys: &[(&'static str, &'static str)], signals: &[&str]| {
        let mut play = model_door([-300.0, 0.0, 0.0], keys, signals);
        let start = play.yaw(1);
        play.wait(2.0);
        [start, play.yaw(1)]
    };
    let assert_yaws = |yaws: [f64; 2], expected: [f64; 2]| {
        assert_near(yaws[0], expected[0], 1e-4);
        assert_near(yaws[1], expected[1], 1e-4);
    };
    assert_yaws(yaw(&[("spawnpos", "1")], &["Close,,0"]), [90.0, 0.0]);
    assert_yaws(yaw(&[("spawnpos", "2")], &["Close,,0"]), [-90.0, 0.0]);
    assert_yaws(yaw(&[("spawnflags", "1")], &[]), [90.0, 90.0]);
    let ajar = [
        ("spawnpos", "3"),
        ("angles", "0 270 0"),
        ("ajarangles", "0 255 0"),
    ];
    assert_yaws(yaw(&ajar, &[]), [-105.0, -105.0]);
    assert_yaws(yaw(&ajar, &["Close,,0"]), [-105.0, -90.0]);
    assert_yaws(yaw(&ajar, &["Open,,0"]), [-105.0, 0.0]);
    let far = [("distance", "-60"), ("speed", "300")];
    assert_yaws(yaw(&far, &["Open,,0"]), [0.0, -60.0]);
    assert_yaws(
        yaw(&far, &["SetRotationDistance,45,0", "Open,,0"]),
        [0.0, 45.0],
    );
    assert_yaws(yaw(&[], &["OpenAwayFrom,!player,0"]), [0.0, 90.0]);
    // It comes back after a while.
    assert_yaws(yaw(&[("returndelay", "0.1")], &["Open,,0"]), [0.0, 0.0]);
    // One that turns and starts open calls its ends what they are.
    let mut play = model_door([0.0; 3], &[("spawnpos", "1")], &["Close,,0"]);
    play.wait(2.0);
    assert_eq!(told(&play)[..4], [0, 0, 1, 1]);
}

#[test]
fn what_hangs_on_a_door_that_starts_open_is_turned_with_it() {
    let mut keys = door(&[ROTATING, ("origin", "0 0 0")]);
    keys.extend([("spawnpos", "1"), ("distance", "-45")]);
    let plank = [
        ("classname", "func_brush"),
        ("model", "*2"),
        ("origin", "0 -100 0"),
        ("parentname", "door"),
    ];
    let leaf = vec![[[-2.0, 0.0, 0.0], [2.0, 64.0, 112.0]]];
    let shapes = [leaf.clone(), leaf];
    let mut play = Play::new([300.0, 0.0, 0.0], Vec::new(), &shapes, &[&keys, &plank]);
    play.wait(0.1);
    assert_near(play.yaw(2), -45.0, 1e-6);
    // Around the hinge of the door in the middle of the map, and not around its own origin.
    assert_close(play.shift(2), [0.0; 3], 1e-6);
}

fn button(pairs: &[(&'static str, &'static str)], signals: &[&str]) -> Play {
    let told: Vec<_> = signals
        .iter()
        .map(|signal| format!("button,{signal},-1"))
        .collect();
    let mut auto = vec![AUTO];
    auto.extend(told.iter().map(|signal| ("OnMapSpawn", signal.as_str())));
    let mut keys = vec![
        ("classname", "func_button"),
        MODEL,
        ("targetname", "button"),
        ("speed", "10"),
        ("OnPressed", "a,Pressed,,0,-1"),
        ("OnUseLocked", "a,Locked,,0,-1"),
        ("OnIn", "a,In,,0,-1"),
        ("OnOut", "a,Out,,0,-1"),
    ];
    keys.extend(pairs);
    let knob = vec![[[60.0, -10.0, 50.0], [65.0, 10.0, 70.0]]];
    Play::new([20.0, 0.0, 0.0], Vec::new(), &[knob], &[&keys, &auto])
}

fn pressed(play: &Play) -> [usize; 4] {
    ["pressed", "locked", "in", "out"].map(|name| play.count(&format!("a.{name}()")))
}

#[test]
fn buttons_go_in_wait_and_come_back() {
    // Its way is 5 long and takes half a second.
    let mut play = button(&[("spawnflags", "1024"), ("wait", "1")], &[]);
    play.press(0.0, 0.0).wait(0.2);
    assert_eq!(pressed(&play), [1, 0, 0, 0]);
    // Not again before it is back.
    play.press(0.0, 0.0).wait(0.5).press(0.0, 0.0);
    assert_eq!(pressed(&play), [1, 0, 1, 0]);
    assert_close(play.shift(1), [5.0, 0.0, 0.0], 1e-9);
    play.wait(1.6);
    assert_eq!(pressed(&play), [1, 0, 1, 1]);
    play.press(0.0, 0.0);
    assert_eq!(pressed(&play)[0], 2);

    // One that does not move, as most in the game.
    let mut play = button(&[("spawnflags", "1025"), ("wait", "0.5")], &["Press,,0"]);
    play.wait(0.1);
    assert_eq!(pressed(&play), [1, 0, 1, 0]);
    play.wait(1.0);
    assert_eq!(pressed(&play), [1, 0, 1, 1]);
    assert_eq!(play.shift(1).length(), 0.0);
    // With -1 it stays in. As a switch it comes back when it is pressed again.
    for (flags, expected) in [("1025", [1, 0, 1, 0]), ("1057", [2, 0, 1, 1])] {
        let mut play = button(&[("spawnflags", flags), ("wait", "-1")], &[]);
        play.press(0.0, 0.0).wait(1.0).press(0.0, 0.0).wait(1.0);
        assert_eq!(pressed(&play), expected);
    }
    let mut play = button(&[("spawnflags", "3073"), ("wait", "1")], &["Unlock,,1"]);
    play.press(0.0, 0.0);
    assert_eq!(pressed(&play), [0, 1, 0, 0]);
    play.wait(1.0).press(0.0, 0.0);
    assert_eq!(pressed(&play), [1, 1, 1, 0]);
}

/// The lever on `d1_town_03` turns by 15 degrees, and only when a trigger has unlocked it.
#[test]
fn a_lever_turns_and_reports_like_a_button() {
    let auto = [AUTO, ("OnMapSpawn", "lever,Unlock,,1,-1")];
    let lever: &[(&str, &str)] = &[
        ("classname", "func_rot_button"),
        MODEL,
        ("targetname", "lever"),
        ("spawnflags", "3073"),
        ("distance", "15"),
        ("speed", "30"),
        ("wait", "-1"),
        ("OnPressed", "a,Pressed,,0,-1"),
        ("OnUseLocked", "a,Locked,,0,-1"),
        ("OnIn", "a,In,,0,-1"),
        ("OnOut", "a,Out,,0,-1"),
    ];
    let knob = vec![[[60.0, -10.0, 50.0], [65.0, 10.0, 70.0]]];
    let mut play = Play::new([20.0, 0.0, 0.0], Vec::new(), &[knob], &[lever, &auto]);
    play.press(0.0, 0.0).wait(0.9);
    assert_eq!((pressed(&play), play.yaw(1)), ([0, 1, 0, 0], 0.0));
    play.wait(0.2).press(0.0, 0.0).wait(0.3);
    assert_eq!(pressed(&play), [1, 1, 0, 0]);
    play.wait(0.3);
    assert_eq!(pressed(&play), [1, 1, 1, 0]);
    assert_near(play.yaw(1), 15.0, 0.1);
}

#[test]
fn the_use_key_reaches_only_so_far_and_not_through_walls() {
    let try_from = |x: f64, walls: Boxes| {
        let knob = vec![[[200.0, -10.0, 50.0], [205.0, 10.0, 70.0]]];
        let keys: &[(&str, &str)] = &[
            ("classname", "func_button"),
            MODEL,
            ("spawnflags", "1025"),
            ("wait", "0"),
            ("OnPressed", "a,Pressed,,0,-1"),
        ];
        let mut play = Play::new([x, 0.0, 0.0], walls, &[knob], &[keys]);
        play.press(0.0, 0.0);
        // Holding the key is one press.
        for _ in 0..50 {
            play.step(look(0.0, 0.0, 0.0), true);
        }
        play.count("a.pressed()")
    };
    assert_eq!(try_from(101.0, Vec::new()), 2);
    assert_eq!(try_from(99.0, Vec::new()), 0);
    let wall = |x: f64| vec![[[x, -50.0, 0.0], [x + 5.0, 50.0, 100.0]]];
    assert_eq!(try_from(130.0, wall(150.0)), 0);
    // A handle that is sunk a little into something can be reached.
    assert_eq!([194.0, 197.0].map(|x| try_from(130.0, wall(x))), [0, 2]);
}

/// The buttons of the Combine lie in the body of a model, like the one of the lock on `d1_canals_08`.
#[test]
fn the_use_key_reaches_a_button_in_its_model_and_not_one_behind_it() {
    let presses = |class: &str, [near, far]: [f64; 2]| {
        let button: &[(&str, &str)] = &[
            ("classname", "func_button"),
            MODEL,
            ("spawnflags", "1025"),
            ("wait", "0"),
            ("OnPressed", "a,Pressed,,0,-1"),
        ];
        // The bit is for a door that does not open for hands.
        let case: &[(&str, &str)] = &[
            ("classname", class),
            ("model", "x.mdl"),
            ("spawnflags", "32768"),
        ];
        let models = [
            vec![floor()],
            vec![[[70.0, -10.0, 50.0], [80.0, 10.0, 70.0]]],
        ];
        let map = Map::read(&map_of_boxes(&models, &text(&[button, case])).encode()).unwrap();
        let ys = [-20.0, 20.0].into_iter();
        let corners =
            ys.flat_map(|y| [40.0, 80.0].map(|z| [near, far].map(|x| DVec3::new(x, y, z))));
        let shape = EntityShape {
            entity: 2,
            pieces: vec![corners.flatten().collect()],
            place: DAffine3::IDENTITY,
            is_solid: true,
            stands: false,
        };
        let mut play = Play::with_map(map, [0.0; 3], |_| vec![shape], true);
        play.press(0.0, 0.0).press(0.0, 0.0);
        // It stops the player as before.
        let feet = play.run(look(0.0, 0.0, 1.0), 2.0).player.feet().x;
        assert_near(feet, near - HALF, 0.1);
        play.count("a.pressed()")
    };
    assert_eq!(presses("prop_dynamic", [60.0, 90.0]), 2);
    assert_eq!(presses("prop_dynamic", [50.0, 65.0]), 0);
    assert_eq!(presses("prop_door_rotating", [60.0, 90.0]), 0);
}

/// The tank on `d2_prison_01` stands before the way out until the map breaks it.
#[test]
fn a_signal_breaks_a_prop_that_never_moves() {
    let tank = [
        ("classname", "prop_dynamic"),
        ("model", "models/tank.mdl"),
        ("targetname", "tank"),
        ("solid", "6"),
        ("OnBreak", "a,Broken,,0,-1"),
    ];
    let start = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "tank,Break,,2,-1"),
    ];
    let map = Map::read(&map_of_boxes(&[vec![floor()]], &text(&[&tank, &start])).encode()).unwrap();
    let corners = [-60.0, 60.0].into_iter();
    let corners =
        corners.flat_map(|y| [0.0, 90.0].map(|z| [100.0, 200.0].map(|x| DVec3::new(x, y, z))));
    let shape = EntityShape {
        entity: 1,
        pieces: vec![corners.flatten().collect()],
        place: DAffine3::IDENTITY,
        is_solid: true,
        stands: false,
    };
    let mut play = Play::with_map(map, [0.0; 3], |_| vec![shape], true);
    let ahead = look(0.0, 0.0, 1.0);
    let feet = play.run(ahead, 1.8).player.feet().x;
    assert_near(feet, 100.0 - HALF, 0.1);
    let feet = play.run(ahead, 2.0).player.feet().x;
    assert!(feet > 250.0, "{feet}");
    assert_eq!(play.count("a.broken()"), 1);
}

#[test]
fn a_wheel_turns_while_it_is_held_and_moves_a_gate() {
    let play = |flags: &'static str| {
        let wheel = vec![[[-2.0, -10.0, -10.0], [2.0, 10.0, 10.0]]];
        let gate = vec![[[300.0, -10.0, 0.0], [310.0, 10.0, 100.0]]];
        Play::new(
            [20.0, 0.0, 0.0],
            Vec::new(),
            &[wheel, gate],
            &[
                &[
                    ("classname", "momentary_rot_button"),
                    MODEL,
                    ("origin", "62 0 60"),
                    ("spawnflags", flags),
                    ("distance", "180"),
                    ("speed", "90"),
                    ("returnspeed", "45"),
                    ("Position", "gate,SetPosition,,0,-1"),
                ],
                &[
                    ("classname", "func_movelinear"),
                    ("targetname", "gate"),
                    ("model", "*2"),
                    ("movedir", "-90 0 0"),
                    ("movedistance", "80"),
                    ("speed", "1000"),
                    ("OnFullyOpen", "a,Open,,0,-1"),
                    ("OnFullyClosed", "a,Closed,,0,-1"),
                ],
            ],
        )
    };
    let hold = |play: &mut Play, seconds: f64| {
        for _ in 0..(seconds * 100.0) as usize {
            play.step(IDLE, true);
        }
    };
    let mut first = play("1024");
    hold(&mut first, 1.0);
    assert_close(first.shift(2), [0.0, 0.0, 40.0], 2.0);
    hold(&mut first, 1.5);
    assert_close(first.shift(2), [0.0, 0.0, 80.0], 1e-9);
    assert_eq!([first.count("a.open()"), first.count("a.closed()")], [1, 0]);
    first.wait(5.0);
    assert_close(first.shift(2), [0.0; 3], 1e-9);
    assert_eq!([first.count("a.open()"), first.count("a.closed()")], [1, 1]);
    // Bit 32: it stays as it is left.
    let mut second = play("1056");
    hold(&mut second, 1.0);
    // The last signal is still on its way to the gate.
    let left = second.wait(0.05).shift(2);
    second.wait(3.0);
    assert!(left.z > 30.0);
    assert_eq!(second.shift(2), left);
}

#[test]
fn walls_come_and_go_but_never_around_the_player() {
    let brush = |solidity: &'static str, disabled: &'static str, signals: &[&str]| {
        let told: Vec<_> = signals
            .iter()
            .map(|signal| format!("wall,{signal},-1"))
            .collect();
        let mut auto = vec![AUTO];
        auto.extend(told.iter().map(|signal| ("OnMapSpawn", signal.as_str())));
        let keys: &[(&str, &str)] = &[
            ("classname", "func_brush"),
            ("targetname", "wall"),
            MODEL,
            ("Solidity", solidity),
            ("StartDisabled", disabled),
        ];
        let wall = vec![[[60.0, -50.0, 0.0], [80.0, 50.0, 100.0]]];
        Play::new([0.0; 3], Vec::new(), &[wall], &[keys, &auto])
    };
    let state = |play: &mut Play| {
        let stops = play.run(walk(0.0), 1.0).player.feet().x < 60.0;
        (play.seen(1).len() == 1, stops)
    };
    assert_eq!(state(&mut brush("0", "0", &[])), (true, true));
    assert_eq!(state(&mut brush("0", "1", &[])), (false, false));
    assert_eq!(state(&mut brush("1", "0", &[])), (true, false));
    assert_eq!(state(&mut brush("2", "1", &[])), (false, true));
    assert_eq!(state(&mut brush("0", "0", &["Disable,,0"])), (false, false));
    assert_eq!(state(&mut brush("0", "1", &["Toggle,,0"])), (true, true));
    assert_eq!(state(&mut brush("0", "0", &["Kill,,0"])), (false, false));

    // It appears where the player stands, and stops the player only from outside.
    let mut play = brush("0", "1", &["Enable,,1"]);
    play.run(walk(0.0), 0.55).wait(1.0);
    assert_near(play.player.feet().x, 70.0, 15.0);
    assert_eq!(play.seen(1).len(), 1);
    play.run(walk(0.0), 0.6).run(walk(180.0), 1.0);
    assert_near(play.player.feet().x, 80.0 + HALF, 0.1);
}

#[test]
fn walls_that_are_only_for_others_never_stop_the_player() {
    const SOLID: u8 = 0x1;
    const MONSTERCLIP: u32 = 0x20000;
    let wall: Boxes = vec![[[60.0, -50.0, 0.0], [80.0, 50.0, 100.0]]];
    let text = common::text(&[
        &[
            ("classname", "func_brush"),
            ("targetname", "wall"),
            MODEL,
            ("Solidity", "2"),
        ],
        &[
            AUTO,
            ("OnMapSpawn", "wall,Disable,,0,-1"),
            ("OnMapSpawn", "wall,Enable,,0.1,-1"),
        ],
    ]);
    let mut file = headwater_test_game::map_of_boxes(&[vec![common::floor()], wall], &text);
    let last = file.lumps[18].last_chunk_mut::<4>().unwrap();
    assert_eq!(last[0], SOLID);
    *last = MONSTERCLIP.to_le_bytes();
    let mut play = Play::of_map(&file, [0.0; 3], |_| Vec::new(), true);
    play.run(walk(0.0), 1.0);
    assert!(play.player.feet().x > 90.0);

    // And one that only stops things.
    let wall: Boxes = vec![[[60.0, -50.0, 0.0], [80.0, 50.0, 100.0]]];
    let end_of = |class: &str| {
        let wall_of = &[("classname", class), MODEL][..];
        let mut play = Play::new(
            [0.0; 3],
            Vec::new(),
            std::slice::from_ref(&wall),
            &[wall_of],
        );
        play.run(walk(0.0), 1.0).player.feet().x
    };
    assert!(end_of("func_clip_vphysics") > 90.0 && end_of("func_wall") < 60.0);
}

/// `docs/behaviour/map-logic.md`, 3.6. Signals turn a wheel too, and a wheel that locks itself at its
/// end keeps a gate open.
#[test]
fn signals_turn_a_wheel_and_lock_it() {
    let play = |flags: &'static str, signals: &[&'static str]| {
        let wheel = [
            ("classname", "momentary_rot_button"),
            MODEL,
            ("targetname", "wheel"),
            ("origin", "62 0 60"),
            ("spawnflags", flags),
            ("distance", "-180"),
            ("speed", "90"),
            ("returnspeed", "360"),
            ("OnFullyClosed", "a,End,,0,-1"),
            ("OnFullyClosed", "wheel,Lock,,0,-1"),
            ("OnFullyOpen", "a,Start,,0,-1"),
            ("OnReachedPosition", "a,There,,0,-1"),
            ("OnUnpressed", "a,Free,,0,-1"),
        ];
        let mut auto = vec![("classname", "logic_auto")];
        auto.extend(signals.iter().map(|signal| ("OnMapSpawn", *signal)));
        let body = vec![[[-2.0, -10.0, -10.0], [2.0, 10.0, 10.0]]];
        Play::new([20.0, 0.0, 0.0], Vec::new(), &[body], &[&wheel, &auto])
    };
    let counts = |play: &Play| {
        ["a.end()", "a.start()", "a.there()", "a.free()"].map(|signal| play.count(signal))
    };
    let hold = |play: &mut Play, seconds: f64| {
        (0..(seconds * 100.0) as usize).for_each(|_| play.step(IDLE, true));
    };
    // Half of the way at its own speed, where it stays. Without bit 1024 nobody can turn it by hand.
    let mut half = play("0", &["wheel,SetPosition,0.5,0,-1"]);
    half.wait(0.5);
    assert_near(half.yaw(1), -45.0, 1.0);
    half.wait(2.0);
    hold(&mut half, 1.0);
    assert_near(half.yaw(1), -90.0, 0.1);
    assert_eq!(counts(&half), [0, 0, 1, 0]);
    // By hand to the end: it locks itself and does not go back. A signal frees it.
    let mut whole = play("1024", &["wheel,Unlock,,4,-1"]);
    hold(&mut whole, 2.5);
    whole.wait(1.0);
    assert_near(whole.yaw(1).abs(), 180.0, 0.1);
    assert_eq!(counts(&whole), [1, 0, 0, 1]);
    whole.wait(2.0);
    assert_near(whole.yaw(1), 0.0, 0.1);
    assert_eq!(counts(&whole), [1, 1, 0, 1]);
    // Locked from the start the player cannot turn it, but the map can.
    let mut locked = play("3072", &["wheel,SetPosition,1,1,-1"]);
    hold(&mut locked, 1.0);
    assert_near(locked.yaw(1), 0.0, 1e-9);
    locked.wait(2.1);
    assert_near(locked.yaw(1).abs(), 180.0, 0.1);
    let mut at_once = play("0", &["wheel,SetPositionImmediately,0.25,0,-1"]);
    at_once.wait(0.05);
    assert_near(at_once.yaw(1), -45.0, 0.1);
}

/// Scenes tell a door to lock and to close, in this order: `docs/behaviour/map-logic.md`, 3.4.
#[test]
fn a_locked_door_still_closes_when_the_map_wants_it() {
    let keys = &[("speed", "128"), ("wait", "-1")];
    let mut play = doorway([0.0; 3], keys, &["Open,,0", "Lock,,1", "Close,,1.1"]);
    play.wait(2.0);
    assert_close(play.shift(1), [0.0; 3], 1e-9);
    assert_eq!(told(&play), [1, 1, 1, 1, 0, 0]);
}

/// `Open` leads to the end also from where `SetPosition` has left it, or while it is on its way there.
#[test]
fn whatever_stands_halfway_opens_to_the_end() {
    let keys = &[
        ("classname", "func_movelinear"),
        ("movedistance", "64"),
        ("speed", "128"),
    ];
    for opens in ["Open,,1", "Open,,0.1", "Toggle,,1"] {
        let mut play = doorway([0.0; 3], keys, &["SetPosition,0.5,0", opens]);
        play.wait(2.0);
        assert_close(play.shift(1), [0.0, 64.0, 0.0], 1e-9);
        assert_eq!(told(&play)[1], 1, "{opens}");
    }
    let signals = ["SetPosition,0.5,0", "Close,,1", "Open,,1.1"];
    let mut play = doorway([0.0; 3], keys, &signals);
    play.wait(2.0);
    assert_close(play.shift(1), [0.0, 64.0, 0.0], 1e-9);
}
