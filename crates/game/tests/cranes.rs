//! The cranes of the coast and their magnets: `docs/behaviour/vehicles.md`, 15.10.

mod common;

use std::rc::Rc;

use glam::{DAffine3, DVec3, dvec3};
use headwater_formats::bsp::{Entity, Map};
use headwater_game::{Event, PLAYER};
use headwater_movement::Controls;
use headwater_test_game::map_of_boxes;
use headwater_world::matter::Matter;
use headwater_world::models::Models;
use headwater_world::solid::{EntityShape, Solids};
use headwater_world::vehicles::{BOOM, CRANE, JEEP, MAGNET, Vehicle};
use headwater_world::{placement, ropes};

use common::{Boxes, IDLE, Play, assert_close, assert_near, text};

const CRANE_: usize = 1;
const MAGNET_: usize = 2;
const LOAD: usize = 3;
/// The crane stands 400 above the floor. The end of its boom is 703 before the axis at first, and the top of the
/// magnet 350 below that.
const HANGS: [f64; 3] = [0.0, 703.0, 1163.0];

/// A crane whose boom points along y, its magnet, and one thing on the floor: what that is, and where.
fn play(load: &[(&str, &str)], magnet: &[(&str, &str)], others: &[&[(&str, &str)]]) -> Play {
    play_in(Vec::new(), load, magnet, others)
}

/// The same with walls.
fn play_in(
    walls: Boxes,
    load: &[(&str, &str)],
    magnet: &[(&str, &str)],
    others: &[&[(&str, &str)]],
) -> Play {
    let crane = [
        ("classname", CRANE),
        ("targetname", "crane"),
        ("origin", "0 0 400"),
        ("magnetname", "magnet"),
        ("model", "models/crane.mdl"),
        ("PlayerOn", "sat,Trigger,,0,-1"),
        ("PlayerOff", "stood,Trigger,,0,-1"),
    ];
    let own = [
        ("classname", MAGNET),
        ("targetname", "magnet"),
        ("origin", "0 703 1163"),
        ("model", "models/magnet.mdl"),
        ("OnAttach", "attached,Trigger,,0,-1"),
    ];
    let magnet = [magnet, &own[..]].concat();
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "crane,ForcePlayerIn,,0.5,1"),
    ];
    let mut entities: Vec<&[(&str, &str)]> = vec![&crane, &magnet, load];
    entities.extend(others);
    if others.is_empty() {
        entities.push(&auto);
    }
    let floor = [[-4000.0, -4000.0, -64.0], [4000.0, 4000.0, 0.0]];
    // What gets out of the map is gone.
    let sky = [[-4000.0, -4000.0, 3000.0], [4000.0, 4000.0, 3064.0]];
    let walls = [vec![floor, sky], walls].concat();
    let map = map_of_boxes(&[walls], &text(&entities)).encode();
    let map = Map::read(&map).unwrap();
    let mut solids = Solids::new(&map, &Models::default());
    let shapes = [
        (CRANE_, [[-40.0, -40.0, 60.0], [40.0, 180.0, 190.0]], 0.0),
        (MAGNET_, [[-56.0, -59.0, -78.0], [56.0, 59.0, 79.0]], 1000.0),
        (LOAD, [[-30.0, -60.0, 0.0], [30.0, 60.0, 40.0]], 500.0),
    ];
    for (entity, [min, max], mass) in shapes {
        let corner = |n: usize| {
            let pick = |axis: usize| [min, max][n >> axis & 1][axis];
            dvec3(pick(0), pick(1), pick(2))
        };
        solids.entities.push(EntityShape {
            entity,
            pieces: vec![(0..8).map(corner).collect()],
            place: placement::exact(&map.entities[entity]),
            is_solid: true,
            stands: false,
        });
        if mass > 0.0 {
            let matter = Matter {
                mass,
                inertia: 1.0,
                damping: 0.2,
                spin_damping: 0.2,
                friction: 0.8,
                elasticity: 0.1,
                density: 2700.0,
            };
            solids.matter.insert(entity, matter);
        }
    }
    solids.vehicles.insert(CRANE_, Rc::new(Vehicle::crane()));
    if map.entities[LOAD].class() == JEEP.as_bytes() {
        solids.vehicles.insert(LOAD, Rc::new(Vehicle::buggy()));
    }
    let is_model = |own: &str| map.entities[LOAD].get("model") == Some(own.as_bytes());
    if is_model(METAL) || is_model(HEAVY) {
        solids.magnetic.insert(LOAD);
    }
    if is_model(HEAVY) {
        solids.matter.get_mut(&LOAD).unwrap().mass = 1300.0;
    }
    let is_weight = |own: &Entity| own.get("targetname") == Some(b"weight");
    if let Some(entity) = map.entities.iter().position(is_weight) {
        let mut own = solids.entities[solids.entities.len() - 1].clone();
        own.entity = entity;
        own.place = placement::exact(&map.entities[entity]);
        solids.entities.push(own);
        solids.matter.insert(entity, solids.matter[&LOAD]);
    }
    Play::of_solids(map, solids, [-300.0, 0.0, 0.0])
}

