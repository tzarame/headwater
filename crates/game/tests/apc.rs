//! The APC and its driver. `docs/behaviour/helicopter.md`, section 6.

mod common;
#[path = "common/fights.rs"]
mod fights;

use glam::DVec3;
use headwater_formats::bsp::Map;
use headwater_game::{Event, Id, harm};
use headwater_world::enemies::{APC, APC_PIECES};
use headwater_world::particles::WRECK;
use headwater_world::solid::EntityShape;
use headwater_world::{items, placement};

use common::{Boxes, Play, assert_near, look};
use fights::*;

const DRIVER: &str = "npc_apcdriver";
const FIRES: &str = "PropAPC.FireCannon";
const LAUNCHES: &str = "PropAPC.FireRocket";
const WITHOUT_ROCKETS: (&str, &str) = ("spawnflags", "65540");
const WITHOUT_GUN: (&str, &str) = ("spawnflags", "131076");

type Keys<'a> = &'a [(&'static str, &'static str)];

/// The APC is the first entity after the world, and its nose points along y.
fn start(feet: [f64; 3], walls: Boxes, driver: Keys, more: &[Pairs]) -> Play {
    start_at("0 0 0", feet, walls, driver, more)
}

fn start_at(
    origin: &'static str,
    feet: [f64; 3],
    walls: Boxes,
    driver: Keys,
    more: &[Pairs],
) -> Play {
    let car = [
        ("targetname", "apc"),
        ("model", "models/combine_apc.mdl"),
        ("missilehint", "hint"),
        ("OnDeath", "log,Dead,,0,-1"),
    ];
    let own = [
        ("vehicle", "apc"),
        ("targetname", "driver"),
        ("OnDamaged", "log,Hurt,,0,-1"),
    ];
    let own = [driver, &own].concat();
    let things = [
        &[thing(APC, origin, &car), thing(DRIVER, "0 0 144", &own)],
        more,
    ]
    .concat();
    let models = [vec![[[-100.0; 3], [100.0; 3]]]];
    let map = map(walls, &models, &things);
    let bodies = bodies(&map);
    let mut play = play_changed(feet, map, |solids| {
        solids.entities.retain(|own| own.entity != 1);
        for body in bodies {
            let wreck = solids.entities.iter().find(|own| own.entity == body.entity);
            if wreck.is_none() {
                solids.entities.push(body);
            }
        }
    });
    play.game.kit.weapons.insert("weapon_pistol".to_owned(), 18);
    play.game.kit.in_hands = Some("weapon_pistol".to_owned());
    play
}

fn middle(play: &Play, id: Id) -> DVec3 {
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    min.midpoint(max)
}

fn bodies(map: &Map) -> Vec<EntityShape> {
    let all = map.entities.iter().enumerate();
    let all = all.filter(|(_, own)| own.class() == APC.as_bytes());
    let bodies = all.map(|(entity, own)| {
        let ends = [[-66.0, -126.0, 28.0], [66.0, 97.0, 114.0]];
        let corner = |n: usize| DVec3::from([0, 1, 2].map(|axis| ends[n >> axis & 1][axis]));
        EntityShape {
            entity,
            pieces: vec![(0..8).map(corner).collect()],
            place: placement::exact(own),
            is_solid: true,
            stands: false,
        }
    });
    bodies.collect()
}

fn car(play: &Play) -> DVec3 {
    play.seen(1)[0].origin
}

fn turn(play: &Play) -> f64 {
    let nose = play.seen(1)[0].turn * DVec3::Y;
    nose.y.atan2(nose.x).to_degrees()
}

fn dial(play: &Play, name: &str) -> f64 {
    let car = play.seen(1).remove(0);
    car.dials.iter().find(|own| own.0 == name).unwrap().1
}

fn point(name: &'static str, place: &'static str, more: Keys) -> Pairs {
    thing(
        "path_corner",
        place,
        &[&[("targetname", name)], more].concat(),
    )
}

