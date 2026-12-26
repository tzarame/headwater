//! A vortigaunt goes with the player, gets bait out of a body, and leads whoever has it.
//! `docs/behaviour/enemies.md`, 13.6.

mod common;
#[path = "common/fights.rs"]
mod fights;

use std::collections::HashMap;

use glam::DVec3;
use headwater_game::Event;
use headwater_world::charging::{CHARGES, ENDS, STARTS};
use headwater_world::objects::{RUN, WALK};
use headwater_world::timing::Pace;

use common::{IDLE, Play, assert_close, assert_near, walk};
use fights::*;

const VORT: &str = "npc_vortigaunt";
const PODS: &str = "weapon_bugbait";
const DONE: &str = "log.done()";
const OVER: &str = "log.success()";

/// A vortigaunt at the start of the map. The movements take 2, 1 and 1 seconds.
fn play(feet: [f64; 3], entities: &[Pairs]) -> Play {
    let own = [
        ("targetname", "vort"),
        ("OnFinishedExtractingBugbait", "log,Done,,0,-1"),
    ];
    let entities = [&[thing(VORT, "0 0 1", &own)], entities].concat();
    let mut play = fights::play(feet, Vec::new(), &[], &entities);
    let pace = |seconds, loops, speed, events: &[(f64, &str)]| Pace {
        seconds,
        loops,
        speed,
        fades: [0.1; 2],
        events: events.iter().map(|(t, e)| (*t, (*e).to_owned())).collect(),
        ..Pace::default()
    };
    let glows = [
        (0.25, "ae_vortigaunt_heal_startglow"),
        (0.5, "ae_vortigaunt_heal_startsound"),
    ];
    let beams = [(0.1, "ae_vortigaunt_heal_startbeams")];
    let own = HashMap::from([
        (STARTS.to_owned(), pace(2.0, false, 0.0, &glows)),
        (CHARGES.to_owned(), pace(1.0, true, 0.0, &beams)),
        (ENDS.to_owned(), pace(1.0, false, 0.0, &[])),
        (WALK.to_owned(), pace(1.0, true, 44.0, &[])),
        (RUN.to_owned(), pace(0.5, true, 140.0, &[])),
    ]);
    play.game.timing.movements.insert(1, own);
    play
}

/// The body lies at the side of him.
fn extracts() -> [Pairs; 2] {
    let signals = [("OnMapSpawn", "vort,ExtractBugbait,body,1,-1")];
    [
        thing("info_target", "0 200 1", &[("targetname", "body")]),
        thing("logic_auto", "0 0 0", &signals),
    ]
}

fn lines(log: &Log) -> Vec<(f64, &str)> {
    let lines = log.iter().filter_map(|(when, _, event)| match event {
        Event::Speaks { sound, .. } => Some((*when, sound.as_str())),
        _ => None,
    });
    lines.collect()
}

#[test]
fn he_gets_bait_out_of_the_body() {
    let mut play = play([-300.0, 0.0, 0.0], &extracts());
    let mut log = watch(&mut play, IDLE, 5.0);
    assert!(play.game.find(PODS).is_empty() && play.count(DONE) == 0);
    assert_near(play.yaw(1), 90.0, 0.01);
    // The beams end in the body.
    let end = play.game.find(&headwater_world::charging::chest(1))[0];
    let end = play.game.whereabouts(end).unwrap().bounds[0];
    assert_close(end, [0.0, 200.0, 41.0], 0.1);
    log.extend(watch(&mut play, IDLE, 5.0));
    // A second until the signal, less than one for the turn, two, and four rounds.
    let done = play.heard(DONE);
    assert!(done.len() == 1 && (7.0..8.1).contains(&done[0]), "{done:?}");
    let pods = feet(&play, PODS);
    assert_close(pods.with_z(0.0), [0.0, 140.0, 0.0], 1.0);
    let said = lines(&log);
    let names: Vec<_> = said.iter().map(|(_, name)| *name).collect();
    assert_eq!(names, ["coast.vort_extract01", "coast.vort_podsforyou01"]);
    assert_near(said[0].0, 1.0, 0.05);
    assert_near(said[1].0, done[0], 0.05);
    // There is no suit to be charged.
    assert_eq!(play.game.kit.armor, 0.0);
    assert!(sounds(&log, "NPC_Vortigaunt.SuitOn").is_empty());
}

/// "Если вход пришёл дальше 256 от тела: сначала подойти к телу на 128", and he does not say a word before.
#[test]
fn he_comes_to_a_body_that_is_far_away() {
    let signals = [("OnMapSpawn", "vort,ExtractBugbait,body,1,-1")];
    let entities = [
        thing("info_target", "0 478 1", &[("targetname", "body")]),
        thing("logic_auto", "0 0 0", &signals),
    ];
    let mut play = play([-300.0, 0.0, 0.0], &entities);
    let log = watch(&mut play, IDLE, 15.0);
    // 350 units with 140 in a second.
    let begins = lines(&log)[0];
    assert_eq!(begins.1, "coast.vort_extract01");
    assert_near(begins.0, 1.0 + 2.5, 0.5);
    assert_near(feet(&play, VORT).y, 350.0, 10.0);
    assert_eq!(play.count(DONE), 1);
}

