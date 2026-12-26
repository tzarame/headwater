//! People in scenes: they walk, wait, turn, look, make gestures and speak. `docs/behaviour/acting.md`,
//! sections 1 to 3 and 5; scenarios of `openspec/changes/acting/specs/scene-acting/spec.md`.

mod common;
#[path = "common/stage.rs"]
mod stage;

use glam::DVec3;
use headwater_formats::graph::Graph;
use headwater_game::Event;
use headwater_test_game::scenes::{
    CurveFile, END, EventFile, FACE, GESTURE, GRIMACE, HOLDS, LOOK, LOOP, ORDER, PAUSE, SEQUENCE,
    SIGNAL, SPEAK, WALK, event, moment, play as scene_of,
};
use headwater_world::acting::Stance;

use common::{IDLE, Play, assert_close, assert_near, look, walk};
use stage::{EYES, MOUTH, Pairs, Stage, auto, citizen, scene_entity, script};

fn stage(milliseconds: u32, events: &[EventFile]) -> Stage {
    Stage {
        scene: scene_of("scenes\\a.vcd", milliseconds, events),
        can_act: true,
        ..Stage::default()
    }
}

/// Goes to a mark. A pause waits for it.
fn goes(who: &str, start: f32, to: &str) -> EventFile {
    EventFile {
        flags: HOLDS,
        ..event(who, WALK, start, start + 1.0, to)
    }
}

fn mark(name: &'static str, origin: &'static str) -> Pairs {
    vec![
        ("classname", "info_target"),
        ("targetname", name),
        ("origin", origin),
    ]
}

/// The scene starts with the map and tells its signals and its end to `log`.
fn logged(more: &[(&'static str, &'static str)]) -> Pairs {
    let mut signals = vec![
        ("OnTrigger1", "log,One,,0,-1"),
        ("OnTrigger2", "log,Two,,0,-1"),
        ("OnTrigger3", "log,Three,,0,-1"),
        ("OnCompletion", "log,Done,,0,-1"),
    ];
    signals.extend(more);
    scene_entity(&signals)
}

/// Ann is the third thing of every map here.
const ANN: usize = 3;

fn on_stage(origin: &'static str, others: &[Pairs]) -> Vec<Pairs> {
    let mut all = vec![
        auto(&["scene,Start,,0,-1"]),
        logged(&[]),
        citizen("Ann", origin),
    ];
    all.extend(others.iter().cloned());
    all
}

fn stance(play: &Play, entity: usize) -> Stance<'_> {
    play.seen(entity).remove(0).stance.expect("who can act")
}

fn at(play: &Play, entity: usize) -> DVec3 {
    play.seen(entity)[0].origin
}

/// Scenario "Гражданина уводят". `cage_playerclip` of the station stays closed until a citizen has
/// gone by, and nobody but the citizen can do that.
#[test]
fn a_citizen_who_is_taken_away_opens_the_cage() {
    let area = vec![[[100.0, 250.0, 0.0], [120.0, 350.0, 80.0]]];
    let clip = vec![[[-50.0, 30.0, 0.0], [50.0, 40.0, 80.0]]];
    let entities = [
        auto(&["customs_takeaway_vcd,Start,,0,-1"]),
        citizen("customs_takeaway_citizen", "0 300 0"),
        vec![
            ("classname", "trigger_once"),
            ("model", "*1"),
            ("spawnflags", "2"),
            ("filtername", "citizens"),
            ("OnTrigger", "cage_playerclip,Disable,,1,-1"),
        ],
        vec![
            ("classname", "func_brush"),
            ("model", "*2"),
            ("targetname", "cage_playerclip"),
        ],
        vec![
            ("classname", "logic_choreographed_scene"),
            ("targetname", "customs_takeaway_vcd"),
            ("SceneFile", "scenes/a.vcd"),
            ("target1", "customs_takeaway_citizen"),
            ("target3", "customs_takeaway_citizen_exit"),
            ("OnCompletion", "customs_takeaway_citizen,Kill,,0,-1"),
        ],
        // A little above the floor.
        mark("customs_takeaway_citizen_exit", "300 300 9"),
        vec![
            ("classname", "filter_activator_class"),
            ("targetname", "citizens"),
            ("filterclass", "npc_citizen"),
        ],
    ];
    let events = [
        goes("!target1", 1.0, "!target3"),
        moment(PAUSE, 1.4, "noaction"),
    ];
    let mut play = Stage {
        name: "d1_trainstation_01",
        feet: [0.0; 3],
        models: vec![area, clip],
        ..stage(1500, &events)
    }
    .play(&entities);
    play.run(IDLE, 2.9);
    assert_eq!(play.seen(4).len(), 1, "it opens too early");
    play.run(IDLE, 0.7);
    assert!(play.seen(4).is_empty(), "it does not open");
    // The scene waits for the walk of 300 units: it begins at 1 second and takes 3.2.
    assert_eq!(play.seen(2).len(), 1);
    play.run(IDLE, 0.5);
    assert_near(at(&play, 2).x, 300.0, 3.0);
    play.run(IDLE, 0.5);
    assert!(play.seen(2).is_empty());
    assert_eq!(play.notes_with("stand-in").len(), 0);
}

