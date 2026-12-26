//! Rockets that the map lets fly. `docs/behaviour/enemies.md`, 5.2.

mod common;
#[path = "common/fights.rs"]
mod fights;

use headwater_game::Event;

use common::{IDLE, Play, assert_near};
use fights::*;

fn launcher(more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("targetname", "launcher"),
        ("missilemodel", "models/weapons/w_missile.mdl"),
        ("launchsound", "PropAPC.FireRocket"),
        ("flysound", "fire_large"),
        ("homingspeed", "400"),
        ("launchdelay", "1.5"),
        ("damage", "50"),
        ("damageradius", "256"),
        ("smoketrail", "1 0 0"),
    ];
    thing("npc_launcher", "0 0 100", &[more, &own[..]].concat())
}

fn track(name: &'static str, place: &'static str, next: &'static str) -> Pairs {
    thing(
        "path_track",
        place,
        &[("targetname", name), ("target", next)],
    )
}

fn tell(signal: &'static str) -> Pairs {
    thing(
        "logic_relay",
        "0 0 0",
        &[("targetname", "tell"), ("OnTrigger", signal)],
    )
}

/// Where and when rockets explode, and when they are heard to leave.
fn told(log: &Log) -> (Vec<(f64, glam::DVec3)>, Vec<f64>) {
    let booms = log.iter().filter_map(|(now, _, event)| match event {
        Event::Exploded { place, .. } => Some((*now, *place)),
        _ => None,
    });
    (booms.collect(), sounds(log, "PropAPC.FireRocket"))
}

fn start(more: &[(&'static str, &'static str)], things: &[Pairs]) -> Play {
    let wall = vec![[[1000.0, -200.0, 0.0], [1020.0, 200.0, 300.0]]];
    let things = [&[launcher(more)], things].concat();
    play([-1500.0, 0.0, 0.0], wall, &[], &things)
}

/// As on `d1_eli_02`: from point to point, again and again while the map wants it.
#[test]
fn rockets_follow_the_points_of_the_map() {
    let things = [
        track("one", "200 0 100", "two"),
        track("two", "200 400 100", ""),
        thing("npc_bullseye", "0 900 100", &[("targetname", "hated")]),
        tell("launcher,SetEnemyEntity,hated,0,-1"),
    ];
    let mut play = start(&[("pathcornername", "one")], &things);
    // Before it knows against whom it does nothing.
    play.game.signal("launcher", "TurnOn");
    let log = watch(&mut play, IDLE, 1.0);
    assert_eq!(told(&log).1.len(), 0);
    play.game.signal("tell", "Trigger");
    let log = watch(&mut play, IDLE, 4.0);
    let (booms, leaves) = told(&log);
    assert_eq!(leaves.len(), 3);
    assert_near(leaves[1] - leaves[0], 1.5, 0.02);
    // 600 units at 400 in a second.
    assert_eq!(booms.len(), 2);
    assert_near(booms[0].0 - leaves[0], 1.5, 0.05);
    assert!(booms[0].1.distance(glam::DVec3::new(200.0, 400.0, 100.0)) < 5.0);
    play.game.signal("launcher", "TurnOff");
    let log = watch(&mut play, IDLE, 4.0);
    assert_eq!((told(&log).0.len(), told(&log).1.len()), (1, 0));
}

/// As on `d3_c17_06b`: somebody else finds the target, and what is in between is hit.
#[test]
fn a_rocket_flies_straight_at_whom_another_one_finds() {
    let far = |target: &'static str| {
        let finder = [
            ("StartOn", "0"),
            // The player stands behind that.
            ("MaxSearchDist", "1480"),
            ("targetname", "finder"),
            ("OnFoundEnemy", "launcher,SetEnemyEntity,,0,-1"),
            ("OnFoundEnemy", "launcher,FireOnce,,0.1,-1"),
        ];
        let things = [
            thing("npc_enemyfinder", "0 -100 100", &finder),
            thing("npc_bullseye", target, &[("targetname", "hated")]),
            tell("finder,SetRelationship,hated D_HT 99,0,-1"),
        ];
        let mut play = start(&[("homingspeed", "2000")], &things);
        play.game.signal("tell", "Trigger");
        play.game.signal("finder", "TurnOn");
        let log = watch(&mut play, IDLE, 3.0);
        let (booms, leaves) = told(&log);
        assert_eq!((booms.len(), leaves.len()), (1, 1), "{target}");
        (booms[0].1, booms[0].0 - leaves[0])
    };
    let (place, time) = far("800 0 100");
    assert!((place.x - 800.0).abs() < 5.0, "{place}");
    assert_near(time, 0.4, 0.03);
    // Behind the wall.
    let (place, _) = far("1400 0 300");
    assert!(place.x < 1000.0 && place.x > 990.0, "{place}");
}
