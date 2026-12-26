//! The buggy of the coast: `docs/behaviour/vehicles.md`, section 15, and its checks in 15.11.

mod common;
#[path = "common/fights.rs"]
mod fights;
#[path = "common/water.rs"]
mod water;

use std::rc::Rc;

use glam::{DAffine3, DVec3, dvec3};
use headwater_formats::bsp::Map;
use headwater_game::{Event, Placed};
use headwater_movement::{Controls, PLACEHOLDERS};
use headwater_test_game::map_of_boxes;
use headwater_world::items::add_patterns;
use headwater_world::matter::Matter;
use headwater_world::models::Models;
use headwater_world::placement;
use headwater_world::solid::{EntityShape, Solids};
use headwater_world::vehicles::{JEEP, Vehicle};

use common::{Boxes, IDLE, Play, assert_close, assert_near, look, text};

const BUGGY: usize = 1;
const MATTER: Matter = Matter {
    mass: 1000.0,
    inertia: 1.0,
    damping: 0.0,
    spin_damping: 0.0,
    friction: 0.8,
    elasticity: 0.25,
    density: 2700.0,
};

fn play(keys: &[(&str, &str)], walls: Boxes, slopes: Vec<Vec<DVec3>>) -> Play {
    play_in(None, keys, walls, slopes)
}

/// If there is a height, everything is under water up to it. Only for a map without walls.
fn play_in(
    surface: Option<f32>,
    keys: &[(&str, &str)],
    walls: Boxes,
    slopes: Vec<Vec<DVec3>>,
) -> Play {
    let model = ("model", "models/buggy.mdl");
    // The first one of the same key counts.
    let own = [
        &[("classname", JEEP), ("targetname", "jeep")],
        keys,
        &[model],
    ]
    .concat();
    let floor = [[-9000.0, -9000.0, -64.0], [9000.0, 9000.0, 0.0]];
    let walls = [vec![floor], walls].concat();
    let map = map_of_boxes(&[walls], &text(&[&own])).encode();
    let mut map = Map::read(&map).unwrap();
    if let Some(surface) = surface {
        water::flood(&mut map, surface);
    }
    let mut solids = Solids::new(&map, &Models::default());
    solids.pieces.extend(slopes);
    let corner = |n: usize| {
        let pick = |axis: usize, ends: [f64; 2]| ends[n >> axis & 1];
        dvec3(
            pick(0, [-30.0, 30.0]),
            pick(1, [-100.0, 62.0]),
            pick(2, [16.0, 56.0]),
        )
    };
    solids.entities.push(EntityShape {
        entity: BUGGY,
        pieces: vec![(0..8).map(corner).collect()],
        place: placement::exact(&map.entities[BUGGY]),
        is_solid: true,
        stands: false,
    });
    solids.matter.insert(BUGGY, MATTER);
    let is_buggy = map.entities[BUGGY].get("model") == Some(b"models/buggy.mdl");
    if is_buggy {
        solids.vehicles.insert(BUGGY, Rc::new(Vehicle::buggy()));
    }
    Play::of_solids(map, solids, [-300.0, 0.0, 0.0])
}

fn buggy(play: &Play) -> Placed<'_> {
    play.seen(BUGGY).remove(0)
}

fn place(play: &Play) -> DAffine3 {
    let own = buggy(play);
    DAffine3::from_rotation_translation(own.turn, own.origin)
}

fn dial(play: &Play, name: &str) -> f64 {
    let own = buggy(play).dials.into_iter().find(|(own, _)| *own == name);
    own.unwrap().1
}

/// How far each wheel is pressed in, in units: front left, front right, rear left, rear right.
fn pressed(play: &Play) -> [f64; 4] {
    let names = ["fl", "fr", "rl", "rr"].map(|name| format!("vehicle_wheel_{name}_height"));
    let travels = Vehicle::buggy().wheels.unwrap().travels;
    [0, 1, 2, 3].map(|n| (1.0 - dial(play, &names[n])) * travels[n])
}

