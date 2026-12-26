//! Shells with headcrabs. `docs/behaviour/enemies.md`, 5.1.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::{Event, Id};

use common::{IDLE, Play, assert_near};
use fights::*;

const CANISTER: &str = "env_headcrabcanister";
const CRAB: &str = "npc_headcrab";
const HISSES: &str = "HeadcrabCanister.AfterLanding";
/// 1000 units ahead of the player. It comes from the right, 60 degrees above the ground.
const PLACE: DVec3 = DVec3::new(1000.0, 0.0, 0.0);

fn canister(more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("targetname", "pod"),
        ("model", "*1"),
        ("angles", "-60 -90 0"),
        ("flighttime", "2"),
        ("flightspeed", "1000"),
        ("headcrabcount", "3"),
        ("smokelifetime", "4"),
        ("spawnflags", "8192"),
        ("OnLaunched", "log,Launched,,0,-1"),
        ("OnImpacted", "log,Impacted,,0,-1"),
        ("OnOpened", "log,Opened,,0,-1"),
    ];
    thing(CANISTER, "1000 0 0", &[more, &own[..]].concat())
}

fn start(feet: [f64; 3], more: &[(&'static str, &'static str)]) -> Play {
    let model = vec![[[-16.0, -16.0, -16.0], [40.0, 16.0, 16.0]]];
    play(feet, Vec::new(), &[model], &[canister(more)])
}

fn crabs(play: &Play) -> Vec<DVec3> {
    let all = play.game.find(CRAB).into_iter();
    let place = |id: Id| {
        play.game
            .placed(1.0)
            .find(|own| own.id == id)
            .unwrap()
            .origin
    };
    all.map(place).collect()
}

fn heard(play: &Play, what: &str) -> Vec<f64> {
    play.heard(&format!("log.{what}()"))
}

/// Nobody sees it before the map calls it. It lands at its time, opens, and lets its headcrabs out one after another.
#[test]
fn it_comes_down_and_opens() {
    let mut play = start([0.0; 3], &[]);
    let status = |play: &Play| play.game.canisters().next().unwrap();
    play.wait(1.0);
    assert!(!status(&play).is_visible && !status(&play).flies);
    play.game.signal("pod", "FireCanister");
    play.wait(1.5);
    // Half a second before it lands.
    let there = PLACE + DVec3::new(0.0, -0.5, 0.75_f64.sqrt()) * 500.0;
    let id = play.game.find("pod")[0];
    let own = play.game.placed(1.0).find(|own| own.id == id).unwrap();
    assert!(own.origin.distance(there) < 25.0, "{}", own.origin);
    assert!(status(&play).flies && status(&play).is_visible);
    play.wait(0.6);
    assert!(status(&play).landed.is_some() && status(&play).smokes);
    let landed = heard(&play, "impacted")[0];
    assert_near(landed - heard(&play, "launched")[0], 2.0, 0.02);
    assert!(crabs(&play).is_empty());
    play.wait(1.6);
    assert_near(heard(&play, "opened")[0] - landed, 0.5 + 1.13, 0.03);
    // The first one comes half a second later, and so do the others.
    for count in 0..=3 {
        assert_eq!(crabs(&play).len(), count);
        play.wait(0.5);
    }
    play.wait(2.5);
    let all = crabs(&play);
    assert_eq!(all.len(), 3);
    for own in all {
        assert!(own.z < 1.0 && own.distance(PLACE) > 20.0, "{own}");
    }
    assert!(!status(&play).smokes);
}

/// Whoever stands near is hurt, the less the farther away that is.
#[test]
fn its_fall_hurts() {
    let lost = |far: f64| {
        let harm = [("damage", "60"), ("damageradius", "200")];
        let mut play = start([1000.0, far, 0.0], &harm);
        play.game.kit.health = 100.0;
        play.game.signal("pod", "FireCanister");
        play.wait(2.1);
        100.0 - play.game.kit.health
    };
    let [near, far, away] = [60.0, 120.0, 260.0].map(lost);
    assert!(near > far && far > 5.0, "{near} {far}");
    assert_eq!(away, 0.0);
}

/// With bits 16384 and 32768 it opens and lets them out only when the map says so.
#[test]
fn the_map_can_open_it() {
    let mut play = start([0.0; 3], &[("spawnflags", "57346")]);
    play.game.signal("pod", "OpenCanister");
    play.game.signal("pod", "FireCanister");
    play.wait(6.0);
    assert!(heard(&play, "opened").is_empty());
    // It is not open yet.
    play.game.signal("pod", "SpawnHeadcrabs");
    play.game.signal("pod", "OpenCanister");
    play.wait(3.0);
    assert_eq!((heard(&play, "opened").len(), crabs(&play).len()), (1, 0));
    play.game.signal("pod", "SpawnHeadcrabs");
    play.wait(3.0);
    play.game.signal("pod", "SpawnHeadcrabs");
    play.wait(3.0);
    assert_eq!(crabs(&play).len(), 3);
}

/// One that lies there from the start is empty until the map wants something else, and nothing brings it down again.
#[test]
fn one_on_the_ground_keeps_them() {
    let mut play = start([0.0; 3], &[("spawnflags", "4099"), ("smokelifetime", "-1")]);
    play.game.signal("pod", "FireCanister");
    let log = watch(&mut play, IDLE, 5.0);
    let status = play.game.canisters().next().unwrap();
    assert!(status.is_visible && status.smokes && status.landed.is_none());
    assert!(crabs(&play).is_empty() && heard(&play, "launched").is_empty());
    let hisses = |event: &Event| matches!(event, Event::Hums(name) if name == HISSES);
    assert_eq!(log.iter().filter(|(.., event)| hisses(event)).count(), 1);
    play.game.signal("pod", "StopSmoke");
    play.game.signal("pod", "SpawnHeadcrabs");
    play.wait(2.0);
    assert!(!play.game.canisters().next().unwrap().smokes);
    assert_eq!(crabs(&play).len(), 3);
}

#[test]
fn the_map_can_take_it_away_in_the_air() {
    let mut play = start([0.0; 3], &[]);
    play.game.signal("pod", "FireCanister");
    play.wait(1.0);
    play.game.signal("pod", "Kill");
    play.wait(4.0);
    assert_eq!(play.game.canisters().count(), 0);
    assert!(heard(&play, "impacted").is_empty() && crabs(&play).is_empty());
}
