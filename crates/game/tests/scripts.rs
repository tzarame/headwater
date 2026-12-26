//! `scripted_sequence`. `docs/behaviour/acting.md`, section 4.

mod common;
#[path = "common/stage.rs"]
mod stage;

use glam::DVec3;
use headwater_game::Event;

use common::{Play, assert_close, assert_near};
use headwater_world::timing::Body;
use stage::{Pairs, Stage, auto, citizen, script};

/// The movement that Ann shows. She is the second entity.
fn shown(play: &Play) -> Option<String> {
    let movement = play.seen(2)[0].movement;
    movement.map(|(name, _)| name.to_owned())
}

fn ann(signals: &[&'static str], scripts: &[Pairs]) -> Play {
    let mut entities = vec![auto(signals), citizen("ann", "0 0 0")];
    entities.extend_from_slice(scripts);
    Stage::default().play(&entities)
}

#[test]
fn a_script_brings_somebody_and_waits_until_it_shall_begin() {
    let more = [
        ("m_iszIdle", "Sit"),
        ("m_iszPlay", "Wave"),
        ("m_iszPostIdle", "Tell"),
        ("spawnflags", "4"),
    ];
    let signals = ["act,MoveToPosition,,0,-1", "act,BeginSequence,,5,-1"];
    let mut play = ann(&signals, &[script("act", "ann", "200 0 0", &more)]);
    play.wait(1.0);
    assert_eq!(shown(&play), Some("act_walk".to_owned()));
    play.wait(1.5);
    assert_close(play.seen(2)[0].origin, [200.0, 0.0, 0.0], 0.05);
    assert_eq!(shown(&play), Some("sit".to_owned()));
    play.wait(2.4);
    assert_eq!(play.count("log.begin()"), 0);
    play.wait(0.2);
    assert_eq!(play.heard("log.begin()"), [5.01]);
    assert_eq!(shown(&play), Some("wave".to_owned()));
    play.wait(1.5);
    // The map hears of the end before the movement that comes after it.
    assert_eq!(play.heard("log.end()"), [6.51]);
    assert_eq!(shown(&play), Some("tell".to_owned()));
    // Of that one the last picture stays.
    play.wait(3.0);
    assert_eq!(shown(&play), Some("tell".to_owned()));
    assert_eq!(play.count("log.end()"), 1);
}

#[test]
fn people_come_to_a_script_as_it_says() {
    // How, and when it begins, where they are half a second after the start, and then.
    let from = DVec3::ZERO;
    let there = [200.0, 0.0, 0.0];
    for (how, begins, early, late, turn) in [
        ("0", 0.01, from, [0.0; 3], 0.0),
        ("1", 2.7, DVec3::X * 39.0, there, 90.0),
        ("2", 1.7, DVec3::X * 78.0, there, 90.0),
        ("3", 1.7, DVec3::X * 78.0, there, 90.0),
        ("4", 0.01, DVec3::from(there), there, 90.0),
        ("5", 0.5, from, [0.0; 3], 90.0),
    ] {
        let more = [
            ("m_fMoveTo", how),
            ("m_iszCustomMove", "Run"),
            ("angles", "0 90 0"),
        ];
        let mut play = ann(
            &["act,BeginSequence,,0,-1"],
            &[script("act", "ann", "200 0 0", &more)],
        );
        play.wait(0.5);
        let ann = play.seen(2)[0].origin;
        assert!((ann - early).length() < 3.0, "{how}: {ann}");
        play.wait(3.0);
        assert_near(play.heard("log.begin()")[0], begins, 0.06);
        assert_close(play.seen(2)[0].origin, late, 0.05);
        assert_near(play.yaw(2), turn, 0.01);
    }
}

#[test]
fn a_script_can_ask_for_somebody_as_soon_as_they_are_there() {
    // Bit 16. Bob comes out of a template.
    let template: Pairs = vec![
        ("classname", "point_template"),
        ("targetname", "maker"),
        ("Template01", "bob"),
    ];
    let act = script("act", "bob", "200 0 0", &[("spawnflags", "16")]);
    let mut play = ann(
        &["maker,ForceSpawn,,1,-1", "act,BeginSequence,,5,-1"],
        &[citizen("bob", "0 100 0"), template, act],
    );
    play.wait(2.0);
    assert!((50.0..150.0).contains(&play.seen(3)[0].origin.x));
    play.wait(2.5);
    assert_close(play.seen(3)[0].origin, [200.0, 0.0, 0.0], 0.05);
    assert_eq!(play.count("log.begin()"), 0);
    play.wait(1.0);
    assert_eq!(play.heard("log.begin()"), [5.01]);
}

#[test]
fn scripts_with_one_name_begin_together() {
    let bob = citizen("bob", "0 100 0");
    let far = script("act", "ann", "300 0 0", &[]);
    let near = script("act", "bob", "50 100 0", &[("m_iszIdle", "Sit")]);
    let mut play = ann(&["act,BeginSequence,,0,-1"], &[bob, far, near]);
    play.wait(1.5);
    let bob = &play.seen(3)[0];
    assert_close(bob.origin, [50.0, 100.0, 0.0], 0.05);
    assert_eq!(bob.movement.map(|(name, _)| name), Some("sit"));
    play.wait(3.0);
    let begins = play.heard("log.begin()");
    assert_eq!(begins.len(), 2);
    assert_near(begins[0], 3.2, 0.05);
    assert_near(begins[1], begins[0], 0.011);
}

#[test]
fn one_script_goes_on_where_another_one_ends() {
    let first = [("m_iszPlay", "Push"), ("m_iszNextScript", "second")];
    let second = [("m_fMoveTo", "0"), ("angles", "0 10 0")];
    let mut play = ann(
        &["first,BeginSequence,,0,-1"],
        &[
            script("first", "ann", "200 0 0", &first),
            script("second", "ann", "900 0 0", &second),
        ],
    );
    play.wait(3.5);
    let [_, begins] = play.heard("log.begin()")[..] else {
        panic!("not both have begun");
    };
    assert_near(begins, play.heard("log.end()")[0], 0.011);
    assert_eq!(shown(&play), Some("wave".to_owned()));
    // That movement has carried her there and turned her.
    assert_close(play.seen(2)[0].origin, [230.0, 0.0, 0.0], 0.05);
    assert_near(play.yaw(2), 90.0, 0.01);
    play.wait(1.5);
    assert_eq!(shown(&play), None);
}

#[test]
fn a_movement_tells_its_script_when_something_happens() {
    let more = [
        ("m_iszPlay", "Tell"),
        ("m_fMoveTo", "0"),
        ("OnScriptEvent01", "log,One,,0,-1"),
        ("OnScriptEvent02", "log,Two,,0,-1"),
        ("OnScriptEvent03", "log,Never,,0,-1"),
    ];
    let mut play = ann(
        &["act,BeginSequence,,1,-1"],
        &[script("act", "ann", "0 0 0", &more)],
    );
    let mut sounds = Vec::new();
    for step in 0..300 {
        play.wait(0.01);
        for (_, event) in play.game.events() {
            if let Event::Sounds { sound } = event {
                sounds.push((step, sound.clone()));
            }
        }
    }
    let begin = play.heard("log.begin()")[0];
    assert_near(play.heard("log.one()")[0], begin + 0.25, 0.011);
    assert_near(play.heard("log.two()")[0], begin + 1.0, 0.011);
    let count = play.count("log.one()") + play.count("log.two()") + play.count("log.never()");
    assert_eq!(count, 2);
    // Each once, also the one at the very start.
    let [(start, first), (middle, second)] = &sounds[..] else {
        panic!("{sounds:?}");
    };
    assert_eq!([first.as_str(), second], ["test.step", "test.bang"]);
    assert_near(f64::from(*start), begin * 100.0, 2.0);
    assert_near(f64::from(*middle), begin * 100.0 + 50.0, 2.0);
}

#[test]
fn a_script_means_those_around_it_and_is_gone_after_its_work() {
    // Two have the name: the nearest one within the radius is meant, or nobody.
    for (radius, begins) in [("0", 1.2), ("150", 1.2), ("90", 0.01)] {
        let far = citizen("npc", "600 0 0");
        let near = citizen("npc", "100 0 0");
        let act = script("act", "npc", "200 0 0", &[("m_flRadius", radius)]);
        let signals = ["act,BeginSequence,,0,-1", "act,BeginSequence,,6,-1"];
        let mut play = Stage::default().play(&[auto(&signals), far, near, act]);
        play.wait(9.0);
        assert_near(play.heard("log.begin()")[0], begins, 0.05);
        assert_eq!(play.count("log.begin()"), 1);
        assert_eq!(play.seen(2)[0].origin.x, 600.0);
        let is_there = (play.seen(3)[0].origin.x - 200.0).abs() < 0.05;
        assert_eq!(is_there, radius != "90");
    }
    // With bit 4 it can begin again. Without a movement it only brings somebody.
    let signals = ["act,BeginSequence,,0,-1", "act,BeginSequence,,6,-1"];
    let more = [("spawnflags", "4"), ("m_iszPlay", "")];
    let mut play = ann(&signals, &[script("act", "ann", "200 0 0", &more)]);
    play.wait(9.0);
    let ends = play.heard("log.end()");
    assert_eq!(ends.len(), 2);
    assert_near(ends[0], 2.2, 0.05);
    assert_near(ends[1], 6.01, 0.011);
    assert_eq!(play.heard("log.begin()"), ends);
}

#[test]
fn a_thing_goes_into_a_hand_and_out_of_it() {
    let signals = [
        "hat,SetParentAttachment,hand,0.1,-1",
        "hat,SetParent,ann,0.2,-1",
        "act,BeginSequence,,0.2,-1",
        "hat,SetParentAttachment,Hand,0.5,-1",
        "hat,ClearParent,,1.5,-1",
        "ann,SetParent,hat,2.4,-1",
        "ann,SetParent,,2.5,-1",
        "act,BeginSequence,,2.6,-1",
    ];
    let act = script("act", "ann", "200 0 0", &[("spawnflags", "4")]);
    let mut play = ann(&signals, &[citizen("hat", "0 80 0"), act]);
    // Without a parent there is no hand.
    play.wait(0.15);
    assert_eq!(play.seen(3)[0].hangs, None);
    play.wait(0.3);
    let hat = &play.seen(3)[0];
    assert_eq!((hat.hangs, hat.origin.y.round()), (None, 80.0));
    play.wait(0.5);
    let ann = play.seen(2)[0].clone();
    let hat = &play.seen(3)[0];
    assert_eq!(hat.hangs, Some((ann.id, "hand")));
    assert_close(hat.origin, ann.origin.into(), 1e-6);
    play.wait(1.5);
    let hat = &play.seen(3)[0];
    assert_eq!(hat.hangs, None);
    assert!(hat.origin.x < play.seen(2)[0].origin.x - 20.0);
    assert_eq!(play.notes_with("cannot hang on hand").len(), 1);
}

/// `docs/behaviour/map-logic.md`, 3.14.
#[test]
fn what_is_carried_is_in_nobodys_way_and_goes_with_its_bearer() {
    let run = |signals: &[&'static str]| {
        let mut crate_ = citizen("crate", "0 80 0");
        crate_.push(("parentname", "ann"));
        let mut play = ann(signals, &[crate_]);
        play.wait(1.0);
        let body = play.player.body();
        let is_free = |x, y| play.game.world.is_free(body, DVec3::new(x, y, 1.0));
        (is_free(0.0, 80.0), play.seen(2).len(), play.seen(3).len())
    };
    let hangs = "crate,SetParentAttachment,hand,0.1,-1";
    assert_eq!(run(&[]), (false, 1, 1));
    assert_eq!(run(&[hangs]), (true, 1, 1));
    assert_eq!(run(&[hangs, "ann,Kill,,0.5,-1"]), (true, 0, 0));
    // On its own it is as solid as before, where the hand was.
    let (_, people, things) = run(&[hangs, "crate,ClearParent,,0.5,-1", "ann,Kill,,0.6,-1"]);
    assert_eq!((people, things), (0, 1));
}

#[test]
fn a_thing_that_was_let_go_is_solid_again() {
    let signals = [
        "crate,SetParentAttachment,hand,0.1,-1",
        "crate,ClearParent,,0.5,-1",
        "ann,Kill,,0.6,-1",
    ];
    let mut thing = citizen("crate", "0 80 0");
    thing.push(("parentname", "ann"));
    let mut play = ann(&signals, &[thing]);
    play.wait(1.0);
    let there = play.seen(3)[0].origin + DVec3::Z;
    assert!(!play.game.world.is_free(play.player.body(), there));
}

/// `docs/behaviour/acting.md`, 7.7.
#[test]
fn somebody_gets_something_into_the_hand_and_loses_it_again() {
    const SUITCASE: &str = "weapon_citizensuitcase";
    let signals = [
        "ann,GiveWeapon,Weapon_CitizenSuitcase,0.1,-1",
        "ann,GiveWeapon,weapon_unknown,0.2,-1",
        "ann,GiveWeapon,weapon_crowbar,1,-1",
        "ann_weapon,Kill,,2,-1",
        "ann,GiveWeapon,weapon_crowbar,3,-1",
        "ann,Kill,,4,-1",
    ];
    let mut play = ann(&signals, &[]);
    let mut body = Body::default();
    body.holds = [SUITCASE, "weapon_crowbar"].map(str::to_owned).into();
    play.game.timing.bodies.insert(2, body);
    let holds = |play: &Play| {
        play.seen(2)
            .first()
            .and_then(|ann| ann.holds.map(str::to_owned))
    };
    assert_eq!(holds(&play), None);
    play.wait(0.5);
    // What has no model is not given, and takes nothing away.
    assert_eq!(holds(&play).as_deref(), Some(SUITCASE));
    assert_eq!(play.notes_with("gets no weapon_unknown").len(), 1);
    play.wait(1.0);
    assert_eq!(holds(&play).as_deref(), Some("weapon_crowbar"));
    assert_eq!(play.game.find("ann_weapon").len(), 1);
    play.wait(1.0);
    assert_eq!(
        (holds(&play), play.game.find("ann_weapon").len()),
        (None, 0)
    );
    play.wait(2.0);
    assert_eq!(play.game.find("ann_weapon").len(), 0);
}

#[test]
fn a_load_changes_how_somebody_walks_and_stands() {
    let act = script("act", "ann", "200 0 0", &[("m_iszPlay", "")]);
    let signals = [
        "ann,GiveWeapon,weapon_citizensuitcase,0,-1",
        "act,BeginSequence,,1,-1",
    ];
    let entities = [auto(&signals), citizen("ann", "0 0 0"), act];
    for has_movements in [true, false] {
        let stage = Stage {
            can_act: true,
            ..Stage::default()
        };
        let mut play = stage.play(&entities);
        let mut body = Body::default();
        body.holds = vec!["weapon_citizensuitcase".to_owned()];
        play.game.timing.bodies.insert(2, body);
        let own = play.game.timing.movements.get_mut(&2).unwrap();
        if has_movements {
            for (name, usual) in [
                ("act_walk_suitcase", "act_walk"),
                ("act_idle_suitcase", "sit"),
            ] {
                own.insert(name.to_owned(), own[usual].clone());
            }
        }
        let shown = |play: &Play| {
            let stance = play.seen(2)[0].stance.clone().unwrap();
            let idle = stance
                .layers
                .first()
                .map(|show| (show.name.to_owned(), show.share));
            (stance.walk.map(|walk| walk.name.to_owned()), idle)
        };
        play.wait(0.5);
        let idle = Some(("act_idle_suitcase".to_owned(), 1.0));
        assert_eq!(shown(&play), (None, idle.filter(|_| has_movements)));
        play.wait(1.5);
        let (walk, idle) = shown(&play);
        let expected = if has_movements {
            "act_walk_suitcase"
        } else {
            "act_walk"
        };
        assert_eq!(walk.as_deref(), Some(expected));
        // It does not cover the walk.
        assert!(idle.is_none_or(|idle| idle.1 < 0.01));
    }
}

/// On `d1_trainstation_06` the crowbar in the hand of Barney gets `TurnOn`.
#[test]
fn a_signal_does_not_make_solid_what_is_in_a_hand() {
    let brush = [
        ("classname", "func_brush"),
        ("targetname", "crowbar"),
        ("model", "*1"),
        ("parentname", "ann"),
    ];
    let is_free = |signals: &[&'static str]| {
        let entities = [auto(signals), citizen("ann", "0 0 0"), brush.to_vec()];
        let mut play = Stage {
            models: vec![vec![[[200.0, 0.0, 0.0], [220.0, 20.0, 60.0]]]],
            ..Stage::default()
        }
        .play(&entities);
        play.wait(1.0);
        let there = play.seen(3)[0].origin + DVec3::new(210.0, 10.0, 1.0);
        play.game.world.is_free(play.player.body(), there)
    };
    let hangs = "crowbar,SetParentAttachment,hand,0.1,-1";
    let on = "crowbar,Enable,,0.5,-1";
    assert_eq!([is_free(&[on]), is_free(&[hangs, on])], [false, true]);
}

/// An empty name lets go, and is no mistake. A point that the model lacks changes nothing.
#[test]
fn nobody_hangs_on_nothing() {
    let mut thing = citizen("hat", "0 80 0");
    thing.push(("parentname", "ann"));
    let act = script("act", "ann", "200 0 0", &[]);
    let run = |signal: &'static str| {
        let signals = [signal, "act,BeginSequence,,0.5,-1"];
        let mut play = ann(&signals, &[thing.clone(), act.clone()]);
        let body = Body::default();
        play.game.timing.bodies.insert(2, body);
        play.wait(5.0);
        let hat = &play.seen(3)[0];
        let notes = play.notes_with("cannot hang on").len();
        (hat.origin.x.round(), hat.hangs.is_some(), notes)
    };
    assert_eq!(run("hat,SetParent,,0.1,-1"), (0.0, false, 0));
    assert_eq!(
        run("hat,SetParentAttachment,tail,0.1,-1"),
        (200.0, false, 1)
    );
}