/// From the left, with the use key.
fn use_it(play: &mut Play) {
    let there = place(play).transform_point3(dvec3(-75.0, -37.0, 5.0));
    let world = &play.game.world;
    play.player.teleport(there, DVec3::ZERO, world);
    let way = place(play).transform_point3(dvec3(0.0, -37.0, 35.0)) - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    let yaw = way.y.atan2(way.x).to_degrees();
    play.press(pitch as f32, yaw as f32);
}

fn get_in(play: &mut Play) {
    use_it(play);
    play.wait(2.0);
    assert!(play.player.is_seated() && play.game.ridden().is_some());
}

fn drive(gas: f32, right: f32) -> Controls {
    Controls {
        walk: [gas, -right],
        ..IDLE
    }
}

fn speed(play: &Play) -> f64 {
    play.player.velocity().length()
}

/// How far its roof is from upright, in degrees.
fn leans(play: &Play) -> f64 {
    (buggy(play).turn * DVec3::Z)
        .z
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
}

/// A slope of 20 degrees that goes up along y.
fn slope() -> Vec<DVec3> {
    let rise = 2000.0 * 20.0_f64.to_radians().tan();
    let ends = [(0.0, 0.0), (2000.0, 0.0), (2000.0, rise)];
    let corners = [-800.0, 800.0]
        .into_iter()
        .flat_map(|x| ends.map(|(y, z)| dvec3(x, y, z)));
    corners.collect()
}

/// "Стоит на ровном": its weight presses the wheels in by 5.6, and nothing moves it, on a slope neither.
#[test]
fn it_stands_still() {
    let mut play = play(&[("origin", "0 0 10")], Vec::new(), Vec::new());
    play.wait(3.0);
    let pressed = pressed(&play);
    assert_near(pressed.iter().sum::<f64>() / 4.0, 5.6, 0.5);
    // Its weight is a bit farther back.
    assert!(pressed[2] > pressed[0] && pressed[0] > 4.0, "{pressed:?}");
    assert_near(pressed[0], pressed[1], 0.1);
    let from = place(&play).translation;
    play.wait(10.0);
    assert!(place(&play).translation.distance(from) < 1.0);
    assert_eq!(play.game.loose_things(), [1, 0]);

    let mut play = self::play(
        &[("origin", "0 1000 380"), ("angles", "-20 90 0")],
        Vec::new(),
        vec![slope()],
    );
    play.wait(3.0);
    let from = place(&play).translation;
    assert!(from.z > 300.0, "{from}");
    play.wait(10.0);
    let way = place(&play).translation.distance(from);
    assert!(way < 1.0, "{way}");
}

/// 616 within 2.7 seconds, not faster, and 880 with the boost, which lasts for three seconds and needs a rest.
#[test]
fn it_gets_to_its_top_speed_and_beyond() {
    let mut play = play(&[("origin", "0 -8000 5")], Vec::new(), Vec::new());
    play.wait(1.0);
    get_in(&mut play);
    let mut steps = 0;
    while speed(&play) < 610.0 {
        play.step(drive(1.0, 0.0), false);
        steps += 1;
        assert!(steps < 400, "{}", speed(&play));
    }
    assert_near(f64::from(steps) / 100.0, 2.7, 0.3);
    play.run(drive(1.0, 0.0), 1.0);
    assert_near(speed(&play), 616.0, 8.0);
    let boosted = Controls {
        is_fast: true,
        ..drive(1.0, 0.0)
    };
    play.run(boosted, 2.0);
    assert_near(speed(&play), 880.0, 12.0);
    assert_near(dial(&play, "vehicle_guage"), 1.0, 0.02);
    // The boost is over, and the key does nothing for three seconds.
    play.run(boosted, 2.5);
    assert!(speed(&play) < 840.0, "{}", speed(&play));
    play.run(boosted, 2.0);
    assert!(speed(&play) > 840.0, "{}", speed(&play));
}

