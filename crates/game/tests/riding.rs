//! People who get on lifts and trains and ride on them. `docs/behaviour/acting.md`, 5.2.

mod common;
#[path = "common/stage.rs"]
mod stage;

use common::{Boxes, Play, assert_close, assert_near};
use glam::DVec3;
use headwater_formats::graph::Graph;
use stage::{Pairs, Stage, auto, citizen, script};

/// A floor of 120 by 120 with walls on all sides but that where x is large.
fn cabin() -> Boxes {
    vec![
        [[-60.0, -60.0, 0.0], [60.0, 60.0, 8.0]],
        [[-60.0, -60.0, 8.0], [-52.0, 60.0, 100.0]],
        [[-52.0, -60.0, 8.0], [60.0, -52.0, 100.0]],
        [[-52.0, 52.0, 8.0], [60.0, 60.0, 100.0]],
    ]
}

/// The cabin stands at 0 0 0 and goes with 100 units in a second to `end`, where there is a floor in
/// front of its door. Ann is entity 2.
fn play(ann: &'static str, end: &'static str, signals: &[&'static str], scripts: &[Pairs]) -> Play {
    play_with(ann, end, "0", signals, scripts)
}

/// `flags` are those of the end.
fn play_with(
    ann: &'static str,
    end: &'static str,
    flags: &'static str,
    signals: &[&'static str],
    scripts: &[Pairs],
) -> Play {
    let stop = |name, origin, more: &[_]| {
        let mut stop = vec![
            ("classname", "path_track"),
            ("targetname", name),
            ("origin", origin),
            ("orientationtype", "1"),
        ];
        stop.extend_from_slice(more);
        stop
    };
    let train = vec![
        ("classname", "func_tracktrain"),
        ("model", "*1"),
        ("targetname", "lift"),
        ("target", "p1"),
        ("startspeed", "100"),
        ("orientationtype", "0"),
    ];
    let mut entities = vec![
        auto(signals),
        citizen("ann", ann),
        train,
        stop("p1", "0 0 0", &[("target", "p2")]),
        stop("p2", end, &[("spawnflags", flags), ("target", "p3")]),
    ];
    entities.extend_from_slice(scripts);
    // Nothing jumps to where a path ends.
    entities.push(stop("p3", end, &[]));
    let nodes = [[-200.0, 150.0], [200.0, 150.0], [200.0, 0.0]];
    Stage {
        walls: vec![[[62.0, -100.0, 290.0], [400.0, 100.0, 308.0]]],
        models: vec![cabin()],
        graph: Some(Graph {
            nodes: nodes.map(|[x, y]| Some([x, y, 0.0])).to_vec(),
            links: vec![[0, 1], [1, 2]],
        }),
        ..Stage::default()
    }
    .play(&entities)
}

#[test]
fn somebody_gets_on_a_lift_rides_and_gets_off() {
    let mut play = play(
        "250 0 0",
        "0 0 300",
        &[
            "on,MoveToPosition,,0,-1",
            "lift,StartForward,,4,-1",
            "off,MoveToPosition,,8,-1",
        ],
        &[
            script("on", "ann", "0 0 20", &[]),
            script("off", "ann", "200 0 320", &[]),
        ],
    );
    play.wait(3.9);
    assert_close(play.seen(2)[0].origin, [0.0, 0.0, 8.0], 0.05);
    for _ in 0..350 {
        play.wait(0.01);
        let [ann, lift] = [2, 3].map(|entity| play.seen(entity)[0].origin);
        assert_near(ann.z - lift.z, 8.0, 0.1);
        assert_near(ann.truncate().length(), 0.0, 0.05);
    }
    assert_near(play.seen(3)[0].origin.z, 300.0, 0.01);
    play.wait(4.0);
    assert_close(play.seen(2)[0].origin, [200.0, 0.0, 308.0], 0.1);
}

#[test]
fn whoever_gets_on_does_not_go_through_the_walls() {
    let on = script("on", "ann", "0 0 20", &[]);
    let mut play = play("-200 0 0", "0 0 300", &["on,MoveToPosition,,0,-1"], &[on]);
    let mut farthest = 0.0_f64;
    for _ in 0..1200 {
        play.wait(0.01);
        let ann = play.seen(2)[0].origin;
        let is_beside = ann.x.abs() < 60.0 && ann.y.abs() > 50.0 && ann.y.abs() < 70.0;
        assert!(!is_beside, "in a wall at {ann}");
        farthest = farthest.max(ann.x);
    }
    assert!(farthest > 60.0);
    assert_close(play.seen(2)[0].origin, [0.0, 0.0, 8.0], 0.05);
}

#[test]
fn a_train_takes_people_along_when_it_jumps() {
    let signals = ["lift,StartForward,,1,-1"];
    let mut play = play_with("20 0 20", "0 0 300", "16", &signals, &[]);
    play.wait(0.9);
    assert_close(play.seen(2)[0].origin, [20.0, 0.0, 8.0], 0.05);
    play.wait(0.5);
    assert_near(play.seen(3)[0].origin.z, 300.0, 0.01);
    assert_close(play.seen(2)[0].origin, [20.0, 0.0, 308.0], 0.05);
}

#[test]
fn one_can_walk_in_a_train_that_goes() {
    // It goes to the side, and Ann ahead in it. Bob beside it stays where he is.
    let signals = ["lift,StartForward,,0.5,-1", "on,MoveToPosition,,1,-1"];
    let there = script("on", "ann", "40 50 20", &[]);
    let bob = citizen("bob", "0 -150 0");
    let mut play = play("-35 0 20", "0 400 0", &signals, &[there, bob]);
    play.wait(1.0);
    let before = play.seen(2)[0].origin;
    assert_close(before, [-35.0, 49.0, 8.0], 2.0);
    // The place that the script means stays in the map, the way there goes with the train.
    play.wait(0.5);
    let ahead = play.seen(2)[0].origin - before;
    assert!(ahead.x > 30.0 && ahead.y > 45.0, "{ahead}");
    play.wait(3.5);
    let lift = play.seen(3)[0].origin;
    assert_near(lift.y, 400.0, 0.01);
    assert_close(play.seen(2)[0].origin - lift, [40.0, 0.0, 8.0], 3.0);
    let bob: DVec3 = play.seen(7)[0].origin;
    assert_close(bob, [0.0, -150.0, 0.0], 0.05);
}