/// Scenario "Игрок на пути".
#[test]
fn a_player_in_the_way_delays_the_rest_of_the_scene_and_nothing_is_lost() {
    let events = [
        moment(SIGNAL, 0.0, "1"),
        goes("Ann", 0.0, "mark"),
        moment(PAUSE, 0.5, "noaction"),
        moment(SIGNAL, 0.5, "2"),
        moment(SIGNAL, 1.5, "3"),
    ];
    let run = |feet: [f64; 3], stays: f64| {
        let mut play = Stage {
            feet,
            ..stage(2000, &events)
        }
        .play(&on_stage("0 0 0", &[mark("mark", "300 0 0")]));
        play.wait(stays);
        play.run(walk(90.0), 1.0).wait(8.0);
        assert_close(at(&play, ANN), [300.0, 0.0, 0.0], 0.05);
        ["one", "two", "three", "done"].map(|name| {
            let heard = play.heard(&format!("log.{name}()"));
            let [time] = heard[..] else {
                panic!("{name}: {heard:?}");
            };
            time
        })
    };
    let free = run([0.0, 500.0, 0.0], 0.0);
    assert_near(free[1], 3.2, 0.05);
    assert_near(free[2] - free[1], 1.0, 0.011);
    // She comes to a stop before the player after 1.4 seconds or so, and goes around after another one.
    let held = run([170.0, 0.0, 0.0], 4.5);
    assert_eq!(held[0], free[0]);
    let delays = [1, 2, 3].map(|n| held[n] - free[n]);
    assert!((1.0..2.5).contains(&delays[0]), "{delays:?}");
    assert!(
        delays.iter().all(|delay| (delay - delays[0]).abs() < 1e-6),
        "{delays:?}"
    );
}

/// Scenario "Человека нет".
#[test]
fn who_or_what_is_missing_costs_only_its_own_events() {
    let sequence = |who: &str, name: &str| event(who, SEQUENCE, 0.2, 1.0, name);
    let events = [
        goes("Bob", 0.1, "mark"),
        goes("Ann", 0.1, "nowhere"),
        goes("Ann", 0.2, "mark"),
        sequence("Bob", "wave"),
        sequence("Ann", "never heard of"),
        event("Ann", LOOK, 0.0, 3.0, "nobody"),
        event("Ann", FACE, 0.0, 3.0, "nobody"),
        event("Bob", SIGNAL, 0.5, -1.0, "1"),
        moment(SIGNAL, 1.0, "2"),
        goes("Bob", 1.1, "mark"),
        moment(PAUSE, 1.5, "noaction"),
        moment(SIGNAL, 1.6, "3"),
    ];
    let mut play = stage(2000, &events).play(&on_stage("0 0 0", &[mark("mark", "50 0 0")]));
    play.wait(3.0);
    for (name, time) in [("one", 0.51), ("two", 1.0), ("three", 1.61), ("done", 2.0)] {
        assert_near(play.heard(&format!("log.{name}()"))[0], time, 0.021);
    }
    assert_close(at(&play, ANN), [50.0, 0.0, 0.0], 0.05);
    // Each reason once, however often it matters.
    for (words, count) in [
        ("bob, who", 1),
        ("nowhere, who", 1),
        ("nobody, who", 1),
        ("lacks", 1),
    ] {
        assert_eq!(play.notes_with(words).len(), count, "{words}");
    }
}

#[test]
fn a_walk_with_a_turn_goes_sideways_and_the_body_stays_turned() {
    // She goes along x and looks along y.
    let events = [
        goes("Ann", 0.0, "mark"),
        event("Ann", FACE, 0.0, 1.0, "door"),
    ];
    let others = [mark("mark", "200 0 0"), mark("door", "100 100000 0")];
    let mut play = stage(3000, &events).play(&on_stage("0 0 0", &others));
    let mut before = 0.0;
    for _ in 0..100 {
        play.wait(0.01);
        // No faster than half a circle in 0.6 seconds, with a gentle start and end.
        let yaw = play.yaw(ANN);
        assert!(
            yaw >= before - 1e-6 && yaw - before < 3.0,
            "from {before} to {yaw}"
        );
        before = yaw;
    }
    assert_near(play.yaw(ANN), 90.0, 0.2);
    let seen = stance(&play, ANN).walk.unwrap();
    assert_near(seen.side, -90.0, 0.5);
    assert_eq!((seen.name, seen.share), ("walk", 1.0));
    // When the turn is over she turns to where she goes, and then she stays as she is.
    play.wait(0.25);
    assert_near(play.yaw(ANN), 90.0 - 180.0 * 0.25, 5.0);
    play.wait(3.0);
    assert_near(play.yaw(ANN), 0.0, 0.1);
    assert_eq!(stance(&play, ANN).walk, None);

    // The curve says how much of the turn is done. When it goes down she does not turn back.
    let mut turn = event("Ann", FACE, 0.0, 2.0, "door");
    turn.ramp = vec![(0.0, 0), (1.0, 128), (2.0, 0)];
    let mut play = stage(3000, &[turn]).play(&on_stage("0 0 0", &others));
    play.wait(0.5);
    assert_near(play.yaw(ANN), 90.0 / 4.0, 1.0);
    play.wait(0.6);
    assert_near(play.yaw(ANN), 45.0, 0.5);
    play.wait(2.0);
    assert_near(play.yaw(ANN), 45.0, 0.5);
}

