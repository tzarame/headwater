//! The strider. `docs/behaviour/enemies.md`, section 18.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_game::{Blow, Id, PLAYER, harm};
use headwater_world::timing::{Leg, Pace};

use common::{Boxes, Play, assert_near};
use fights::*;

const STRIDER: &str = "npc_strider";
/// It leaves the player alone.
const LIKES: (&str, &str) = ("relationship", "!player D_LI 99");
const GUN: &str = "NPC_Strider.FireMinigun";

type Keys<'a> = &'a [(&'static str, &'static str)];

fn strider(origin: &'static str, more: Keys) -> Pairs {
    let own = [
        ("targetname", "strider"),
        ("OnDeath", "log,Dead,,0,-1"),
        ("OnHalfHealth", "log,Half,,0,-1"),
    ];
    thing(STRIDER, origin, &[more, &own].concat())
}

/// One of its points in the air.
fn point(origin: &'static str) -> Pairs {
    thing("info_node_air_hint", origin, &[("hinttype", "904")])
}

fn start(feet: [f64; 3], walls: Boxes, things: &[Pairs]) -> Play {
    play(feet, walls, &[], things)
}

/// Its walk as the model has it: that leads ahead by itself.
fn walking(mut play: Play) -> Play {
    let id = only(&play, STRIDER);
    let entity = play.game.whereabouts(id).unwrap().entity;
    let walk = Pace {
        seconds: 1.3,
        loops: true,
        path: vec![Leg {
            until: 1.3,
            speeds: [365.0; 2],
            place: DVec3::X * 475.0,
            turn: 0.0,
        }],
        ..Pace::default()
    };
    let movements = play.game.timing.movements.entry(entity).or_default();
    movements.insert("walk_all".to_owned(), walk);
    play
}

fn place(play: &Play) -> DVec3 {
    let id = only(play, STRIDER);
    let entity = play.game.whereabouts(id).unwrap().entity;
    play.seen(entity)[0].origin
}

fn rocket(play: &mut Play, id: Id, amount: f64) {
    let from = place(play) + DVec3::X * 60.0;
    let blow = Blow {
        amount,
        kind: harm::BLAST,
        from: Some(from),
        at: None,
        by: PLAYER,
    };
    play.game.hurt(id, blow);
}

/// Whoever stands before a wall does not open it: here that is the strider itself, between the point behind it and
/// the wall.
#[test]
fn it_does_not_go_through_the_wall_before_it() {
    let wall = vec![[[150.0, -900.0, 0.0], [200.0, 500.0, 900.0]]];
    let things = [
        strider("0 0 500", &[LIKES]),
        point("-400 0 500"),
        point("0 700 500"),
        point("500 700 500"),
        thing("path_corner", "400 0 500", &[("targetname", "behind")]),
        thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "strider,SetTargetPath,behind,0.1,-1")],
        ),
    ];
    let mut play = start([0.0, -1900.0, 0.0], wall, &things);
    let mut farthest: f64 = 0.0;
    for _ in 0..140 {
        endure(&mut play, 0.1);
        farthest = farthest.max(place(&play).y);
    }
    assert!(
        farthest > 600.0,
        "it got to {farthest:.0}, and not around the wall"
    );
    assert_near(place(&play).x, 400.0, 40.0);
}