fn barrel<'a>(model: &'a str, origin: &'a str) -> [(&'a str, &'a str); 4] {
    [
        ("classname", "prop_physics"),
        ("targetname", "load"),
        ("model", model),
        ("origin", origin),
    ]
}

const METAL: &str = "models/metal.mdl";
/// As the car with its weight.
const HEAVY: &str = "models/heavy.mdl";

fn place(play: &Play, entity: usize) -> DAffine3 {
    let Some(own) = play.seen(entity).pop() else {
        panic!("{entity} is gone: {:?}", play.notes_with(""));
    };
    DAffine3::from_rotation_translation(own.turn, own.origin)
}

fn origin(play: &Play, entity: usize) -> DVec3 {
    place(play, entity).translation
}

fn boom(play: &Play) -> f64 {
    let crane = play.seen(CRANE_).remove(0);
    let dial = crane.dials.iter().find(|(name, _)| *name == BOOM);
    dial.unwrap().1
}

/// Presses keys: ahead and to the right.
fn drive(play: &mut Play, gas: f32, right: f32, seconds: f64) {
    let controls = Controls {
        walk: [gas, -right],
        ..IDLE
    };
    play.run(controls, seconds);
}

/// Holds the first key for a tenth of a second.
fn click(play: &mut Play) {
    for _ in 0..10 {
        play.game.wants.attack = true;
        play.step(IDLE, false);
    }
}

fn plays(play: &Play, name: &str) -> usize {
    let is_it = |(_, event): &&(_, Event)| *event == Event::Plays(name.to_owned());
    play.game.events().iter().filter(is_it).count()
}

/// Nobody drives it: the magnet hangs still where the map has it, and the cable goes there from the boom.
#[test]
fn a_magnet_hangs_on_its_crane() {
    let mut play = play(
        &barrel(METAL, "2000 0 0"),
        &[],
        &[&[("classname", "info_target")]],
    );
    play.wait(3.0);
    assert_close(origin(&play, MAGNET_), HANGS, 1.0);
    assert_near(boom(&play), 0.0, 0.01);
    let ends = ropes::cables(CRANE_).map(|name| {
        let id = play.game.find(&name).first().copied();
        id.map(|id| play.game.whereabouts(id).unwrap().bounds[0])
    });
    // The text of this map has not gone through what adds them.
    assert_eq!(ends, [None, None]);
    assert!(play.game.winches().next().is_none());
}

/// A signal puts the player into it, and the keys turn it by 25 degrees in a second and bring the boom out
/// within five.
#[test]
fn the_player_turns_it_and_moves_its_boom() {
    let mut play = play(&barrel(METAL, "2000 0 0"), &[], &[]);
    let mut hints = 0;
    let mut starts = 0;
    for _ in 0..450 {
        play.step(IDLE, false);
        let is_hint = |(id, event): &&(_, Event)| {
            *id == PLAYER && *event == Event::Hinted("Valve_Hint_CraneKeys".to_owned())
        };
        hints += play.game.events().iter().filter(is_hint).count();
        starts += plays(&play, "Crane_engine_start");
    }
    assert_eq!((hints, starts), (1, 1));
    assert_eq!(play.count("sat.trigger()"), 1);
    assert!(play.game.ridden().is_some());
    assert_close(play.player.eyes(), [84.0, 147.0, 526.0], 1.0);

    drive(&mut play, 0.0, 1.0, 4.0);
    // It takes half a second to start.
    let turned = -play.yaw(CRANE_);
    assert_near(turned, 25.0 * 3.75, 1.0);
    let winch = play.game.winches().next().unwrap().1;
    assert!(winch.is_turned && winch.turns && !winch.moves_boom);
    play.wait(1.0);
    assert_near(-play.yaw(CRANE_), 25.0 * 4.0, 1.0);
    assert!(!play.game.winches().next().unwrap().1.turns);
    // The player looks with it.
    let seat = place(&play, CRANE_).transform_point3(dvec3(84.0, 147.0, 126.0));
    assert_close(play.player.eyes(), seat.to_array(), 1.0);

    drive(&mut play, 1.0, 0.0, 2.75);
    assert_near(boom(&play), 1.0, 0.02);
    drive(&mut play, 1.0, 0.0, 4.0);
    assert_near(boom(&play), 2.0, 1e-9);
    play.wait(10.0);
    let far = origin(&play, MAGNET_);
    assert_near(far.truncate().length(), 1306.0, 10.0);
    assert_near(far.z, 879.0 - 350.0 - 79.0, 5.0);

    // Out again with the use key.
    play.step(IDLE, true);
    play.wait(4.0);
    assert!(play.game.ridden().is_none());
    assert_eq!(play.count("stood.trigger()"), 1);
    assert!(play.game.winches().next().is_none());
}

