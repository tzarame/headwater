//! The player speaks to somebody with the use key. `docs/behaviour/talk.md`, section 2.

mod common;
#[path = "common/stage.rs"]
mod stage;

use std::rc::Rc;

use headwater_formats::talker::Rules;
use headwater_game::Event;
use headwater_test_game::scenes::{LOOP, SPEAK, event, play};

use common::{IDLE, Play, walk};
use stage::{Pairs, Stage, auto, citizen};

/// A semicolon ends a line.
const RULES: &str = r#"
    criterion Use concept TLK_USE required
    criterion Push concept TLK_PLPUSH required
    criterion Idle NPCState 1 required
    response Hello { scene scenes/a.vcd delay 2 }
    response Twice { norepeat scene scenes/a.vcd scene scenes/a.vcd }
    response Sorry { scene scenes/a.vcd }
    response Nothing { }
    rule Hello { criteria Use Idle; response Hello }
    rule Twice { criteria Use Idle; twice 1 required; response Twice }
    rule Silent { criteria Use Idle; silent 1 weight 2 required; response Nothing }
    rule Tied { criteria Use Idle; twice 1 required; response Nothing }
    rule Always { criteria Use; always 1 required; response Hello }
    rule Sorry { criteria Push; response Sorry }
    rule Stays { criteria Push; stays 1 required; response Nothing }
"#;

/// Ann is the first entity, 60 units ahead of the player. What she says takes a second and begins with it.
fn play_with(more: &[(&'static str, &'static str)], others: &[Pairs]) -> Play {
    play_named("!target1", more, others)
}

/// The same with this actor in the scene.
fn play_named(actor: &str, more: &[(&'static str, &'static str)], others: &[Pairs]) -> Play {
    let mut own = citizen("ann", "60 0 0");
    own.extend(more);
    let mut entities = vec![own];
    entities.extend_from_slice(others);
    // The last one is what `talk::add_scenes` adds.
    entities.push(vec![
        ("classname", "logic_choreographed_scene"),
        ("SceneFile", "scenes/a.vcd"),
        ("target1", "npc_citizen"),
        ("headwater_pattern", "answer"),
    ]);
    let events = [
        event(actor, SPEAK, 0.0, 0.9, "Any.Hello"),
        event(actor, LOOP, 1.0, -1.0, "0"),
    ];
    let stage = Stage {
        feet: [0.0; 3],
        scene: play("scenes\\a.vcd", 1000, &events),
        ..Stage::default()
    };
    let mut play = stage.play(&entities);
    let rules = Rules::read("a", |_| Some(RULES.replace(';', "\n").into()));
    assert!(rules.warnings.is_empty(), "{:?}", rules.warnings);
    play.game.timing.talk = Rc::new(rules);
    play.wait(0.1);
    play
}

/// Presses the key and tells who says something within this time.
fn ask(play: &mut Play, seconds: f64) -> Vec<usize> {
    let mut said = Vec::new();
    for step in 0..(seconds * 100.0) as u32 {
        play.step(IDLE, step == 0);
        said.extend(speakers(play));
    }
    said
}

fn speakers(play: &Play) -> Vec<usize> {
    let events = play.game.events().iter();
    let events = events.filter(|(_, event)| matches!(event, Event::Speaks { .. }));
    let ids = events.map(|(id, _)| play.game.whereabouts(*id).unwrap().entity);
    ids.collect()
}

#[test]
fn the_map_hears_whom_the_player_uses() {
    let heard = |play: &Play| [play.count("log.used()"), play.count("log.once()")];
    let outputs = [
        ("OnPlayerUse", "log,Used,,0,-1"),
        ("OnPlayerUse", "log,Once,,0,1"),
    ];
    let mut near = play_with(&outputs, &[]);
    near.press(0.0, 180.0);
    assert_eq!(heard(&near), [0, 0]);
    // Once for each time the key goes down.
    near.press(0.0, 0.0);
    near.step(IDLE, true);
    near.step(IDLE, true);
    near.wait(0.1);
    assert_eq!(heard(&near), [2, 1]);
    // From too far away.
    near.run(walk(180.0), 0.5).wait(0.5);
    near.press(0.0, 0.0);
    assert_eq!(heard(&near), [2, 1]);
}

