//! People who have to come along before the player can go on: `docs/behaviour/way-eli-town.md`,
//! section 6.

mod common;
#[path = "common/stage.rs"]
mod stage;

use common::{Play, assert_near, look, walk};
use headwater_test_game::scenes::{SPEAK, event, play as scene_of};
use stage::{Pairs, Stage, auto, citizen, script};

/// The gate for people, and the trigger for the player that it switches on, in the same place.
fn lift(filter: &'static str) -> [Pairs; 2] {
    let gate = vec![
        ("classname", "trigger_once"),
        ("model", "*1"),
        ("spawnflags", "2"),
        ("filtername", filter),
        ("OnTrigger", "go,Enable,,0,-1"),
        ("OnTrigger", "log,Came,,0,-1"),
    ];
    let go = vec![
        ("classname", "trigger_once"),
        ("model", "*2"),
        ("targetname", "go"),
        ("spawnflags", "1"),
        ("StartDisabled", "1"),
        ("OnTrigger", "log,Goes,,0,-1"),
    ];
    [gate, go]
}

/// The player stands in the middle of the lift from the start.
fn stage() -> Stage {
    let cabin = |low: f64| vec![[[-80.0, low, 0.0], [80.0, 60.0, 100.0]]];
    Stage {
        feet: [0.0; 3],
        models: vec![cabin(-60.0), cabin(-50.0)],
        ..Stage::default()
    }
}

fn came(play: &Play) -> [usize; 2] {
    ["log.came()", "log.goes()"].map(|signal| play.count(signal))
}

#[test]
fn whoever_does_not_come_is_fetched_after_a_while() {
    let entities = [
        &lift("")[..],
        &[citizen("far", "900 0 0"), citizen("moss", "0 600 0")],
    ]
    .concat();
    let mut play = stage().play(&entities);
    play.wait(14.9);
    assert_eq!(came(&play), [0, 0]);
    play.wait(0.3);
    assert_eq!(came(&play), [1, 1]);
    // The nearer one, beside the player.
    let place = play.seen(4)[0].origin;
    assert!(place.x.abs() < 80.0 && place.y.abs() < 60.0, "{place}");
    assert!(place.distance(play.player.feet()) > 32.0, "{place}");
    assert_eq!(play.seen(3)[0].origin.x, 900.0);
    play.wait(20.0);
    assert_eq!(play.notes_with("does not come").len(), 1);
    assert_eq!(play.seen(3)[0].origin.x, 900.0);
}

#[test]
fn nobody_is_fetched_without_need() {
    let moss = || citizen("moss", "0 600 0");
    // The player does not wait there.
    let mut away = stage().play(&[&lift("")[..], &[moss()]].concat());
    away.wait(8.0);
    away.run(walk(0.0), 2.0).wait(20.0);
    assert_eq!(came(&away), [0, 0]);
    // The time counts from the last arrival.
    away.run(walk(180.0), 2.0);
    away.wait(10.0);
    assert_eq!(came(&away), [0, 0]);
    // Nobody is there whom the gate lets through.
    let filter = vec![
        ("classname", "filter_activator_name"),
        ("targetname", "is_eli"),
        ("filtername", "eli"),
    ];
    let mut others = stage().play(&[&lift("is_eli")[..], &[moss(), filter]].concat());
    others.wait(20.0);
    assert_eq!(came(&others), [0, 0]);
    assert_eq!(others.seen(3)[0].origin.y, 600.0);
    // The player does not need anybody there.
    let [gate, mut go] = lift("");
    go[0].1 = "trigger_multiple";
    go[4].1 = "0";
    let mut open = stage().play(&[gate, go, moss()]);
    open.wait(20.0);
    assert_eq!(open.count("log.came()"), 0);
    // A gate that only pushes the player holds nobody up.
    let [gate, mut go] = lift("");
    go[0].1 = "trigger_push";
    let mut push = stage().play(&[gate, go, moss()]);
    push.wait(20.0);
    assert_eq!(came(&push), [0, 0]);
}

/// Whoever is on the way there is the right one, and whoever speaks will come by themselves.
#[test]
fn one_who_is_expected_comes_first_and_may_finish_speaking() {
    let entities = [
        &lift("")[..],
        &[
            citizen("near", "0 300 0"),
            citizen("moss", "0 -1200 0"),
            script("come", "moss", "-30 0 0", &[]),
            auto(&["come,BeginSequence,,14,-1"]),
        ],
    ]
    .concat();
    let mut play = stage().play(&entities);
    play.wait(20.0);
    assert_eq!(came(&play), [0, 0]);
    play.wait(8.0);
    assert_eq!(came(&play), [1, 1]);
    assert_near(play.seen(4)[0].origin.x, -30.0, 1.0);
    assert_eq!(play.notes_with("does not come").len(), 0);
    assert_eq!(play.seen(3)[0].origin.y, 300.0);

    let speech = [event("moss", SPEAK, 0.0, 10.0, "moss.tour")];
    let stage = Stage {
        scene: scene_of("scenes\\a.vcd", 10_000, &speech),
        can_act: true,
        ..stage()
    };
    // Of two whoever was in a scene is the guide, also from farther away.
    let entities = [
        &lift("")[..],
        &[
            citizen("moss", "0 600 0"),
            citizen("near", "0 300 0"),
            stage::scene_entity(&[]),
            auto(&["scene,Start,,5,-1"]),
        ],
    ]
    .concat();
    let mut play = stage.play(&entities);
    play.wait(24.8);
    assert_eq!(came(&play), [0, 0]);
    play.wait(0.5);
    assert_eq!(came(&play), [1, 1]);
    assert_eq!(play.seen(4)[0].origin.y, 300.0);
}

/// The player stands in the only way in and looks at her. She is put to where she goes, if that is in
/// the gate, or else into the gate, and goes on from there.
#[test]
fn one_whom_the_player_holds_up_is_fetched_too() {
    for (goal, y) in [("0 -30 0", -30.0), ("0 -900 0", -900.0)] {
        let entities = [
            &lift("")[..],
            &[
                citizen("moss", "0 300 0"),
                script("come", "moss", goal, &[]),
                auto(&["come,BeginSequence,,0,-1"]),
            ],
        ]
        .concat();
        let mut stage = Stage {
            feet: [0.0, 50.0, 0.0],
            walls: vec![
                [[-80.0, 60.0, 0.0], [-30.0, 400.0, 200.0]],
                [[30.0, 60.0, 0.0], [80.0, 400.0, 200.0]],
            ],
            ..stage()
        };
        // The gate begins farther inside.
        stage.models[0] = vec![[[-80.0, -60.0, 0.0], [80.0, 30.0, 100.0]]];
        let mut play = stage.play(&entities);
        play.run(look(0.0, 90.0, 0.0), 15.0);
        assert_eq!(came(&play), [0, 0], "{goal}");
        while came(&play)[0] == 0 {
            play.run(look(0.0, 90.0, 0.0), 0.01);
        }
        let here = play.seen(3)[0].origin.y;
        assert!(
            (-60.0..=30.0).contains(&here) && (y < -60.0 || here == y),
            "{here}"
        );
        play.run(look(0.0, 90.0, 0.0), 0.1);
        assert_eq!(came(&play), [1, 1], "{goal}");
        assert_eq!(play.notes_with("does not come").len(), 1);
        play.wait(12.0);
        assert_near(play.seen(3)[0].origin.y, y, 1.0);
    }
}
