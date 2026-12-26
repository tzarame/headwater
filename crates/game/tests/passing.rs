//! People make way for the player, or let the player pass. Scenarios "Очередь на вокзале" and "Ящик на пути" of
//! `openspec/changes/living-map/specs/map-objects/spec.md`.

mod common;
#[path = "common/stage.rs"]
mod stage;

use glam::{DQuat, DVec3};
use headwater_movement::{Controls, PLACEHOLDERS};
use headwater_world::occupations::Occupation;

use common::{Boxes, IDLE, Play, assert_close, assert_near, people, walk};
use stage::{Stage, citizen, script};

/// A passage that is hardly wider than the player, along x.
fn passage() -> Boxes {
    vec![
        [[-100.0, 20.0, 0.0], [600.0, 40.0, 200.0]],
        [[-100.0, -40.0, 0.0], [600.0, -20.0, 200.0]],
    ]
}

/// Where the player stops in front of someone 16 units wide.
const REACH: f64 = 8.0 + PLACEHOLDERS.width / 2.0;

/// People whom the map has told to stay.
fn play(places: &[&str]) -> Play {
    let person = |place| [("classname", "npc_citizen"), ("origin", place)];
    let mut entities: Vec<_> = places.iter().map(|place| person(*place)).collect();
    entities.push([
        ("classname", "logic_auto"),
        ("OnMapSpawn", "npc_citizen,StartScripting,,0,-1"),
    ]);
    let entities: Vec<&[_]> = entities.iter().map(|pairs| &pairs[..]).collect();
    Play::with_shapes([0.0; 3], passage(), &[], &entities, people, true)
}

/// Seconds until the player is this far. Stays on the floor all the way.
fn time_to(play: &mut Play, x: f64) -> f64 {
    for step in 0..1000 {
        if play.player.feet().x > x {
            return f64::from(step) * 0.01;
        }
        play.step(walk(0.0), false);
        assert!(step < 5 || play.player.is_on_floor());
    }
    panic!("held at {}", play.player.feet());
}

#[test]
fn whoever_is_walked_against_for_a_second_lets_the_player_pass() {
    let mut play = play(&["100 0 0"]);
    let place = play.shift(1);
    let before = 100.0 - REACH;
    time_to(&mut play, before - 0.5);
    play.run(walk(0.0), 0.9);
    assert_near(play.player.feet().x, before, 0.1);
    let time = time_to(&mut play, 100.0 + REACH);
    assert!((0.1..0.6).contains(&time), "{time}");
    // Nobody was moved, and the way is closed again from the other side.
    assert_eq!(play.shift(1), place);
    play.run(walk(0.0), 0.2).run(walk(180.0), 1.0);
    assert_near(play.player.feet().x, 100.0 + REACH, 0.1);
    play.run(walk(180.0), 1.5);
    assert!(play.player.feet().x < before);
}

#[test]
fn the_second_starts_again_whenever_the_player_stops() {
    let mut play = play(&["60 0 0"]);
    for controls in [IDLE, walk(90.0), walk(180.0)] {
        play.run(walk(0.0), 0.95).run(controls, 0.02);
    }
    assert_near(play.player.feet().x, 60.0 - REACH, 5.0);
    play.run(walk(0.0), 2.0);
    assert!(play.player.feet().x > 60.0 + REACH);
}

#[test]
fn stopping_inside_of_somebody_holds_nobody() {
    let mut play = play(&["100 0 0", "110 0 0"]);
    time_to(&mut play, 95.0);
    play.wait(3.0);
    assert!(play.player.is_on_floor());
    let inside = play.player.feet();
    // Back without waiting. Behind the player they are solid.
    play.run(walk(180.0), 0.5);
    assert!(inside.x - play.player.feet().x > 50.0);
    play.run(walk(0.0), 0.8);
    assert_near(play.player.feet().x, 100.0 - REACH, 0.1);
    // Both at once, or one after the other, but not for ever.
    assert!(time_to(&mut play, 110.0 + REACH) < 2.5);
}