/// The first key lets the magnet down. What is made of metal sticks to it where it is touched, comes up with
/// it, and falls when the key is pressed again.
#[test]
fn a_magnet_takes_metal_and_lets_go() {
    let mut play = play(&barrel(METAL, "0 690 0"), &[], &[]);
    play.wait(4.5);
    click(&mut play);
    play.wait(1.0);
    let falls = HANGS[2] - origin(&play, MAGNET_).z;
    assert!((150.0..=300.0).contains(&falls), "{falls}");
    play.wait(7.0);
    assert_eq!(play.count("attached.trigger()"), 1);
    let magnet = origin(&play, MAGNET_);
    assert_near(magnet.z, HANGS[2], 5.0);
    let load = place(&play, LOAD);
    assert_near(magnet.z - load.translation.z, 78.0 + 40.0, 4.0);
    // Not in its middle.
    let aside = place(&play, MAGNET_)
        .inverse()
        .transform_point3(load.translation);
    assert_near(aside.truncate().length(), 13.0, 5.0);

    // It goes along.
    drive(&mut play, 0.0, -1.0, 3.0);
    // The swing is small, and over soon.
    let swings = origin(&play, LOAD);
    assert!(swings.z < 1300.0, "{swings}");
    play.wait(8.0);
    let load = origin(&play, LOAD);
    let way = load.y.atan2(load.x).to_degrees();
    assert_near(way, 90.0 + 75.0, 3.0);
    assert!(load.z > 900.0, "{load}");

    click(&mut play);
    play.wait(3.0);
    assert!(origin(&play, LOAD).z < 5.0);
    assert_near(origin(&play, MAGNET_).z, HANGS[2], 5.0);
}

/// Whoever is not made of metal stays there, and the magnet comes up empty. So it does from the floor. And with
/// the bit 16 it takes only cars.
#[test]
fn other_things_do_not_stick() {
    let only_cars = [("spawnflags", "16")];
    let cases: [(&str, &str, &[_]); 3] = [
        ("models/wood.mdl", "0 703 0", &[]),
        (METAL, "2000 0 0", &[]),
        (METAL, "0 703 0", &only_cars),
    ];
    for (model, at, magnet) in cases {
        let mut play = play(&barrel(model, at), magnet, &[]);
        play.wait(4.5);
        click(&mut play);
        let mut lowest = f64::INFINITY;
        for _ in 0..500 {
            play.step(IDLE, false);
            lowest = lowest.min(origin(&play, MAGNET_).z);
        }
        assert!(lowest < 200.0, "{model} {at}: {lowest}");
        play.wait(4.5);
        assert_eq!(play.count("attached.trigger()"), 0);
        assert_near(origin(&play, MAGNET_).z, HANGS[2], 5.0);
        assert!(origin(&play, LOAD).z < 5.0);
    }
}

/// The driver of `d2_coast_01` fetches the car and brings it to its goal.
fn driven(walls: Boxes) -> Play {
    let car = [
        ("classname", JEEP),
        ("targetname", "jeep"),
        ("model", "models/buggy.mdl"),
        ("origin", "0 750 5"),
    ];
    let driver = [
        ("classname", "npc_cranedriver"),
        ("targetname", "driver"),
        ("vehicle", "crane"),
        ("releasepause", "2.5"),
        ("OnPickedUpObject", "driver,ForceDrop,goal,0,1"),
        ("OnPickedUpObject", "picked,Trigger,,0,-1"),
        ("OnPausingBeforeDrop", "pausing,Trigger,,0,-1"),
        ("OnDroppedObject", "dropped,Trigger,,0,-1"),
        ("OnDroppedObject", "flip,TurnOn,,0,1"),
        ("OnDroppedObject", "flip,Kill,,2,1"),
    ];
    let goal = [
        ("classname", "info_target"),
        ("targetname", "goal"),
        ("origin", "-950 -300 37"),
    ];
    let flip = [
        ("classname", "phys_keepupright"),
        ("targetname", "flip"),
        ("attach1", "jeep"),
        ("angles", "180 0 0"),
        ("angularlimit", "150"),
        ("spawnflags", "1"),
    ];
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "driver,ForcePickup,jeep,1,1"),
    ];
    // The map ties a weight to the car that nobody sees, and the magnet meets that first.
    let weight = [
        ("classname", "prop_physics"),
        ("targetname", "weight"),
        ("model", "models/wood.mdl"),
        ("origin", "0 750 60"),
        ("notsolid", "1"),
    ];
    let tie = [
        ("classname", "phys_constraint"),
        ("attach1", "weight"),
        ("attach2", "jeep"),
        ("origin", "0 750 60"),
    ];
    let only_cars = [("spawnflags", "16")];
    let others: [&[_]; 6] = [&driver, &goal, &flip, &auto, &weight, &tie];
    play_in(walls, &car, &only_cars, &others)
}

