//! The ship that brings soldiers. `docs/behaviour/helicopter.md`, 8.1 and 13, and `docs/behaviour/enemies.md`, 14.4.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::{DVec3, dvec3};
use headwater_game::{Id, harm};
use headwater_world::enemies::is_container;
use headwater_world::timing::{Leg, Pace};

use common::{IDLE, Play, assert_near, walk};
use fights::*;

const SHIP: &str = "npc_combinedropship";
const SOLDIER: &str = "npc_combine_s";
/// From the point of its path to 250 above the ground, at most 500 a second, and down with 200.
const LANDS_AFTER: f64 = 5.0;

/// It flies to a point that lets it land at (0, 0, 0) with three soldiers. The player is in `flags` and `more`.
fn start(feet: [f64; 3], more: &[(&'static str, &'static str)]) -> Play {
    let ship = [
        ("targetname", "ship"),
        ("target", "one"),
        ("CrateType", "1"),
        ("LandTarget", "land"),
        ("NPCTemplate", "first"),
        ("NPCTemplate2", "second"),
        ("NPCTemplate3", "third"),
        ("Dustoff1", "left"),
        ("Dustoff2", "right"),
        ("Dustoff3", "left"),
        ("OnFinishedDropoff", "log,Done,,0,-1"),
        ("OnCrateShotDownBeforeDropoff", "log,Lost,,0,-1"),
    ];
    let sample = |name| {
        let own = [
            ("targetname", name),
            ("spawnflags", "2048"),
            ("additionalequipment", "weapon_smg1"),
        ];
        thing(SOLDIER, "0 3000 0", &own)
    };
    let point = |name, place| thing("info_target", place, &[("targetname", name)]);
    let path = [
        ("targetname", "one"),
        ("OnPass", "ship,LandTakeCrate,3,0,-1"),
    ];
    let things = [
        thing(SHIP, "-1200 300 900", &[&ship[..], more].concat()),
        thing("path_track", "-700 200 700", &path),
        thing(
            "info_target",
            "0 0 0",
            &[("targetname", "land"), ("angles", "0 90 0")],
        ),
        point("left", "-300 600 0"),
        point("right", "300 600 0"),
        sample("first"),
        sample("second"),
        sample("third"),
    ];
    let map = map(Vec::new(), &[], &things);
    let boxes = map.entities.iter().map(|own| match own.class() {
        _ if is_container(own) => Some([[-240.0, -66.0, -45.0], [171.0, 72.0, 96.0]]),
        b"npc_combinedropship" => Some([[-180.0, -130.0, -22.0], [180.0, 130.0, 217.0]]),
        _ => None,
    });
    let boxes: Vec<_> = boxes.collect();
    let mut play = play_changed(feet, map, |solids| {
        for shape in &mut solids.entities {
            if let Some([min, max]) = boxes[shape.entity] {
                let corner = |n: usize| {
                    let pick = |axis: usize| if n >> axis & 1 == 0 { min } else { max }[axis];
                    DVec3::from([0, 1, 2].map(pick))
                };
                shape.pieces = vec![(0..8).map(corner).collect()];
            }
        }
    });
    let jump = Pace {
        seconds: 2.67,
        path: vec![Leg {
            until: 2.67,
            speeds: [100.0; 2],
            place: dvec3(266.0, 0.0, 0.0),
            turn: 0.0,
        }],
        ..Pace::default()
    };
    for movements in play.game.timing.movements.values_mut() {
        if movements.contains_key("grenthrow") {
            movements.insert("dropship_deploy".to_owned(), jump.clone());
        }
    }
    play
}

/// Like `endure`, but whoever is about to jump out stands in the container.
fn keep_alive(play: &mut Play, seconds: f64) -> Log {
    let mut log = Vec::new();
    for _ in 0..(seconds * 10.0).round() as usize {
        play.game.kit.health = 100.0;
        log.extend(watch(play, IDLE, 0.1));
    }
    log
}

fn soldiers(play: &Play) -> Vec<(Id, DVec3)> {
    let all = play.game.enemies().filter(|own| own.1 == SOLDIER);
    all.map(|own| (own.0, own.2)).collect()
}

fn ship(play: &Play) -> DVec3 {
    let id = only(play, SHIP);
    let own = play.game.placed(1.0).find(|own| own.id == id);
    own.unwrap().origin
}

/// The only thing of its class.
fn container(play: &Play) -> Option<Id> {
    play.game.find("prop_physics_override").first().copied()
}

