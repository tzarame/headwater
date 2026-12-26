//! Scenes as the map sees them, scripts for people, and what stands in for people for now. `docs/behaviour/map-logic.md`,
//! sections 5.3 and 6; scenario "Дверь, которую открывает сцена" of
//! `openspec/changes/living-map/specs/map-logic/spec.md`.

mod common;
#[path = "common/stage.rs"]
mod stage;

use glam::DVec3;
use headwater_formats::bsp::Map;
use headwater_movement::PLACEHOLDERS;
use headwater_test_game::map_of_boxes;
use headwater_test_game::scenes::scene;
use headwater_world::objects::WALK;
use headwater_world::placement;
use headwater_world::solid::EntityShape;
use headwater_world::timing::Pace;

use common::{Boxes, Play, assert_close, assert_near, look, text, walk};
use stage::{Pairs, Stage, auto, citizen, scene_entity, script};

fn stage(signals: &[(f32, u8)], completion: Option<f32>) -> Stage {
    Stage {
        scene: scene("scenes\\a.vcd", 3000, signals, completion),
        ..Stage::default()
    }
}

/// The movement that is shown, and since when.
fn shown(play: &Play, entity: usize) -> Option<(String, f64)> {
    let movement = play.seen(entity)[0].movement;
    movement.map(|(name, since)| (name.to_owned(), since))
}

#[test]
fn a_scene_opens_a_locked_door_at_its_moment() {
    let door = vec![[[0.0, 300.0, 0.0], [10.0, 364.0, 100.0]]];
    let mut play = Stage {
        models: vec![door],
        ..stage(&[(2.0, 3), (0.5, 1)], None)
    }
    .play(&[
        auto(&["scene,Start,,1,-1"]),
        scene_entity(&[
            ("OnStart", "log,Start,,0,-1"),
            ("OnTrigger1", "log,One,,0,-1"),
            ("OnTrigger3", "door,Unlock,,0,-1"),
            ("OnTrigger3", "door,Open,,0.1,-1"),
            ("OnTrigger4", "log,Never,,0,-1"),
            ("OnCompletion", "log,Done,,0,-1"),
        ]),
        vec![
            ("classname", "func_door"),
            ("targetname", "door"),
            ("model", "*1"),
            ("movedir", "0 90 0"),
            ("speed", "100"),
            ("wait", "-1"),
            ("spawnflags", "2048"),
        ],
    ]);
    play.wait(3.1);
    assert_eq!(play.shift(3), DVec3::ZERO);
    play.wait(2.0);
    assert_close(play.shift(3), [0.0, 64.0, 0.0], 0.01);
    assert_eq!(play.heard("log.start()"), [1.0]);
    assert_eq!(play.heard("log.one()"), [1.5]);
    assert_eq!(play.heard("door.unlock()"), [3.0]);
    assert_eq!(play.heard("log.done()"), [4.0]);
    assert_eq!(play.count("log.never()"), 0);
    assert!(
        play.notes_with("does nothing yet: start to logic_ch")
            .is_empty()
    );
}