/// `d2_coast_01`: the driver fetches the car with the player in it, brings it to its goal, waits there with it
/// for 2.5 seconds, and lets it fall. It turns over on its way down.
#[test]
fn a_driver_does_what_signals_ask() {
    let mut play = driven(Vec::new());
    let mut seen = Vec::new();
    for _ in 0..6000 {
        play.step(IDLE, false);
        if play.count("dropped.trigger()") > 0 {
            break;
        }
        seen.push(origin(&play, LOAD));
    }
    let [picked, pausing, dropped] =
        ["picked", "pausing", "dropped"].map(|name| play.heard(&format!("{name}.trigger()"))[0]);
    assert!(picked < pausing, "{picked} {pausing}");
    assert_near(dropped - pausing, 2.5, 0.03);
    assert!(pausing < 40.0, "{pausing}");
    let last = *seen.last().unwrap();
    assert_close(last.with_z(0.0), [-950.0, -300.0, 0.0], 100.0);
    assert_near(last.z + 36.0, 37.0 + 313.0, 60.0);
    play.wait(5.0);
    let roof = place(&play, LOAD).transform_vector3(DVec3::Z).z;
    assert!(roof < -0.5, "{roof}");
    assert_eq!(play.notes_with("does nothing yet").len(), 0);
}

/// A turn of four seconds makes the magnet swing, but hardly up, and not for long: with a load, too. It goes past 90
/// degrees both ways.
#[test]
fn a_magnet_does_not_swing_for_long() {
    for (way, takes) in [(1.0, false), (-1.0, false), (1.0, true), (-1.0, true)] {
        let mut play = play(&barrel(METAL, "0 703 0"), &[], &[]);
        play.wait(4.5);
        if takes {
            click(&mut play);
            play.wait(12.0);
            assert_eq!(play.count("attached.trigger()"), 1);
        }
        let rest = origin(&play, MAGNET_).z;
        assert_near(rest, HANGS[2], 2.0);
        let mut highest = rest;
        for step in 0..700 {
            drive(&mut play, 0.0, if step < 400 { way } else { 0.0 }, 0.01);
            highest = highest.max(origin(&play, MAGNET_).z);
        }
        let tip = place(&play, CRANE_).transform_point3(dvec3(0.0, 703.0, 763.0));
        let aside = origin(&play, MAGNET_).distance(tip);
        let up = highest - rest;
        assert!(
            up < 25.0 && aside < 30.0,
            "{way} {takes}: {up:.1} up, {aside:.1} aside"
        );
    }
}

/// The player sits locked up in the car. So the driver lets go of it whatever comes: if it cannot get down to
/// the goal, and if something lies on it that the magnet meets first.
#[test]
fn a_driver_does_not_wait_for_ever() {
    let below_the_goal = [[-1600.0, -900.0, 480.0], [-500.0, 300.0, 500.0]];
    let on_the_car = [[-100.0, 650.0, 160.0], [100.0, 850.0, 180.0]];
    for (wall, latest) in [(below_the_goal, 60.0), (on_the_car, 90.0)] {
        let mut play = driven(vec![wall]);
        play.wait(latest);
        assert_eq!(play.count("dropped.trigger()"), 1, "{wall:?}");
    }
}

/// A crane that is turned to and fro makes its load turn over. That is over soon.
#[test]
fn a_load_that_turns_over_calms() {
    let mut play = play(&barrel(HEAVY, "0 660 0"), &[], &[]);
    play.wait(4.5);
    click(&mut play);
    play.wait(12.0);
    assert_eq!(play.count("attached.trigger()"), 1);
    drive(&mut play, 1.0, 0.0, 6.0);
    for way in [1.0, -1.0].repeat(5) {
        drive(&mut play, 0.0, way, 1.5);
    }
    play.wait(8.0);
    let was = origin(&play, LOAD);
    play.wait(0.1);
    let speed = origin(&play, LOAD).distance(was) / 0.1;
    assert!(speed < 20.0, "{speed}");
}