/// Dog in `d3_c17_02` looks at the car for the scene when its script already wants him to turn to the street.
#[test]
fn a_script_that_begins_later_turns_somebody_although_a_scene_does_too() {
    let events = [event("Ann", FACE, 0.0, 4.0, "door")];
    let turns = [("m_fMoveTo", "5"), ("angles", "0 -90 0")];
    let others = [
        mark("door", "100 100000 0"),
        script("act", "ann", "0 0 0", &turns),
        auto(&["act,BeginSequence,,1,-1"]),
    ];
    let mut play = stage(5000, &events).play(&on_stage("0 0 0", &others));
    play.wait(0.9);
    assert_near(play.yaw(ANN), 90.0, 0.2);
    play.wait(3.0);
    assert_near(play.yaw(ANN), -90.0, 0.2);
    let begun = play.heard("log.begin()")[0];
    // Half a circle takes a second. The scene goes on for two more.
    assert_near(begun, 2.0, 0.05);
}

/// Alyx is taken away in `d3_c17_07` by a scene and by a script, one after the other.
#[test]
fn a_scene_and_a_script_do_not_carry_somebody_both_at_once() {
    let (late, early) = ("act,BeginSequence,,1,-1", "act,BeginSequence,,0.5,-1");
    // Half of the first one, and then the whole of the second one from there.
    let both = (135.0, [36.2, 21.2, 0.0]);
    for (scene, asks, begin, (yaw, feet)) in [
        (0.5, "push", late, both),
        (1.0, "shove", early, both),
        // She does that already, and somebody else can be in step with her.
        (1.0, "push", early, (90.0, [30.0, 0.0, 0.0])),
    ] {
        let events = [event("Ann", SEQUENCE, scene, scene + 1.0, asks)];
        let push = [("m_iszPlay", "push"), ("m_fMoveTo", "0")];
        let others = [script("act", "ann", "0 0 0", &push), auto(&[begin])];
        let mut play = stage(4000, &events).play(&on_stage("0 0 0", &others));
        play.wait(4.0);
        assert_near(play.yaw(ANN), yaw, 3.0);
        assert_close(at(&play, ANN), feet, 1.0);
    }
}

/// The way of the scene: standing turns into walking, the feet never slide faster than the legs go.
#[test]
fn legs_and_way_belong_together() {
    let events = [goes("Ann", 0.0, "mark")];
    let mut play = stage(3000, &events).play(&on_stage("0 0 0", &[mark("mark", "200 0 0")]));
    let mut before = (0.0, 0.0, 0.0);
    let mut slid = 0.0;
    for _ in 0..230 {
        play.wait(0.01);
        let x = at(&play, ANN).x;
        let (circles, share) = stance(&play, ANN)
            .walk
            .map_or((before.1, 0.0), |walk| (walk.circles, walk.share));
        // One circle of the walk is 100 units.
        let step = (x - before.0, (circles - before.1) * 100.0);
        assert!(step.0 <= step.1 + 1e-6 || share == 0.0, "{step:?}");
        slid += if share == 1.0 {
            (step.0 - step.1).abs()
        } else {
            0.0
        };
        assert!(
            (share - before.2).abs() < 0.08,
            "a jerk from {} to {share}",
            before.2
        );
        before = (x, circles, share);
    }
    assert_near(before.0, 200.0, 0.05);
    assert!(slid < 1.0, "{slid}");
}

#[test]
fn looks_follow_whom_they_name_and_end_gently() {
    let mut first = event("Ann", LOOK, 0.0, 4.0, "!player");
    first.ramp = vec![(0.0, 0), (0.5, 255), (4.0, 255)];
    let events = [
        first,
        event("Ann", LOOK, 1.0, 4.0, "Bob"),
        event("Ann", LOOK, 1.0, 4.0, "door"),
        // That is straight ahead.
        event("Ann", LOOK, 1.0, 4.0, "!self"),
    ];
    let others = [citizen("Bob", "100 0 0"), mark("door", "7 8 9")];
    let mut entities = on_stage("0 0 0", &others);
    entities[0] = auto(&["scene,Start,,0,-1", "scene,Cancel,,2,-1"]);
    let mut play = Stage {
        feet: [100.0, 300.0, 0.0],
        ..stage(4000, &events)
    }
    .play(&entities);
    play.wait(0.25);
    let looks = stance(&play, ANN).looks;
    assert_eq!(looks.len(), 1);
    assert_near(looks[0].1, 0.5, 0.05);
    play.run(walk(0.0), 1.0);
    let looks = stance(&play, ANN).looks;
    let eyes = play.player.eyes();
    assert!(
        looks[0].0.distance(eyes) < 5.0 && eyes.x > 150.0,
        "{looks:?} {eyes}"
    );
    assert_close(looks[1].0, (DVec3::X * 100.0 + EYES).into(), 0.05);
    assert_eq!(
        (looks.len(), looks[2].0, looks[2].1),
        (4, DVec3::new(7.0, 8.0, 9.0), 1.0)
    );
    assert_close(looks[3].0, (DVec3::X * 100.0 + EYES).into(), 0.05);
    // The scene is taken from the stage.
    let shares =
        |play: &Play| -> Vec<f64> { stance(play, ANN).looks.iter().map(|look| look.1).collect() };
    play.wait(0.75);
    let mut before = shares(&play);
    assert_eq!(before, [1.0; 4]);
    for _ in 0..25 {
        play.wait(0.01);
        let now = shares(&play);
        let mut pairs = now.iter().zip(&before);
        assert!(
            pairs.all(|(now, before)| *now <= *before && before - now < 0.1),
            "{now:?}"
        );
        before = now;
    }
    assert!(before.is_empty(), "{before:?}");
}