/// It follows the points on the ground, slows down before the corner and stands where a point tells it so.
#[test]
fn it_drives_along_its_path() {
    let orders = ("OnMapSpawn", "driver,StartForward,,0.5,-1");
    let path = [
        thing("logic_auto", "0 0 0", &[orders]),
        point(
            "one",
            "0 200 50",
            &[("target", "two"), ("OnPass", "log,One,,0,-1")],
        ),
        point(
            "two",
            "0 1500 50",
            &[("target", "three"), ("OnPass", "log,Two,,0,-1")],
        ),
        point(
            "three",
            "1500 1500 50",
            &[("target", "four"), ("OnPass", "driver,Stop,,0,-1")],
        ),
        point("four", "1900 1500 50", &[]),
    ];
    let mut play = start([-1500.0, 0.0, 0.0], Vec::new(), &[("target", "one")], &path);
    play.wait(0.4);
    assert_eq!(car(&play), DVec3::ZERO);
    let (mut fastest, mut at_corner) = (0.0_f64, 0.0);
    for _ in 0..120 {
        let from = car(&play);
        endure(&mut play, 0.1);
        let speed = car(&play).distance(from) / 0.1;
        fastest = fastest.max(speed);
        if play.count("log.two()") == 0 {
            at_corner = speed;
        }
        assert!(car(&play).z.abs() < 0.5, "{}", car(&play));
    }
    assert_eq!(play.count("log.one()"), 1);
    assert!((600.0..617.0).contains(&fastest), "{fastest}");
    assert!((200.0..370.0).contains(&at_corner), "{at_corner}");
    let end = car(&play);
    assert!((1700.0..1901.0).contains(&end.x), "{end}");
    assert_near(end.y, 1500.0, 150.0);
    assert!(turn(&play).abs() < 25.0, "{}", turn(&play));
    let spin = dial(&play, "vehicle_wheel_fl_spin");
    endure(&mut play, 1.0);
    assert_eq!(
        (car(&play), dial(&play, "vehicle_wheel_fl_spin")),
        (end, spin)
    );
}

/// A wall and whoever is there: the one stops it, the other one dies.
#[test]
fn it_runs_over_people_and_stops_at_walls() {
    let path = [
        thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "driver,StartForward,,0,-1")],
        ),
        point("one", "0 1900 0", &[]),
        thing(ZOMBIE, "0 700 0", &[("spawnflags", "16")]),
    ];
    let wall = vec![[[-300.0, 1200.0, 0.0], [300.0, 1250.0, 200.0]]];
    let mut play = start([-1500.0, 0.0, 0.0], wall, &[("target", "one")], &path);
    endure(&mut play, 6.0);
    assert!(play.game.enemies().all(|own| own.1 != ZOMBIE));
    let end = car(&play);
    assert!((1050.0..1100.0).contains(&end.y), "{end}");
}

/// Eight bullets in a second, and a rest. It turns to whoever is behind it, with 60 degrees in a second.
#[test]
fn its_gun_turns_and_shoots() {
    let mut play = start([0.0, 1000.0, 0.0], Vec::new(), &[WITHOUT_ROCKETS], &[]);
    let log = endure(&mut play, 6.0);
    let shots = sounds(&log, FIRES);
    assert!((0.8..1.3).contains(&shots[0]), "{shots:?}");
    assert_near(shots[7] - shots[0], 0.875, 0.05);
    assert_near(shots[8] - shots[0], 2.5, 0.05);
    let blows = blows(&log);
    assert!(!blows.is_empty() && blows.iter().all(|blow| blow.1 == 3.0));
    assert!(sounds(&log, LAUNCHES).is_empty());

    let mut play = start([-100.0, -1000.0, 0.0], Vec::new(), &[WITHOUT_ROCKETS], &[]);
    let log = endure(&mut play, 6.0);
    let first = sounds(&log, FIRES)[0];
    assert!((3.4..4.0).contains(&first), "{first}");
    assert!(!fights::blows(&log).is_empty());
    let yaw = dial(&play, "vehicle_weapon_yaw");
    assert!((165.0..180.0).contains(&yaw), "{yaw}");
}

fn rocket(play: &Play) -> Option<Id> {
    play.game.find(items::ROCKET).first().copied()
}

/// It rises for a second and comes down on whoever stands there. A bullet ends it, and a wall is in its way.
#[test]
fn its_rocket_finds_whoever_stands() {
    let mut play = start([0.0, 1700.0, 0.0], Vec::new(), &[WITHOUT_GUN], &[]);
    let log = endure(&mut play, 1.6);
    let [launched] = sounds(&log, LAUNCHES)[..] else {
        panic!("{:?}", sounds(&log, LAUNCHES));
    };
    let place = middle(&play, rocket(&play).unwrap());
    assert!(place.z > 200.0, "{place}");
    let log = endure(&mut play, 4.0);
    let hits = blows(&log);
    assert!(hits.iter().any(|blow| blow.1 > 35.0), "{hits:?}");
    assert!((launched + 2.0..launched + 4.0).contains(&hits[0].0));

    // The next one is shot down.
    while rocket(&play).is_none() {
        endure(&mut play, 0.1);
    }
    let mut log = Vec::new();
    while let Some(id) = rocket(&play) {
        let way = middle(&play, id) - play.player.eyes();
        let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
        let yaw = way.y.atan2(way.x).to_degrees();
        play.game.wants.attack = !play.game.wants.attack;
        play.game.kit.health = 100.0;
        log.extend(watch(&mut play, look(pitch as f32, yaw as f32, 0.0), 0.01));
        assert!(log.len() < 100_000);
    }
    assert_eq!(blows(&log), []);
    let blasts = log
        .iter()
        .filter(|own| matches!(own.2, Event::Exploded { .. }));
    assert!(blasts.count() > 0);
}