/// Backwards it is slower. Whoever wants back while it rolls ahead brakes first.
#[test]
fn it_goes_back_and_brakes() {
    let mut play = play(&[("origin", "0 0 5")], Vec::new(), Vec::new());
    play.wait(1.0);
    get_in(&mut play);
    play.run(drive(-1.0, 0.0), 3.0);
    let velocity = play.player.velocity();
    assert_near(velocity.y, -246.0, 6.0);
    play.run(drive(1.0, 0.0), 4.0);
    let fast = speed(&play);
    assert!(fast > 550.0);
    // The friction of braked wheels is 0.7: 490 units a second in a second.
    play.run(drive(-1.0, 0.0), 0.5);
    assert_near(fast - speed(&play), 245.0, 25.0);
    play.run(drive(-1.0, 0.0), 0.6);
    // Nothing pressed: it rolls on, and loses 60 in a second.
    play.run(drive(1.0, 0.0), 1.0);
    let before = speed(&play);
    play.run(IDLE, 1.0);
    assert_near(before - speed(&play), 60.0, 12.0);
}

/// Slowly it turns within a small circle. At its top speed the tail breaks out, and it does not turn over.
#[test]
fn it_steers_and_slides() {
    let mut play = play(&[("origin", "0 0 5")], Vec::new(), Vec::new());
    play.wait(1.0);
    get_in(&mut play);
    // A little gas now and then keeps it at about 150.
    let mut turned = 0.0;
    let nose = |play: &Play| buggy(play).turn * DVec3::Y;
    let mut way = 0.0;
    for _ in 0..300 {
        let gas = f32::from(speed(&play) < 150.0);
        let before = nose(&play);
        play.step(drive(gas, 1.0), false);
        let now = nose(&play);
        turned += before.truncate().angle_to(now.truncate());
        way += speed(&play) * 0.01;
    }
    // To the right.
    assert!(turned < -1.0, "{turned}");
    let radius = way / -turned;
    assert!((90.0..220.0).contains(&radius), "{radius}");
    assert_near(dial(&play, "vehicle_steer"), 1.0, 0.01);
    assert!(leans(&play) < 10.0);

    // 415 would be the circle of its wheels at its top speed, but the ground does not hold that. The hand brake
    // swings the tail out.
    let fast = |brakes: bool| {
        let mut play = self::play(&[("origin", "0 -8000 5")], Vec::new(), Vec::new());
        play.wait(1.0);
        get_in(&mut play);
        play.run(drive(1.0, 0.0), 4.0);
        let turns = Controls {
            jump: brakes,
            ..drive(if brakes { 0.0 } else { 1.0 }, 1.0)
        };
        play.run(turns, 0.5);
        let (mut most, mut slides, mut way, mut turned) = (0.0_f64, 0.0_f64, 0.0, 0.0);
        for _ in 0..100 {
            let before = play.player.velocity().truncate();
            play.step(turns, false);
            let now = play.player.velocity();
            turned += before.angle_to(now.truncate()).abs();
            way += now.length() * 0.01;
            most = most.max(leans(&play));
            let along = now.normalize_or_zero();
            slides = slides.max(along.dot(buggy(&play).turn * DVec3::X).abs());
        }
        assert!(most < 35.0, "{most}");
        (way / turned, slides)
    };
    let (radius, slides) = fast(false);
    // 616 by 616 through 1.07 of its weight would be 506.
    assert!(radius > 480.0 && radius < 700.0, "{radius}");
    assert!(slides < 0.3, "{slides}");
    let (_, slides) = fast(true);
    assert!(slides > 0.4, "{slides}");
}

