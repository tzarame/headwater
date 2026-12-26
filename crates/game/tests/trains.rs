//! Trains, lifts, things that spin and hang on others, ladders. `docs/behaviour/map-logic.md`,
//! section 3.8; scenarios "Игрок в поезде" and "Лестница на складе вокзала".

mod common;

use common::{Boxes, IDLE, Play, assert_close, assert_near, look, walk};
use glam::DVec3;

const AUTO: (&str, &str) = ("classname", "logic_auto");
const TRAIN: (&str, &str) = ("classname", "func_tracktrain");
const STOP: (&str, &str) = ("classname", "path_track");
const FAR: [f64; 3] = [-500.0, -500.0, 0.0];

type Pairs = Vec<(&'static str, &'static str)>;

/// Stops `p1`, `p2` and so on, each with its place and other keys. Every one names the next.
fn path(stops: &[(&'static str, Pairs)]) -> Vec<Pairs> {
    const NAMES: [&str; 6] = ["p1", "p2", "p3", "p4", "p5", "none"];
    const PASSES: [&str; 5] = [
        "a,P1,,0,-1",
        "a,P2,,0,-1",
        "a,P3,,0,-1",
        "a,P4,,0,-1",
        "a,P5,,0,-1",
    ];
    let stop = |(n, (origin, keys)): (usize, &(&'static str, Pairs))| {
        let mut all = vec![
            STOP,
            ("targetname", NAMES[n]),
            ("target", NAMES[n + 1]),
            ("origin", *origin),
            ("orientationtype", "1"),
            ("OnPass", PASSES[n]),
        ];
        all.retain(|(key, _)| !keys.iter().any(|(other, _)| other == key));
        all.extend(keys);
        all
    };
    stops.iter().enumerate().map(stop).collect()
}

/// The train is entity 1 and named `train`; the signals go to it.
fn ride(
    feet: [f64; 3],
    body: Boxes,
    keys: &[(&'static str, &'static str)],
    path: &[Pairs],
    signals: &[&str],
) -> Play {
    let mut train = vec![
        TRAIN,
        ("model", "*1"),
        ("targetname", "train"),
        ("target", "p1"),
        ("startspeed", "200"),
        ("wheels", "50"),
        ("orientationtype", "1"),
    ];
    train.retain(|(key, _)| !keys.iter().any(|(other, _)| other == key));
    train.extend(keys);
    let told: Vec<_> = signals
        .iter()
        .map(|signal| format!("{signal},-1"))
        .collect();
    let mut auto = vec![AUTO];
    auto.extend(told.iter().map(|signal| ("OnMapSpawn", signal.as_str())));
    let mut entities: Vec<&[(&str, &str)]> = vec![&train, &auto];
    entities.extend(path.iter().map(Vec::as_slice));
    Play::new(feet, Vec::new(), &[body], &entities)
}

fn small() -> Boxes {
    vec![[[-8.0, -8.0, 0.0], [8.0, 8.0, 8.0]]]
}

fn passes(play: &Play) -> [usize; 5] {
    ["a.p1()", "a.p2()", "a.p3()", "a.p4()", "a.p5()"].map(|name| play.count(name))
}

fn at(play: &Play) -> DVec3 {
    play.seen(1)[0].origin
}

fn straight() -> Vec<Pairs> {
    path(&[("0 0 0", vec![]), ("300 0 0", vec![]), ("600 0 0", vec![])])
}

#[test]
fn a_train_begins_at_its_first_stop_and_ends_at_the_last() {
    let keys = [("origin", "-900 40 700"), ("height", "4")];
    let mut play = ride(
        FAR,
        small(),
        &keys,
        &straight(),
        &["train,StartForward,,0.5"],
    );
    assert_close(at(&play), [0.0, 0.0, 4.0], 1e-9);
    play.wait(0.5);
    assert_close(at(&play), [0.0, 0.0, 4.0], 1e-9);
    play.wait(1.0);
    assert_close(at(&play), [200.0, 0.0, 4.0], 2.1);
    play.wait(5.0);
    assert_close(at(&play), [600.0, 0.0, 4.0], 1e-9);
    assert_eq!(passes(&play), [0, 1, 1, 0, 0]);
    assert_near(play.heard("a.p2()")[0], 2.0, 0.03);
}

/// The freight lift of `d1_town_02` has two stops at the same place at both ends, and only the last one
/// opens its door.
#[test]
fn a_train_passes_stops_at_the_same_place_in_both_directions() {
    let ends = path(&[
        ("0 0 0", vec![]),
        ("0 0 0", vec![]),
        ("300 0 0", vec![]),
        ("300 0 0", vec![]),
    ]);
    let there = ["train,StartForward,,0.5"];
    let mut play = ride(FAR, small(), &[], &ends, &there);
    play.wait(4.0);
    assert_eq!(passes(&play), [0, 1, 1, 1, 0]);
    let back = [("target", "p3")];
    let mut play = ride(FAR, small(), &back, &ends, &["train,StartBackward,,0.5"]);
    play.wait(4.0);
    assert_eq!((at(&play).x, passes(&play)), (0.0, [1, 1, 0, 0, 0]));
}

/// The secret door of `d1_trainstation_04` is such a train.
#[test]
fn a_train_leaves_a_first_stop_that_is_switched_off_but_goes_to_no_other_one() {
    let off = || vec![("spawnflags", "1")];
    let path = path(&[("0 0 0", off()), ("300 0 0", vec![]), ("600 0 0", off())]);
    let mut play = ride(
        FAR,
        small(),
        &[("origin", "5 0 0")],
        &path,
        &["train,StartForward,,1"],
    );
    play.wait(0.5);
    assert_close(at(&play), [0.0; 3], 1e-9);
    play.wait(6.0);
    assert_close(at(&play), [300.0, 0.0, 0.0], 1e-9);
}

#[test]
fn a_train_obeys_its_signals() {
    let share = |signals: &[&str], seconds: f64| {
        let mut play = ride(FAR, small(), &[], &straight(), signals);
        play.wait(seconds);
        (at(&play).x, passes(&play))
    };
    // A part of its greatest speed, or units per second. Both make it start.
    assert_near(share(&["train,SetSpeed,0.6,0"], 1.0).0, 120.0, 1.3);
    assert_near(share(&["train,SetSpeed,7,0"], 1.0).0, 200.0, 2.1);
    assert_near(share(&["train,SetSpeedReal,50,0"], 1.0).0, 50.0, 0.6);
    let stop = ["train,SetSpeed,0.5,0", "train,Stop,,1", "train,Resume,,2"];
    assert_near(share(&stop, 1.9).0, 100.0, 1.1);
    assert_near(share(&stop, 3.0).0, 200.0, 2.1);
    let toggle = ["train,Toggle,,0", "train,Toggle,,1", "train,Toggle,,2"];
    assert_near(share(&toggle, 1.9).0, 200.0, 2.1);
    assert_near(share(&toggle, 2.5).0, 300.0, 3.1);
    assert_near(
        share(&["train,StartForward,,0", "train,SetSpeed,0,1"], 3.0).0,
        200.0,
        2.1,
    );
    // There and back again, over the same stops.
    let back = ["train,StartForward,,0", "train,StartBackward,,2"];
    let (x, passed) = share(&back, 6.0);
    assert_eq!((x, passed), (0.0, [1, 2, 0, 0, 0]));
    let (x, passed) = share(
        &[
            "train,StartForward,,0",
            "train,Reverse,,4",
            "train,StartBackward,,4.1",
        ],
        9.0,
    );
    assert_eq!((x, passed), (0.0, [1, 2, 1, 0, 0]));
    // One with a speed of its own starts by itself.
    let mut play = ride(FAR, small(), &[("speed", "100")], &straight(), &[]);
    play.wait(1.0);
    assert_near(at(&play).x, 100.0, 1.1);
}

#[test]
fn stops_change_the_speed_and_the_way() {
    let drive =
        |keys: &[(&'static str, &'static str)], path: &[Pairs], signals: &[&str], time: f64| {
            let mut all = vec!["train,StartForward,,0"];
            all.extend(signals);
            let mut play = ride(FAR, small(), keys, path, &all);
            play.wait(time);
            play
        };
    // At the second stop at once, or from the first one on gradually. 0 leaves the speed alone.
    let slow = path(&[
        ("0 0 0", vec![("speed", "0")]),
        ("200 0 0", vec![("speed", "50")]),
        ("900 0 0", vec![]),
    ]);
    let play = drive(&[], &slow, &[], 2.0);
    assert_near(at(&play).x, 250.0, 1.0);
    for kind in ["1", "2"] {
        let play = drive(&[("velocitytype", kind)], &slow, &[], 1.0);
        assert!((120.0..175.0).contains(&at(&play).x), "{}", at(&play));
        let play = drive(&[("velocitytype", kind)], &slow, &[], 6.0);
        assert!((350.0..450.0).contains(&at(&play).x), "{}", at(&play));
    }

    // A branch is taken when it is open, and a closed stop ends the path.
    let branch = path(&[
        ("0 0 0", vec![("altpath", "p4")]),
        ("100 0 0", vec![]),
        ("200 0 0", vec![("target", "")]),
        ("0 100 0", vec![("target", "")]),
    ]);
    let open = "p1,EnableAlternatePath,,0";
    let play = drive(&[], &branch, &["p3,DisablePath,,0"], 3.0);
    assert_close(at(&play), [100.0, 0.0, 0.0], 1e-9);
    let mut play = ride(
        FAR,
        small(),
        &[],
        &branch,
        &[open, "train,StartForward,,0.1"],
    );
    play.wait(3.0);
    assert_close(at(&play), [0.0, 100.0, 0.0], 1e-9);
    assert_eq!(passes(&play), [0, 0, 0, 1, 0]);

    // Bit 16: whoever goes there is there at once.
    let jump = path(&[
        ("0 0 0", vec![]),
        ("100 0 0", vec![]),
        ("1000 500 0", vec![("spawnflags", "16")]),
        ("1000 600 0", vec![]),
    ]);
    let play = drive(&[], &jump, &[], 0.6);
    assert_near(at(&play).x, 1000.0, 1e-6);
    assert_near(at(&play).y, 520.0, 4.5);
    // Where the path ends it drives there like anywhere else: the razor train of `d2_coast_07`.
    let end = path(&[
        ("0 0 0", vec![]),
        ("100 0 0", vec![]),
        ("1000 0 0", vec![("spawnflags", "16"), ("target", "")]),
    ]);
    assert_near(at(&drive(&[], &end, &[], 1.0)).x, 200.0, 5.0);
}

#[test]
fn a_train_looks_along_its_path() {
    let bend = path(&[
        ("0 0 0", vec![]),
        ("0 300 0", vec![]),
        ("-300 300 100", vec![]),
        ("-300 600 100", vec![]),
    ]);
    let yaw_at = |keys: &[(&'static str, &'static str)], time: f64| {
        let mut play = ride(FAR, small(), keys, &bend, &["train,StartForward,,0"]);
        play.wait(time);
        play
    };
    assert_near(yaw_at(&[], 0.01).yaw(1), 90.0, 1e-6);
    assert_near(yaw_at(&[], 2.0).yaw(1), 180.0, 0.1);
    // Half way around the corner when it is there.
    let play = yaw_at(&[], 1.5);
    assert!((120.0..165.0).contains(&play.yaw(1)), "{}", play.yaw(1));
    // The nose goes up with the path, except with bit 1.
    let nose = |play: &Play| (play.seen(1)[0].turn * DVec3::X).z;
    assert_near(
        nose(&yaw_at(&[], 2.0)),
        (100.0_f64 / 300.0).atan().sin(),
        0.01,
    );
    assert_near(nose(&yaw_at(&[("spawnflags", "1")], 2.0)), 0.0, 1e-9);
    for still in [("orientationtype", "0"), ("spawnflags", "16")] {
        assert_near(yaw_at(&[still], 2.0).yaw(1), 0.0, 1e-9);
    }
    // Stops can keep the turn as it is or name another one.
    let named = path(&[
        (
            "0 0 0",
            vec![("orientationtype", "2"), ("angles", "0 30 0")],
        ),
        (
            "400 0 0",
            vec![("orientationtype", "2"), ("angles", "0 90 0")],
        ),
        ("800 0 0", vec![("orientationtype", "0")]),
    ]);
    let mut play = ride(FAR, small(), &[], &named, &["train,StartForward,,0"]);
    play.wait(1.0);
    assert_near(play.yaw(1), 60.0, 0.6);
    play.wait(2.5);
    assert_near(play.yaw(1), 90.0, 0.1);
}

/// A floor with walls at the front and the back, and a door in it that is a thing of its own.
fn wagon() -> Boxes {
    vec![
        [[-150.0, -60.0, 0.0], [150.0, 60.0, 8.0]],
        [[-150.0, -60.0, 8.0], [-140.0, 60.0, 120.0]],
        [[140.0, -60.0, 8.0], [150.0, 60.0, 120.0]],
        [[-150.0, 56.0, 8.0], [150.0, 60.0, 120.0]],
        [[-150.0, -60.0, 8.0], [-32.0, -56.0, 120.0]],
        [[32.0, -60.0, 8.0], [150.0, -56.0, 120.0]],
    ]
}

/// Scenario "Игрок в поезде".
#[test]
fn a_wagon_with_a_door_takes_the_player_along() {
    let way = path(&[
        ("0 0 0", vec![]),
        ("900 0 0", vec![]),
        ("900 900 200", vec![]),
        ("0 900 200", vec![]),
    ]);
    let train = [
        TRAIN,
        ("model", "*1"),
        ("targetname", "train"),
        ("target", "p1"),
        ("startspeed", "300"),
        ("wheels", "300"),
        ("orientationtype", "1"),
        ("spawnflags", "512"),
        // Far away in the text, together with its door.
        ("origin", "0 -1500 500"),
    ];
    let door = [
        ("classname", "func_door"),
        ("model", "*2"),
        ("targetname", "door"),
        ("parentname", "train"),
        ("origin", "0 -1558 556"),
        ("movedir", "0 0 0"),
        ("spawnflags", "32"),
        ("lip", "0"),
        ("wait", "4"),
        ("OnFullyOpen", "a,Open,,0,-1"),
    ];
    let trigger = [
        ("classname", "trigger_once"),
        ("model", "*3"),
        ("parentname", "train"),
        ("origin", "100 -1500 508"),
        ("spawnflags", "1"),
        ("OnTrigger", "a,Front,,0,-1"),
    ];
    let auto = [
        AUTO,
        ("OnMapSpawn", "train,StartForward,,0.5,-1"),
        ("OnMapSpawn", "door,Open,,12,-1"),
        ("OnMapSpawn", "train,KillHierarchy,,16,-1"),
    ];
    let mut entities: Vec<&[(&str, &str)]> = vec![&train, &door, &trigger, &auto];
    entities.extend(way.iter().map(Vec::as_slice));
    let leaf = vec![[[-32.0, -2.0, -48.0], [32.0, 2.0, 60.0]]];
    let area = vec![[[-30.0, -50.0, 0.0], [30.0, 50.0, 80.0]]];
    let mut play = Play::new(
        [-60.0, 0.0, 8.0],
        Vec::new(),
        &[wagon(), leaf, area],
        &entities,
    );
    // It went to its first stop with everything that hangs on it.
    assert_close(play.seen(2)[0].origin, [0.0, -58.0, 56.0], 1e-6);

    let own = |play: &Play| {
        let train = &play.seen(1)[0];
        train.turn.inverse() * (play.player.feet() - train.origin)
    };
    let start = own(&play);
    let is_inside = |play: &Play| {
        let place = own(play);
        assert!(place.x.abs() < 140.0 && place.y.abs() < 57.0, "{place}");
        assert!((7.9..60.0).contains(&place.z), "{place}");
    };
    // Along the first straight nobody moves in it.
    for _ in 0..250 {
        play.step(IDLE, false);
        is_inside(&play);
    }
    assert!(play.player.feet().x > 500.0);
    assert_close(own(&play), start.to_array(), 0.1);
    assert_eq!(play.count("a.front()"), 0);
    // Then the player walks about, around both corners and up the hill.
    for step in 0..900 {
        let yaw = play.yaw(1) as f32 + (step / 120) as f32 * 80.0;
        play.step(walk(yaw), false);
        is_inside(&play);
        let door = &play.seen(2)[0];
        let place = &play.seen(1)[0];
        let door = place.turn.inverse() * (door.origin - place.origin);
        assert_close(door, [0.0, -58.0, 56.0], 1e-6);
    }
    assert_close(play.seen(1)[0].origin, [0.0, 900.0, 200.0], 1e-6);
    assert_eq!(play.count("a.front()"), 1);
    // The door slides along the wagon, which looks to -x now, and one can get out.
    play.wait(1.5);
    assert_eq!(play.count("a.open()"), 1);
    assert_close(
        play.seen(2)[0].origin - play.seen(1)[0].origin,
        [-64.0, 58.0, 56.0],
        1e-6,
    );
    play.wait(5.0);
    assert!(
        play.seen(1).is_empty() && play.seen(2).is_empty(),
        "all is removed together"
    );
    assert_near(play.player.feet().z, 0.0, 0.1);
}

#[test]
fn a_lift_goes_up_and_down_with_the_player_and_stops_above_one_who_stands_below() {
    let plate = || vec![[[-40.0, -40.0, 0.0], [40.0, 40.0, 8.0]]];
    let shaft = path(&[("0 0 0", vec![]), ("0 0 300", vec![])]);
    let keys = [("orientationtype", "0")];
    let signals = ["train,StartForward,,0.1", "train,StartBackward,,3"];
    let mut play = ride([0.0, 0.0, 8.0], plate(), &keys, &shaft, &signals);
    play.wait(0.05);
    for _ in 0..600 {
        play.step(IDLE, false);
        assert_near(play.player.feet().z, at(&play).z + 8.0, 0.1);
        assert!(play.player.is_on_floor());
    }
    assert_eq!(passes(&play), [1, 1, 0, 0, 0]);

    let mut play = ride([100.0, 0.0, 0.0], plate(), &keys, &shaft, &signals);
    play.wait(1.8).run(walk(180.0), 0.75).wait(3.0);
    // It waits as low as it can be, and goes on when the way is free.
    let head = headwater_movement::PLACEHOLDERS.standing_height;
    assert_near(at(&play).z, head + 1.0, 1.1);
    assert_eq!(passes(&play), [0, 1, 0, 0, 0]);
    play.run(walk(180.0), 1.0).wait(1.0);
    assert_near(at(&play).z, 0.0, 1e-9);
    assert_eq!(passes(&play), [1, 1, 0, 0, 0]);
}

/// The secret door of `d1_trainstation_04` jumps a unit ahead before it goes on. Whoever stands there is pushed
/// aside, and it waits for those who cannot go anywhere.
#[test]
fn a_short_jump_does_not_end_in_the_player() {
    let stops = path(&[
        ("0 0 0", vec![]),
        ("1 0 0", vec![("spawnflags", "16")]),
        ("5 0 0", vec![]),
    ]);
    let train = [
        TRAIN,
        ("model", "*1"),
        ("targetname", "train"),
        ("target", "p1"),
        ("startspeed", "50"),
        ("orientationtype", "0"),
    ];
    let auto = [AUTO, ("OnMapSpawn", "train,StartForward,,0.2,-1")];
    let mut entities: Vec<&[(&str, &str)]> = vec![&train, &auto];
    entities.extend(stops.iter().map(Vec::as_slice));
    let half = headwater_movement::PLACEHOLDERS.width / 2.0;
    // Three tenths of a unit before the player, and a little more behind.
    let feet = [4.0 + half + 0.3, 0.0, 0.0];
    let wall = feet[0] + half + 0.35;
    let wall = [[wall, -30.0, 0.0], [wall + 8.0, 30.0, 100.0]];
    let door = vec![[[-4.0, -30.0, 0.0], [4.0, 30.0, 100.0]]];
    for walls in [Vec::new(), vec![wall]] {
        let mut play = Play::new(feet, walls.clone(), std::slice::from_ref(&door), &entities);
        play.wait(1.0);
        let is_held = !walls.is_empty();
        assert_eq!(at(&play).x > 4.9, !is_held, "{}", at(&play));
        assert_eq!(passes(&play)[1], usize::from(!is_held));
        // As soon as nobody stands there any more it goes on.
        play.run(walk(90.0), 1.0).wait(1.0);
        assert_near(at(&play).x, 5.0, 0.01);
        assert_eq!(passes(&play)[1..3], [1, 1]);
    }
}

#[test]
fn a_train_that_jumps_takes_its_passenger_along() {
    let jump = path(&[
        ("0 0 0", vec![]),
        ("1000 -700 40", vec![("spawnflags", "16")]),
        ("1000 -400 40", vec![]),
    ]);
    let plate = vec![[[-40.0, -40.0, 0.0], [40.0, 40.0, 8.0]]];
    let keys = [("orientationtype", "0")];
    let feet = [10.0, 20.0, 8.0];
    let mut play = ride(feet, plate, &keys, &jump, &["train,StartForward,,0.1"]);
    play.wait(3.0);
    assert_eq!(play.jumps.len(), 1);
    assert_eq!(play.jumps[0].look, None);
    assert_close(play.player.feet(), [1010.0, -380.0, 48.0], 0.2);
}

#[test]
fn things_spin_start_and_stop() {
    let spin = |keys: &[(&'static str, &'static str)], signals: &[&str], time: f64| {
        let mut rotor = vec![
            ("classname", "func_rotating"),
            ("model", "*1"),
            ("targetname", "rotor"),
            ("maxspeed", "90"),
        ];
        rotor.extend(keys);
        let told: Vec<_> = signals
            .iter()
            .map(|signal| format!("rotor,{signal},-1"))
            .collect();
        let mut auto = vec![AUTO];
        auto.extend(told.iter().map(|signal| ("OnMapSpawn", signal.as_str())));
        let hand = [
            ("classname", "func_brush"),
            ("model", "*2"),
            ("parentname", "rotor"),
            ("origin", "100 0 0"),
        ];
        let blade = vec![[[-50.0, -5.0, 50.0], [50.0, 5.0, 60.0]]];
        let mut play = Play::new(FAR, Vec::new(), &[blade, small()], &[&rotor, &auto, &hand]);
        play.wait(time);
        play
    };
    assert_near(spin(&[], &[], 1.0).yaw(1), 0.0, 1e-9);
    let play = spin(&[("spawnflags", "1")], &[], 1.0);
    assert_near(play.yaw(1), 90.0, 1e-6);
    // What hangs on it goes around it.
    assert_close(play.seen(3)[0].origin, [0.0, 100.0, 0.0], 1e-6);
    assert_near(
        spin(&[("spawnflags", "2")], &["Start,,0"], 1.01).yaw(1),
        -90.0,
        1e-6,
    );
    assert_near(
        spin(&[], &["StartBackward,,0", "Stop,,0.51"], 3.0).yaw(1),
        -45.0,
        1e-6,
    );
    assert_near(
        spin(&[], &["Toggle,,0", "Toggle,,1"], 3.0).yaw(1),
        90.0,
        1.0,
    );
    assert_near(
        spin(&[], &["Start,,0", "StopAtStartPos,,1"], 9.0).yaw(1),
        0.0,
        1e-9,
    );
    // With bit 16 it takes a while: 0.7 seconds for a friction of 20, which also stands for 0 and for none.
    let turned = |friction: &'static str| {
        let keys = [("spawnflags", "17"), ("fanfriction", friction)];
        spin(&keys, &[], 1.0).yaw(1)
    };
    let usual = 90.0 - 0.7 * 90.0 / 2.0;
    for (friction, wanted) in [
        ("20", usual),
        ("0", usual),
        ("-5", usual),
        ("", usual),
        ("100", 90.0 - 0.14 * 90.0 / 2.0),
        ("1", 90.0 / 14.0 / 2.0),
    ] {
        assert_near(turned(friction), wanted, 1.0);
    }
    // `Reverse` at its full speed: it stands after 0.7 seconds, and is as fast the other way after 1.4.
    let slow = [("spawnflags", "17"), ("fanfriction", "20")];
    let reversed = |time| spin(&slow, &["Reverse,,1"], time).yaw(1);
    assert_near(reversed(1.7), 90.0, 1.0);
    assert_near(reversed(2.4), usual, 1.0);
    assert_near(reversed(3.0), usual - 0.6 * 90.0, 1.0);
    // Without the bit it turns at once.
    let quick =
        |flags, signals: &[&str], time| spin(&[("spawnflags", flags)], signals, time).yaw(1);
    assert_near(quick("1", &["Reverse,,1"], 1.5), 45.0, 1.0);
    // Only where it goes now changes: the next `SetSpeed` turns it ahead again, as the crusher of `d1_town_01` needs.
    let again = ["Reverse,,1", "SetSpeed,1,2"];
    assert_near(quick("1", &again, 2.0), 0.0, 1.0);
    assert_near(quick("1", &again, 3.0), 90.0, 1.0);
    // One that stands goes on standing, and starts as it would have.
    assert_near(quick("0", &["Reverse,,0"], 1.0), 0.0, 1e-9);
    assert_near(quick("0", &["Reverse,,0", "Start,,1"], 2.0), 90.0, 1.0);
}

/// A shaft in an upper floor at 200, with the ends of a ladder in its middle.
fn tower() -> Boxes {
    vec![
        [[-300.0, -300.0, 184.0], [300.0, -25.0, 200.0]],
        [[-300.0, 25.0, 184.0], [300.0, 300.0, 200.0]],
        [[-300.0, -25.0, 184.0], [-25.0, 25.0, 200.0]],
        [[25.0, -25.0, 184.0], [300.0, 25.0, 200.0]],
        [[-60.0, -33.0, 0.0], [60.0, -25.0, 300.0]],
    ]
}

/// Scenario "Лестница на складе вокзала", with both ways to give a ladder.
#[test]
fn ladders_of_both_kinds_lead_to_the_upper_floor() {
    const LADDER: (&str, &str) = ("classname", "func_useableladder");
    const END: (&str, &str) = ("classname", "func_ladderendpoint");
    let climb = |entities: &[&[(&str, &str)]]| {
        let mut play = Play::new([0.0, 120.0, 0.0], tower(), &[], entities);
        play.run(look(-40.0, 270.0, 1.0), 5.0);
        play
    };
    let ends = [
        ("point0", "0 0 0"),
        ("point1", "0 0 200"),
        ("origin", "0 0 100"),
    ];
    let mut whole = vec![LADDER];
    whole.extend(ends);
    let lower: &[(&str, &str)] = &[
        END,
        ("targetname", "low"),
        ("target", "high"),
        ("origin", "0 0 0"),
    ];
    let upper: &[(&str, &str)] = &[
        END,
        ("targetname", "high"),
        ("target", "low"),
        ("origin", "0 0 200"),
    ];
    let is_up = |play: &Play| {
        play.player.is_on_floor() && !play.player.is_on_ladder() && play.player.feet().z > 199.0
    };
    for entities in [&[whole.as_slice()][..], &[lower, upper]] {
        let play = climb(entities);
        assert!(is_up(&play), "{}", play.player.feet());
        assert_eq!(play.game.world.ladders.len(), 1);
        assert_eq!(play.notes_with("nothing yet").len(), 0);
    }
    let exit: &[(&str, &str)] = &[
        ("classname", "info_ladder_dismount"),
        ("targetname", "exit"),
        ("origin", "48 0 205"),
    ];
    let mut play = climb(&[&whole, exit]);
    assert_eq!(play.game.world.ladder_exits, [DVec3::new(48.0, 0.0, 205.0)]);
    // Nobody is led to a place that is gone.
    play.game.signal("exit", "Kill");
    play.wait(0.02);
    assert!(play.game.world.ladder_exits.is_empty());
    assert_near(play.player.feet().x, 48.0, 20.0);
    // One that is switched off, and one whose other end is not there.
    let mut off = whole.clone();
    off.extend([("StartDisabled", "1"), ("targetname", "ladder")]);
    assert!(!is_up(&climb(&[&off])));
    assert!(!is_up(&climb(&[lower])));
    let on: &[(&str, &str)] = &[AUTO, ("OnMapSpawn", "ladder,Enable,,0,-1")];
    assert!(is_up(&climb(&[&off, on])));
}

/// The first stop of the secret door of `d1_trainstation_04` stops it, and the wagons of `d1_trainstation_01`
/// need that of theirs in the moment when they leave.
#[test]
fn the_first_stop_is_passed_at_the_start_or_when_the_speed_is_set_or_never() {
    let first = |speed: &'static str, signal: &str| {
        let keys = [("speed", speed)];
        let mut play = ride(FAR, small(), &keys, &straight(), &[signal]);
        play.wait(1.0);
        play.heard("a.p1()")
    };
    assert_eq!(first("50", "train,StartForward,,0.5"), [0.01]);
    for signal in ["StartForward", "Resume", "Toggle"] {
        assert_eq!(first("0", &format!("train,{signal},,0.5")), [0.0; 0]);
    }
    assert_eq!(first("0", "train,SetSpeed,0.5,0.5"), [0.51]);
}
