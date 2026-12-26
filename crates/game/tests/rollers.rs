//! Roller mines. `docs/behaviour/enemies.md`, section 17.

mod common;
#[path = "common/fights.rs"]
mod fights;
#[path = "common/water.rs"]
mod pools;

use std::collections::BTreeSet;
use std::rc::Rc;

use glam::{DVec3, dvec3};
use headwater_game::{Event, Id, harm};
use headwater_movement::Controls;
use headwater_world::matter::Matter;
use headwater_world::vehicles::{JEEP, Vehicle};

use common::{IDLE, Play, look};
use fights::*;

const ROLLER: &str = "npc_rollermine";
const SHOCKS: &str = "NPC_RollerMine.Shock";
const JOLTS: &str = "NPC_RollerMine.JoltVehicle";
const BURIED: (&str, &str) = ("startburied", "1");
/// So much it takes, and so long it is stunned: `arsenal` says so.
const SHOCK: f64 = 7.0;
const STUNNED: f64 = 2.0;
const RADIUS: f64 = 11.5;
/// It goes on from the floor for a car at full speed.
const ROAD: [[f64; 3]; 2] = [[-2000.0, 2000.0, -16.0], [2000.0, 12000.0, 0.0]];

fn roller(origin: &'static str, more: &[(&'static str, &'static str)]) -> Pairs {
    thing(ROLLER, origin, more)
}

/// Balls of the size and weight of those of the game, and a car if there is any.
fn start(
    feet: [f64; 3],
    things: &[Pairs],
    change: impl FnOnce(&mut headwater_formats::bsp::Map),
) -> Play {
    start_on(&[], feet, things, change)
}

fn start_on(
    walls: &[[[f64; 3]; 2]],
    feet: [f64; 3],
    things: &[Pairs],
    change: impl FnOnce(&mut headwater_formats::bsp::Map),
) -> Play {
    let mut map = map(walls.to_vec(), &[], things);
    change(&mut map);
    let all = map.entities.iter().enumerate();
    let of = |class: &str| {
        let own = all
            .clone()
            .filter(|(_, own)| own.class() == class.as_bytes());
        own.map(|(n, _)| n).collect::<Vec<_>>()
    };
    let (balls, cars) = (of(ROLLER), of(JEEP));
    play_changed(feet, map, |solids| {
        let turns = [-1.0, 0.0, 1.0];
        let ways = turns.iter().flat_map(|x| turns.map(|y| (*x, y)));
        let ways = ways.flat_map(|(x, y)| turns.map(|z| dvec3(x, y, z)));
        let ball: Vec<_> = ways
            .filter(|way| *way != DVec3::ZERO)
            .map(|way| way.normalize() * RADIUS)
            .collect();
        let corner = |n: usize| {
            let pick = |axis: usize, ends: [f64; 2]| ends[n >> axis & 1];
            dvec3(
                pick(0, [-30.0, 30.0]),
                pick(1, [-100.0, 62.0]),
                pick(2, [16.0, 56.0]),
            )
        };
        for shape in &mut solids.entities {
            if balls.contains(&shape.entity) {
                (shape.pieces, shape.stands) = (vec![ball.clone()], false);
            } else if cars.contains(&shape.entity) {
                shape.pieces = vec![(0..8).map(corner).collect()];
            }
        }
        let matter = |mass| Matter {
            mass,
            inertia: 1.0,
            damping: 0.0,
            spin_damping: 0.0,
            friction: 0.8,
            elasticity: 0.25,
            density: 2700.0,
        };
        solids
            .matter
            .extend(balls.iter().map(|own| (*own, matter(50.0))));
        solids
            .matter
            .extend(cars.iter().map(|own| (*own, matter(1000.0))));
        let buggy = Rc::new(Vehicle::buggy());
        solids
            .vehicles
            .extend(cars.iter().map(|own| (*own, buggy.clone())));
    })
}

fn rollers(play: &Play) -> Vec<Id> {
    play.game.find(ROLLER)
}

fn place(play: &Play, id: Id) -> DVec3 {
    let [min, max] = play.game.whereabouts(id).unwrap().bounds;
    min.midpoint(max)
}

/// Whether one of them has come out: near to somebody another model with spikes is seen in its place.
fn has_come(play: &Play, number: usize, from: DVec3) -> bool {
    place(play, rollers(play)[number]).distance(from) > 40.0
}

fn is_seen(play: &Play, entity: usize) -> bool {
    !play.seen(entity).is_empty()
}