#[test]
fn things_do_not_let_the_player_pass() {
    let mut walls = passage();
    walls.push([[90.0, -20.0, 0.0], [110.0, 20.0, 60.0]]);
    let mut play = Play::new([0.0; 3], walls, &[], &[]);
    play.run(walk(0.0), 5.0);
    assert_near(play.player.feet().x, 90.0 - PLACEHOLDERS.width / 2.0, 0.1);
    // A movable one neither.
    let post = [[[90.0, -20.0, 0.0], [110.0, 20.0, 60.0]]];
    let brush = [("classname", "func_brush"), ("model", "*1")];
    let mut play = Play::new([0.0; 3], passage(), &[post.to_vec()], &[&brush]);
    let runs = Controls {
        is_fast: true,
        ..walk(0.0)
    };
    play.run(runs, 5.0);
    assert_near(play.player.feet().x, 90.0 - PLACEHOLDERS.width / 2.0, 0.1);
}

/// Ann stands there, looks to where the player comes from and can walk.
fn ann(place: &'static str, walls: Boxes) -> Play {
    let stage = Stage {
        feet: [0.0; 3],
        walls,
        ..Stage::default()
    };
    let mut own = citizen("ann", place);
    own.push(("angles", "0 180 0"));
    stage.play(&[own])
}

fn place(play: &Play) -> DVec3 {
    play.seen(1)[0].origin
}

/// Whether the player is inside of Ann, however she is turned.
fn are_mixed(play: &Play) -> bool {
    let way = (play.player.feet() - place(play)).truncate().abs();
    way.max_element() < REACH - 5.0
}

#[test]
fn whoever_has_nothing_to_do_steps_aside_and_looks_at_the_player() {
    for (from, yaw) in [("100 0 0", 0.0), ("100 5 0", 0.0), ("70 -70 0", -45.0)] {
        let mut play = ann(from, Vec::new());
        let home = place(&play);
        let along = DQuat::from_rotation_z(f64::from(yaw).to_radians()) * DVec3::X;
        let mut time = 0.0;
        while play.player.feet().dot(along) < 200.0 {
            play.step(walk(yaw), false);
            time += 0.01;
            assert!(!are_mixed(&play), "{from}: inside of her");
            assert!(time < 2.5, "{from}: held at {}", play.player.feet());
        }
        let aside = place(&play) - home;
        assert!(aside.dot(along).abs() < 0.1, "{aside}");
        // From where she stood, not to the other side.
        assert!(home.y != 5.0 || aside.y > 0.0, "{aside}");
        // Nothing calls her back.
        play.wait(3.0);
        assert_close(place(&play) - home, aside.to_array(), 0.1);
        // She has not turned her back to the player.
        let ahead = play.seen(1)[0].turn * DVec3::X;
        assert!(ahead.dot(aside) < 0.0, "{from}: she looks along {ahead}");
    }
}

/// Ann is busy with this at (100, 0) and has begun with it before the player comes.
fn busy_ann(stays: &str) -> Play {
    let hint = [
        ("classname", "info_node_hint"),
        ("targetname", "place"),
        ("hinttype", "12"),
        ("hintactivity", "Job"),
        ("origin", "100 0 0"),
        ("angles", "0 90 0"),
    ];
    let goal = [
        ("classname", "ai_goal_actbusy"),
        ("targetname", "goal"),
        ("actor", "ann"),
        ("OnNPCStartedBusy", "log,Started,,0,-1"),
        ("OnNPCFinishedBusy", "log,Finished,,0,-1"),
    ];
    let stage = Stage {
        feet: [-300.0, 0.0, 0.0],
        ..Stage::default()
    };
    let force = stage::auto(&["goal,ForceNPCToActBusy,ann place 0,0,-1"]);
    let mut play = stage.play(&[
        citizen("ann", "100 0 0"),
        hint.to_vec(),
        goal.to_vec(),
        force,
    ]);
    let job = Occupation {
        stay: Some(stays.to_owned()),
        ..Occupation::default()
    };
    play.game.timing.occupations = [("job".to_owned(), job)].into();
    play.wait(1.5);
    assert_eq!(play.count("log.started()"), 1);
    play
}

