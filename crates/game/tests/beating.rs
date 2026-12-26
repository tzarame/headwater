//! Cops with a baton. `docs/behaviour/acting.md`, 7.5.

mod common;
#[path = "common/stage.rs"]
mod stage;

use common::{Play, assert_near, look};
use glam::DVec3;
use headwater_game::Event;
use headwater_world::objects::{RUN, SWING};
use stage::{Pairs, Stage, auto, scene_entity};

fn cop(name: &'static str, origin: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("classname", "npc_metropolice"),
        ("targetname", name),
        ("origin", origin),
        ("additionalequipment", "weapon_stunstick"),
        ("OnStunnedPlayer", "log,Stunned,,0,-1"),
    ];
    [more, &own].concat()
}

fn hate(more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("classname", "ai_relationship"),
        ("targetname", "hate"),
        ("subject", "cop*"),
        ("target", "!player"),
        ("disposition", "1"),
        ("StartActive", "1"),
    ];
    [more, &own].concat()
}

/// The player stands at 0 0 0 and looks along x.
fn play(walls: common::Boxes, models: Vec<common::Boxes>, entities: &[Pairs]) -> Play {
    Stage {
        feet: [0.0; 3],
        walls,
        models,
        ..Stage::default()
    }
    .play(entities)
}

fn at(play: &Play, entity: usize) -> f64 {
    play.seen(entity)[0].origin.x
}

#[test]
fn cops_wait_behind_a_door_and_then_run_and_strike() {
    let door = vec![vec![[[100.0, -100.0, 0.0], [110.0, 100.0, 200.0]]]];
    let entities = [
        auto(&["door,Open,,2,-1", "hate,RevertRelationship,,7,-1"]),
        cop("cop_1", "300 0 0", &[]),
        hate(&[]),
        vec![
            ("classname", "func_door"),
            ("targetname", "door"),
            ("model", "*1"),
            ("movedir", "-90 0 0"),
            ("speed", "1000"),
            ("wait", "-1"),
        ],
    ];
    let mut play = play(Vec::new(), door, &entities);
    play.wait(2.0);
    assert_eq!(at(&play, 2), 300.0);
    play.wait(0.6);
    assert_eq!(play.seen(2)[0].movement.map(|(name, _)| name), Some(RUN));
    let mut turns = Vec::new();
    let mut blows = Vec::new();
    let mut places = Vec::new();
    for step in 0..440 {
        play.step(look(0.0, 0.0, 0.0), false);
        turns.extend(play.jumps.drain(..).filter_map(|jump| jump.look));
        let hurts = |(_, event): &&(u32, Event)| matches!(event, Event::Hurt(_));
        blows.extend(play.game.events().iter().filter(hurts).map(|_| step));
        places.push(at(&play, 2));
    }
    // 250 units with 200 in a second, and then 0.37 seconds until it hits.
    let stunned = play.heard("log.stunned()");
    assert_near(stunned[0], 4.0, 0.15);
    // He strikes near enough, rests for a second after each blow, and stops when he shall.
    for blow in &blows {
        let place = places[*blow];
        assert!((40.0..50.0).contains(&place), "{place}");
    }
    // In between he steps back, so that nobody is shut in.
    let between = places[blows[0]..blows[1]].iter().copied();
    assert_near(between.fold(0.0, f64::max), 45.0 + 48.0, 5.0);
    assert_eq!(stunned.len(), 2);
    assert_near(stunned[1] - stunned[0], 0.8 + 1.0, 0.1);
    assert_eq!((blows.len(), play.game.kit.health), (2, 80.0));
    // The look goes up and to a side, but not far.
    assert_eq!(turns.len(), 2);
    assert!(
        turns
            .iter()
            .all(|[pitch, yaw]| *pitch == -5.0 && yaw.abs() == 8.0)
    );
}