/// It climbs what the coast has, and what is much steeper.
#[test]
fn it_climbs_a_slope() {
    let mut play = play(&[("origin", "0 -600 5")], Vec::new(), vec![slope()]);
    play.wait(1.0);
    get_in(&mut play);
    play.run(drive(1.0, 0.0), 4.0);
    let there = place(&play).translation;
    assert!(there.y > 700.0 && there.z > 200.0, "{there}");
    assert!(speed(&play) > 250.0, "{}", speed(&play));
}

/// Out of the air it lands on its wheels, and its springs hold it.
#[test]
fn it_lands_on_its_wheels() {
    let mut play = play(&[("origin", "0 0 400")], Vec::new(), Vec::new());
    play.wait(6.0);
    let there = place(&play);
    assert!(leans(&play) < 3.0, "{}", leans(&play));
    assert_near(there.translation.z, 2.0, 4.0);
    assert_eq!(play.game.loose_things(), [1, 0]);
}

/// The player gets in and out on its left side. The engine is heard, and it stands while nobody is in it.
#[test]
fn one_gets_in_and_out() {
    let mut play = play(&[("origin", "0 0 5")], Vec::new(), Vec::new());
    play.wait(2.0);
    use_it(&mut play);
    let mut heard = Vec::new();
    for _ in 0..200 {
        play.step(IDLE, false);
        let own = play
            .game
            .events()
            .iter()
            .filter_map(|(_, event)| match event {
                Event::Plays(name) => Some(name.clone()),
                _ => None,
            });
        heard.extend(own);
    }
    // Its engine is one of the sounds that go on.
    assert_eq!(heard, [""; 0]);
    assert_eq!(play.game.motors().count(), 1);
    let eyes = place(&play).transform_point3(dvec3(-9.0, -42.0, 55.0));
    assert_close(play.player.eyes(), eyes.into(), 0.5);
    play.step(IDLE, true);
    let mut eyes = play.player.eyes();
    while play.player.is_seated() {
        eyes = play.player.eyes();
        play.step(IDLE, false);
    }
    // The points in its file are lower than the eyes of somebody who stands there: they rise smoothly.
    assert!(!play.player.is_crouched());
    let mut rises = 0f64;
    for _ in 0..20 {
        let now = play.player.eyes();
        rises = rises.max(now.z - eyes.z);
        eyes = now;
        play.step(IDLE, false);
    }
    assert!((0.5..3.0).contains(&rises), "{rises}");
    let standing = play.player.feet().z + PLACEHOLDERS.standing_eyes;
    assert_near(play.player.eyes().z, standing, 0.01);
    play.wait(1.0);
    assert_eq!(play.game.motors().count(), 0);
    let own = place(&play).inverse().transform_point3(play.player.feet());
    assert!(own.x < -50.0, "{own}");
}

/// Whoever lies on the back with it cannot be driven.
#[test]
fn nobody_gets_into_one_that_lies_on_its_back() {
    let keys = [("origin", "0 0 90"), ("angles", "0 0 180")];
    let mut play = play(&keys, Vec::new(), Vec::new());
    play.wait(4.0);
    assert!(leans(&play) > 120.0, "{}", leans(&play));
    use_it(&mut play);
    play.wait(1.0);
    assert!(play.game.ridden().is_none());
    // It does not get up by itself, as a boat does.
    play.wait(5.0);
    assert!(leans(&play) > 120.0);
}

/// One that has fallen on its back lies there, and the player stands beside it with the gravity gun.
fn lying(origin: &str, walls: Boxes, x: f64) -> Play {
    let keys = [("origin", origin), ("angles", "0 0 180")];
    let mut play = play(&keys, walls, Vec::new());
    play.game.arms = fights::arsenal(play.game.map());
    play.wait(5.0);
    assert!(leans(&play) > 120.0, "{}", leans(&play));
    play.player
        .teleport(dvec3(x, 0.0, 0.0), DVec3::ZERO, &play.game.world);
    let gun = "weapon_physcannon";
    play.game.kit.weapons.insert(gun.to_owned(), 0);
    play.game.kit.in_hands = Some(gun.to_owned());
    play.wait(1.0);
    play
}