#[test]
fn a_scene_stops_and_goes_on_as_it_is_told() {
    // It stops itself at its first mark, as the one with the cage of the station does.
    let marks = scene_entity(&[
        ("OnTrigger1", "scene,Pause,,0,-1"),
        ("OnTrigger1", "log,One,,0,-1"),
        ("OnTrigger2", "log,Two,,0,-1"),
        ("OnTrigger3", "log,Late,,0,-1"),
        ("OnCompletion", "log,Done,,0,-1"),
    ]);
    let stage = || stage(&[(0.5, 1), (1.0, 2), (2.5, 3)], Some(2.0));
    // To go on without having stopped, or to stop without having begun, means nothing.
    let mut play = stage().play(&[
        auto(&[
            "scene,Pause,,0,-1",
            "scene,Start,,0.1,-1",
            "scene,Resume,,0.2,-1",
            "scene,Resume,,5.1,-1",
        ]),
        marks.clone(),
    ]);
    play.wait(9.0);
    // The mark does not come again, and what is left takes as long as before.
    assert_eq!(play.heard("log.one()"), [0.6]);
    assert_eq!(play.heard("log.two()"), [5.6]);
    // Some signals come only after the scene has said that it is complete.
    assert_eq!(play.heard("log.done()"), [6.6]);
    assert_eq!(play.heard("log.late()"), [7.1]);

    // Whoever starts it again while it plays changes nothing. Later it plays again, from the start.
    let mut play = stage().play(&[
        auto(&[
            "scene,Start,,0,-1",
            "scene,Resume,,0.7,-1",
            "scene,Start,,0.8,-1",
            "scene,Start,,4,-1",
        ]),
        marks.clone(),
    ]);
    play.wait(6.0);
    // Signals of the start of the map arrive in the first step.
    assert_eq!(play.heard("log.one()"), [0.51, 4.5]);
    let [two] = play.heard("log.two()")[..] else {
        panic!("it was started again");
    };
    assert_near(two, 1.2, 1e-6);

    for end in ["Cancel", "Kill"] {
        let signal: &'static str = format!("scene,{end},,0.7,-1").leak();
        let signals = [
            "scene,Start,,0,-1",
            signal,
            "scene,Resume,,0.8,-1",
            "scene,Start,,1,-1",
        ];
        let mut play = stage().play(&[auto(&signals), marks.clone()]);
        play.wait(4.0);
        // One that was only stopped can begin again.
        let ones: &[f64] = if end == "Cancel" {
            &[0.51, 1.5]
        } else {
            &[0.51]
        };
        assert_eq!(play.heard("log.one()"), ones);
        assert_eq!(play.count("log.two()") + play.count("log.done()"), 0);
    }
}

#[test]
fn scenes_never_hold_up_the_game() {
    // One that nobody knows is over at once, and one that begins again and again takes its time.
    let loops = |file, name, signal| {
        vec![
            ("classname", "logic_choreographed_scene"),
            ("targetname", name),
            ("SceneFile", file),
            ("OnStart", signal),
            ("OnCompletion", signal),
        ]
    };
    let mut play = Stage::default().play(&[
        auto(&["known,Start,,0,-1", "unknown,Start,,0,-1"]),
        loops("scenes/a.vcd", "known", "known,Start,,0,-1"),
        loops("scenes/none.vcd", "unknown", "unknown,Start,,0,-1"),
    ]);
    play.wait(7.0);
    // Twice in each round: `OnStart` asks in vain.
    assert_eq!(play.count("known.start()"), 1 + 3 + 2);
    assert!((1000..=1500).contains(&play.count("unknown.start()")));
    let [_, signals] = play.game.counts();
    assert!(signals < 10);
    assert!(play.game.warnings.is_empty(), "{:?}", play.game.warnings);
}