#[test]
fn whoever_steps_back_in_time_is_not_hit() {
    let entities = [auto(&[]), cop("cop_1", "45 0 0", &[]), hate(&[])];
    let mut play = play(Vec::new(), Vec::new(), &entities);
    let swings = |play: &Play| {
        play.seen(2)[0]
            .movement
            .is_some_and(|(name, _)| name == SWING)
    };
    for _ in 0..200 {
        play.wait(0.01);
        if swings(&play) {
            break;
        }
    }
    assert!(swings(&play));
    let back = DVec3::new(-100.0, 0.0, 0.0);
    play.player.teleport(back, DVec3::ZERO, &play.game.world);
    play.wait(0.7);
    assert_eq!(play.count("log.stunned()"), 0);
    // But he comes after the player.
    play.wait(3.0);
    assert!(play.count("log.stunned()") > 0);
}

/// Nor whoever stands behind a wall that comes up while he swings.
#[test]
fn a_baton_does_not_go_through_a_wall() {
    for closes in [false, true] {
        let wall = vec![vec![[[20.0, -100.0, 0.0], [24.0, 100.0, 200.0]]]];
        let entities = [
            auto(&[]),
            cop("cop_1", "45 0 0", &[]),
            hate(&[]),
            vec![
                ("classname", "func_brush"),
                ("targetname", "wall"),
                ("model", "*1"),
                ("StartDisabled", "1"),
            ],
        ];
        let mut play = play(Vec::new(), wall, &entities);
        let is_swing = |play: &Play| {
            let shown = play.seen(2)[0].movement;
            shown.is_some_and(|(name, _)| name == SWING)
        };
        while !is_swing(&play) {
            play.wait(0.01);
            assert!(play.game.time(1.0) < 2.0);
        }
        if closes {
            play.game.signal("wall", "Enable");
        }
        play.wait(0.7);
        let is_hit = play.count("log.stunned()") > 0;
        assert_eq!((is_hit, play.game.kit.health < 100.0), (!closes, !closes));
    }
}

#[test]
fn nobody_strikes_without_a_reason() {
    // Nobody looks for the player yet.
    let state = vec![
        ("classname", "env_global"),
        ("globalstate", "gordon_precriminal"),
        ("spawnflags", "1"),
        ("initialstate", "1"),
    ];
    let calm = |entities: &[Pairs]| {
        let entities = [entities, std::slice::from_ref(&state)].concat();
        let mut play = play(Vec::new(), Vec::new(), &entities);
        play.wait(4.0);
        (play.count("log.stunned()"), at(&play, 2))
    };
    let cop_1 = || cop("cop_1", "300 0 0", &[]);
    let still = (0, 300.0);
    // A post alone is none, nor is somebody else's enemy, and liking counts more here.
    assert_eq!(calm(&[auto(&[]), cop_1()]), still);
    assert_eq!(
        calm(&[auto(&[]), cop_1(), hate(&[("StartActive", "0")])]),
        still
    );
    assert_eq!(
        calm(&[auto(&[]), cop_1(), hate(&[("subject", "other")])]),
        still
    );
    assert_eq!(
        calm(&[auto(&[]), cop_1(), hate(&[("target", "npc_citizen")])]),
        still
    );
    let like = hate(&[("disposition", "3"), ("rank", "5")]);
    assert_eq!(calm(&[auto(&[]), cop_1(), like, hate(&[])]), still);
    let unarmed = cop("cop_1", "300 0 0", &[("additionalequipment", "0")]);
    assert_eq!(calm(&[auto(&[]), unarmed, hate(&[])]), still);
    // But it begins when the map says so.
    let later = [
        auto(&["hate,ApplyRelationship,,0.5,-1"]),
        cop_1(),
        hate(&[("StartActive", "0")]),
    ];
    assert!(calm(&later).0 > 0);
    // Without that state the police is an enemy, unless the map says something else.
    let others = |more: &[Pairs]| {
        let mut play = play(
            Vec::new(),
            Vec::new(),
            &[&[auto(&[]), cop_1()], more].concat(),
        );
        play.wait(4.0);
        play.count("log.stunned()")
    };
    assert!(others(&[]) > 0);
    assert_eq!(others(&[hate(&[("disposition", "3")])]), 0);
}