#[test]
fn gestures_are_stretched_by_their_tags_and_sequences_run_at_their_own_speed() {
    let mut wave = event("Ann", GESTURE, 1.0, 5.0, "Wave");
    // The movement up to its peak takes a quarter of the event and three quarters of the gesture.
    wave.tags = vec![("apex".into(), 1024, 3072)];
    wave.ramp = vec![(0.0, 51), (4.0, 51)];
    let mut events = vec![
        wave,
        event("Ann", GESTURE, 1.0, 2.0, ""),
        event("Ann", GESTURE, 1.0, 1.0, "sit"),
        // It takes one and a half seconds, and the scene cuts it.
        event("Ann", SEQUENCE, 0.5, 1.7, "wave"),
        // Later in the file, but below all gestures.
        event("Ann", SEQUENCE, 1.0, 9.0, "sit"),
    ];
    events[1].actor = "ANN".into();
    let mut play = stage(9000, &events).play(&on_stage("0 0 0", &[]));
    let shown = |play: &Play| -> Vec<(String, f64, f64)> {
        let layers = stance(play, ANN).layers;
        layers
            .iter()
            .map(|show| (show.name.to_owned(), show.time, show.share))
            .collect()
    };
    play.wait(1.01);
    let layers = shown(&play);
    let names: Vec<_> = layers.iter().map(|(name, ..)| name.as_str()).collect();
    assert_eq!(names, ["wave", "sit", "wave"]);
    assert_near(layers[0].1, 0.5 / 1.5, 0.01);
    assert_eq!((layers[0].2, layers[1].2 < 0.05), (1.0, true));
    assert_near(layers[2].2, 0.2, 1e-9);
    for (seconds, time) in [(0.5, 0.375), (0.5, 0.75), (1.5, 0.875), (1.45, 0.996)] {
        play.wait(seconds);
        let layers = shown(&play);
        assert_near(layers[layers.len() - 1].1, time, 0.01);
    }
    // The circle goes on for as long as the scene wants.
    play.wait(2.0);
    let layers = shown(&play);
    assert_eq!(
        (layers.len(), &layers[0].0[..], layers[0].2),
        (1, "sit", 1.0)
    );
    play.wait(3.0);
    assert!(shown(&play).is_empty());
}

#[test]
fn a_sequence_carries_whoever_shows_it() {
    let events = [
        event("Ann", SEQUENCE, 0.5, 1.5, "push"),
        goes("Ann", 2.0, "mark"),
    ];
    let mut play = stage(3000, &events).play(&on_stage("0 0 0", &[mark("mark", "30 200 0")]));
    play.wait(1.01);
    assert_close(at(&play, ANN), [15.0, 0.0, 0.0], 0.4);
    assert_near(play.yaw(ANN), 45.0, 1.0);
    play.wait(0.9);
    assert_close(at(&play, ANN), [30.0, 0.0, 0.0], 0.4);
    assert_near(play.yaw(ANN), 90.0, 1.0);
    // The next walk begins where it ended.
    play.wait(3.0);
    assert_close(at(&play, ANN), [30.0, 200.0, 0.0], 0.05);
}

#[test]
fn circles_repeat_what_lies_in_them() {
    let mut circle = moment(LOOP, 1.2, "0.4");
    circle.times = 2;
    let events = [
        moment(SIGNAL, 0.2, "1"),
        moment(SIGNAL, 0.5, "2"),
        // It lies across the start of the circle and is over at its end.
        event("Ann", LOOK, 0.3, 0.8, "door"),
        circle.clone(),
        moment(SIGNAL, 1.4, "3"),
        // This one leads nowhere.
        moment(LOOP, 1.45, "1.5"),
    ];
    let others = [mark("door", "7 8 9")];
    let mut play = stage(1600, &events).play(&on_stage("0 0 0", &others));
    let mut looks = Vec::new();
    for _ in 0..400 {
        play.wait(0.01);
        looks.push(!stance(&play, ANN).looks.is_empty());
    }
    let [ones, twos, threes] = ["one", "two", "three"].map(|n| play.heard(&format!("log.{n}()")));
    assert_eq!(ones.len(), 1);
    assert_eq!(twos.len(), 3);
    assert_near(twos[1] - twos[0], 0.8, 0.021);
    assert_eq!((threes.len(), play.count("log.done()")), (1, 1));
    let begins = looks.windows(2).filter(|pair| !pair[0] && pair[1]).count();
    assert_eq!(begins, 3);

    // Most circles of the game go on until somebody cancels the scene.
    circle.times = -1;
    let mut entities = on_stage("0 0 0", &others);
    entities[0] = auto(&["scene,Start,,0,-1", "scene,Cancel,,5,-1"]);
    // It starts where the circle leads to and is not over at its end.
    let look = event("Ann", LOOK, 0.4, 1.6, "door");
    let events = [events[1].clone(), look, circle];
    let mut play = stage(1500, &events).play(&entities);
    for _ in 0..8 {
        play.wait(0.5);
        assert_eq!(stance(&play, ANN).looks.len(), 1);
    }
    play.wait(5.0);
    let twos = play.count("log.two()");
    assert!((5..=7).contains(&twos), "{twos}");
    assert_eq!(play.count("log.done()"), 0);
}