/// A step with the eyes on its middle.
fn faces(play: &Play) -> Controls {
    let way = place(play).transform_point3(dvec3(0.0, -19.0, 36.0)) - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    look(pitch as f32, way.y.atan2(way.x).to_degrees() as f32, 0.0)
}

/// A shot of the gravity gun, and what happens within the two seconds after it: how often it is heard to roll
/// over, how high its origin gets, and where its roof points in the middle of the turn.
fn shoots(play: &mut Play) -> (usize, f64, DVec3) {
    let (mut rolls, mut highest, mut roof) = (0, f64::MIN, DVec3::ZERO);
    for step in 0..200 {
        play.game.wants.attack = step == 0;
        let sees = faces(play);
        play.step(sees, false);
        let is_roll = |(_, event): &&(_, Event)| *event == Event::Plays("ATV_rollover".to_owned());
        rolls += play.game.events().iter().filter(is_roll).count();
        highest = highest.max(buggy(play).origin.z);
        if step == 40 {
            roof = buggy(play).turn * DVec3::Z;
        }
    }
    (rolls, highest, roof)
}

/// "Брошенная с 300 вверх колёсами лежит; гравипушка ставит её на колёса не позже третьего раза" (15.7).
#[test]
fn the_gravity_gun_puts_it_back_on_its_wheels() {
    for x in [-150.0, 150.0] {
        let mut play = lying("0 0 300", Vec::new(), x);
        let mut shots = 0;
        while leans(&play) > 20.0 {
            shots += 1;
            assert!(shots <= 3, "{}", leans(&play));
            let (rolls, _, roof) = shoots(&mut play);
            assert_eq!(rolls, 1);
            // The side that was hit goes up: it does not roll over whoever shoots.
            assert!(roof.x * x > 0.0, "{roof}");
        }
        get_in(&mut play);
        play.run(drive(1.0, 0.0), 2.0);
        assert!(speed(&play) > 200.0);
    }
}

/// Where it cannot stand it only jumps, and can be tried again.
#[test]
fn under_a_low_ceiling_it_stays_on_its_back() {
    let ceiling = [[-400.0, -400.0, 90.0], [400.0, 400.0, 120.0]];
    let mut play = lying("0 0 80", vec![ceiling], -150.0);
    for _ in 0..2 {
        let lay = buggy(&play).origin.z;
        let (rolls, highest, _) = shoots(&mut play);
        assert_eq!(rolls, 1);
        assert!(highest > lay + 10.0 && leans(&play) > 120.0);
    }
}

/// Without the gun the use key does the same, but only if it is held for a second and a half.
#[test]
fn the_use_key_puts_it_back_on_its_wheels() {
    let mut play = lying("0 0 300", Vec::new(), -80.0);
    play.game.kit.in_hands = None;
    let mut holds = |seconds: f64| {
        for _ in 0..(seconds * 100.0) as usize {
            let sees = faces(&play);
            play.step(sees, true);
        }
        play.wait(2.0);
        leans(&play)
    };
    assert!(holds(1.4) > 120.0);
    assert!(holds(1.4) > 120.0);
    assert!(holds(1.7) < 20.0);
}