#[test]
fn a_script_leads_somebody_over_the_floor_and_lets_them_perform() {
    let step = [[90.0, -100.0, 0.0], [120.0, 100.0, 10.0]];
    let area = vec![[[60.0, -50.0, 0.0], [61.0, 50.0, 80.0]]];
    let mut play = Stage {
        walls: vec![step],
        models: vec![area],
        ..Stage::default()
    }
    .play(&[
        auto(&["act,BeginSequence,,1,-1", "act,BeginSequence,,2,-1"]),
        citizen("Ann", "0 0 0"),
        // Above the floor, as maps hold people.
        script(
            "act",
            "ann",
            "200 0 20",
            &[("m_iszPostIdle", "Sit"), ("angles", "0 90 0")],
        ),
        vec![
            ("classname", "trigger_once"),
            ("model", "*1"),
            ("spawnflags", "2"),
            ("OnTrigger", "log,Seen,,0,-1"),
        ],
    ]);
    play.wait(0.99);
    assert_eq!((play.seen(2)[0].origin.x, shown(&play, 2)), (0.0, None));
    play.wait(0.01);
    let mut highest = 0.0_f64;
    let mut before = 0.0;
    for n in 1..=215 {
        play.wait(0.01);
        let ann = &play.seen(2)[0];
        // She sets out and stops gently, in 0.2 seconds each. Between that she goes evenly.
        let step = ann.origin.x - before;
        before = ann.origin.x;
        assert!((0.0..1.001).contains(&step), "{n}: {step}");
        assert!(step > 0.999 || !(21..198).contains(&n), "{n}: {step}");
        // She looks where she goes.
        assert_near((ann.turn * DVec3::X).x, 1.0, 1e-6);
        let on_step = (100.0..110.0).contains(&ann.origin.x);
        assert_near(
            ann.origin.z,
            if on_step {
                10.0
            } else {
                ann.origin.z.clamp(0.0, 10.0)
            },
            0.05,
        );
        highest = highest.max(ann.origin.z);
    }
    assert_near(highest, 10.0, 0.05);
    assert_eq!(shown(&play, 2).unwrap().0, WALK);
    // With half of a body in front of her.
    let [seen] = play.heard("log.seen()")[..] else {
        panic!("a trigger for people saw nobody, or twice");
    };
    assert_near(seen, 1.55, 0.03);

    // There she turns to where the script looks.
    play.wait(0.25);
    assert!((20.0..70.0).contains(&play.yaw(2)), "{}", play.yaw(2));
    assert_eq!(play.count("log.begin()"), 0);
    play.wait(0.31);
    let ann = &play.seen(2)[0];
    assert_close(ann.origin, [200.0, 0.0, 0.0], 0.05);
    assert_near((ann.turn * DVec3::X).y, 1.0, 1e-6);
    let [begin] = play.heard("log.begin()")[..] else {
        panic!("it begins once");
    };
    assert_near(begin, 3.7, 0.05);
    assert_eq!(shown(&play, 2), Some(("wave".to_owned(), begin)));
    play.wait(2.0);
    assert_near(play.heard("log.end()")[0], begin + 1.5, 1e-6);
    assert_eq!(shown(&play, 2).unwrap().0, "sit");
}

#[test]
fn whoever_cannot_walk_to_a_place_is_there_when_a_walk_would_end() {
    let wall = [[100.0, -500.0, 0.0], [110.0, 500.0, 200.0]];
    let area = vec![[[60.0, -50.0, 0.0], [61.0, 50.0, 80.0]]];
    let people = [
        auto(&["act,BeginSequence,,1,-1"]),
        citizen("ann", "0 0 0"),
        script("act", "ann", "200 0 0", &[]),
        vec![
            ("classname", "trigger_multiple"),
            ("model", "*1"),
            ("spawnflags", "2"),
            ("OnStartTouch", "log,Come,,0,-1"),
            ("OnEndTouch", "log,Go,,0,-1"),
        ],
    ];
    // A wall, or no movement for the walk: then 80 units in a second.
    for (walls, can_walk, arrival) in [(vec![wall], true, 3.01), (vec![], false, 3.51)] {
        let mut play = Stage {
            walls,
            models: vec![area.clone()],
            can_walk,
            ..Stage::default()
        }
        .play(&people);
        play.wait(arrival - 0.02);
        assert_eq!((play.seen(2)[0].origin.x, shown(&play, 2)), (0.0, None));
        play.wait(0.02);
        assert_close(play.seen(2)[0].origin, [200.0, 0.0, 0.0], 0.05);
        play.wait(2.0);
        assert_eq!(play.heard("log.begin()"), [arrival]);
        assert_eq!(play.heard("log.end()"), [arrival + 1.5]);
        // What notices people on the way does so.
        assert_near(play.heard("log.come()")[0], arrival - 0.01, 1e-6);
        assert_near(play.heard("log.go()")[0], arrival, 0.011);
        assert_eq!(shown(&play, 2), None);
    }
    // Very far away nobody waits for the whole walk.
    let mut far = Stage::default().play(&[
        auto(&["act,BeginSequence,,0,-1"]),
        citizen("ann", "0 0 0"),
        script("act", "ann", "0 90000 0", &[]),
    ]);
    far.wait(32.0);
    assert_eq!(far.heard("log.begin()"), [30.02]);
}

