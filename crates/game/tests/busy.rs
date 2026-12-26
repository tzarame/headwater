//! People who are busy in places of the map. `docs/behaviour/acting.md`, 7.2.

mod common;
#[path = "common/stage.rs"]
mod stage;

use common::{Play, assert_close, assert_near};
use headwater_world::objects::{RUN, WALK};
use headwater_world::occupations::Occupation;
use stage::{Pairs, Stage, auto, citizen, scene_entity, script};

const GOAL: &[(&str, &str)] = &[
    ("classname", "ai_goal_actbusy"),
    ("targetname", "goal"),
    ("busysearchrange", "500"),
    ("OnNPCStartedBusy", "log,Started,,0,-1"),
    ("OnNPCFinishedBusy", "log,Finished,,0,-1"),
    ("OnNPCLeft", "log,Left,,0,-1"),
];

fn goal(actor: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    [GOAL, &[("actor", actor)], more].concat()
}

fn hint(name: &'static str, origin: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("classname", "info_node_hint"),
        ("targetname", name),
        ("hinttype", "12"),
        ("hintactivity", "Bench"),
        ("origin", origin),
    ];
    [more, &own].concat()
}

/// On a bench one sits down for a second, sits for two and gets up for one and a half.
fn play(entities: &[Pairs]) -> Play {
    let mut play = Stage::default().play(entities);
    let text = |name: &str| Some(name.to_owned());
    let bench = Occupation {
        enter: text("tell"),
        stay: text("sit"),
        leave: text("wave"),
        seconds: [2.0; 2],
    };
    play.game.timing.occupations = [("bench".to_owned(), bench)].into();
    play
}

fn shown(play: &Play, entity: usize) -> Option<&str> {
    play.seen(entity)[0].movement.map(|(name, _)| name)
}

fn at(play: &Play, entity: usize) -> f64 {
    play.seen(entity)[0].origin.x
}

#[test]
fn somebody_goes_to_a_bench_sits_for_a_while_and_gets_up() {
    let mut play = play(&[
        auto(&["goal,ForceNPCToActBusy,ann seat,0,-1"]),
        citizen("ann", "0 0 0"),
        goal("ann", &[]),
        hint("seat", "200 0 8", &[("angles", "0 90 0")]),
    ]);
    play.wait(1.0);
    assert_eq!(shown(&play, 2), Some(WALK));
    play.wait(2.0);
    assert_close(play.seen(2)[0].origin, [200.0, 0.0, 0.0], 0.05);
    assert_near(play.yaw(2), 90.0, 0.01);
    assert_eq!(
        (shown(&play, 2), play.count("log.started()")),
        (Some("tell"), 0)
    );
    play.wait(1.0);
    assert_eq!(shown(&play, 2), Some("sit"));
    play.wait(2.0);
    assert_eq!(shown(&play, 2), Some("wave"));
    play.wait(2.0);
    assert_eq!(shown(&play, 2), None);
    let [started, finished] = ["log.started()", "log.finished()"].map(|s| play.heard(s));
    assert_eq!([started.len(), finished.len()], [1, 1]);
    // After 200 units, a quarter of a turn and a second.
    assert_near(started[0], 3.7, 0.05);
    assert_near(finished[0] - started[0], 3.5, 0.05);
    // The goal does not go on by itself.
    play.wait(5.0);
    assert_eq!(play.count("log.started()"), 1);
}