/// What it knows of the ways between its points stays right when walls of the map come and go: it sees through
/// those anyway. That each known answer is still the same is asserted where it is used, for every pair of a search.
#[test]
fn it_goes_the_same_way_whatever_moves() {
    let wall = vec![[[-50.0, -900.0, 0.0], [50.0, 300.0, 900.0]]];
    let brush = [[-650.0, 200.0, 300.0], [-550.0, 300.0, 700.0]];
    let things = [
        strider("-900 0 512", &[LIKES]),
        point("-600 600 512"),
        point("0 700 512"),
        point("600 600 512"),
        thing("path_corner", "900 0 512", &[("targetname", "there")]),
        thing("path_corner", "-900 0 512", &[("targetname", "back")]),
        thing(
            "logic_relay",
            "0 0 0",
            &[
                ("targetname", "go_there"),
                ("OnTrigger", "strider,SetTargetPath,there,0,-1"),
            ],
        ),
        thing(
            "logic_relay",
            "0 0 0",
            &[
                ("targetname", "go_back"),
                ("OnTrigger", "strider,SetTargetPath,back,0,-1"),
            ],
        ),
        thing(
            "func_brush",
            "0 0 0",
            &[("targetname", "gate"), ("model", "*1")],
        ),
    ];
    let mut play = play([0.0, -1900.0, 0.0], wall, &[vec![brush]], &things);
    let mut ways = Vec::new();
    for (gate, goal) in [
        ("Enable", "go_there"),
        ("Enable", "go_back"),
        ("Disable", "go_there"),
        ("Kill", "go_back"),
    ] {
        play.game.signal("gate", gate);
        play.game.signal(goal, "Trigger");
        let mut highest: f64 = 0.0;
        for _ in 0..140 {
            endure(&mut play, 0.1);
            highest = highest.max(place(&play).y);
        }
        ways.push(highest.round());
    }
    assert!(
        ways[0] > 590.0 && ways.iter().all(|way| (way - ways[0]).abs() < 5.0),
        "{ways:?}"
    );
}

/// It goes around a wall from point to point, and on along the path of the map.
#[test]
fn it_walks_from_point_to_point() {
    let wall = vec![[[-50.0, -900.0, 0.0], [50.0, 300.0, 900.0]]];
    let things = [
        strider("-900 0 512", &[LIKES]),
        point("-600 600 512"),
        point("0 700 512"),
        point("600 600 512"),
        thing(
            "path_corner",
            "900 0 512",
            &[
                ("targetname", "one"),
                ("target", "two"),
                ("OnPass", "log,One,,0,-1"),
            ],
        ),
        thing(
            "path_corner",
            "900 -500 512",
            &[("targetname", "two"), ("OnPass", "log,Two,,0,-1")],
        ),
        thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "strider,SetTargetPath,one,0.1,-1")],
        ),
    ];
    let mut play = start([0.0, -1900.0, 0.0], wall, &things);
    let (mut fastest, mut highest) = (0.0_f64, 0.0_f64);
    let mut before = place(&play);
    for _ in 0..140 {
        endure(&mut play, 0.1);
        let now = place(&play);
        fastest = fastest.max(now.distance(before) / 0.1);
        highest = highest.max(now.y);
        let is_in_wall = now.x.abs() < 45.0 && now.y < 300.0;
        assert!(!is_in_wall, "{now}");
        before = now;
    }
    assert!(
        (340.0..370.0).contains(&fastest) || fastest < 160.0,
        "{fastest}"
    );
    assert!((590.0..=701.0).contains(&highest), "{highest}");
    assert_eq!([play.count("log.one()"), play.count("log.two()")], [1, 1]);
    assert_near(before.distance(DVec3::new(900.0, -500.0, 512.0)), 0.0, 1.0);
}

/// Maps send it to where it shall shoot by the same orders as people.
#[test]
fn an_order_sends_it_to_a_place() {
    let order = [
        ("targetname", "order"),
        ("m_iszEntity", "strider"),
        ("schedule", "5"),
        ("goalent", "one"),
        ("spawnflags", "4"),
    ];
    let things = [
        strider("-600 0 512", &[LIKES]),
        thing(
            "path_corner",
            "0 0 512",
            &[("targetname", "one"), ("OnPass", "log,One,,0,-1")],
        ),
        thing("aiscripted_schedule", "0 0 0", &order),
        thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "order,StartSchedule,,0.1,-1")],
        ),
    ];
    let mut play = walking(start([0.0, -1900.0, 0.0], Vec::new(), &things));
    play.wait(5.0);
    assert_eq!(play.count("log.one()"), 1);
    assert_near(place(&play).distance(DVec3::new(0.0, 0.0, 512.0)), 0.0, 1.0);
}

/// Makers stand on the ground.
#[test]
fn a_maker_puts_it_high_above_itself() {
    let maker = [
        ("TemplateName", "strider"),
        ("MaxNPCCount", "1"),
        ("MaxLiveChildren", "1"),
    ];
    let things = [
        strider("900 900 512", &[("spawnflags", "2048")]),
        thing("npc_template_maker", "0 0 5", &maker),
        point("50 0 520"),
        point("700 0 520"),
    ];
    let mut play = start([0.0, -1900.0, 0.0], Vec::new(), &things);
    play.wait(1.0);
    assert_near(
        place(&play).distance(DVec3::new(50.0, 0.0, 520.0)),
        0.0,
        1.0,
    );
}