/// "Дверь 1,13 с, солдаты по одному через 1 с, каждый прыгает сам 2,67 с, дверь 1,33 с, взлёт, `OnFinishedDropoff`".
#[test]
fn it_lands_and_lets_soldiers_out() {
    // The player flies, so nobody sees anybody.
    let mut play = start([0.0, -2500.0, 0.0], &[]);
    play.player.start_flying();
    let mut comes = Vec::new();
    let mut done = None;
    let mut lowest = f64::MAX;
    for _ in 0..2000 {
        play.wait(0.01);
        while comes.len() < soldiers(&play).len() {
            comes.push(play.game.time(1.0));
        }
        lowest = lowest.min(ship(&play).z);
        if done.is_none() && play.count("log.done()") == 1 {
            done = Some(play.game.time(1.0));
        }
    }
    assert_eq!(comes.len(), 3);
    assert!((3.0..9.0).contains(&comes[0]), "{comes:?}");
    assert_near(comes[1] - comes[0], 1.0, 0.021);
    assert_near(comes[2] - comes[1], 1.0, 0.021);
    assert_near(done.unwrap() - comes[2], 2.67 + 1.33, 0.05);
    // The container hangs 23 above its place, and those who jump out land 56 below that.
    assert_near(lowest, 33.0, 0.5);
    assert_eq!(
        [play.count("log.done()"), play.count("log.lost(3)")],
        [1, 0]
    );
    // They have run to their places.
    let places = [dvec3(-300.0, 600.0, 0.0), dvec3(300.0, 600.0, 0.0)];
    for (_, place) in soldiers(&play) {
        let is_there = places.iter().any(|own| own.distance(place) < 80.0);
        assert!(is_there, "{place}");
    }
}

/// "Любой урон ранит контейнер … 100, только от взрывов": the map hears how many were still inside, and never both
/// that and that all are out.
#[test]
fn an_explosion_takes_the_container() {
    let lost_with = |out: usize, inside: &str| {
        let mut play = start([0.0, -2500.0, 0.0], &[]);
        play.player.start_flying();
        play.wait(1.0);
        while soldiers(&play).len() < out {
            play.wait(0.05);
        }
        let own = container(&play).unwrap();
        for id in [own, only(&play, SHIP)] {
            hit(&mut play, id, 1e4, harm::BULLET);
            hit(&mut play, id, 1e4, harm::CRUSH);
        }
        hit(&mut play, own, 99.0, harm::BLAST);
        play.wait(0.1);
        assert!(container(&play).is_some());
        hit(&mut play, own, 2.0, harm::BLAST);
        play.wait(12.0);
        assert!(container(&play).is_none());
        assert_eq!(play.count(&format!("log.lost({inside})")), 1);
        assert_eq!(play.count("log.done()"), 0);
        assert_eq!(soldiers(&play).len(), out, "nobody comes any more");
        assert!(ship(&play).z > 100.0, "it leaves");
    };
    lost_with(0, "3");
    lost_with(1, "2");
}

/// As on `d3_c17_11`, where the gate of the roof waits for its soldiers.
#[test]
fn nothing_takes_the_container_that_the_map_keeps_whole() {
    let mut play = start([0.0, -2500.0, 0.0], &[("Invulnerable", "1")]);
    play.player.start_flying();
    play.wait(1.0);
    let own = container(&play).unwrap();
    hit(&mut play, own, 1e4, harm::BLAST);
    play.wait(30.0);
    assert_eq!((play.count("log.done()"), soldiers(&play).len()), (1, 3));
}

/// "Пушка контейнера: ближе `gunrange`, 8 пуль в секунду, урон 2".
#[test]
fn its_gun_keeps_others_from_the_door() {
    let harm_of = |range: &'static str| {
        // Ahead of it and a little to the left.
        let mut play = start([-100.0, 700.0, 0.0], &[("GunRange", range)]);
        let mut log = Vec::new();
        while play.count("log.done()") == 0 && soldiers(&play).is_empty() {
            log.extend(keep_alive(&mut play, 0.1));
        }
        blows(&log).iter().filter(|own| own.1 == 2.0).count()
    };
    let count = harm_of("3000");
    assert!(count > 5, "{count}");
    assert_eq!(harm_of("300"), 0);
}

/// "Место занято: сесть всё равно".
#[test]
fn whoever_stands_there_can_walk_out() {
    let mut play = start(
        [20.0, 0.0, 0.0],
        &[("spawnflags", "32768"), ("GunRange", "1")],
    );
    play.wait(LANDS_AFTER + 4.0);
    assert_near(ship(&play).z, 33.0, 0.5);
    // It waits for a signal.
    assert!(soldiers(&play).is_empty());
    assert!(play.player.feet().distance(dvec3(20.0, 0.0, 0.0)) < 5.0);
    play.run(walk(0.0), 2.0);
    assert!(play.player.feet().x > 200.0, "{}", play.player.feet());
    play.game.signal("ship", "StopWaitingForDropoff");
    keep_alive(&mut play, 2.0);
    assert!(!soldiers(&play).is_empty());
    // The map takes both away at once.
    play.game.signal("ship", "Kill");
    play.run(IDLE, 0.1);
    assert!(play.game.find(SHIP).is_empty() && container(&play).is_none());
}
