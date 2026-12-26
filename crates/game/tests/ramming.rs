//! A map lets the antlion guard run into a door: `SetChargeTarget`, `docs/behaviour/way-prison.md`, 3.2.

mod common;
#[path = "common/fights.rs"]
mod fights;

use headwater_game::Event;

use common::{Boxes, IDLE, Play};
use fights::*;

const GUARD: &str = "npc_antlionguard";
const HITS: &str = "NPC_AntlionGuard.HitHard";

/// The guard stands far from the door at x 0 and looks away. The mark is before the door and the place where it
/// begins 180 units away, as on `d2_prison_03`.
fn play(walls: Boxes, mark: &[(&'static str, &'static str)], signals: &[&'static str]) -> Play {
    let guard = [("targetname", "guard"), ("angles", "0 180 0")];
    let own = [("targetname", "mark"), ("spawnflags", "4")];
    let auto = signals.iter().map(|signal| ("OnMapSpawn", *signal));
    let auto = [("classname", "logic_auto")].into_iter().chain(auto);
    let entities = [
        thing(GUARD, "-700 300 1", &guard),
        thing("npc_bullseye", "-16 0 43", &[mark, &own].concat()),
        thing("info_target", "-196 0 8", &[("targetname", "start")]),
        auto.collect(),
    ];
    // The player is behind the door.
    fights::play([600.0, 0.0, 0.0], walls, &[], &entities)
}

fn door() -> Boxes {
    vec![[[0.0, -400.0, 0.0], [16.0, 400.0, 200.0]]]
}

/// It goes to where it begins, runs into the mark, and is free when that is gone.
#[test]
fn it_breaks_a_door_for_the_map() {
    let mark = [("health", "1"), ("OnDamaged", "log,Open,,0,-1")];
    let mut play = play(door(), &mark, &["guard,SetChargeTarget,MARK start,1,-1"]);
    let mut nearest = f64::INFINITY;
    for _ in 0..150 {
        endure(&mut play, 0.1);
        let far = (feet(&play, GUARD).truncate() - glam::DVec2::new(-196.0, 0.0)).length();
        nearest = nearest.min(far);
        if play.count("log.open()") > 0 {
            break;
        }
    }
    assert_eq!(play.count("log.open()"), 1);
    assert!(nearest < 45.0, "{nearest}");
    assert!(play.game.find("mark").is_empty());
    let place = feet(&play, GUARD);
    assert!((-90.0..-40.0).contains(&place.x), "{place}");
    // It never was about the player before.
    let log = endure(&mut play, 1.0);
    assert!(blows(&log).is_empty());
}

/// One that stands it is run into again and again, with a pause, until the map says that it is enough.
#[test]
fn it_goes_on_until_the_map_ends_it() {
    let mark = [("health", "100000"), ("OnDamaged", "log,Hit,,0,-1")];
    let signals = [
        "guard,SetChargeTarget,mark start,1,-1",
        "guard,ClearChargeTarget,,40,-1",
    ];
    let mut play = play(door(), &mark, &signals);
    let log = endure(&mut play, 40.0);
    let hits = play.heard("log.hit()");
    assert!((3..10).contains(&hits.len()), "{hits:?}");
    for pair in hits.windows(2) {
        assert!(pair[1] - pair[0] > 4.0, "{hits:?}");
    }
    assert!(sounds(&log, HITS).len() >= hits.len());
    let log = watch(&mut play, IDLE, 10.0);
    assert_eq!(play.heard("log.hit()").len(), hits.len());
    let roars = |own: &&(f64, _, Event)| matches!(&own.2, Event::Plays(name) if name == "NPC_AntlionGuard.Roar");
    // Only now it looks for the player.
    assert_eq!(log.iter().filter(roars).count(), 1);
}

/// Names that are not in the map leave it as it is.
#[test]
fn a_mark_that_is_not_there_is_forgotten() {
    let signals = ["guard,SetChargeTarget,nobody start,0,-1"];
    let mut play = play(Vec::new(), &[("health", "1")], &signals);
    let log = endure(&mut play, 8.0);
    assert_eq!(sounds(&log, "NPC_AntlionGuard.Roar").len(), 1);
    assert!(play.notes_with("does nothing yet").is_empty());
}