#[test]
fn whoever_is_asked_answers_and_then_waits_a_little() {
    // Bob is a citizen, too, and comes first among them. He is not asked.
    let mut play = play_with(&[], &[citizen("aaron", "60 200 0")]);
    let things = play.game.things().count();
    // The circle in the scene does not count, and nothing is left of it.
    assert_eq!(ask(&mut play, 2.5), [1]);
    assert_eq!(play.game.things().count(), things);
    // A pause of two seconds comes after the scene of one.
    assert_eq!(ask(&mut play, 0.7), []);
    assert_eq!(ask(&mut play, 1.0), [1]);
}

#[test]
fn the_map_decides_what_somebody_says() {
    // These come one after the other and then never again. Of two rules with the same score the one that
    // says something is taken.
    let mut play = play_with(&[("ResponseContext", "Twice:1")], &[]);
    let all = [0; 3].map(|_| ask(&mut play, 1.5).len());
    assert_eq!(all, [1, 1, 0]);
    // Silence is an answer as well.
    let change = [auto(&[
        "ann,AddContext,silent:0,2,-1",
        "ann,ClearContext,,5.5,-1",
    ])];
    let mut play = play_with(&[("responsecontext", "silent:1,twice:1")], &change);
    assert_eq!(ask(&mut play, 2.1), []);
    assert_eq!(ask(&mut play, 1.4), [1]);
    assert_eq!(ask(&mut play, 1.4), [1]);
    assert_eq!(ask(&mut play, 0.1), []);
    play.wait(1.0);
    // Nothing is known about her any more.
    assert_eq!(ask(&mut play, 1.4), [1]);
}

#[test]
fn whoever_the_map_leads_does_not_answer() {
    let leads = [auto(&["ann,StartScripting,,0,-1"])];
    assert_eq!(ask(&mut play_with(&[], &leads), 1.0), []);
    // Some rules do not care.
    let always = [("responsecontext", "always:1")];
    assert_eq!(ask(&mut play_with(&always, &leads), 1.0), [1]);
}

#[test]
fn only_one_answers_at_a_time() {
    let mut play = play_with(&[], &[citizen("bob", "0 60 0")]);
    play.press(0.0, 0.0);
    play.press(0.0, 90.0);
    let mut said = Vec::new();
    for _ in 0..80 {
        play.step(IDLE, false);
        said.extend(speakers(&play));
    }
    assert_eq!(said, []);
    play.wait(3.0);
    play.step(common::look(0.0, 90.0, 0.0), true);
    let mut said = speakers(&play);
    play.step(IDLE, false);
    said.extend(speakers(&play));
    assert_eq!(said, [2]);
}

/// `env_speaker`: section 4.
#[test]
fn a_map_reminds_the_player_until_it_is_told_to_stop() {
    let speaker = vec![
        ("classname", "env_speaker"),
        ("targetname", "nags"),
        ("spawnflags", "1"),
        ("rulescript", "scripts/talker/nags.txt"),
        ("concept", "GetIn"),
        ("delaymin", "2"),
        ("delaymax", "2"),
    ];
    let signals = auto(&[
        "nags,TurnOn,,1,-1",
        // This one changes nothing.
        "nags,TurnOn,,2.5,-1",
        "nags,TurnOff,,4,-1",
        "nags,Toggle,,8,-1",
        "nags,TurnOff,,9.5,-1",
    ]);
    // The scene names the one who speaks.
    let mut play = play_named("ann", &[], &[speaker, signals]);
    // Rules with the same name do not take the place of each other, as those of `nags_canals.txt`.
    let rules = "response Go { scene scenes/a.vcd }
                 rule Nag {
                     concept GetIn required
                     response Go
                 }
                 rule Nag {
                     concept GetOut required
                     response None
                 }";
    let rules = Rules::read("nags", |_| Some(rules.into()));
    play.game.timing.speakers = [(2, Rc::new(rules))].into();
    let mut said = Vec::new();
    for step in 0..1200 {
        play.step(IDLE, false);
        said.extend(speakers(&play).into_iter().map(|who| (who, step / 10)));
    }
    assert_eq!(said, [(1, 9), (1, 29), (1, 79)]);
}

#[test]
fn somebody_who_makes_way_says_so_and_others_stay() {
    let push = |play: &mut Play| {
        let mut said = 0;
        for _ in 0..130 {
            play.step(walk(0.0), false);
            said += speakers(play).len();
        }
        (said, play.seen(1)[0].origin.y.abs() > 20.0)
    };
    let mut play = play_with(&[], &[]);
    assert_eq!(push(&mut play), (1, true));
    let mut play = play_with(&[("responsecontext", "stays:1")], &[]);
    assert_eq!(push(&mut play), (0, false));
}
