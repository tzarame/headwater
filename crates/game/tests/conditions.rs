//! `ai_script_conditions`: `docs/behaviour/acting.md`, 7.8.

mod common;
#[path = "common/stage.rs"]
mod stage;

use common::{Boxes, IDLE, Play, assert_near, look};
use headwater_movement::Controls;
use stage::{Pairs, Stage, auto, citizen, script};

type Keys<'a> = &'a [(&'static str, &'static str)];

/// The player at 0 0 0 with the eyes at 64, Ann 200 units ahead, who looks at the player, and a mark
/// on the floor to the left of her.
fn play(
    walls: Boxes,
    models: Vec<Boxes>,
    keys: Keys,
    signals: &[&'static str],
    more: &[Pairs],
) -> Play {
    let own = [
        ("classname", "ai_script_conditions"),
        ("targetname", "wait"),
        ("OnConditionsSatisfied", "log,Yes,,0,-1"),
        ("OnConditionsTimeout", "log,No,,0,-1"),
    ];
    let mut ann = citizen("ann", "200 0 0");
    ann.push(("angles", "0 180 0"));
    let mut mark = citizen("mark", "200 200 64");
    mark[0].1 = "info_target";
    let entities = [&[auto(signals), ann, mark, [keys, &own].concat()], more].concat();
    Stage {
        feet: [0.0; 3],
        walls,
        models,
        can_act: true,
        ..Stage::default()
    }
    .play(&entities)
}

/// Whether it comes true within a second while the player looks there.
fn comes_true(keys: Keys, [pitch, yaw]: [f32; 2]) -> bool {
    seen_from(Vec::new(), Vec::new(), keys, [pitch, yaw])
}

fn seen_from(walls: Boxes, models: Vec<Boxes>, keys: Keys, [pitch, yaw]: [f32; 2]) -> bool {
    let brush = [("classname", "func_brush"), ("model", "*1")];
    let more: &[Pairs] = if models.is_empty() {
        &[]
    } else {
        &[brush.to_vec()]
    };
    let mut play = play(walls, models, keys, &[], more);
    play.run(look(pitch, yaw, 0.0), 1.0);
    play.count("log.yes()") == 1
}

const ACTOR: (&str, &str) = ("Actor", "ann");
const TARGET: (&str, &str) = ("target", "mark");

#[test]
fn angles_are_whole_and_a_wedge_does_not_ask_for_the_height() {
    let of_actor = |wide, cone| {
        [
            ACTOR,
            ("PlayerActorFOV", wide),
            ("PlayerActorFOVTrueCone", cone),
        ]
    };
    // 45 degrees are 22.5 to each side.
    for (yaw, expected) in [
        (0.0, true),
        (20.0, true),
        (-20.0, true),
        (25.0, false),
        (180.0, false),
    ] {
        assert_eq!(
            comes_true(&of_actor("45", "1"), [0.0, yaw]),
            expected,
            "{yaw}"
        );
        assert_eq!(
            comes_true(&of_actor("-45", "1"), [0.0, yaw]),
            !expected,
            "{yaw}"
        );
    }
    assert!(!comes_true(&of_actor("45", "1"), [60.0, 0.0]));
    assert!(comes_true(&of_actor("45", "0"), [60.0, 0.0]));
    assert!(comes_true(&of_actor("360", "1"), [0.0, 180.0]));
    let of_target = [
        TARGET,
        ("PlayerTargetFOV", "30"),
        ("PlayerTargetFOVTrueCone", "1"),
    ];
    assert!(comes_true(&of_target, [0.0, 45.0]) && !comes_true(&of_target, [0.0, 0.0]));
}

#[test]
fn walls_and_brushes_hide_somebody_and_people_do_not() {
    let sees = [ACTOR, ("PlayerActorLOS", "1")];
    let hidden = [ACTOR, ("PlayerActorLOS", "0")];
    let any = [ACTOR, ("PlayerActorLOS", "2")];
    let wall: Boxes = vec![[[100.0, -50.0, 0.0], [110.0, 50.0, 200.0]]];
    let try_all = |walls: &Boxes, models: &[Boxes]| {
        [&sees, &hidden, &any].map(|keys| seen_from(walls.clone(), models.to_vec(), keys, [0.0; 2]))
    };
    assert_eq!(try_all(&Vec::new(), &[]), [true, false, true]);
    assert_eq!(try_all(&wall, &[]), [false, true, true]);
    assert_eq!(try_all(&Vec::new(), &[wall]), [false, true, true]);
    let mut crowded = play(
        Vec::new(),
        Vec::new(),
        &sees,
        &[],
        &[citizen("bob", "100 0 0")],
    );
    crowded.wait(1.0);
    assert_eq!(crowded.count("log.yes()"), 1);
}

#[test]
fn distances_can_be_a_limit_in_both_directions() {
    for (limit, near) in [("210", true), ("190", false), ("0", true)] {
        assert_eq!(
            comes_true(&[ACTOR, ("PlayerActorProximity", limit)], [0.0; 2]),
            near
        );
    }
    assert!(!comes_true(
        &[ACTOR, ("PlayerActorProximity", "-210")],
        [0.0; 2]
    ));
    assert!(comes_true(
        &[ACTOR, ("PlayerActorProximity", "-190")],
        [0.0; 2]
    ));
    // Ann and the mark are 210 units from each other: it hangs above the floor.
    let between = |limit| comes_true(&[ACTOR, TARGET, ("ActorTargetProximity", limit)], [0.0; 2]);
    assert!(between("220") && !between("200"));
}

#[test]
fn somebody_has_to_be_there_and_to_look() {
    let sees = ("ActorSeePlayer", "1");
    assert!(comes_true(&[ACTOR, sees], [0.0, 180.0]));
    assert!(!comes_true(&[ACTOR, ("ActorSeePlayer", "0")], [0.0; 2]));
    // Bob looks away.
    let bob = [citizen("bob", "200 -100 0")];
    let mut away = play(Vec::new(), Vec::new(), &[("Actor", "bob"), sees], &[], &bob);
    away.wait(1.0);
    assert_eq!(away.count("log.yes()"), 0);
    // Whoever is not there yet is waited for. What is asked of nobody does not count.
    assert!(!comes_true(
        &[("Actor", "nobody"), ("PlayerActorFOV", "360")],
        [0.0; 2]
    ));
    assert!(comes_true(
        &[("ScriptStatus", "1"), sees, ("PlayerBlockingActor", "2")],
        [0.0; 2]
    ));
    // Nobody fights and nobody is in a script here.
    assert!(comes_true(
        &[ACTOR, ("MinimumState", "1"), ("MaximumState", "1")],
        [0.0; 2]
    ));
    assert!(!comes_true(&[ACTOR, ("MinimumState", "3")], [0.0; 2]));
    let in_script = |wanted| {
        let act = script("act", "ann", "200 0 0", &[]);
        let begins = ["act,BeginSequence,,0,-1", "wait,Enable,,0.3,-1"];
        let keys = [ACTOR, ("ScriptStatus", wanted), ("StartDisabled", "1")];
        let mut play = play(Vec::new(), Vec::new(), &keys, &begins, &[act]);
        play.wait(1.0);
        play.count("log.yes()")
    };
    assert_eq!([in_script("0"), in_script("1")], [0, 1]);
}

#[test]
fn it_has_to_last_and_is_told_only_once() {
    let keys = [
        ACTOR,
        ("StartDisabled", "1"),
        ("PlayerActorFOV", "45"),
        ("RequiredTime", "1"),
    ];
    let signals = [
        "wait,Enable,,1,-1",
        "wait,Enable,,6,-1",
        "wait,Disable,,6.5,-1",
    ];
    let mut play = play(Vec::new(), Vec::new(), &keys, &signals, &[]);
    let away = look(0.0, 90.0, 0.0);
    // A look aside begins it anew.
    play.run(IDLE, 1.6).run(away, 0.4).run(IDLE, 4.0);
    let heard = play.heard("log.yes()");
    assert_eq!(heard.len(), 1);
    assert_near(heard[0], 3.05, 0.11);
    // Switched on again it waits again, until it is switched off.
    play.run(IDLE, 3.0);
    assert_eq!(play.count("log.yes()"), 1);
}

#[test]
fn whoever_waits_can_give_up() {
    let gives_up = |least, most| {
        let keys = [
            ACTOR,
            ("PlayerActorFOV", "45"),
            ("MinTimeout", least),
            ("MaxTimeout", most),
        ];
        let mut play = play(Vec::new(), Vec::new(), &keys, &[], &[]);
        play.run(look(0.0, 180.0, 0.0), 5.0);
        // After that it does not watch any more.
        play.run(IDLE, 1.0);
        (play.heard("log.no()"), play.count("log.yes()"))
    };
    assert_eq!(gives_up("0", "0"), (vec![], 1));
    let (times, late) = gives_up("0", "2");
    assert_near(times[0], 2.0, 0.02);
    assert_eq!((times.len(), late), (1, 0));
    let (times, _) = gives_up("1", "3");
    assert!((1.0..=3.02).contains(&times[0]), "{times:?}");
}

/// Otherwise a map could stand still for ever.
#[test]
fn a_scene_that_stands_still_goes_on_after_a_while_near_the_player() {
    let away: Controls = look(0.0, 180.0, 0.0);
    let waits = |far: &'static str, resumes: bool| {
        let input = if resumes {
            "scene,Resume,,0,-1"
        } else {
            "scene,Start,,0,-1"
        };
        let keys = [
            ACTOR,
            ("PlayerActorFOV", "45"),
            ("origin", far),
            ("OnConditionsSatisfied", input),
        ];
        let mut play = play(Vec::new(), Vec::new(), &keys, &[], &[]);
        play.run(away, 60.0);
        assert_eq!(play.count("log.yes()"), 0);
        play.run(away, 35.0).count("log.yes()")
    };
    assert_eq!(waits("500 0 0", true), 1);
    assert_eq!(waits("2000 0 0", true), 0);
    assert_eq!(waits("500 0 0", false), 0);
}