#[test]
fn a_scene_comes_first() {
    // Its people are in it for three seconds.
    let mut stage = Stage {
        feet: [0.0; 3],
        ..Stage::default()
    };
    let walk = headwater_test_game::scenes::event(
        "cop_1",
        headwater_test_game::scenes::GESTURE,
        0.0,
        3.0,
        "wave",
    );
    stage.scene = headwater_test_game::scenes::play("scenes\\a.vcd", 3000, &[walk]);
    let mut play = stage.play(&[
        auto(&["scene,Start,,0,-1"]),
        cop("cop_1", "300 0 0", &[]),
        hate(&[]),
        scene_entity(&[]),
    ]);
    play.wait(2.9);
    assert_eq!(at(&play, 2), 300.0);
    play.wait(3.0);
    assert!(play.count("log.stunned()") > 0);
}

/// The nodes lead around the first one, but the second one waits behind or takes his place while he
/// steps back: they do not shut the player in.
#[test]
fn cops_with_a_baton_stay_behind_each_other() {
    let entities = [
        auto(&[]),
        cop("cop_1", "60 0 0", &[]),
        cop("cop_2", "200 0 0", &[]),
        hate(&[]),
    ];
    let mut play = play(Vec::new(), Vec::new(), &entities);
    let node = |x: f32, y: f32| Some([x, y, 0.0]);
    play.game.timing.graph = Some(headwater_formats::graph::Graph {
        nodes: vec![node(150.0, 70.0), node(0.0, 60.0)],
        links: vec![[0, 1]],
    });
    for _ in 0..80 {
        play.wait(0.1);
        for cop in [2, 3] {
            let place = play.seen(cop)[0].origin;
            // Nobody comes around to the other side.
            assert!(place.x > 10.0, "{place}");
        }
    }
    assert!(play.count("log.stunned()") > 2);
}

/// It would take for ever to look along such a way.
#[test]
fn a_cop_at_a_damaged_place_costs_no_time() {
    let far = cop("cop_1", "3e38 0 0", &[]);
    let mut play = play(Vec::new(), Vec::new(), &[auto(&[]), far, hate(&[])]);
    play.wait(0.5);
    assert_eq!(play.count("log.stunned()"), 0);
}

/// 15 seconds after they have seen the player the map gets its blow in any case.
#[test]
fn a_player_out_of_reach_holds_up_nothing() {
    let stunned = |connected: bool| {
        // On a pillar that nobody can climb.
        let pillar = vec![[[-20.0, -20.0, 0.0], [20.0, 20.0, 90.0]]];
        let mut cop_1 = cop("cop_1", "300 0 0", &[]);
        cop_1.retain(|(key, _)| connected || *key != "OnStunnedPlayer");
        let entities = [auto(&[]), cop_1, hate(&[])];
        let mut play = Stage {
            feet: [0.0, 0.0, 90.0],
            walls: pillar,
            ..Stage::default()
        }
        .play(&entities);
        play.wait(17.0);
        play.heard("log.stunned()")
    };
    let heard = stunned(true);
    assert_eq!(heard.len(), 1);
    // He has to turn around first.
    assert_near(heard[0], 16.2, 0.1);
    assert!(stunned(false).is_empty());
}

/// `docs/behaviour/menu-saves.md`, section 5, rule 8: whoever was after the player has forgotten that, and
/// stands where the map has him if that is not where the player comes back.
#[test]
fn a_cop_has_forgotten_a_player_who_comes_back() {
    let mark: Pairs = vec![("classname", "info_landmark"), ("targetname", "mark")];
    let all = [mark.clone(), cop("cop_1", "400 0 0", &[]), hate(&[])];
    let stage = |name| Stage {
        name,
        feet: [0.0; 3],
        ..Stage::default()
    };
    let mut play = stage("first").play(&all);
    while at(&play, 2) > 150.0 {
        play.step(look(0.0, 0.0, 0.0), false);
        assert!(play.game.time(1.0) < 10.0);
    }
    let exit = |map: &str| headwater_game::Exit {
        map: map.to_owned(),
        landmark: "mark".to_owned(),
    };
    play.game.exit = Some(exit("second"));
    play.go_on(stage("second").map(&[mark])).unwrap();
    play.game.exit = Some(exit("first"));
    play.go_on(stage("first").map(&all)).unwrap();
    play.game.timing = stage("first").timing(&all);
    assert_eq!(at(&play, 2), 400.0);
    play.wait(0.1);
    assert!(at(&play, 2) > 380.0, "{}", at(&play, 2));
}