/// It falls off a high road and stays on its side against the wall, with wheels that touch it. The engine
/// dies, and the driver gets out and puts it back on its wheels without any gun (15.7).
#[test]
fn a_driver_who_falls_on_the_side_is_not_stuck() {
    let road = [[0.0, -500.0, 0.0], [600.0, 3000.0, 400.0]];
    let mut play = play(&[("origin", "200 0 410")], vec![road], Vec::new());
    play.wait(1.0);
    get_in(&mut play);
    play.run(drive(0.5, -0.3), 8.0);
    assert!(leans(&play) > 60.0, "{}", leans(&play));
    assert!(speed(&play) < 1.0);
    assert_eq!(play.game.motors().count(), 0);
    play.press(0.0, 90.0);
    play.wait(2.0);
    assert!(play.game.ridden().is_none());
    for _ in 0..170 {
        let sees = faces(&play);
        play.step(sees, true);
    }
    play.wait(2.0);
    assert!(leans(&play) < 20.0, "{}", leans(&play));
    get_in(&mut play);
    assert_eq!(play.game.motors().count(), 1);
}

/// Drives for so long with gas, boosted or not: how often it hops, and how often the player is told about the boost.
fn strains(play: &mut Play, gas: f32, is_fast: bool, seconds: f64) -> [usize; 2] {
    let (mut hops, mut hints, mut before) = (0, 0, 0.0);
    for _ in 0..(seconds * 100.0) as usize {
        let controls = Controls {
            is_fast,
            ..drive(gas, 0.0)
        };
        play.step(controls, false);
        let rises = play.player.velocity().z;
        hops += usize::from(rises > 100.0 && rises - before > 100.0);
        before = rises;
        let is_hint =
            |(_, event): &&(_, Event)| *event == Event::Hinted("Valve_Hint_JeepTurbo".to_owned());
        hints += play.game.events().iter().filter(is_hint).count();
    }
    [hops, hints]
}

/// "Стоит, но села на брюхо" (15.7): with a box below its belly and no gravity gun the boost gets it off, with
/// three hops at most, ahead or back.
#[test]
fn boosted_it_hops_off_what_it_sits_on() {
    let ways = [1.0, -1.0].map(|gas| {
        let block = [[-20.0, -50.0, 0.0], [20.0, 20.0, 26.0]];
        let mut play = play(&[("origin", "0 0 26")], vec![block], Vec::new());
        play.wait(1.0);
        get_in(&mut play);
        let from = buggy(&play).origin;
        assert_eq!(strains(&mut play, gas, false, 4.0), [0, 1]);
        assert!(buggy(&play).origin.distance(from) < 5.0);
        let hops = strains(&mut play, gas, true, 6.0)[0];
        assert!(leans(&play) < 20.0);
        (hops, buggy(&play).origin.distance(from))
    });
    let is_off = |(hops, far): (usize, f64)| (1..=3).contains(&hops) && far > 300.0;
    assert!(ways.into_iter().any(is_off), "{ways:?}");
}

/// Whoever sits on a box and only wants ahead, against a wall, hops in vain and is told once that there are other
/// ways too, after the third hop. Whoever gets off is not.
#[test]
fn who_hops_in_vain_is_told_about_the_other_ways() {
    let told = |walls: Boxes| {
        let block = [[-20.0, -50.0, 0.0], [20.0, 20.0, 26.0]];
        let mut play = play(
            &[("origin", "0 0 26")],
            [vec![block], walls].concat(),
            Vec::new(),
        );
        play.wait(1.0);
        get_in(&mut play);
        let (mut hops, mut before, mut hints) = (0, 0.0, Vec::new());
        for _ in 0..1500 {
            let controls = Controls {
                is_fast: true,
                ..drive(1.0, 0.0)
            };
            play.step(controls, false);
            let rises = play.player.velocity().z;
            hops += usize::from(rises > 100.0 && rises - before > 100.0);
            before = rises;
            let is_hint = |(_, event): &&(_, Event)| {
                *event == Event::Hinted("Valve_Hint_Movement".to_owned())
            };
            if play.game.events().iter().any(|own| is_hint(&own)) {
                hints.push(hops);
            }
        }
        (hops, hints)
    };
    let (hops, hints) = told(vec![[[-300.0, 72.0, 0.0], [300.0, 140.0, 400.0]]]);
    assert!(hops > 4, "{hops}");
    assert!(hints.len() == 1 && hints[0] == 4, "{hints:?}");
    assert_eq!(told(Vec::new()).1.len(), 0);
}