/// Its bullets come nearer for a second, and then each one hits. Behind a wall nobody is hurt.
#[test]
fn its_gun_sweeps_the_street() {
    let mut play = start([1200.0, 0.0, 0.0], Vec::new(), &[strider("0 0 512", &[])]);
    let log = endure(&mut play, 7.0);
    let shots = sounds(&log, GUN);
    assert_near(shots[19] - shots[0], 1.9, 0.02);
    assert!(shots[20] - shots[19] > 1.9);
    let hits = blows(&log);
    assert!(hits.iter().all(|blow| blow.1 == 5.0), "{hits:?}");
    let first: Vec<_> = hits
        .iter()
        .filter(|blow| blow.0 < shots[19] + 0.01)
        .collect();
    assert!((8..=13).contains(&first.len()), "{}", first.len());
    assert!(first[0].0 > shots[0] + 0.7);

    let wall = vec![[[1100.0, -200.0, 0.0], [1120.0, 200.0, 600.0]]];
    let mut play = start([1200.0, 0.0, 0.0], wall, &[strider("0 0 512", &[])]);
    let log = endure(&mut play, 4.0);
    assert_eq!(sounds(&log, GUN), []);
}

/// What the map names is gone, and whoever stands beside that as well. Too much in between: the order is over.
#[test]
fn its_cannon_hits_what_the_map_names() {
    let target = thing(
        "npc_bullseye",
        "900 300 60",
        &[
            ("targetname", "goal"),
            ("health", "1"),
            ("OnDeath", "log,Hit,,0,-1"),
        ],
    );
    let order = thing(
        "logic_auto",
        "0 0 0",
        &[("OnMapSpawn", "strider,SetCannonTarget,goal,0.1,-1")],
    );
    let things = [strider("0 0 512", &[LIKES]), target, order];
    let mut play = start([900.0, 360.0, 0.0], Vec::new(), &things);
    let log = watch(&mut play, common::IDLE, 1.45);
    assert_eq!(sounds(&log, "NPC_Strider.Charge").len(), 1);
    assert_eq!(play.count("log.hit()"), 0);
    let log = watch(&mut play, common::IDLE, 0.2);
    assert_eq!(play.count("log.hit()"), 1);
    assert_eq!(blows(&log)[0].1, 150.0);

    let mut play = start([-900.0, 360.0, 0.0], Vec::new(), &things);
    let log = watch(&mut play, common::IDLE, 3.0);
    assert_eq!((play.count("log.hit()"), blows(&log)), (1, vec![]));

    let wall = vec![[[400.0, -900.0, 0.0], [420.0, 900.0, 900.0]]];
    let mut play = start([-900.0, 360.0, 0.0], wall, &things);
    play.wait(11.0);
    assert_eq!(play.count("log.hit()"), 0);
    assert_eq!(play.notes_with("never sees").len(), 1);
}

/// Seven rockets of the player, and one of a citizen counts half. Bullets do nothing.
#[test]
fn it_dies_of_rockets() {
    let mut play = start([-1900.0, 0.0, 0.0], Vec::new(), &[strider("0 0 512", &[])]);
    play.wait(0.1);
    let id = only(&play, STRIDER);
    for _ in 0..100 {
        hit(&mut play, id, 100.0, harm::BULLET);
    }
    for count in 1..=6 {
        rocket(&mut play, id, if count == 1 { 50.0 } else { 100.0 });
        play.wait(0.1);
        assert_eq!(play.count("log.half()"), usize::from(count >= 4), "{count}");
    }
    rocket(&mut play, id, 100.0);
    play.wait(0.1);
    assert_eq!(play.count("log.dead()"), 0);
    rocket(&mut play, id, 50.0);
    play.wait(0.1);
    assert_eq!(play.count("log.dead()"), 1);
    play.wait(2.0);
    assert!(play.game.find(STRIDER).is_empty());
    assert_eq!(play.game.find("prop_ragdoll").len(), 1);
}