#[test]
fn a_pause_can_end_by_itself_and_one_without_walkers_is_none() {
    let mut waits = moment(PAUSE, 1.0, "automate");
    waits.parameters[1] = "Resume 2.0".into();
    let events = [
        moment(SIGNAL, 0.5, "1"),
        waits,
        moment(SIGNAL, 1.0, "2"),
        moment(PAUSE, 1.2, "noaction"),
        moment(SIGNAL, 1.5, "3"),
        moment(END, 1.6, "noaction"),
    ];
    let mut play = stage(2000, &events).play(&on_stage("0 0 0", &[]));
    play.wait(5.0);
    for (name, time) in [("one", 0.51), ("two", 3.0), ("three", 3.5), ("done", 3.6)] {
        assert_near(play.heard(&format!("log.{name}()"))[0], time, 0.021);
    }
}

/// The map does so with the woman at the fence on `d1_trainstation_01`.
#[test]
fn words_come_although_a_later_scene_has_begun() {
    let events = [
        event("Ann", GESTURE, 0.0, 2.9, "wave"),
        event("Ann", SPEAK, 0.7, 2.5, "Ann.Hello"),
    ];
    let mut second = scene_entity(&[]);
    second[1] = ("targetname", "second");
    let mut entities = on_stage("0 0 0", &[second]);
    entities[0] = auto(&[
        "scene,Start,,0,-1",
        "second,Start,,0.1,-1",
        "second,Cancel,,0.6,-1",
    ]);
    let mut play = stage(3000, &events).play(&entities);
    let speaks = |play: &Play| stance(play, ANN).words.is_some();
    // The gesture of the first one goes on beside that of the second one.
    play.wait(0.55);
    assert_eq!(stance(&play, ANN).layers.len(), 2);
    play.wait(0.1);
    assert!(!speaks(&play));
    play.wait(0.1);
    assert!(speaks(&play));
    // What another scene had said before is nothing for the one that is stopped.
    let mut entities = entities.clone();
    entities[0] = auto(&[
        "scene,Start,,0,-1",
        "second,Start,,0.1,-1",
        "second,Cancel,,0.75,-1",
    ]);
    let mut play = stage(3000, &events).play(&entities);
    play.wait(1.0);
    assert!(speaks(&play));
}

#[test]
fn the_scene_that_begins_last_leads_but_all_send_their_signals() {
    let events = [
        event("Ann", LOOK, 0.0, 3.0, "door"),
        goes("Ann", 0.0, "mark"),
        event("Ann", SPEAK, 0.0, 2.5, "Ann.Hello"),
        event("Ann", GESTURE, 1.5, 3.0, "wave"),
        moment(SIGNAL, 2.0, "1"),
    ];
    let mut second = scene_entity(&[("OnTrigger1", "log,Second,,0,-1")]);
    second[1] = ("targetname", "second");
    let others = [mark("mark", "0 900 0"), mark("door", "7 8 9"), second];
    let mut entities = on_stage("0 0 0", &others);
    entities[0] = auto(&["scene,Start,,0,-1", "second,Start,,1,-1"]);
    let mut play = stage(3000, &events).play(&entities);
    let mut said = Vec::new();
    let mut gestures = 0;
    for step in 0..500 {
        play.step(IDLE, false);
        let events = play.game.events().iter();
        said.extend(events.filter_map(|(_, event)| match event {
            Event::Speaks { sound, seconds, .. } => Some((step, sound.clone(), *seconds)),
            Event::Hushes => Some((step, "hush".to_owned(), 0.0)),
            _ => None,
        }));
        gestures = gestures.max(stance(&play, ANN).layers.len());
    }
    // The words of the first one are cut off by those of the second one. It makes its gesture.
    let words: Vec<_> = said.iter().map(|(_, sound, _)| sound.as_str()).collect();
    assert_eq!(words, ["ann.hello", "hush", "ann.hello"]);
    assert_eq!((said[0].2, gestures), (2.5, 2));
    assert_eq!(play.heard("log.one()").len(), 1);
    assert_near(play.heard("log.second()")[0], 3.0, 0.021);
    let mouth = play.game.mouth_of(play.game.find("ann")[0]).unwrap();
    // She looks where she goes, along y.
    let feet = at(&play, ANN);
    assert!(
        (mouth - feet).distance(DVec3::new(0.0, MOUTH.x, MOUTH.z)) < 0.05,
        "{mouth} {feet}"
    );
}