/// Section 17, rule 1: on foot one gets as near as 350 to one in the ground, and in a car 1200. Nothing else keeps it
/// from coming out than a wall.
#[test]
fn it_sleeps_in_the_ground_until_somebody_is_near() {
    let sleeps =
        |feet: [f64; 3], walls: &[[[f64; 3]; 2]], more: &[(&'static str, &'static str)]| {
            let keys = [&[BURIED], more].concat();
            let mut play = start_on(walls, feet, &[roller("0 0 12", &keys)], |_| ());
            play.wait(20.0);
            !is_seen(&play, 1) && play.game.kit.health == 100.0
        };
    assert!(sleeps([400.0, 0.0, 0.0], &[], &[]));
    assert!(!sleeps([340.0, 0.0, 0.0], &[], &[]));
    let wall = [[150.0, -500.0, 0.0], [160.0, 500.0, 200.0]];
    assert!(sleeps([300.0, 0.0, 0.0], &[wall], &[]));
    assert!(!sleeps(
        [1500.0, 0.0, 0.0],
        &[],
        &[("uniformsightdist", "1")]
    ));

    let comes = |place: &'static str, y: f64| {
        let mut play = driving(&[roller(place, &[BURIED])]);
        play.wait(1.0);
        has_come(&play, 0, dvec3(0.0, y, 12.0))
    };
    assert!(comes("0 1150 12", 1150.0) && !comes("0 1300 12", 1300.0));
}

/// "В 340 вылезла, касается через 1,7–1,8 с", and that hurts. Here it needs up to two tenths longer: that much of the hop
/// is left when it begins to roll.
#[test]
fn it_comes_out_and_shocks() {
    let mut play = start([340.0, 0.0, 0.0], &[roller("0 0 12", &[BURIED])], |_| ());
    let log = watch(&mut play, IDLE, 2.1);
    let shocks = sounds(&log, SHOCKS);
    assert_eq!(shocks.len(), 1, "{shocks:?}");
    assert!((1.6..2.1).contains(&shocks[0]), "{shocks:?}");
    assert_eq!(blows(&log)[0].1, SHOCK);
    // It leaps back and rests.
    let id = rollers(&play)[0];
    let far = |play: &Play| place(play, id).distance(play.player.feet());
    assert_eq!(blows(&watch(&mut play, IDLE, STUNNED - 0.3)), []);
    assert!(far(&play) > 60.0, "{}", far(&play));
    assert!(!blows(&watch(&mut play, IDLE, 5.0)).is_empty());
}

/// One wakes all of its squad, and whoever is awake sees as far as everybody.
#[test]
fn a_squad_wakes_up_together() {
    let own = |squad| [BURIED, ("squadname", squad)];
    let things = [
        roller("300 0 12", &own("one")),
        roller("1200 0 12", &own("one")),
        roller("1200 300 12", &own("two")),
        // A maker puts them on the ground, and they do not sleep.
        roller("-1500 0 12", &[]),
    ];
    let mut play = start([0.0; 3], &things, |_| ());
    let last = rollers(&play)[3];
    let before = place(&play, last).x;
    play.wait(1.5);
    let places = [[300.0, 0.0], [1200.0, 0.0], [1200.0, 300.0]];
    let come = [0, 1, 2].map(|n| {
        let [x, y] = places[n];
        has_come(&play, n, dvec3(x, y, 12.0))
    });
    assert_eq!(come, [true, true, false]);
    assert!(place(&play, last).x > before + 100.0);
}

/// Bullets and the crowbar only push it, an explosion, fire and water are its end.
#[test]
fn only_explosions_fire_and_water_end_it() {
    let far = [-1900.0, 0.0, 0.0];
    let mut play = start(far, &[roller("0 0 12", &[])], |_| ());
    let id = rollers(&play)[0];
    for kind in [harm::BULLET, harm::CLUB] {
        (0..100).for_each(|_| assert!(!hit(&mut play, id, 10.0, kind)));
    }
    play.wait(1.0);
    assert_eq!(rollers(&play), [id]);
    for kind in [harm::BLAST, harm::FIRE] {
        let mut play = start(far, &[roller("0 0 12", &[])], |_| ());
        let id = rollers(&play)[0];
        hit(&mut play, id, 10.0, kind);
        play.wait(0.05);
        assert!(rollers(&play).is_empty());
    }
    // It rolls into the water behind the player, who is hurt a little by that.
    let mut play = start(far, &[roller("-1800 0 12", &[])], |map| {
        pools::flood(map, 20.0)
    });
    let log = watch(&mut play, IDLE, 0.1);
    assert!(rollers(&play).is_empty());
    let [(_, amount)] = blows(&log)[..] else {
        panic!("{:?}", blows(&log));
    };
    assert!((1.0..30.0).contains(&amount), "{amount}");
}