/// Only explosions and the gun of the boat harm it, but its driver notices everything.
#[test]
fn what_is_left_of_it_has_its_name() {
    let mut play = start([-1500.0, 0.0, 0.0], Vec::new(), &[], &[]);
    play.wait(0.1);
    let id = only(&play, APC);
    for _ in 0..200 {
        hit(&mut play, id, 100.0, harm::BULLET);
    }
    play.wait(0.05);
    assert_eq!(play.count("log.dead()"), 0);
    assert_eq!(play.count("log.hurt()"), 200);
    hit(&mut play, id, 500.0, harm::BLAST);
    endure(&mut play, 0.1);
    assert_eq!(play.count("log.dead()"), 0);
    hit(&mut play, id, 251.0, harm::BULLET | harm::BOAT_GUN);
    endure(&mut play, 0.1);
    assert_eq!(play.count("log.dead()"), 1);
    assert!(play.game.find(DRIVER).is_empty() && play.game.find(APC).is_empty());
    let [wreck] = play.game.find("apc")[..] else {
        panic!("{:?}", play.game.find("apc"));
    };
    let pieces = |play: &Play| {
        let things = play.game.find("prop_physics");
        things.len()
    };
    assert_eq!(pieces(&play), APC_PIECES.len());
    let from = middle(&play, wreck);
    endure(&mut play, 31.0);
    assert_eq!(pieces(&play), 0);
    let lies = middle(&play, wreck);
    assert!(lies.distance(from) < 60.0, "{from} {lies}");
    // It burns for as long as it is there, and the other pieces never did.
    let fires: Vec<_> = play.game.flames(1.0).collect();
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].effect, WRECK);
    let [low, _] = play.game.whereabouts(wreck).unwrap().bounds;
    assert!((fires[0].place.translation.z - low.z - 60.0).abs() < 0.1);
}

/// While a ship carries it nobody shoots from it. Shot down, it falls.
#[test]
fn it_hangs_below_a_ship() {
    let ship = [
        ("targetname", "ship"),
        ("CrateType", "2"),
        ("apcvehiclename", "apc"),
    ];
    let more = [
        thing("npc_combinedropship", "0 0 500", &ship),
        thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "ship,DropAPC,,4,-1")],
        ),
    ];
    let mut play = start([0.0, 1000.0, 0.0], Vec::new(), &[], &more);
    let log = endure(&mut play, 3.5);
    assert_eq!(sounds(&log, FIRES), []);
    assert_eq!(sounds(&log, LAUNCHES), []);
    let log = endure(&mut play, 3.0);
    assert!(!sounds(&log, FIRES).is_empty());

    // One that is shot down before falls as a wreck.
    let mut play = start_at("0 0 380", [0.0, 1900.0, 0.0], Vec::new(), &[], &more[..1]);
    endure(&mut play, 0.5);
    let id = only(&play, APC);
    hit(&mut play, id, 751.0, harm::BLAST);
    play.wait(0.05);
    let wreck = play.game.find("apc")[0];
    let from = middle(&play, wreck);
    play.wait(2.0);
    assert!(middle(&play, wreck).z < from.z - 200.0, "{from}");
}

/// Whoever is inside of a brush for that makes the next rocket fly at something else.
#[test]
fn a_hint_gives_the_rocket_another_goal() {
    let more = [
        thing(
            "info_apc_missile_hint",
            "0 1700 0",
            &[("targetname", "hint"), ("target", "goal"), ("model", "*1")],
        ),
        thing(
            "npc_bullseye",
            "1500 1700 40",
            &[
                ("targetname", "goal"),
                ("health", "1"),
                ("OnDeath", "log,Met,,0,-1"),
            ],
        ),
    ];
    let mut play = start([0.0, 1700.0, 0.0], Vec::new(), &[WITHOUT_GUN], &more);
    let log = endure(&mut play, 5.8);
    assert_eq!(play.count("log.met()"), 1);
    assert_eq!(blows(&log), []);
}