/// With all wheels on the ground it is not stuck: it can go back. And nobody climbs over walls with hops.
#[test]
fn with_its_nose_at_a_wall_it_does_not_hop() {
    let wall = [[-200.0, 150.0, 0.0], [200.0, 200.0, 100.0]];
    let mut play = play(&[("origin", "0 0 10")], vec![wall], Vec::new());
    play.wait(1.0);
    get_in(&mut play);
    assert_eq!(strains(&mut play, 1.0, true, 5.0), [0, 0]);
    assert!(buggy(&play).origin.y < 150.0);
}

/// One that stands is pushed away, so that it gets off what it sits on.
#[test]
fn the_gravity_gun_pushes_one_that_stands() {
    let mut play = play(&[("origin", "0 0 10")], Vec::new(), Vec::new());
    play.game.arms = fights::arsenal(play.game.map());
    let gun = "weapon_physcannon";
    play.game.kit.weapons.insert(gun.to_owned(), 0);
    play.game.kit.in_hands = Some(gun.to_owned());
    let there = dvec3(0.0, -280.0, 0.0);
    play.player.teleport(there, DVec3::ZERO, &play.game.world);
    play.wait(2.0);
    let before = buggy(&play).origin;
    play.game.wants.attack = true;
    let sees = faces(&play);
    play.step(sees, false);
    play.wait(1.0);
    let went = buggy(&play).origin - before;
    assert!(went.y > 4.0 && went.x.abs() < 1.0, "{went}");
    // It reaches no farther than to anything else.
    let there = dvec3(0.0, -330.0, 0.0);
    play.player.teleport(there, DVec3::ZERO, &play.game.world);
    let before = buggy(&play).origin;
    assert_eq!(shoots(&mut play).0, 0);
    assert!(buggy(&play).origin.distance(before) < 0.1);
}

/// Drives for so long: the sounds of its engine that are heard, and how fast it gets.
fn heard_in(play: &mut Play, controls: Controls, seconds: f64) -> (Vec<String>, f64) {
    let (mut heard, mut fastest) = (Vec::new(), 0.0_f64);
    for _ in 0..(seconds * 100.0) as usize {
        play.step(controls, false);
        fastest = fastest.max(speed(play));
        heard.extend(
            play.game
                .events()
                .iter()
                .filter_map(|(_, event)| match event {
                    Event::Plays(name)
                        if name.ends_with("_in_water") || name == "ATV_engine_stop" =>
                    {
                        Some(name.clone())
                    }
                    _ => None,
                }),
        );
    }
    (heard, fastest)
}

/// "Вода" (15.9): slowly into the sea. The engine is 34 above the ground.
#[test]
fn its_engine_dies_under_water() {
    // It looks up the slope and rolls back down into water that is 60 deep where the slope begins.
    let keys = [("origin", "0 700 270")];
    let mut play = play_in(Some(60.0), &keys, Vec::new(), vec![slope()]);
    play.wait(1.0);
    get_in(&mut play);
    let mut heard = Vec::new();
    for _ in 0..3000 {
        if play.game.motors().count() == 1 {
            heard.extend(heard_in(&mut play, drive(-0.3, 0.0), 0.01).0);
        }
    }
    assert_eq!(heard, ["ATV_stall_in_water"]);
    let engine = place(&play).transform_point3(dvec3(0.0, -75.0, 34.0));
    assert_near(engine.z, 60.0, 4.0);
    // It rolls on, stops, and the gas does nothing but that sound, once for each time the key goes down.
    heard_in(&mut play, IDLE, 4.0);
    let (heard, _) = heard_in(&mut play, drive(1.0, 0.0), 2.0);
    assert_eq!(heard, ["ATV_start_in_water"]);
    assert!(speed(&play) < 5.0 && play.game.motors().count() == 0);
    let mut heard = Vec::new();
    for _ in 0..3 {
        heard_in(&mut play, IDLE, 0.1);
        heard.extend(heard_in(&mut play, drive(1.0, 0.0), 0.1).0);
    }
    assert_eq!(heard, ["ATV_start_in_water"]);
}