#[test]
fn a_signal_tells_how_to_get_there_and_for_how_long() {
    let run = |words: &'static str, more: &[(&'static str, &'static str)]| {
        let signal: &str = format!("goal,ForceNPCToActBusy,{words},0,-1").leak();
        play(&[
            auto(&[signal]),
            citizen("ann", "0 0 0"),
            goal("nobody", &[]),
            hint("seat", "200 0 8", more),
        ])
    };
    let mut fast = run("ann seat $act_run 0", &[]);
    fast.wait(0.5);
    assert_eq!(shown(&fast, 2), Some(RUN));
    // 0 is for ever.
    fast.wait(30.0);
    assert_eq!(
        (shown(&fast, 2), at(&fast, 2).round()),
        (Some("sit"), 200.0)
    );
    assert_eq!(fast.count("log.finished()"), 0);
    // There at once, by the signal or by the name of what to do. The first name counts.
    let at_once = [("hintactivity", "bench teleport")];
    for (words, more) in [("ann seat teleport 5", &[][..]), ("ann seat 5", &at_once)] {
        let mut play = run(words, more);
        play.wait(0.1);
        assert_eq!((at(&play, 2), shown(&play, 2)), (200.0, Some("tell")));
        play.wait(8.0);
        let [started, finished] = ["log.started()", "log.finished()"].map(|s| play.heard(s)[0]);
        assert_near(finished - started, 6.5, 0.05);
    }
    // An order is an order, also for those who begin nothing alone (7.11).
    let mut led = play(&[
        auto(&[
            "ann,StartScripting,,0,-1",
            "goal,ForceNPCToActBusy,ann seat,0.1,-1",
        ]),
        citizen("ann", "0 0 0"),
        goal("nobody", &[]),
        hint("seat", "200 0 8", &[]),
    ]);
    led.wait(4.0);
    assert_eq!(led.count("log.started()"), 1);
    // Without a place it is the nearest free one.
    let mut near = run("ann", &[]);
    near.wait(3.0);
    assert_near(at(&near, 2), 200.0, 0.05);
}

#[test]
fn people_choose_free_places_by_themselves_as_long_as_they_shall() {
    let mut play = play(&[
        auto(&["goal,Activate,,0,-1", "goal,Deactivate,,40,-1"]),
        citizen("cit_1", "0 0 0"),
        citizen("cit_2", "0 100 0"),
        goal("cit_*", &[]),
        hint("a", "200 0 8", &[]),
        hint("b", "200 100 8", &[]),
        hint("c", "200 200 8", &[]),
        hint("off", "10 0 8", &[("StartHintDisabled", "1")]),
        hint("far", "0 900 8", &[]),
        hint("exit", "10 50 8", &[("hinttype", "903")]),
    ]);
    play.wait(5.0);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..340 {
        play.wait(0.1);
        let [a, b] = [2, 3].map(|entity| play.seen(entity)[0].origin.round());
        let sits = |entity| shown(&play, entity) == Some("sit");
        assert!(a != b || !sits(2) || !sits(3), "both at {a}");
        for (place, entity) in [(a, 2), (b, 3)] {
            if sits(entity) {
                assert_eq!(place.x, 200.0, "{place}");
                seen.insert(place.y as i32);
            }
        }
    }
    // Each of them has been somewhere else after a while.
    assert_eq!(seen, [0, 100, 200].into());
    assert!(play.count("log.finished()") >= 6);
    // Then everybody gets up, and nobody sits down again.
    play.wait(12.0);
    let count = play.count("log.started()");
    assert_eq!(count, play.count("log.finished()"));
    assert_eq!((shown(&play, 2), shown(&play, 3)), (None, None));
}

/// The map switches places off and on again.
#[test]
fn people_take_no_places_that_are_off() {
    for (signal, is_free) in [("a,EnableHint,,0,-1", true), ("a,DisableHint,,0,-1", false)] {
        let mut play = play(&[
            auto(&["goal,Activate,,1,-1", signal]),
            citizen("cit", "0 0 0"),
            goal("cit", &[]),
            hint(
                "a",
                "200 0 8",
                &[("StartHintDisabled", if is_free { "1" } else { "0" })],
            ),
        ]);
        play.wait(30.0);
        assert_eq!(play.count("log.started()") > 0, is_free, "{signal}");
    }
}