#[test]
fn a_player_in_the_way_only_delays_a_script() {
    // In a corridor as wide as the player, with a wall behind.
    let corridor = |feet| Stage {
        feet,
        walls: vec![
            [[-50.0, 17.0, 0.0], [300.0, 30.0, 100.0]],
            [[-50.0, -30.0, 0.0], [300.0, -17.0, 100.0]],
            [[117.0, -30.0, 0.0], [130.0, 30.0, 10.0]],
        ],
        ..Stage::default()
    };
    let people = [
        auto(&["act,BeginSequence,,0,-1"]),
        citizen("ann", "0 0 0"),
        script("act", "ann", "200 0 0", &[]),
    ];
    let mut play = corridor([100.0, 0.0, 0.0]).play(&people);
    // `step` checks that nobody is inside of the player.
    play.wait(4.0);
    let x = play.seen(2)[0].origin.x;
    assert!((60.0..80.0).contains(&x), "{x}");
    assert_eq!(play.count("log.begin()"), 0);
    // While the player looks to where she wants to go she does not jump there.
    play.wait(8.0);
    assert_near(play.seen(2)[0].origin.x, x, 0.1);
    play.run(look(0.0, 90.0, 0.0), 0.1);
    assert_close(play.seen(2)[0].origin, [200.0, 0.0, 0.0], 0.05);
    play.wait(2.0);
    assert_eq!((play.count("log.begin()"), play.count("log.end()")), (1, 1));
    // But nobody can hold up the map for ever.
    let mut play = corridor([100.0, 0.0, 0.0]).play(&people);
    play.wait(29.0);
    assert_eq!(play.count("log.begin()"), 0);
    play.wait(2.0);
    assert_eq!(play.count("log.begin()"), 1);

    // Or just where the script wants her. She is there then, but has no body before the player goes.
    let mut stage = corridor([200.0, 0.0, 0.0]);
    stage.can_walk = false;
    let mut play = stage.play(&people);
    play.wait(9.0);
    assert_eq!((play.count("log.begin()"), play.count("log.end()")), (1, 1));
    assert_close(play.seen(2)[0].origin, [200.0, 0.0, 0.0], 0.05);
    assert_near(play.player.feet().x, 200.0, 0.1);
    // Only for a moment against her: then she would go aside.
    play.run(walk(0.0), 1.0).run(walk(180.0), 1.0);
    assert_close(play.seen(2)[0].origin, [200.0, 0.0, 0.0], 0.05);
    let gap = play.player.feet().x - 200.0;
    assert_near(gap, 8.0 + PLACEHOLDERS.width / 2.0, 0.1);
}

/// A box of 12 units, about 57 kg.
fn crate_at(name: &'static str, origin: &'static str, flags: &'static str) -> Pairs {
    vec![
        ("classname", "func_physbox"),
        ("targetname", name),
        ("model", "*1"),
        ("origin", origin),
        ("spawnflags", flags),
        ("OnBreak", "log,Broken,,0,-1"),
    ]
}

fn small_box() -> Boxes {
    vec![[[-6.0, -6.0, 0.0], [6.0, 6.0, 12.0]]]
}