#[test]
fn a_polite_scene_waits_until_its_people_have_spoken() {
    let events = [
        event("Ann", SPEAK, 0.0, 1.5, "Ann.Hello"),
        moment(SIGNAL, 0.5, "1"),
    ];
    let mut second = scene_entity(&[("OnTrigger1", "log,Second,,0,-1"), ("busyactor", "1")]);
    second[1] = ("targetname", "second");
    let mut entities = on_stage("0 0 0", &[second]);
    entities[0] = auto(&["scene,Start,,0,-1", "second,Start,,0.2,-1"]);
    let mut play = stage(2000, &events).play(&entities);
    play.wait(4.0);
    assert_near(play.heard("log.second()")[0], 2.0, 0.031);
}

fn wall() -> [[f64; 3]; 2] {
    [[140.0, -300.0, 0.0], [160.0, 300.0, 200.0]]
}

/// Nodes around the wall, with one that is not connected and a link that leads through it.
fn graph() -> Graph {
    let nodes = [
        Some([60.0, 0.0, 0.0]),
        Some([60.0, 400.0, 0.0]),
        Some([240.0, 400.0, 0.0]),
        Some([240.0, 0.0, 0.0]),
        Some([100.0, -100.0, 0.0]),
        None,
    ];
    Graph {
        nodes: nodes.into(),
        links: vec![[0, 1], [1, 2], [2, 3]],
    }
}

#[test]
fn people_go_around_walls_along_the_nodes_of_the_game() {
    let events = [
        goes("Ann", 0.0, "mark"),
        moment(PAUSE, 0.1, "noaction"),
        moment(SIGNAL, 0.2, "1"),
    ];
    let run = |graph: Option<Graph>| {
        let mut play = Stage {
            walls: vec![wall()],
            graph,
            ..stage(3000, &events)
        }
        .play(&on_stage("0 0 0", &[mark("mark", "300 0 0")]));
        let mut places = vec![at(&play, ANN)];
        for _ in 0..1500 {
            play.wait(0.01);
            places.push(at(&play, ANN));
        }
        assert_close(at(&play, ANN), [300.0, 0.0, 0.0], 0.05);
        let farthest = places
            .windows(2)
            .map(|p| p[0].distance(p[1]))
            .fold(0.0, f64::max);
        let length: f64 = places.windows(2).map(|p| p[0].distance(p[1])).sum();
        let highest = places.iter().map(|place| place.y).fold(0.0, f64::max);
        (farthest, length, highest, play.heard("log.one()"))
    };
    let (farthest, length, highest, heard) = run(Some(graph()));
    assert!(farthest <= 1.001, "she jumps by {farthest}");
    assert!(highest > 312.0 && highest < 401.0, "{highest}");
    // Shorter than from node to node: that would be 1100 and more.
    assert!((850.0..1050.0).contains(&length), "{length}");
    assert_near(heard[0], length / 100.0 + 0.3, 0.1);
    // Without the nodes she is there when a straight walk would end, and one can read why.
    let (farthest, _, highest, heard) = run(None);
    assert_eq!((farthest, highest), (300.0, 0.0));
    assert_near(heard[0], 3.1, 0.05);
    // So she is with nodes that lead nowhere, or in a circle.
    let mut lost = graph();
    lost.links = vec![[0, 1], [1, 0], [2, 3], [3, 3]];
    assert_eq!(run(Some(lost)).0, 300.0);
    assert_eq!(run(Some(Graph::default())).0, 300.0);
}

#[test]
fn closed_doors_and_other_people_are_waited_for() {
    let door = vec![[[140.0, -40.0, 0.0], [160.0, 40.0, 100.0]]];
    let sides = [
        [[140.0, -300.0, 0.0], [160.0, -40.0, 200.0]],
        [[140.0, 40.0, 0.0], [160.0, 300.0, 200.0]],
    ];
    let events = [goes("Ann", 0.0, "mark")];
    let mut entities = on_stage(
        "0 0 0",
        &[
            mark("mark", "400 0 0"),
            vec![
                ("classname", "func_door"),
                ("targetname", "door"),
                ("model", "*1"),
                ("movedir", "-90 0 0"),
                ("speed", "400"),
                ("wait", "-1"),
            ],
            citizen("Bob", "250 0 0"),
        ],
    );
    entities[0] = auto(&["scene,Start,,0,-1", "door,Open,,4,-1"]);
    let mut play = Stage {
        walls: sides.into(),
        models: vec![door],
        ..stage(3000, &events)
    }
    .play(&entities);
    play.wait(3.9);
    let x = at(&play, ANN).x;
    assert!((110.0..134.0).contains(&x), "{x}");
    let walks = stance(&play, ANN).walk.is_some_and(|walk| walk.share > 0.0);
    assert!(!walks, "she walks on the spot");
    // Bob does not go away. After a second she goes through him.
    play.wait(1.9);
    let x = at(&play, ANN).x;
    assert!((215.0..245.0).contains(&x), "{x}");
    play.wait(3.5);
    assert_close(at(&play, ANN), [400.0, 0.0, 0.0], 0.05);
}

/// The scene is over long before they arrive. Policemen have a will of their own then, but nobody to
/// fight, and go on like others.
#[test]
fn whoever_is_still_on_the_way_when_the_scene_ends_gets_there() {
    for class in ["npc_citizen", "npc_metropolice"] {
        let events = [goes("Ann", 0.0, "mark")];
        let mut entities = on_stage("0 0 0", &[mark("mark", "400 0 0")]);
        entities[2][0] = ("classname", class);
        let mut play = stage(1000, &events).play(&entities);
        play.wait(1.5);
        assert_eq!(play.count("log.done()"), 1);
        let x = at(&play, ANN).x;
        assert!(x < 200.0, "{class} {x}");
        play.wait(8.0);
        assert_close(at(&play, ANN), [400.0, 0.0, 0.0], 0.05);
    }
}