/// `docs/behaviour/acting.md`, 7.11.
#[test]
fn whoever_the_map_leads_begins_nothing_alone() {
    for back in ["cit,StopScripting,,8,-1", "cit,ExitScripting,,8,-1"] {
        let mut play = play(&[
            auto(&["goal,Activate,,1,-1", "cit,StartScripting,,0,-1"]),
            citizen("cit", "0 0 0"),
            // Twice is not more than once.
            auto(&["cit,StartScripting,,2,-1", back]),
            goal("cit", &[]),
            hint("a", "200 0 8", &[]),
        ]);
        play.wait(7.9);
        assert_eq!((play.count("log.started()"), at(&play, 2)), (0, 0.0));
        play.wait(6.0);
        assert_eq!(play.count("log.started()"), 1, "{back}");
    }
}

#[test]
fn some_only_go_to_places_of_their_own() {
    let mut ann = citizen("ann", "0 0 0");
    ann.push(("hintgroup", "Hall"));
    let mut play = play(&[
        auto(&[]),
        ann,
        goal("ann", &[("StartActive", "1")]),
        hint("a", "100 0 8", &[]),
        hint("b", "200 0 8", &[("Group", "hall")]),
    ]);
    play.wait(3.5);
    assert_near(at(&play, 2), 200.0, 0.05);
}

#[test]
fn whoever_shall_leave_goes_away_and_is_gone() {
    let mut ann = citizen("ann", "0 0 0");
    ann.push(("OnUser1", "goal,ForceThisNPCToLeave,,0,-1"));
    let mut play = play(&[
        auto(&[
            "goal,ForceNPCToActBusy,ann seat teleport 0,0,-1",
            "ann,FireUser1,,3,-1",
        ]),
        ann,
        goal("ann", &[]),
        hint("seat", "200 0 8", &[]),
        hint("door", "400 0 8", &[("hinttype", "903")]),
        hint("farther", "900 0 8", &[("hinttype", "903")]),
    ]);
    play.wait(4.0);
    // `FireUser1` comes from the start of the map, so nobody has set it off.
    assert_eq!(play.seen(2).len(), 1);
    let play = &mut play_leaving();
    play.wait(4.0);
    assert!(at(play, 2) > 230.0);
    play.wait(2.0);
    assert_eq!((play.seen(2).len(), play.count("log.left()")), (0, 1));
}

/// Ann is noticed by a trigger, which makes her the one who has set the signal off.
fn play_leaving() -> Play {
    let mut play = Stage {
        models: vec![vec![[[150.0, -50.0, 0.0], [250.0, 50.0, 80.0]]]],
        ..Stage::default()
    }
    .play(&[
        auto(&["goal,ForceNPCToActBusy,ann seat teleport 0,0,-1"]),
        citizen("ann", "0 0 0"),
        goal("ann", &[]),
        hint("seat", "200 0 8", &[]),
        hint("door", "400 0 8", &[("hinttype", "903")]),
        hint("farther", "900 0 8", &[("hinttype", "903")]),
        vec![
            ("classname", "trigger_once"),
            ("model", "*1"),
            ("spawnflags", "2"),
            ("OnTrigger", "goal,ForceThisNPCToLeave,,3,-1"),
        ],
    ]);
    play.wait(0.1);
    play
}

#[test]
fn scripts_and_scenes_can_take_somebody_away() {
    let act = script("act", "ann", "400 0 0", &[]);
    let mut play = play(&[
        auto(&[
            "goal,ForceNPCToActBusy,ann seat teleport 0,0,-1",
            "act,BeginSequence,,3,-1",
        ]),
        citizen("ann", "0 0 0"),
        goal("ann", &[]),
        hint("seat", "200 0 8", &[]),
        act,
        scene_entity(&[]),
    ]);
    play.wait(9.0);
    assert_near(at(&play, 2), 400.0, 0.05);
    assert_eq!(
        (play.count("log.end()"), play.count("log.finished()")),
        (1, 0)
    );
    assert_eq!(shown(&play, 2), None);
}