/// `docs/behaviour/map-physics.md`, 5.6.
#[test]
fn people_push_things_and_wait_if_one_is_stuck() {
    let entities = [
        auto(&["act,BeginSequence,,0,-1"]),
        citizen("ann", "0 0 0"),
        script("act", "ann", "200 0 0", &[]),
        crate_at("crate", "100 0 0", "0"),
    ];
    let with = |more: &[Pairs]| {
        let stage = Stage {
            models: vec![small_box(), vec![[[-2.0, -50.0, 0.0], [2.0, 50.0, 50.0]]]],
            ..Stage::default()
        };
        stage.play(&[&entities, more].concat())
    };
    let mut free = with(&[]);
    free.wait(3.0);
    let [begin] = free.heard("log.begin()")[..] else {
        panic!("she is not there");
    };
    // She has to set out and to come to a stop.
    assert_near(begin, 2.2, 0.2);
    assert_close(free.seen(2)[0].origin, [200.0, 0.0, 0.0], 0.05);
    // It has been pushed all the way, and stays on the floor.
    let there = free.wait(1.0).seen(4)[0].origin;
    assert!((212.0..240.0).contains(&there.x), "{there}");
    assert_near(there.z, 0.0, 0.3);

    // A wall only for things holds it.
    let wall = vec![
        ("classname", "func_clip_vphysics"),
        ("model", "*2"),
        ("origin", "150 0 0"),
    ];
    let mut stuck = with(&[wall]);
    stuck.wait(4.0);
    let there = stuck.seen(4)[0].origin;
    // She presses it aslant into the wall, 143 to 150 from beginnings that hardly differ. Its middle does
    // not get to the other side.
    assert!((137.0..151.0).contains(&there.x), "{there}");
    let ann = stuck.seen(2)[0].origin.x;
    assert!((120.0..140.0).contains(&ann), "{ann}");
    assert_eq!(stuck.count("log.begin()"), 0);
    // The player looks at her all the time, so she waits as long as anybody does.
    stuck.wait(29.0);
    assert_close(stuck.seen(2)[0].origin, [200.0, 0.0, 0.0], 0.05);
    assert_eq!(stuck.count("log.begin()"), 1);
}

#[test]
fn scenes_and_scripts_free_and_break_things() {
    let entities = [
        auto(&["scene,Start,,0,-1", "act,BeginSequence,,0,-1"]),
        scene_entity(&[("OnTrigger1", "crate,EnableMotion,,0,-1")]),
        citizen("ann", "0 0 0"),
        script(
            "act",
            "ann",
            "0 0 0",
            &[("OnEndSequence", "boards,Break,,0,-1")],
        ),
        // Held in the air.
        crate_at("crate", "100 0 50", "32768"),
        crate_at("boards", "200 0 0", "32768"),
    ];
    let stage = Stage {
        models: vec![small_box()],
        ..stage(&[(1.0, 1)], None)
    };
    let mut play = stage.play(&entities);
    play.wait(0.9);
    assert_near(play.seen(5)[0].origin.z, 50.0, 0.01);
    assert_eq!(play.seen(6).len(), 1);
    play.wait(1.1);
    assert_near(play.seen(5)[0].origin.z, 0.0, 0.1);
    assert!(play.seen(6).is_empty());
    assert_eq!(play.count("log.broken()"), 1);
}

#[test]
fn scripts_keep_their_times_without_people_and_do_not_quarrel_about_them() {
    let mut play = Stage::default().play(&[
        auto(&["lonely,BeginSequence,,1,-1"]),
        script("lonely", "nobody", "200 0 0", &[]),
    ]);
    play.wait(2.0);
    assert_near(play.heard("log.begin()")[0], 1.01, 1e-6);
    assert_near(play.heard("log.end()")[0], 1.02, 1e-6);

    // The later one leads her. The other still tells the map what it waits for.
    let mut play = Stage::default().play(&[
        auto(&["first,BeginSequence,,0,-1", "second,BeginSequence,,1,-1"]),
        citizen("ann", "0 0 0"),
        script("first", "ann", "200 0 0", &[]),
        script("second", "npc_citizen", "100 300 0", &[]),
    ]);
    play.wait(9.0);
    assert_close(play.seen(2)[0].origin, [100.0, 300.0, 0.0], 0.05);
    assert_eq!((play.count("log.begin()"), play.count("log.end()")), (2, 2));

    // One that is stopped or gone lets her go where she is, and says nothing more.
    for signal in ["act,CancelSequence,,1,-1", "act,Kill,,1,-1"] {
        let mut play = Stage::default().play(&[
            auto(&["act,BeginSequence,,0,-1", signal]),
            citizen("ann", "0 0 0"),
            script("act", "ann", "200 0 0", &[]),
        ]);
        play.wait(4.0);
        assert_near(play.seen(2)[0].origin.x, 89.5, 0.6);
        assert_eq!(shown(&play, 2), None);
        assert_eq!(play.count("log.begin()") + play.count("log.end()"), 0);
    }
    // Nobody waits for the movement of somebody who is gone.
    let mut play = Stage::default().play(&[
        auto(&["act,BeginSequence,,0,-1", "ann,Kill,,1,-1"]),
        citizen("ann", "0 0 0"),
        script("act", "ann", "200 0 0", &[]),
    ]);
    play.wait(4.0);
    assert_eq!(play.heard("log.begin()"), [2.01]);
    assert_eq!(play.heard("log.end()"), [2.02]);
}