/// The player sits in a car at (0, 0, 0) that looks along y.
fn driving(rollers: &[Pairs]) -> Play {
    let car = [
        ("targetname", "jeep"),
        ("model", "models/buggy.mdl"),
        ("vehiclelocked", "0"),
    ];
    let things = [&[thing(JEEP, "0 0 4", &car)], rollers].concat();
    let mut play = start_on(&[ROAD], [-75.0, -37.0, 0.0], &things, |_| ());
    play.wait(0.5);
    let way = dvec3(0.0, -37.0, 39.0) - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    play.press(pitch as f32, way.y.atan2(way.x).to_degrees() as f32);
    play.wait(2.0);
    assert!(play.game.ridden().is_some());
    play
}

/// Which of them hold on to the car: each jolts it every three seconds.
fn hanging(play: &mut Play, controls: Controls, seconds: f64) -> BTreeSet<Id> {
    let mut log = Vec::new();
    for _ in 0..(seconds * 10.0) as usize {
        play.game.kit.health = 100.0;
        log.extend(watch(play, controls, 0.1));
    }
    let jolts = log
        .iter()
        .filter(|(_, _, event)| *event == Event::Plays(JOLTS.to_owned()));
    jolts.map(|(_, id, _)| *id).collect()
}

/// How far off its line a car at full speed is so long after the first jolt, if nobody steers, and how far it has turned.
fn goes_astray(places: &[&'static str], seconds: f64) -> (f64, f64) {
    let own: Vec<_> = places.iter().map(|own| roller(own, &[])).collect();
    let mut play = driving(&own);
    let gas = Controls {
        walk: [1.0, 0.0],
        ..IDLE
    };
    let mut before = play.player.feet();
    for _ in 0..100 {
        let log = watch(&mut play, gas, 0.1);
        let from = play.player.feet();
        let way = from - std::mem::replace(&mut before, from);
        if way.length() < 60.0 || sounds(&log, JOLTS).is_empty() {
            continue;
        }
        let yaw = play.yaw(1);
        watch(&mut play, gas, seconds);
        let off = (play.player.feet() - from).cross(way.normalize()).z;
        return (off.abs(), (play.yaw(1) - yaw).abs());
    }
    panic!("no jolt at full speed");
}

#[test]
fn one_on_a_car_is_harmless_and_three_are_not() {
    for place in ["300 0 12", "200 300 12", "200 -300 12"] {
        let (off, turn) = goes_astray(&[place], 2.9);
        assert!((3.0..126.0).contains(&off) && turn < 10.0, "{off} {turn}");
    }
    // So far it is from the middle of the road to the edge of the cliffs.
    let (off, _) = goes_astray(&["200 -300 12", "240 -340 12", "160 -340 12"], 5.0);
    assert!(off > 235.0, "{off}");
}

/// It warns, reddens and explodes, and does not go for anybody any more.
#[test]
fn it_powers_down() {
    let named = [("targetname", "mine")];
    let mut play = start([-250.0, 0.0, 0.0], &[roller("0 0 12", &named)], |_| ());
    let id = rollers(&play)[0];
    play.wait(0.5);
    play.game.signal("mine", "InteractivePowerDown");
    let log = watch(&mut play, IDLE, 0.7);
    assert_eq!(sounds(&log, "NPC_RollerMine.Hurt").len(), 1);
    assert_eq!(rollers(&play), [id]);
    assert_eq!(play.seen(1)[0].told.color, Some([1.0, 0.0, 0.0]));
    play.wait(0.2);
    assert!(rollers(&play).is_empty());
}

/// Three hold on to a car and no more. They jolt it in turns, and it still goes where the player wants.
#[test]
fn three_hold_on_to_a_car() {
    let places = [
        "600 0 12",
        "600 100 12",
        "600 -100 12",
        "700 0 12",
        "700 100 12",
    ];
    let mut play = driving(&places.map(|own| roller(own, &[])));
    endure(&mut play, 4.0);
    let first = hanging(&mut play, IDLE, 5.1);
    assert_eq!(first.len(), 3);
    let from = play.player.feet();
    let log = endure(&mut play, 6.0);
    let far = play.player.feet().distance(from);
    assert!((10.0..300.0).contains(&far), "{far}");
    assert_eq!(sounds(&log, JOLTS).len(), 6);
    assert_eq!(blows(&log), [], "whoever sits there feels nothing");
    let from = play.player.feet();
    let gas = Controls {
        walk: [1.0, 0.0],
        ..IDLE
    };
    assert_eq!(hanging(&mut play, gas, 3.1), first);
    let far = play.player.feet().distance(from);
    assert!(far > 300.0, "{far}");
}

/// The gravity gun takes one off the car, and one that is thrown is stunned.
#[test]
fn the_gravity_gun_takes_it_and_throws_it() {
    let gun = "weapon_physcannon";
    let mut play = start([-200.0, 0.0, 0.0], &[roller("0 0 12", &[])], |_| ());
    play.game.kit.weapons.insert(gun.to_owned(), 0);
    play.game.kit.in_hands = Some(gun.to_owned());
    let id = rollers(&play)[0];
    let mut log = Vec::new();
    for step in 0..300 {
        let way = place(&play, id) - play.player.eyes();
        let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
        play.game.wants.attack2 = step > 100 && step < 105;
        play.game.wants.attack = step == 290;
        let yaw = way.y.atan2(way.x).to_degrees();
        log.extend(watch(&mut play, look(pitch as f32, yaw as f32, 0.0), 0.01));
    }
    assert_eq!(sounds(&log, "NPC_RollerMine.Held").len(), 1);
    let taken = sounds(&log, "NPC_RollerMine.Held")[0];
    assert!(blows(&log).iter().all(|blow| blow.0 < taken));
    assert_eq!(sounds(&log, "NPC_RollerMine.Tossed").len(), 1);
    let log = endure(&mut play, STUNNED - 0.2);
    assert_eq!(blows(&log), []);
    assert!(place(&play, id).distance(play.player.feet()) > 300.0);
}

/// It goes for antlions as well, and soldiers do not mind it.
#[test]
fn it_goes_for_antlions() {
    let things = [roller("0 0 12", &[]), thing("npc_antlion", "250 0 0", &[])];
    let mut play = start([-1900.0, 0.0, 0.0], &things, |_| ());
    let log = watch(&mut play, IDLE, 3.0);
    assert!(!sounds(&log, SHOCKS).is_empty());
    // Behind a wall it does not see the player, for whom it would set out.
    let things = [roller("0 0 12", &[]), thing(SOLDIER, "250 0 0", &[])];
    let wall = [[-1000.0, -1900.0, 0.0], [-990.0, 1900.0, 300.0]];
    let mut play = start_on(&[wall], [-1900.0, 0.0, 0.0], &things, |_| ());
    let from = place(&play, rollers(&play)[0]);
    let log = watch(&mut play, IDLE, 3.0);
    assert_eq!(sounds(&log, SHOCKS), []);
    assert!(place(&play, rollers(&play)[0]).distance(from) < 5.0);
}

/// A maker counts them, and a ship drops two.
#[test]
fn makers_and_ships_bring_them() {
    let maker = [
        ("NPCType", ROLLER),
        ("MaxNPCCount", "2"),
        ("MaxLiveChildren", "1"),
        ("SpawnFrequency", "0.5"),
        ("OnAllSpawnedDead", "log,Dead,,0,-1"),
    ];
    let mut play = start(
        [-1900.0, 0.0, 0.0],
        &[thing("npc_maker", "0 0 20", &maker)],
        |_| (),
    );
    for left in [1, 0] {
        play.wait(1.5);
        let [id] = rollers(&play)[..] else {
            panic!("{:?}", rollers(&play));
        };
        assert_eq!(play.count("log.dead()"), 0, "{left}");
        hit(&mut play, id, 10.0, harm::BLAST);
    }
    play.wait(1.5);
    assert_eq!(play.count("log.dead()"), 1);

    let ship = [("CrateType", "0"), ("targetname", "ship")];
    let things = [
        thing("npc_combinedropship", "0 0 500", &ship),
        thing(
            "logic_auto",
            "0 0 0",
            &[("OnMapSpawn", "ship,DropMines,2,0.5,-1")],
        ),
    ];
    let mut play = start([-1900.0, 0.0, 0.0], &things, |_| ());
    play.wait(0.4);
    assert!(rollers(&play).is_empty());
    play.wait(2.0);
    let all: Vec<_> = rollers(&play)
        .into_iter()
        .map(|id| place(&play, id))
        .collect();
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|place| place.z < 25.0), "{all:?}");
}