/// The way on leads only past a gate that opens for whoever has it.
#[test]
fn nobody_goes_on_without_it() {
    let mut late = play([-300.0, 0.0, 0.0], &extracts());
    let log = watch(&mut late, IDLE, 100.0);
    let done = late.heard(DONE)[0];
    let nags = |log: &Log| {
        let nags = lines(log).into_iter();
        let nags = nags.filter(|(_, name)| *name == "coast.vort_podnag");
        nags.map(|(when, _)| (when - done).round())
            .collect::<Vec<_>>()
    };
    assert_eq!(nags(&log), [20.0, 40.0, 60.0, 80.0]);
    let has = |play: &Play| play.game.kit.weapons.contains_key(PODS);
    watch(&mut late, IDLE, done + 179.0 - 100.0);
    assert!(!has(&late));
    watch(&mut late, IDLE, 2.0);
    assert!(has(&late));
    // Whoever takes it hears no more of it.
    let mut quick = play([-300.0, 0.0, 0.0], &extracts());
    watch(&mut quick, IDLE, 10.0);
    quick.game.kit.weapons.insert(PODS.to_owned(), 0);
    assert_eq!(nags(&watch(&mut quick, IDLE, 60.0)), [0.0; 0]);
}

/// `leadgoal_vortigaunt` of `d2_coast_11`: it stands where it leads to.
#[test]
fn he_leads_whoever_has_the_bait() {
    let own = [
        ("targetname", "lead"),
        ("actor", "vort"),
        ("goal", "lead"),
        ("weaponname", "weapon_bugbait"),
        ("WaitDistance", "256"),
        ("LeadDistance", "200"),
        ("run", "1"),
        ("OnSuccess", "log,Success,,0,-1"),
    ];
    let signals = [("OnMapSpawn", "lead,Activate,,1,-1")];
    let entities = [
        thing("ai_goal_lead_weapon", "900 0 1", &own),
        thing("logic_auto", "0 0 0", &signals),
    ];
    let mut play = play([-150.0, 0.0, 0.0], &entities);
    let place = |play: &Play| feet(play, VORT);
    play.wait(5.0);
    assert!(place(&play).length() < 2.0, "{}", place(&play));
    play.game.kit.weapons.insert(PODS.to_owned(), 0);
    // He waits for whoever stays behind.
    let mut log = watch(&mut play, IDLE, 5.0);
    let waits = place(&play);
    assert!((30.0..120.0).contains(&waits.x), "{waits}");
    log.extend(watch(&mut play, IDLE, 25.0));
    assert_close(place(&play), waits.into(), 1.0);
    assert_eq!(play.count(OVER), 0);
    // He says once that he goes, and calls by turns.
    let said = lines(&log);
    let names = said
        .iter()
        .map(|(_, name)| name.trim_start_matches("npc_vortigaunt."));
    let names: Vec<_> = names.collect();
    assert_eq!(names[..3], ["fmmustfollow", "followfm", "yesforward"]);
    assert!(!names[1..].contains(&"fmmustfollow"), "{names:?}");
    let pause = said[2].0 - said[1].0;
    assert!((10.0..15.1).contains(&pause), "{pause}");
    for _ in 0..200 {
        let left = place(&play).x - play.player.feet().x;
        play.run(if left > 60.0 { walk(0.0) } else { IDLE }, 0.1);
        if play.count(OVER) > 0 {
            break;
        }
    }
    assert!(place(&play).distance(DVec3::X * 900.0) < 150.0);
    assert!(place(&play).distance(play.player.feet()) < 200.0);
    play.wait(3.0);
    assert_eq!(play.count(OVER), 1);
}

/// `aigf_vort` of `d2_coast_11`.
#[test]
fn he_follows_until_the_map_ends_it() {
    let own = [("targetname", "follow"), ("actor", "vort")];
    let signals = [
        ("OnMapSpawn", "follow,Activate,,0,-1"),
        ("OnMapSpawn", "follow,Deactivate,,20,-1"),
    ];
    let entities = [
        thing("ai_goal_follow", "0 0 0", &own),
        thing("logic_auto", "0 0 0", &signals),
    ];
    let mut play = play([-120.0, 0.0, 0.0], &entities);
    play.wait(2.0);
    assert!(feet(&play, VORT).length() < 2.0, "near enough");
    play.run(walk(180.0), 4.0).wait(13.0);
    let far = |play: &Play| feet(play, VORT).distance(play.player.feet());
    assert!(play.player.feet().x < -700.0);
    assert!((60.0..155.0).contains(&far(&play)), "{}", far(&play));
    // It ends while he is on his way, and he stays where he is.
    let before = feet(&play, VORT);
    play.run(walk(180.0), 1.1);
    let ends = feet(&play, VORT);
    assert!(ends.distance(before) > 10.0, "{before} {ends}");
    play.run(walk(180.0), 2.0).wait(3.0);
    assert!(feet(&play, VORT).distance(ends) < 2.0);
}