#[test]
fn a_movement_tells_when_it_is_done() {
    let ann = |signals: &[&'static str]| {
        let mut ann = citizen("ann", "0 0 0");
        ann.push(("OnAnimationDone", "log,Done,,0,-1"));
        let mut play = Stage::default().play(&[auto(signals), ann]);
        play.wait(6.0);
        play.heard("log.done()")
    };
    assert_eq!(ann(&["ann,SetAnimation,wave,1,-1"]), [2.5]);
    // Another one takes its place.
    assert_eq!(
        ann(&["ann,SetAnimation,Wave,1,-1", "ann,SetAnimation,wave,2,-1"]),
        [3.5]
    );
    assert_eq!(
        ann(&["ann,SetAnimation,wave,1,-1", "ann,SetAnimation,sit,2,-1"]),
        [0.0; 0]
    );
    assert_eq!(ann(&["ann,SetAnimation,unknown,1,-1"]), [1.01]);
    assert_eq!(ann(&["ann,SetDefaultAnimation,wave,1,-1"]), [0.0; 0]);
}

#[test]
fn a_prop_that_moves_lets_the_player_through_when_it_is_done() {
    let post = |y: f64| {
        let corner = |n: usize| {
            DVec3::new(
                if n & 1 == 0 { -5.0 } else { 5.0 },
                y + if n & 2 == 0 { -50.0 } else { 50.0 },
                if n & 4 == 0 { 0.0 } else { 90.0 },
            )
        };
        vec![(0..8).map(corner).collect::<Vec<_>>()]
    };
    let entities = [
        auto(&[
            "door,SetAnimation,open,1,-1",
            "door,SetAnimation,close,3,-1",
        ]),
        vec![
            ("classname", "prop_dynamic"),
            ("targetname", "door"),
            ("origin", "100 0 0"),
        ],
        crate_at("crate", "100 40 90", "0"),
    ];
    let start = |feet| {
        let map = map_of_boxes(
            &[vec![common::floor()], small_box()],
            &text(&entities.each_ref().map(Vec::as_slice)),
        );
        let door = |map: &Map| {
            vec![EntityShape {
                entity: 2,
                pieces: post(0.0),
                place: placement::exact(&map.entities[2]),
                is_solid: true,
                stands: false,
            }]
        };
        let mut play = Play::of_map(&map, feet, door, true);
        let pace = |y| Pace {
            seconds: 0.5,
            bodies: Some(post(y).into()),
            ..Pace::default()
        };
        let paces = [
            ("open".to_owned(), pace(200.0)),
            ("close".to_owned(), pace(0.0)),
        ];
        play.game.timing.movements.insert(2, paces.into());
        play
    };
    let edge = 95.0 - PLACEHOLDERS.width / 2.0;
    let mut play = start([0.0; 3]);
    play.run(walk(0.0), 1.49);
    assert_near(play.player.feet().x, edge, 0.1);
    assert_near(play.seen(3)[0].origin.z, 90.0, 0.3);
    while play.player.feet().x < 100.0 {
        play.step(walk(0.0), false);
        assert!(play.game.time(1.0) < 2.0, "it does not open");
    }
    // Now the player stands in the door. It closes only when nobody is there any more.
    play.wait(3.0);
    let fallen = play.seen(3)[0].origin.z;
    assert!(fallen < 10.0, "what lay on it is still at {fallen}");
    let x = play.player.feet().x;
    assert!(
        (edge..=105.0 + PLACEHOLDERS.width / 2.0).contains(&x),
        "{x}"
    );
    play.run(walk(180.0), 1.0).run(walk(0.0), 2.0);
    assert_near(play.player.feet().x, edge, 0.1);
}