fn shown(play: &Play) -> Option<&str> {
    play.seen(1)[0].movement.map(|(name, _)| name)
}

#[test]
fn whoever_stands_somewhere_for_a_reason_comes_back() {
    let mut play = busy_ann("wave");
    time_to(&mut play, 120.0);
    assert!(place(&play).y.abs() > REACH, "{}", place(&play));
    // Not while the player is near.
    play.wait(3.0);
    assert!(place(&play).y.abs() > REACH, "{}", place(&play));
    play.run(walk(0.0), 1.0).wait(3.0);
    assert_close(place(&play), [100.0, 0.0, 0.0], 0.1);
    assert_near(play.yaw(1), 90.0, 0.1);
    assert_eq!(shown(&play), Some("wave"));
    let heard = ["started", "finished"].map(|name| play.count(&format!("log.{name}()")));
    assert_eq!(heard, [1, 0]);
}

#[test]
fn whoever_sits_stays() {
    let mut play = busy_ann("sit");
    time_to(&mut play, 100.0 - REACH - 0.5);
    play.run(walk(0.0), 0.9);
    assert_near(play.player.feet().x, 100.0 - REACH, 0.1);
    time_to(&mut play, 130.0);
    assert_close(place(&play), [100.0, 0.0, 0.0], 0.1);
    assert_eq!(shown(&play), Some("sit"));
}

/// Others who walk come towards the player, as in the square of `d1_trainstation_02`.
#[test]
fn whoever_comes_along_goes_around_and_on() {
    let mut play = Stage {
        feet: [0.0; 3],
        ..Stage::default()
    }
    .play(&[
        citizen("ann", "300 0 0"),
        vec![
            ("classname", "info_node_hint"),
            ("targetname", "place"),
            ("hinttype", "12"),
            ("origin", "-300 0 0"),
        ],
        vec![
            ("classname", "ai_goal_actbusy"),
            ("targetname", "goal"),
            ("actor", "ann"),
        ],
        stage::auto(&["goal,ForceNPCToActBusy,ann place 0,0,-1"]),
    ]);
    let time = time_to(&mut play, 300.0);
    assert!(time < 3.0, "{time}");
    assert!(!are_mixed(&play));
    play.wait(9.0);
    assert_close(place(&play), [-300.0, 0.0, 0.0], 0.1);
}

#[test]
fn there_has_to_be_room_beside_her() {
    // A wall at the nearer side.
    let wall = vec![[[0.0, 20.0, 0.0], [300.0, 40.0, 200.0]]];
    let mut play = ann("100 3 0", wall);
    time_to(&mut play, 200.0);
    assert!(place(&play).y < -REACH, "{}", place(&play));
    // Walls at both: ahead of the player, who gets through after a second.
    let mut play = ann("100 0 0", passage());
    time_to(&mut play, 85.0);
    assert!(place(&play).x > 105.0 && !are_mixed(&play));
    time_to(&mut play, 300.0);
    // There is no way ahead either.
    let mut end = passage();
    end.push([[112.0, -20.0, 0.0], [120.0, 20.0, 100.0]]);
    let mut play = ann("100 0 0", end);
    time_to(&mut play, 100.0 - REACH - 0.5);
    let time = time_to(&mut play, 85.0);
    assert!((0.2..0.4).contains(&time), "{time}");
}

#[test]
fn whom_a_script_leads_stays() {
    let stage = Stage {
        feet: [0.0; 3],
        ..Stage::default()
    };
    let idles = [("m_iszIdle", "Sit"), ("spawnflags", "4")];
    let bring = stage::auto(&["act,MoveToPosition,,0,-1"]);
    let act = script("act", "ann", "100 0 0", &idles);
    let mut play = stage.play(&[citizen("ann", "100 0 0"), act, bring]);
    time_to(&mut play, 100.0 - REACH - 0.5);
    play.run(walk(0.0), 0.9);
    assert_near(play.player.feet().x, 100.0 - REACH, 0.1);
    time_to(&mut play, 100.0 + REACH);
    assert_close(place(&play), [100.0, 0.0, 0.0], 0.1);
}