/// The wrecks in the tunnel of `d2_coast_09`: a zombie behind something of 500 kg held up the buggy that pushed it
/// (`docs/behaviour/weapons.md`, 4.6).
#[test]
fn a_zombie_does_not_hold_up_what_the_buggy_pushes() {
    let pushes = |mass: f64, gas: f32| {
        let entities = [
            &[
                ("classname", JEEP),
                ("origin", "0 0 10"),
                ("model", "models/buggy.mdl"),
            ][..],
            &[
                ("classname", "func_physbox"),
                ("targetname", "wreck"),
                ("model", "*1"),
                ("origin", "0 104 0.1"),
            ],
            &[
                ("classname", fights::ZOMBIE),
                ("origin", "0 152.6 1"),
                ("angles", "0 90 0"),
                ("OnDeath", "log,Dead,,0,-1"),
            ],
        ];
        // It cannot walk around the wreck.
        let walls = vec![
            [[-9000.0, -9000.0, -64.0], [9000.0, 9000.0, 0.0]],
            [[-70.0, 70.0, 0.0], [-46.0, 400.0, 200.0]],
            [[46.0, 70.0, 0.0], [70.0, 400.0, 200.0]],
        ];
        let wreck = vec![[[-44.0, -40.0, 0.0], [44.0, 40.0, 57.0]]];
        let mut file = map_of_boxes(&[walls, wreck], &text(&entities));
        file.weigh(&[(1, mass, "wood")]);
        let mut map = Map::read(&file.encode()).unwrap();
        add_patterns(&mut map);
        let own = |solids: &mut Solids| {
            let corner = |n: usize| {
                let pick = |axis: usize, ends: [f64; 2]| ends[n >> axis & 1];
                dvec3(
                    pick(0, [-30.0, 30.0]),
                    pick(1, [-100.0, 62.0]),
                    pick(2, [16.0, 56.0]),
                )
            };
            solids.entities.push(EntityShape {
                entity: BUGGY,
                pieces: vec![(0..8).map(corner).collect()],
                place: DAffine3::from_translation(dvec3(0.0, 0.0, 10.0)),
                is_solid: true,
                stands: false,
            });
            solids.matter.insert(BUGGY, MATTER);
            solids.vehicles.insert(BUGGY, Rc::new(Vehicle::buggy()));
        };
        let mut play = fights::play_changed([-300.0, 0.0, 0.0], map, own);
        play.wait(1.0);
        get_in(&mut play);
        play.run(drive(gas, 0.0), 3.0);
        (play.count("log.dead()"), play.seen(2)[0].origin[1])
    };
    let (dead, far) = pushes(500.0, 1.0);
    assert!(dead == 1 && far > 200.0, "{dead} {far}");
    let (dead, far) = pushes(500.0, 0.0);
    assert!(dead == 0 && far < 110.0, "{dead} {far}");
    let (dead, far) = pushes(200.0, 1.0);
    assert!(dead == 0 && far < 110.0, "{dead} {far}");
}

/// The armoured cars of the coast are of the same class. Nobody drives them, but they are things.
#[test]
fn an_armoured_car_is_no_buggy() {
    let keys = [("origin", "0 0 0"), ("model", "models/combine_apc.mdl")];
    let mut play = play(&keys, Vec::new(), Vec::new());
    play.wait(1.0);
    use_it(&mut play);
    play.wait(1.0);
    assert!(play.game.ridden().is_none());
    assert_eq!(buggy(&play).dials.len(), 0);
    assert_eq!(play.game.loose_things()[0], 1);
}
