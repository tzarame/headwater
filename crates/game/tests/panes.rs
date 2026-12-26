//! Panes that break cell by cell, `func_breakable_surf`: `docs/behaviour/map-physics.md`, 2.11.

mod common;
#[path = "common/fights.rs"]
mod fights;

use common::{Boxes, IDLE, Play, assert_near, walk};
use fights::{Pairs, thing, weighed as play};
use glam::{DVec3, dvec3};
use headwater_game::{Blow, PLAYER, harm};
use headwater_movement::Controls;

/// Six cells wide and six high, in the way of whoever goes along x.
fn pane(more: &[(&'static str, &'static str)]) -> Pairs {
    let own = [
        ("model", "*1"),
        ("targetname", "pane"),
        ("OnBreak", "log,Broken,,0,-1"),
    ];
    thing("func_breakable_surf", "0 0 0", &[more, &own].concat())
}

fn glass() -> Boxes {
    vec![[[100.0, -48.0, 0.0], [101.0, 48.0, 96.0]]]
}

fn room(more: &[(&'static str, &'static str)]) -> Play {
    play([0.0; 3], Vec::new(), &[(glass(), 20.0)], &[pane(more)])
}

fn hit(play: &mut Play, amount: f64, kind: u32, at: DVec3) -> bool {
    let id = play.game.find("pane")[0];
    let blow = Blow {
        amount,
        kind,
        from: Some(dvec3(0.0, 0.0, 64.0)),
        at: Some(at),
        by: PLAYER,
    };
    play.game.hurt(id, blow)
}

/// How many cells are left, `None` if it has no hole or is gone.
fn left(play: &Play) -> Option<usize> {
    let (_, pane, _) = play.game.panes().next()?;
    let area = |piece: &Vec<DVec3>| {
        let ways = piece.iter().map(|corner| (*corner - piece[0]).abs());
        let size = ways.fold(DVec3::ZERO, DVec3::max);
        size.y * size.z
    };
    let area: f64 = pane.pieces().iter().map(area).sum();
    Some((area / 256.0).round() as usize)
}

#[test]
fn bullets_make_holes_and_blows_larger_ones() {
    let mut play = room(&[("health", "5")]);
    // It stands less than its health.
    assert!(!hit(&mut play, 4.0, harm::BULLET, dvec3(100.0, 8.0, 40.0)));
    assert_eq!(left(&play), None);
    assert!(hit(&mut play, 4.0, harm::BULLET, dvec3(100.0, 8.0, 40.0)));
    assert_eq!(left(&play), Some(35));
    // From now on nothing holds a bullet off, and one that finds the hole meets nothing.
    assert!(hit(&mut play, 1.0, harm::BULLET, dvec3(100.0, 24.0, 40.0)));
    assert!(!hit(&mut play, 1.0, harm::BULLET, dvec3(100.0, 24.0, 40.0)));
    assert_eq!(left(&play), Some(34));
    play.wait(0.1);
    assert_eq!(play.count("log.broken()"), 1);
    assert!(hit(&mut play, 10.0, harm::CLUB, dvec3(100.0, 8.0, 40.0)));
    let cells = left(&play).unwrap();
    assert!((18..28).contains(&cells), "{cells}");
    play.wait(0.1);
    assert_eq!(play.count("log.broken()"), 1);
    assert!(!play.game.find("pane").is_empty());
}

/// The numbers of `d1_town_01a`, `d3_c17_10a` and what makes no sense.
#[test]
fn shatter_tells_where_and_how_far() {
    let after = |text: &str| {
        let signal: &'static str = format!("pane,Shatter,{text},0.1,-1").leak();
        let auto = thing("logic_auto", "0 0 0", &[("OnMapSpawn", signal)]);
        let things = [pane(&[("health", "1")]), auto];
        let mut play = play([0.0; 3], Vec::new(), &[(glass(), 20.0)], &things);
        play.wait(0.3);
        assert_eq!(play.count("log.broken()"), 1, "{text:?}");
        (left(&play), play.game.find("pane").is_empty())
    };
    // The middle is a corner of four cells: within 35 lie the same 16 as for a blow.
    assert_eq!(after(".5 .5 35"), (Some(20), false));
    let (cells, _) = after("0 0 40");
    assert_eq!(cells, Some(36 - 4));
    for all in ["0 0", "", "a b c", ".5 .5 1000", "1 1 nan"] {
        assert_eq!(after(all), (None, true), "{all:?}");
    }
    assert_eq!(after("1 2 0 4 5 6 7 8 9 10"), (Some(35), false));
}

#[test]
fn who_runs_goes_through_and_who_walks_does_not() {
    let goes = |is_fast| {
        let mut play = room(&[("health", "5")]);
        let controls = Controls {
            is_fast,
            ..walk(0.0)
        };
        play.run(controls, 2.0);
        play.player.feet().x
    };
    assert_near(goes(false), 100.0 - 16.0, 1.0);
    assert!(goes(true) > 200.0);
}

/// What flies into it flies on, and what is left stays solid.
#[test]
fn a_thing_flies_through_and_leaves_a_hole() {
    let cube = vec![[[-6.0; 3], [6.0; 3]]];
    let things = [
        pane(&[("health", "5")]),
        thing(
            "func_physbox",
            "40 0 60",
            &[
                ("model", "*2"),
                ("targetname", "cube"),
                ("spawnflags", "32768"),
            ],
        ),
        thing(
            "env_physexplosion",
            "0 0 60",
            &[
                ("targetname", "blast"),
                ("targetentityname", "cube"),
                ("magnitude", "80"),
                ("spawnflags", "1"),
            ],
        ),
        thing(
            "logic_auto",
            "0 0 0",
            &[
                ("OnMapSpawn", "cube,EnableMotion,,0.1,-1"),
                ("OnMapSpawn", "blast,Explode,,0.1,-1"),
            ],
        ),
    ];
    let models = [(glass(), 20.0), (cube, 40.0)];
    let mut play = play([0.0, -300.0, 0.0], Vec::new(), &models, &things);
    play.run(IDLE, 1.0);
    assert!(play.seen(2)[0].origin.x > 130.0);
    let cells = left(&play).unwrap();
    assert!((10..34).contains(&cells), "{cells}");
    // Beside the hole one still cannot pass.
    play.player
        .teleport(dvec3(60.0, 30.0, 0.05), DVec3::ZERO, &play.game.world);
    play.run(walk(0.0), 1.0);
    assert!(play.player.feet().x < 100.0);
}