#[test]
fn a_mark_in_a_narrow_place_is_reached_as_near_as_possible() {
    let table = [[205.0, -50.0, 0.0], [300.0, 50.0, 60.0]];
    let events = [goes("Ann", 0.0, "mark"), {
        let mut near = goes("Bob", 0.0, "Ann");
        near.near = 48.0;
        near
    }];
    let others = [mark("mark", "200 0 4"), citizen("Bob", "-300 0 0")];
    let mut play = Stage {
        walls: vec![table],
        ..stage(3000, &events)
    }
    .play(&on_stage("0 0 0", &others));
    play.wait(8.0);
    let x = at(&play, ANN).x;
    assert!((180.0..=192.0).contains(&x), "{x}");
    // Who has to keep away stops there.
    assert_near(at(&play, 5).x, -48.0, 0.1);
}

#[test]
fn people_without_anything_to_do_notice_a_player_who_comes_near() {
    let mut play = Stage {
        feet: [400.0, 0.0, 0.0],
        ..stage(1000, &[])
    }
    .play(&on_stage("0 0 0", &[citizen("Bob", "0 60 0")])[1..]);
    let looks = |play: &Play| stance(play, ANN - 1).looks.first().map(|look| look.1);
    play.wait(1.0);
    assert_eq!(looks(&play), None);
    // To 200 units and a little nearer.
    while play.player.feet().x > 195.0 {
        play.step(walk(180.0), false);
    }
    play.wait(0.25);
    assert_near(looks(&play).unwrap(), 0.5, 0.2);
    play.wait(1.0);
    assert_eq!(looks(&play), Some(1.0));
    // And away to the side.
    play.run(walk(120.0), 3.0);
    let feet = play.player.feet();
    assert!(feet.y.atan2(feet.x).to_degrees() > 60.0, "{feet}");
    play.run(look(0.0, 0.0, 0.0), 1.0);
    assert_eq!(looks(&play), None);
}

/// Pictures at any rate show the same moments, and the same steps give the same result.
#[test]
fn poses_do_not_depend_on_when_somebody_looks() {
    let events = [
        goes("Ann", 0.1, "mark"),
        event("Ann", FACE, 0.3, 1.0, "!player"),
        event("Ann", LOOK, 0.2, 2.0, "!player"),
        event("Ann", GESTURE, 0.4, 1.7, "wave"),
        event("Ann", SEQUENCE, 1.2, 2.2, "push"),
    ];
    let start = || {
        Stage {
            feet: [60.0, 200.0, 0.0],
            ..stage(3000, &events)
        }
        .play(&on_stage("0 0 0", &[mark("mark", "200 0 0")]))
    };
    let (mut play, mut other) = (start(), start());
    for step in 0..300 {
        play.step(walk(0.0), false);
        other.step(walk(0.0), false);
        let of = |play: &Play, moment: f64| {
            let mut placed = play.game.placed(moment);
            let ann = placed.find(|thing| thing.entity == ANN).unwrap();
            format!("{:?} {:?} {:?}", ann.origin, ann.turn, ann.stance)
        };
        assert_eq!(of(&play, 1.0), of(&other, 1.0));
        let before = play
            .game
            .placed(1.0)
            .find(|thing| thing.entity == ANN)
            .unwrap();
        let (origin, walk) = (before.origin, before.stance.unwrap().walk);
        let (origin, walk) = (
            origin,
            walk.map(|walk| (walk.circles, walk.share, walk.side)),
        );
        play.step(walk_on(), false);
        other.step(walk_on(), false);
        // The start of this step is the end of the one before.
        let now = play
            .game
            .placed(0.0)
            .find(|thing| thing.entity == ANN)
            .unwrap();
        assert!(now.origin.distance(origin) < 1e-9, "{step}");
        let now = now.stance.unwrap().walk;
        if let (Some(before), Some(now)) = (walk, now) {
            let now = (now.circles, now.share, now.side);
            let is_same = (now.0 - before.0).abs() < 1e-9
                && (now.1 - before.1).abs() < 1e-9
                && (now.2 - before.2).abs() < 1e-6;
            assert!(is_same, "{step}: {before:?} {now:?}");
        }
    }
}

fn walk_on() -> headwater_movement::Controls {
    walk(0.0)
}

/// `passing.rs` lets the player through whoever has been pushed for a second. Whoever walks goes on.
#[test]
fn walking_people_and_the_player_pass_through_each_other() {
    let corridor = vec![
        [[-100.0, 17.0, 0.0], [600.0, 40.0, 200.0]],
        [[-100.0, -40.0, 0.0], [600.0, -17.0, 200.0]],
    ];
    let events = [
        goes("Ann", 0.0, "mark"),
        moment(PAUSE, 0.5, "noaction"),
        moment(SIGNAL, 0.6, "1"),
    ];
    let mut play = Stage {
        feet: [300.0, 0.0, 0.0],
        walls: corridor,
        ..stage(1000, &events)
    }
    .play(&on_stage("0 0 0", &[mark("mark", "400 0 0")]));
    // They meet, stand before each other, and then both go on.
    let mut farthest = 0.0_f64;
    let mut before = at(&play, ANN);
    for _ in 0..700 {
        play.step(walk(180.0), false);
        let now = at(&play, ANN);
        farthest = farthest.max(now.distance(before));
        before = now;
    }
    assert!(farthest <= 1.001, "she jumps by {farthest}");
    assert_close(before, [400.0, 0.0, 0.0], 0.05);
    assert!(play.player.feet().x < -50.0, "{}", play.player.feet());
    let [time] = play.heard("log.one()")[..] else {
        panic!("the scene stops");
    };
    assert!((4.5..7.0).contains(&time), "{time}");
}

/// `docs/behaviour/acting.md`, 6.3 and 6.4.
#[test]
fn faces_follow_the_scene_and_words_know_their_moment() {
    let mut grimace = event("Ann", GRIMACE, 0.5, 1.5, "");
    // All of it at the start, and nothing at the end.
    grimace.ramp = vec![(0.0, 255), (1.0, 0)];
    grimace.face = vec![CurveFile {
        control: "Smile",
        flags: 1,
        limits: [0.0, 2.0],
        points: vec![(0.0, 0), (0.5, 255)],
    }];
    let events = [
        grimace,
        event("Ann", ORDER, 2.0, 2.5, "AI_BLINK"),
        event("Ann", SPEAK, 1.0, 1.2, "Ann.Hello"),
    ];
    let entities = on_stage("200 0 0", &[]);
    let mut play = stage(4000, &events).play(&entities);
    let face = |play: &Play| -> Vec<(String, f64)> {
        let face = stance(play, ANN).face.into_iter();
        face.map(|(name, value)| (name.to_owned(), value)).collect()
    };
    let words = |play: &Play| {
        let words = stance(play, ANN).words;
        words.map(|said| (said.sound.to_owned(), said.seconds))
    };
    play.wait(0.4);
    assert_eq!((face(&play), words(&play)), (vec![], None));
    // Halfway up in the curve. The ramp goes gently.
    play.wait(0.36);
    let [(control, value)] = &face(&play)[..] else {
        panic!("{:?}", face(&play));
    };
    assert_eq!(control, "smile");
    assert_near(*value, 1.0 * 0.844, 0.05);
    play.wait(0.5);
    let (sound, seconds) = words(&play).unwrap();
    assert_eq!(sound, "ann.hello");
    assert_near(seconds, 0.25, 0.02);
    play.wait(0.5);
    assert_eq!(face(&play), []);
    // The recording can be longer than the event.
    assert_near(words(&play).unwrap().1, 0.75, 0.02);
    play.wait(0.36);
    let shut = face(&play);
    assert!(shut[0].0 == "blink" && shut[0].1 > 0.8, "{shut:?}");
    play.wait(0.2);
    assert_eq!(face(&play)[0].1, 0.0);
}

#[test]
fn a_mouth_stops_when_the_words_are_cut_off() {
    let events = [event("Ann", SPEAK, 0.0, 3.0, "Ann.Hello")];
    let mut entities = on_stage("200 0 0", &[]);
    entities.push(auto(&["scene,Cancel,,1,-1"]));
    let mut play = stage(4000, &events).play(&entities);
    play.wait(0.9);
    assert!(stance(&play, ANN).words.is_some());
    play.wait(0.2);
    assert_eq!(stance(&play, ANN).words, None);
}

/// `docs/behaviour/acting.md`, 2.1: such a scene is a face that somebody wears. Whoever set it off
/// plays it, and without anybody only its signals are left.
#[test]
fn a_scene_for_oneself_is_played_by_whoever_started_it() {
    // In the file its start lies a little after a step.
    let mut grimace = event("!self", GRIMACE, 0.1, 3.0, "");
    grimace.face = vec![CurveFile {
        control: "Smile",
        flags: 1,
        limits: [0.0, 1.0],
        points: vec![(0.0, 255)],
    }];
    let events = [grimace, event("!self", SIGNAL, 0.5, -1.0, "1")];
    let run = |starts: Pairs| {
        let mut entities = on_stage("0 0 0", &[starts]);
        entities[0] = auto(&[]);
        let mut play = Stage {
            feet: [100.0, 300.0, 0.0],
            models: vec![vec![[[-50.0, -50.0, 0.0], [50.0, 50.0, 80.0]]]],
            ..stage(4000, &events)
        }
        .play(&entities);
        play.wait(1.0);
        let smiles = stance(&play, ANN)
            .face
            .iter()
            .any(|(name, _)| *name == "smile");
        assert_eq!(play.notes_with("!self").len(), 0);
        (smiles, play.count("log.one()"))
    };
    // A trigger that notices only people.
    let by_ann = vec![
        ("classname", "trigger_once"),
        ("model", "*1"),
        ("spawnflags", "2"),
        ("OnStartTouch", "scene,Start,,0,-1"),
    ];
    assert_eq!(run(by_ann), (true, 1));
    assert_eq!(run(auto(&["scene,Start,,0,-1"])), (false, 1));
}
