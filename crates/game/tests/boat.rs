//! The boat of the canals: `docs/behaviour/vehicles.md`, section 13, and the scenarios of
//! `openspec/changes/airboat/specs/airboat/spec.md`. The nose of its model points along y.

mod common;
#[path = "common/fights.rs"]
mod fights;
#[path = "common/water.rs"]
mod pools;

use std::rc::Rc;

use glam::{DAffine3, DVec3, dvec3};
use headwater_formats::bsp::Map;
use headwater_game::{Event, Placed};
use headwater_movement::Controls;
use headwater_test_game::map_of_boxes;
use headwater_world::matter::Matter;
use headwater_world::models::Models;
use headwater_world::placement;
use headwater_world::solid::{EntityShape, Solids};
use headwater_world::vehicles::{AIRBOAT, STILL_WITH_GUN, Vehicle};

use common::{Boxes, IDLE, Play, assert_close, assert_near, floor, look, people, text};
use pools::flood;

type Pairs<'a> = &'a [(&'a str, &'a str)];

/// Its entity: the first one.
const BOAT: usize = 1;
/// The deep end of the floor.
const FLOOR: f64 = -100.0;

/// Both convex pieces of its body: the floats, with a nose raised by 5, and what is above.
fn hull() -> Vec<Vec<DVec3>> {
    let floats = [-41.0, 41.0].into_iter().flat_map(|x| {
        let side = [
            [-70.0, 0.0],
            [59.0, 0.0],
            [69.0, 5.0],
            [69.0, 19.5],
            [-70.0, 19.5],
        ];
        side.map(|[y, z]| dvec3(x, y, z))
    });
    let top = (0..8).map(|n| {
        let pick = |axis: usize, low, high| if n >> axis & 1 == 0 { low } else { high };
        dvec3(
            pick(0, -34.0, 34.0),
            pick(1, -57.0, 69.0),
            pick(2, 15.0, 71.0),
        )
    });
    vec![floats.collect(), top.collect()]
}

/// A map without a ground but for these boxes and slopes, with the boat first. `surface`: of the water.
fn play_with(
    boat: Pairs,
    surface: Option<f32>,
    walls: Boxes,
    slopes: Vec<Vec<DVec3>>,
    models: &[Boxes],
    others: &[Pairs],
) -> Play {
    play_on("", boat, surface, walls, slopes, models, others)
}

fn play_on(
    name: &str,
    boat: Pairs,
    surface: Option<f32>,
    walls: Boxes,
    slopes: Vec<Vec<DVec3>>,
    models: &[Boxes],
    others: &[Pairs],
) -> Play {
    let boat = [&[("classname", AIRBOAT)], boat].concat();
    let mut all = vec![walls];
    all.extend(models.iter().cloned());
    let entities = [&[&boat[..]], others].concat();
    let mut map = Map::read(&map_of_boxes(&all, &text(&entities)).encode()).unwrap();
    map.name = name.to_owned();
    let mut solids = Solids::new(&map, &Models::default());
    // Its leaves are not those with the brushes.
    if let Some(surface) = surface {
        flood(&mut map, surface);
    }
    solids.pieces.extend(slopes);
    solids.entities.push(EntityShape {
        entity: BOAT,
        pieces: hull(),
        place: placement::exact(&map.entities[BOAT]),
        is_solid: true,
        stands: false,
    });
    let matter = Matter {
        mass: 500.0,
        inertia: 1.0,
        damping: 0.0,
        spin_damping: 0.0,
        friction: 0.1,
        elasticity: 0.15,
        density: 2000.0,
    };
    solids.matter.insert(BOAT, matter);
    let mut vehicle = Vehicle::default();
    // Whoever comes from the left looks at the boat first, and ahead in the end.
    for way in vehicle.enters.iter_mut().filter(|way| way.place.x < 0.0) {
        way.looks = vec![DVec3::X, DVec3::Y];
    }
    solids.vehicles.insert(BOAT, Rc::new(vehicle));
    solids.entities.extend(people(&map));
    // Beside the boat, on a thin plate.
    let play = Play::of_solids(map, solids, [0.0, -200.0, 0.0]);
    assert!(!play.player.is_flying());
    play
}

fn deep_floor() -> [[f64; 3]; 2] {
    let [[x, y, _], [far_x, far_y, _]] = floor();
    [
        [x * 4.0, y * 4.0, FLOOR - 16.0],
        [far_x * 4.0, far_y * 4.0, FLOOR],
    ]
}

/// On open water with its surface at 0.
fn afloat(boat: Pairs) -> Play {
    play_with(
        boat,
        Some(0.0),
        vec![deep_floor(), PLATE],
        Vec::new(),
        &[],
        &[],
    )
}

/// Where the player waits.
const PLATE: [[f64; 3]; 2] = [[-32.0, -232.0, -8.0], [32.0, -168.0, 0.0]];

/// On a floor without water at height 0, everything else as given.
fn ashore(
    walls: &[[[f64; 3]; 2]],
    slopes: Vec<Vec<DVec3>>,
    models: &[Boxes],
    others: &[Pairs],
) -> Play {
    let [[x, y, low], [far_x, far_y, high]] = floor();
    let floor = [[x * 4.0, y * 4.0, low], [far_x * 4.0, far_y * 4.0, high]];
    let walls = [&[floor], walls].concat();
    play_with(&[("origin", "0 0 1")], None, walls, slopes, models, others)
}

fn boat(play: &Play) -> Placed<'_> {
    play.seen(BOAT).remove(0)
}

fn place(play: &Play) -> DAffine3 {
    let own = boat(play);
    DAffine3::from_rotation_translation(own.turn, own.origin)
}

fn dial(play: &Play, name: &str) -> f64 {
    let own = boat(play).dials.into_iter().find(|(own, _)| *own == name);
    own.unwrap().1
}

/// Puts the player to the left of the boat and lets the player get in.
fn get_in(play: &mut Play) {
    use_boat(play);
    play.wait(2.0);
    assert!(play.player.is_seated() && play.game.ridden().is_some());
}

/// Only the use key, from the left.
fn use_boat(play: &mut Play) {
    let there = place(play).transform_point3(dvec3(-70.0, 0.0, -20.0));
    let world = &play.game.world;
    play.player.teleport(there, DVec3::ZERO, world);
    let middle = place(play).transform_point3(DVec3::Z * 30.0);
    let way = middle - play.player.eyes();
    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
    let yaw = way.y.atan2(way.x).to_degrees();
    play.press(pitch as f32, yaw as f32);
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

/// The height of its nose over its stern, in degrees.
fn climbs(play: &Play) -> f64 {
    (boat(play).turn * DVec3::Y).z.asin().to_degrees()
}

/// Which way its nose points, in degrees.
fn course(play: &Play) -> f64 {
    let nose = boat(play).turn * DVec3::Y;
    nose.y.atan2(nose.x).to_degrees()
}

/// "Катер в покое": 3.4 deep, on the spot, and it sleeps in the end. The same if it lies in the water
/// from the start or falls into it.
#[test]
fn it_lies_still_in_the_water() {
    for origin in ["0 0 13", "0 0 -20", "0 0 -3.4"] {
        let mut play = afloat(&[("origin", origin)]);
        play.wait(3.0);
        let rests = place(&play).translation;
        assert_near(rests.z, -3.4, 0.5);
        assert!(climbs(&play).abs() < 1.0, "{}", climbs(&play));
        play.wait(10.0);
        assert!(place(&play).translation.distance(rests) < 1.0);
        assert_eq!(play.game.loose_things(), [1, 0], "{origin}");
    }
}

/// From standing to 598 ± 1% within 5 seconds, never more, and the same backwards. Its nose points along y,
/// so with `angles` `0 90 0` it goes towards smaller x.
#[test]
fn it_gets_to_its_top_speed_both_ways() {
    for gas in [1.0, -1.0] {
        let mut play = afloat(&[("origin", "0 0 -3"), ("angles", "0 90 0")]);
        play.wait(1.0);
        get_in(&mut play);
        let from = place(&play).translation;
        let mut fastest = 0.0_f64;
        for _ in 0..500 {
            play.step(drive(gas, 0.0), false);
            fastest = fastest.max(speed(&play));
        }
        assert_near(speed(&play), 598.4, 6.0);
        assert!(fastest < 604.4, "{fastest}");
        let way = place(&play).translation - from;
        assert!(way.x * f64::from(gas) < -1500.0, "{way}");
        assert_near(way.y, 0.0, 10.0);
        assert_near(dial(&play, "gauge"), 1.0, 0.01);
        // Its propeller is a blur by now.
        assert_eq!(boat(&play).movement.unwrap().0, "fast");
        // Without the propeller it loses a third of its speed in a second.
        play.wait(1.0);
        assert_near(speed(&play), 598.4 * (-0.4_f64).exp(), 6.0);
        play.run(Controls { up: 1.0, ..IDLE }, 1.0);
        assert!(speed(&play) < 1.0, "{}", speed(&play));
    }
}

/// Right is right, it needs a while to turn, and backwards it turns the other way.
#[test]
fn it_turns_with_its_rudder() {
    let turned = |gas: f32, right: f32, before: f64, seconds: f64| {
        let mut play = afloat(&[("origin", "0 0 -3")]);
        play.wait(1.0);
        get_in(&mut play);
        play.run(drive(gas, 0.0), before);
        let old = course(&play);
        play.run(drive(gas, right), seconds);
        assert_near(dial(&play, "vehicle_steer"), f64::from(right), 1e-9);
        (course(&play) - old + 180.0).rem_euclid(360.0) - 180.0
    };
    // A second with 90 degrees, but for its beginning.
    let right = turned(1.0, 1.0, 3.0, 1.0);
    assert!((-85.0..-50.0).contains(&right), "{right}");
    assert_near(turned(1.0, -1.0, 3.0, 1.0), -right, 1.0);
    let backwards = turned(-1.0, 1.0, 3.0, 1.0);
    assert!((50.0..85.0).contains(&backwards), "{backwards}");
    // Who only sets out turns less, and who stands not at all.
    let little = turned(0.1, 1.0, 0.0, 1.0);
    assert!((-40.0..-15.0).contains(&little), "{little}");
    assert_near(turned(0.0, 1.0, 0.0, 1.0), 0.0, 0.5);
}

/// "Снос вбок на воде": after a turn it goes where its nose points, but not at once.
#[test]
fn it_drifts_after_a_turn() {
    let mut play = afloat(&[("origin", "0 -4000 -3")]);
    play.wait(1.0);
    get_in(&mut play);
    play.run(drive(1.0, 0.0), 2.0).run(drive(1.0, 1.0), 1.0);
    let aside = |play: &Play| {
        let right = boat(play).turn * DVec3::X;
        play.player.velocity().dot(right)
    };
    let first = aside(&play);
    assert!(first < -150.0, "{first}");
    play.run(IDLE, 2.0);
    let left = aside(&play) / first;
    // e to the power of -3, but its nose goes on turning for a moment.
    assert!((0.0..0.12).contains(&left), "{left}");
}

/// Our own: to swing from side to side gives nobody more speed.
#[test]
fn nobody_gets_faster_by_swinging() {
    let mut play = afloat(&[("origin", "0 -4000 -3")]);
    play.wait(1.0);
    get_in(&mut play);
    play.run(drive(1.0, 0.0), 2.0);
    for n in 0..600 {
        let right = if n / 60 % 2 == 0 { 1.0 } else { -1.0 };
        play.step(drive(1.0, right), false);
        assert!(speed(&play) < 604.4, "{}", speed(&play));
    }
    assert!(speed(&play) > 300.0);
}

/// The board of `d1_canals_06` in its measures: 22.4 degrees up, a gap, and a wall that is a bit higher.
/// With 1000 units to get faster it lands behind the wall, and with half of the propeller it does not.
#[test]
fn it_jumps_over_a_wall_from_a_board() {
    let wedge = |from: f64, to: f64, height: f64| -> Vec<DVec3> {
        let sides = [-96.0, 96.0].into_iter();
        let sides =
            sides.flat_map(|x| [dvec3(x, from, 0.0), dvec3(x, to, 0.0), dvec3(x, to, height)]);
        sides.collect()
    };
    let far = |gas: f32| {
        let wall = [[-500.0, 1764.0, 0.0], [500.0, 1830.0, 184.0]];
        let mut play = ashore(&[wall], vec![wedge(1000.0, 1368.0, 152.0)], &[], &[]);
        play.wait(1.0);
        get_in(&mut play);
        play.run(drive(gas, 0.0), 5.0);
        (place(&play).translation.y, climbs(&play))
    };
    let (there, climbs) = far(1.0);
    assert!(there > 1830.0, "{there}");
    // It lies flat again.
    assert_near(climbs, 0.0, 6.0);
    let (there, _) = far(0.5);
    assert!(there < 1764.0, "{there}");
}

/// The logs before the dam of `d1_canals_13` in their measures (6.1): 13.7 degrees up to the south.
fn logs(from: f64) -> Vec<DVec3> {
    let sides = [-40.0, 40.0].into_iter();
    let ends = |x| {
        let far = from + 592.0;
        [
            dvec3(x, from, 0.0),
            dvec3(x, far, 0.0),
            dvec3(x, far, 144.0),
        ]
    };
    sides.flat_map(ends).collect()
}

/// The sill is 696 units behind them and 44 lower. Full gas gets over it, also with half of the way to get
/// faster, but not whoever lets go of it in the air.
#[test]
fn it_jumps_from_the_logs_into_the_sluice() {
    let jump = |run: f64, gas_in_air: f32| {
        let end = run + 592.0;
        let sill = [[-500.0, end + 696.0, 0.0], [500.0, end + 900.0, 100.0]];
        let mut play = ashore(&[sill], vec![logs(run)], &[], &[]);
        play.wait(1.0);
        get_in(&mut play);
        let mut leaves = 0.0;
        for _ in 0..800 {
            let is_off = place(&play).translation.y > end + 80.0;
            if !is_off {
                leaves = speed(&play);
            }
            play.step(drive(if is_off { gas_in_air } else { 1.0 }, 0.0), false);
        }
        (leaves, place(&play).translation.y > end + 700.0)
    };
    let (leaves, gets_there) = jump(1400.0, 1.0);
    assert!(gets_there, "{leaves}");
    assert_near(leaves, 598.0, 30.0);
    let (leaves, gets_there) = jump(700.0, 1.0);
    assert!(gets_there, "{leaves}");
    assert!(!jump(1400.0, 0.0).1);
}

/// What a jump has given it is lost again in the water, also with full gas.
#[test]
fn it_does_not_stay_faster_than_its_top_speed() {
    let mut play = play_with(
        &[("origin", "0 -7000 -3")],
        Some(0.0),
        vec![deep_floor(), PLATE],
        vec![logs(-5600.0)],
        &[],
        &[],
    );
    play.wait(1.0);
    get_in(&mut play);
    let mut fastest = 0.0_f64;
    for _ in 0..1100 {
        play.step(drive(1.0, 0.0), false);
        fastest = fastest.max(speed(&play));
    }
    assert!(fastest > 800.0, "{fastest}");
    assert_near(speed(&play), 598.4, 6.0);
}

/// The ways of `docs/behaviour/vehicles.md`, 5.2: walls for vehicles stop it alone, those for the player
/// let it pass.
#[test]
fn it_has_walls_of_its_own() {
    let wall = vec![[[-300.0, 400.0, 0.0], [300.0, 420.0, 200.0]]];
    let run = |class: &str| {
        let models = std::slice::from_ref(&wall);
        let mut play = ashore(
            &[],
            Vec::new(),
            models,
            &[&[("classname", class), ("model", "*1")]],
        );
        play.wait(1.0);
        get_in(&mut play);
        play.run(drive(1.0, 0.0), 3.0);
        play
    };
    let mut play = run("func_vehicleclip");
    // Its nose is 69 ahead.
    let there = place(&play).translation;
    assert_near(there.y, 331.0, 15.0);
    // Whoever gets out walks through.
    play.press(0.0, 0.0).wait(2.0);
    assert!(play.game.ridden().is_none());
    play.run(look(0.0, 90.0, 1.0), 3.0);
    assert!(play.player.feet().y > 430.0, "{}", play.player.feet());
    assert!(place(&run("func_illusionary")).translation.y > 1000.0);

    // Things fall through them too.
    let shelf = vec![[[-30.0, -330.0, 40.0], [30.0, -270.0, 60.0]]];
    let block = vec![[[-10.0, -310.0, 100.0], [10.0, -290.0, 120.0]]];
    let falls: [Pairs; 2] = [
        &[("classname", "func_vehicleclip"), ("model", "*1")],
        &[("classname", "func_physbox"), ("model", "*2")],
    ];
    let mut play = ashore(&[], Vec::new(), &[shelf, block], &falls);
    play.wait(2.0);
    assert_near(play.shift(BOAT + 2).z, -100.0, 1.0);
}

/// Edges lower than its nose do not stop it, higher ones do ("ступень выше 5 остановит катер").
#[test]
fn low_edges_carry_it() {
    let there = |height: f64| {
        let step = [[-300.0, 600.0, 0.0], [300.0, 1000.0, height]];
        let mut play = ashore(&[step], Vec::new(), &[], &[]);
        play.wait(1.0);
        get_in(&mut play);
        play.run(drive(1.0, 0.0), 2.4);
        assert!(climbs(&play) < 10.0);
        let speed = speed(&play);
        (place(&play).translation.y, speed)
    };
    for height in [0.5, 2.0, 4.0] {
        let (y, speed) = there(height);
        assert!(y > 700.0 && speed > 560.0, "{height}: {y}, {speed}");
    }
    let (y, _) = there(16.0);
    assert_near(y, 531.0, 15.0);
}

/// A scenario of its own for each: what the map hears, what is in the hands, where the eyes are.
#[test]
fn one_gets_in_and_out() {
    let mut play = play_with(
        &[
            ("origin", "0 0 -3"),
            ("PlayerOn", "relay,Trigger,,0,-1"),
            ("PlayerOff", "case,FireUser1,,0,-1"),
        ],
        Some(0.0),
        vec![deep_floor(), PLATE],
        Vec::new(),
        &[],
        &[&[("classname", "logic_relay"), ("targetname", "relay")]],
    );
    play.wait(1.0);
    use_boat(&mut play);
    assert_eq!(play.count("relay.trigger()"), 1);
    // The eyes go there smoothly and are where the driver has them after 1.4 seconds.
    let from = place(&play).translation;
    let mut eyes = play.player.eyes();
    for _ in 0..150 {
        play.step(drive(0.0, 0.0), false);
        let way = play.player.eyes().distance(eyes);
        assert!(way < 4.0, "{way}");
        eyes = play.player.eyes();
    }
    let inside = place(&play).transform_point3(dvec3(0.0, -11.0, 62.0));
    assert_close(eyes, inside.into(), 0.5);
    assert_near(place(&play).translation.distance(from), 0.0, 1.0);
    let seat = place(&play).transform_point3(dvec3(0.0, -11.0, 34.0));
    assert_close(play.player.feet(), seat.into(), 0.1);
    assert_eq!(play.player.body().height, 40.0);

    // Out on its left side, on the way, with its speed.
    play.run(drive(1.0, 0.0), 2.0);
    play.step(IDLE, true);
    let mut eyes = play.player.eyes();
    while play.player.is_seated() {
        play.step(IDLE, false);
        let way = play.player.eyes().distance(eyes);
        assert!(way < 10.0, "{way}");
        eyes = play.player.eyes();
    }
    let out = place(&play).inverse().transform_point3(eyes);
    assert_close(out, [-64.0, 20.0, 64.0], 8.0);
    assert!(
        play.player.velocity().y > 300.0,
        "{}",
        play.player.velocity()
    );
    assert_eq!(play.count("case.fireuser1()"), 1);
    // Nobody drives it now, and it comes to rest.
    play.wait(20.0);
    assert_eq!(play.game.loose_things(), [1, 0]);
}

/// `docs/behaviour/vehicles.md`, 4.1: the view follows the movement, wherever the player looks, and only while it lasts.
#[test]
fn whoever_gets_in_is_turned_to_look_ahead() {
    let mut play = afloat(&[("origin", "0 0 -3"), ("angles", "0 120 0")]);
    play.wait(1.0);
    use_boat(&mut play);
    let mut look = [50.0, -100.0];
    let mut run = |play: &mut Play, steps: usize| {
        let mut most = 0.0_f32;
        for _ in 0..steps {
            play.step(Controls { look, ..IDLE }, false);
            let [down, left] = play.game.sway();
            look = [look[0] + down, look[1] + left];
            most = most.max(left.abs());
        }
        let ahead = (f64::from(look[1]) - course(play) + 180.0).rem_euclid(360.0) - 180.0;
        ([f64::from(look[0]), ahead], most)
    };
    let seconds = Vehicle::default().enters[0].seconds;
    // The shortest way from -100 to 120 is that by 140 degrees to the right, in 0.2 seconds.
    let ([pitch, ahead], most) = run(&mut play, 19);
    assert_near(ahead, -90.0, 1.0);
    assert_near(pitch, 0.0, 1.0);
    assert!(most < 8.0, "{most}");
    let ([_, ahead], _) = run(&mut play, (seconds * 50.0) as usize);
    assert_near(ahead, -45.0, 2.0);
    assert!(play.game.turns_player());
    let ([pitch, ahead], _) = run(&mut play, (seconds * 50.0) as usize);
    assert_near(ahead, 0.0, 0.1);
    assert_near(pitch, 0.0, 1.0);
    assert!(!play.game.turns_player());
    // Then the player looks around, and nothing turns the view on the way out.
    play.wait(1.0);
    play.step(IDLE, true);
    while play.player.is_seated() {
        play.step(IDLE, false);
        let [_, left] = play.game.sway();
        assert!(left.abs() < 0.1, "{left}");
    }
}

/// "Управление с конца движения", and before that nothing moves it.
/// The key for the flashlight switches its lamp, and the player has none then.
#[test]
fn it_has_a_lamp_at_its_nose() {
    let mut play = afloat(&[]);
    play.wait(1.0);
    play.game.kit.has_suit = true;
    play.game.wants.light = true;
    play.wait(0.01);
    assert!(play.game.has_light());
    get_in(&mut play);
    assert!(!play.game.has_light());
    let view = headwater_world::placement::View {
        position: play.player.eyes().as_vec3(),
        angles: [0.0; 3],
    };
    assert!(play.game.beam(&view, 1.0).is_none());
    play.game.wants.light = true;
    play.wait(0.01);
    let beam = play.game.beam(&view, 1.0).unwrap();
    assert!(beam.grazes > 1.0, "it lights the road before it");
    let beam = beam.from;
    let own = place(&play);
    let from = own.inverse().transform_point3(beam.position.as_dvec3());
    assert!(from.distance(dvec3(0.0, 40.0, 40.0)) < 0.01, "{from}");
    let way = headwater_world::placement::rotation(beam.angles).as_dmat3() * DVec3::X;
    assert!(way.dot(own.transform_vector3(DVec3::Y)) > 0.9999, "{way}");
    let air = play.game.air();
    play.wait(5.0);
    assert!(play.game.air() >= air, "it takes nothing from the suit");
    // Whoever gets out does not carry it along.
    play.press(0.0, 0.0);
    play.wait(3.0);
    assert!(play.game.ridden().is_none() && play.game.beam(&view, 1.0).is_none());
}

#[test]
fn nobody_drives_before_sitting() {
    let mut play = ashore(&[], Vec::new(), &[], &[]);
    play.wait(1.0);
    use_boat(&mut play);
    play.run(drive(1.0, 0.0), 1.0);
    assert!(speed(&play) < 1.0, "{}", speed(&play));
    play.run(drive(1.0, 0.0), 1.0);
    assert!(speed(&play) > 100.0, "{}", speed(&play));
}

/// `Lock` and walls on all sides keep the player inside, `TurnOff` does not, and `ExitVehicle` throws out.
#[test]
fn one_stays_in_if_there_is_no_way_out() {
    let boat = &[("origin", "0 0 1"), ("targetname", "boat")];
    let floor = floor();
    let tight = [
        [[-60.0, -300.0, 0.0], [-42.0, 300.0, 200.0]],
        [[42.0, -300.0, 0.0], [60.0, 300.0, 200.0]],
        [[-60.0, 71.0, 0.0], [60.0, 300.0, 200.0]],
        [[-60.0, -300.0, 0.0], [60.0, -72.0, 200.0]],
    ];
    let mut play = play_with(boat, None, vec![floor], Vec::new(), &[], &[]);
    play.wait(1.0);
    let refused = |play: &Play| {
        let mut events = play.game.events().iter();
        events.any(|(_, event)| *event == Event::Refused)
    };
    play.game.signal("boat", "Lock");
    play.wait(0.1);
    use_boat(&mut play);
    assert!(play.game.ridden().is_none());
    play.game.signal("boat", "Unlock");
    play.wait(0.1);
    get_in(&mut play);
    play.game.signal("boat", "Lock");
    play.wait(0.1);
    play.step(IDLE, true);
    assert!(refused(&play));
    play.run(drive(1.0, 0.0), 2.0);
    assert!(play.player.is_seated() && speed(&play) > 100.0);
    play.run(Controls { up: 1.0, ..IDLE }, 2.0);
    play.game.signal("boat", "Unlock");
    play.game.signal("boat", "TurnOff");
    play.run(drive(1.0, 0.0), 2.0);
    assert!(play.player.is_seated() && speed(&play) < 100.0);
    // `d2_coast_01` turns the buggy on again only when the player has got out.
    play.step(IDLE, true);
    play.wait(2.0);
    assert!(play.game.ridden().is_none());
    get_in(&mut play);
    play.game.signal("boat", "ExitVehicle");
    play.wait(0.05);
    assert!(play.game.ridden().is_none() && !play.player.is_seated());

    // Only from above one gets in there.
    let walls = [&[floor], &tight[..]].concat();
    let mut play = play_with(boat, None, walls, Vec::new(), &[], &[]);
    play.wait(1.0);
    play.player
        .teleport(dvec3(0.0, 0.0, 73.0), DVec3::ZERO, &play.game.world);
    play.press(89.0, 0.0).wait(2.0);
    assert!(play.player.is_seated());
    play.step(IDLE, true);
    assert!(refused(&play));
    play.wait(3.0);
    assert!(play.player.is_seated());
}

/// "Триггер с битами 1 и 32": only for whoever drives, once. With 512 it is for those on foot, and with 8
/// for the boat itself, whoever sits in it.
#[test]
fn triggers_know_who_drives() {
    let volume = |bits: &'static str, output: &'static str| {
        [
            ("classname", "trigger_once"),
            ("model", "*1"),
            ("spawnflags", bits),
            ("OnTrigger", output),
        ]
    };
    let volumes = [
        volume("33", "rider,Trigger,,0,-1"),
        volume("513", "walker,Trigger,,0,-1"),
        volume("8", "boat,Trigger,,0,-1"),
        volume("1", "player,Trigger,,0,-1"),
    ];
    let names = ["rider", "walker", "boat", "player"];
    let relays = names.map(|name| [("classname", "logic_relay"), ("targetname", name)]);
    let others: Vec<Pairs> = volumes
        .iter()
        .map(|own| &own[..])
        .chain(relays.iter().map(|own| &own[..]))
        .collect();
    let models = [vec![[[-300.0, 400.0, 0.0], [300.0, 500.0, 100.0]]]];
    let run = |rides: bool| {
        let mut play = ashore(&[], Vec::new(), &models, &others);
        play.wait(1.0);
        if rides {
            get_in(&mut play);
            play.run(drive(1.0, 0.0), 2.0);
        } else {
            let world = &play.game.world;
            play.player
                .teleport(dvec3(200.0, 300.0, 0.1), DVec3::ZERO, world);
            play.run(look(0.0, 90.0, 1.0), 1.5);
        }
        names.map(|name| play.count(&format!("{name}.trigger()")))
    };
    assert_eq!(run(true), [1, 0, 1, 1]);
    assert_eq!(run(false), [0, 1, 0, 1]);
}

/// Something low on the left does not stop the way there, but nobody can stand on that side: then it is the
/// right one.
#[test]
fn one_gets_out_where_there_is_room() {
    let low = [[-110.0, -40.0, 0.0], [-45.0, 80.0, 45.0]];
    let mut play = ashore(&[low], Vec::new(), &[], &[]);
    play.wait(1.0);
    let world = &play.game.world;
    play.player
        .teleport(dvec3(90.0, 0.0, 0.1), DVec3::ZERO, world);
    play.press(20.0, 180.0).wait(2.0);
    assert!(play.player.is_seated());
    play.press(0.0, 0.0).wait(1.5);
    assert!(!play.player.is_seated());
    assert_near(play.player.feet().x, 64.0, 3.0);
}

/// Whoever crouches needs less room: out on a ledge that is too high for a step, below a low ceiling.
#[test]
fn one_gets_out_crouching() {
    let ledge = [[-2000.0, -90.0, 0.0], [-46.0, 90.0, 30.0]];
    let roof = [[-2000.0, -90.0, 72.5], [2000.0, 90.0, 80.0]];
    let mut play = ashore(&[ledge, roof], Vec::new(), &[], &[]);
    play.wait(1.0);
    let world = &play.game.world;
    play.player
        .teleport(dvec3(90.0, 0.0, 0.1), DVec3::ZERO, world);
    play.press(20.0, 180.0).wait(2.0);
    assert!(play.player.is_seated());
    play.press(0.0, 0.0).wait(1.5);
    assert!(!play.player.is_seated() && !play.player.is_flying());
    let feet = play.player.feet();
    assert!(feet.x < -50.0 && feet.z > 29.0, "{feet}");
    assert!(play.player.is_crouched());
}

/// Somebody has taken the boat away, or the player out of it.
#[test]
fn a_ride_can_end_from_outside() {
    let boat = &[("origin", "0 0 1"), ("targetname", "boat")];
    let there = &[
        ("classname", "point_teleport"),
        ("targetname", "away"),
        ("target", "!player"),
        ("origin", "900 0 10"),
    ];
    let mut play = play_with(boat, None, vec![floor()], Vec::new(), &[], &[there]);
    play.wait(1.0);
    get_in(&mut play);
    play.game.signal("away", "Teleport");
    play.wait(0.1);
    assert!(play.game.ridden().is_none());
    assert_near(play.player.feet().x, 900.0, 1.0);
    get_in(&mut play);
    play.game.signal("boat", "Kill");
    play.wait(1.0);
    assert!(play.game.ridden().is_none() && !play.player.is_seated());
    assert_eq!(play.seen(BOAT).len(), 0);
    assert!(play.player.is_on_floor());
}

/// On its back it waits for two seconds and gets up within one, but not below a ceiling. The ways out are
/// others until then.
#[test]
fn it_gets_up_from_its_back() {
    let boat = &[("origin", "0 300 72"), ("angles", "180 0 0")];
    let run = |ceiling: &[[[f64; 3]; 2]]| {
        let walls = [&[floor()], ceiling].concat();
        play_with(boat, None, walls, Vec::new(), &[], &[])
    };
    let up = |play: &Play| (boat_turn(play) * DVec3::Z).z;
    let mut play = run(&[]);
    // Nobody sees how it falls, but it lies there when the game begins.
    assert!(up(&play) < -0.9, "{}", up(&play));
    play.wait(1.5);
    assert!(up(&play) < -0.9, "{}", up(&play));
    play.wait(2.5);
    assert!(up(&play) > 0.95, "{}", up(&play));
    assert_near(place(&play).translation.z, 0.0, 2.0);

    let mut play = run(&[[[-300.0, 0.0, 90.0], [300.0, 600.0, 99.0]]]);
    play.wait(6.0);
    assert!(up(&play) < -0.9, "{}", up(&play));
}

fn boat_turn(play: &Play) -> glam::DQuat {
    boat(play).turn
}

/// It lies down on a slope, and in the air it comes back to the horizon and stays there.
#[test]
fn it_lies_on_what_is_below() {
    let slope = [-400.0, 400.0]
        .into_iter()
        .flat_map(|x| [[300.0, 0.0], [1500.0, 0.0], [1500.0, 693.0]].map(|[y, z]| dvec3(x, y, z)));
    let mut play = ashore(&[], vec![slope.collect()], &[], &[]);
    play.wait(1.0);
    get_in(&mut play);
    let mut is_on_top = false;
    for _ in 0..800 {
        play.step(drive(1.0, 0.0), false);
        let there = place(&play).translation;
        if (800.0..1300.0).contains(&there.y) {
            assert_near(climbs(&play), 30.0, 2.0);
        }
        is_on_top = there.y > 1500.0;
        if is_on_top {
            break;
        }
    }
    assert!(is_on_top, "it did not get there");
    // The edge turns it.
    play.run(drive(1.0, 0.0), 0.7);
    for _ in 0..60 {
        play.step(drive(1.0, 0.0), false);
        assert!(place(&play).translation.z > 50.0);
        assert_near(climbs(&play), 0.0, 4.0);
    }
}

/// On a ridge its middle is not above, it does not tip over to the heavier side at once: so slowly
/// crossing one does not throw it about.
#[test]
fn it_does_not_rock_on_a_ridge() {
    let ridge = [-300.0, 300.0]
        .into_iter()
        .flat_map(|x| [[-800.0, 0.0], [0.0, 112.0], [800.0, 0.0]].map(|[y, z]| dvec3(x, y, z)));
    let mut play = play_with(
        &[("origin", "0 0 113")],
        None,
        vec![floor()],
        vec![ridge.collect()],
        &[],
        &[],
    );
    assert_near(climbs(&play), 0.0, 4.0);
    play.wait(0.1);
    assert_near(climbs(&play), 0.0, 4.0);
}

/// `EnableGun` as a key and as a signal, and which parts of the model are seen then.
#[test]
fn its_gun_comes_and_goes() {
    let named = |key: &'static str| {
        let boat = [
            ("origin", "0 0 -3"),
            ("EnableGun", key),
            ("targetname", "boat"),
        ];
        let mut play = afloat(&boat);
        play.wait(0.1);
        play
    };
    let look = boat_look;
    assert_eq!(look(&named("1")), STILL_WITH_GUN);
    let mut play = named("0");
    assert_eq!(look(&play), "still");
    play.game.signal("boat", "EnableGun");
    play.wait(0.1);
    assert_eq!(look(&play), STILL_WITH_GUN);
}

/// Loose things and somebody on foot do not push half a ton, and nobody carries it away.
#[test]
fn it_is_too_heavy_for_hands() {
    let mut play = ashore(&[], Vec::new(), &[], &[]);
    play.wait(1.0);
    let from = place(&play).translation;
    let world = &play.game.world;
    play.player
        .teleport(dvec3(-90.0, 0.0, 0.1), DVec3::ZERO, world);
    play.run(look(0.0, 0.0, 1.0), 3.0);
    assert!(place(&play).translation.distance(from) < 2.0);
    // One can stand on it.
    let world = &play.game.world;
    play.player
        .teleport(dvec3(0.0, 0.0, 74.0), DVec3::ZERO, world);
    play.wait(1.0);
    assert!(play.player.is_on_floor());
    assert!(play.player.feet().z > 60.0);
}

/// Half a minute of random keys in a pool with banks: nothing leaves it, and no number breaks.
#[test]
fn random_keys_do_not_break_it() {
    let walls = vec![
        deep_floor(),
        PLATE,
        [[-1500.0, -1500.0, FLOOR], [-1400.0, 1500.0, 300.0]],
        [[1400.0, -1500.0, FLOOR], [1500.0, 1500.0, 300.0]],
        [[-1500.0, -1500.0, FLOOR], [1500.0, -1400.0, 300.0]],
        [[-1500.0, 1400.0, FLOOR], [1500.0, 1500.0, 300.0]],
        [[300.0, 300.0, FLOOR], [500.0, 500.0, 20.0]],
    ];
    let bank = [-1400.0, 1400.0].into_iter();
    let bank = bank.flat_map(|x| {
        [
            dvec3(x, -1400.0, FLOOR),
            dvec3(x, -700.0, FLOOR),
            dvec3(x, -1400.0, 200.0),
        ]
    });
    let slopes = vec![bank.collect()];
    let mut play = play_with(&[("origin", "0 0 0")], Some(0.0), walls, slopes, &[], &[]);
    play.wait(1.0);
    get_in(&mut play);
    let mut random = 12345_u32;
    let mut controls = IDLE;
    for step in 0..3000 {
        if step % 40 == 0 {
            random = random.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let pick = |shift: u32| (random >> shift & 3) as f32 - 1.0;
            controls = Controls {
                up: f32::from(random >> 24 & 7 == 0),
                ..drive(pick(16).min(1.0), pick(20).min(1.0))
            };
        }
        play.step(controls, false);
        let there = place(&play);
        assert!(there.is_finite());
        assert!(
            there.translation.truncate().abs().max_element() < 1450.0,
            "{there}"
        );
        assert!(there.translation.z > FLOOR - 50.0, "{there}");
    }
    assert!(play.player.is_seated());
}

/// "Ловушка `c13`": the same `logic_auto` creates the boat and switches its gun on, both at once.
#[test]
fn the_boat_is_there_before_the_map_begins() {
    let others: [Pairs; 2] = [
        &[
            ("classname", "point_template"),
            ("targetname", "start"),
            ("Template01", "boat"),
        ],
        &[
            ("classname", "logic_auto"),
            ("OnMapSpawn", "boat,EnableGun,1,0,-1"),
            ("OnNewGame", "start,ForceSpawn,,0,-1"),
        ],
    ];
    let boat = &[("origin", "0 0 1"), ("targetname", "boat")];
    let mut play = play_with(boat, None, vec![floor()], Vec::new(), &[], &others);
    play.wait(0.1);
    assert_eq!(boat_look(&play), STILL_WITH_GUN);
}

/// 4.3: the eyes follow the boat up and down a little later, but they stay between the bar over the head and the
/// seat, however suddenly it moves.
#[test]
fn the_eyes_stay_inside_of_the_boat() {
    let there = |name: &'static str, origin: &'static str| {
        [
            ("classname", "point_teleport"),
            ("targetname", name),
            ("target", "boat"),
            ("origin", origin),
        ]
    };
    let boat: Pairs = &[("origin", "0 0 1"), ("targetname", "boat")];
    let ways = [there("up", "0 0 400"), there("down", "0 0 100")];
    let ways = ways.each_ref().map(|way| &way[..]);
    let mut play = play_with(boat, None, vec![floor()], Vec::new(), &[], &ways);
    play.wait(1.0);
    get_in(&mut play);
    play.wait(1.0);
    let above = |play: &Play| {
        let seat = place(play).transform_point3(Vehicle::default().eyes);
        play.player.eyes().z - seat.z
    };
    assert_near(above(&play), 0.0, 0.1);
    for (name, farthest) in [("up", -20.0), ("down", 5.0)] {
        play.game.signal(name, "Teleport");
        // It is there at the end of this step, and the eyes follow in the next one.
        play.wait(0.01);
        let mut has_come = false;
        for _ in 0..20 {
            play.wait(0.01);
            let own = above(&play);
            assert!((-20.01..5.01).contains(&own), "{name}: {own}");
            has_come |= (own - farthest).abs() < 0.01;
        }
        assert!(has_come, "{name}");
    }
}

/// Drives for so long and returns the sounds that are heard once, with the time of each.
fn listen(play: &mut Play, controls: Controls, seconds: f64) -> Vec<(f64, String)> {
    let mut heard = Vec::new();
    for step in 0..(seconds * 100.0).round() as u32 {
        play.step(controls, false);
        for (_, event) in play.game.events() {
            if let Event::Plays(sound) = event {
                heard.push((f64::from(step) * 0.01, sound.clone()));
            }
        }
    }
    heard
}

fn times(heard: &[(f64, String)], name: &str) -> Vec<f64> {
    let own = heard.iter().filter(|(_, sound)| sound == name);
    own.map(|(time, _)| *time).collect()
}

/// "Таран": a board of health 30 breaks on the way and hardly slows it, but not if it is only pushed.
/// `physdamagescale` counts.
#[test]
fn it_breaks_boards_on_its_way() {
    let through = |health: &str, scale: &str, from: f64| {
        let board: Pairs = &[
            ("classname", "func_breakable"),
            ("model", "*1"),
            ("health", health),
            ("physdamagescale", scale),
        ];
        let model = vec![[[-80.0, from, 0.0], [80.0, from + 4.0, 60.0]]];
        let mut play = ashore(&[], Vec::new(), &[model], &[board]);
        play.wait(1.0);
        get_in(&mut play);
        let mut slowest = (false, f64::INFINITY);
        for _ in 0..400 {
            let before = speed(&play);
            play.step(drive(1.0, 0.0), false);
            if !slowest.0 && play.seen(2).is_empty() {
                slowest = (true, speed(&play) / before);
            }
        }
        let crashes = place(&play).translation.y < from;
        assert_eq!(slowest.0, !crashes, "{health} {scale} {from}");
        slowest.0.then_some(slowest.1)
    };
    let kept = through("30", "1", 900.0).unwrap();
    assert!(kept > 0.95, "{kept}");
    assert_eq!(through("700", "1", 900.0), None);
    assert_eq!(through("100", "0.1", 900.0), None);
    assert!(through("50", "0.1", 900.0).is_some());
    // It has hardly set out, and nothing breaks slower than 100.
    assert_eq!(through("30", "1", 72.0), None);
}

/// Whoever hates the player dies and flies, once, and does not hold it up. Others stop it.
#[test]
fn it_runs_over_enemies_and_nobody_else() {
    let far = |class: &str, scripted: bool| {
        let man: Pairs = &[
            ("classname", class),
            ("origin", "0 900 0"),
            ("targetname", "man"),
            ("OnDeath", "log,Dead,,0,-1"),
            ("OnDamagedByPlayer", "log,Hurt,,0,-1"),
        ];
        let mut play = ashore(&[], Vec::new(), &[], &[man]);
        if scripted {
            play.game.signal("man", "StartScripting");
        }
        play.wait(1.0);
        get_in(&mut play);
        play.run(drive(1.0, 0.0), 3.0);
        let is_past = place(&play).translation.y > 1000.0;
        (is_past, play.count("log.dead()"), play.count("log.hurt()"))
    };
    assert_eq!(far("npc_zombie", false), (true, 1, 1));
    assert_eq!(far("npc_zombie", true), (false, 0, 0));
    assert!(!far("npc_citizen", false).0);
}

/// He sees it coming and gets out of its way in time, but not if it comes too fast from too near.
#[test]
fn policemen_jump_aside() {
    let hits = |aside: &'static str, from: &str| {
        let man: Pairs = &[
            ("classname", "npc_metropolice"),
            ("origin", aside),
            ("OnDeath", "log,Dead,,0,-1"),
        ];
        let boat: Pairs = &[("origin", from)];
        let [[x, y, low], [far_x, far_y, high]] = floor();
        let floor = [[x * 4.0, y * 4.0, low], [far_x * 4.0, far_y * 4.0, high]];
        let mut play = play_with(boat, None, vec![floor], Vec::new(), &[], &[man]);
        let known = fights::movements("npc_metropolice");
        play.game.timing.movements.insert(2, known);
        play.game.timing.radio = fights::recordings("METROPOLICE_DANGER_VEHICLE0 vo/ boat");
        play.game.timing.people.insert(2, Default::default());
        play.wait(1.0);
        get_in(&mut play);
        let log = fights::watch(&mut play, drive(1.0, 0.0), 5.0);
        let warnings = fights::sounds(&log, "metropolice_danger_vehicle").len();
        assert!(place(&play).translation.y > 1500.0);
        let feet = play.seen(2).first().map(|own| own.origin);
        (play.count("log.dead()"), warnings, feet)
    };
    let (dead, warnings, feet) = hits("30 900 0", "0 0 1");
    assert_eq!((dead, warnings), (0, 1));
    assert!(feet.unwrap().x > 60.0, "{feet:?}");
}

/// Whoever sits in a boat is not hidden by its edge.
#[test]
fn a_helicopter_sees_who_drives_a_boat() {
    let heli: Pairs = &[
        ("classname", "npc_helicopter"),
        ("origin", "0 1500 200"),
        ("angles", "0 270 0"),
    ];
    let mut play = ashore(&[], Vec::new(), &[], &[heli]);
    let known = fights::movements("npc_helicopter");
    play.game.timing.movements.insert(2, known);
    play.game.timing.people.insert(2, Default::default());
    get_in(&mut play);
    let log = fights::watch(&mut play, IDLE, 5.0);
    let charges = fights::sounds(&log, "NPC_AttackHelicopter.ChargeGun");
    assert!(!charges.is_empty());
}

/// "Место на пути, где катер будет через 1,5 с, но не ближе 500 от него. Катер стоит: зависнуть над ближней
/// точкой" (`docs/behaviour/helicopter.md`, 2.3).
#[test]
fn a_helicopter_stays_before_the_boat() {
    let heli: Pairs = &[
        ("classname", "npc_helicopter"),
        ("targetname", "heli"),
        ("target", "a"),
        ("origin", "0 900 500"),
    ];
    let point = |name, place, next| {
        [
            ("classname", "path_track"),
            ("targetname", name),
            ("origin", place),
            ("target", next),
        ]
    };
    let auto: Pairs = &[
        ("classname", "logic_auto"),
        ("OnMapSpawn", "heli,StartAlwaysLeadingVehicle,,0,-1"),
    ];
    let points = [point("a", "0 -900 500", "b"), point("b", "0 9000 500", "")];
    let mut play = ashore(&[], Vec::new(), &[], &[heli, &points[0], &points[1], auto]);
    get_in(&mut play);
    let ahead = |play: &Play| play.seen(2)[0].origin.y - place(play).translation.y;
    // The boat gets faster than it for a moment.
    play.run(drive(1.0, 0.0), 6.0);
    for _ in 0..10 {
        play.run(drive(1.0, 0.0), 0.1);
        let ahead = ahead(&play);
        assert!((350.0..1500.0).contains(&ahead), "{ahead}");
    }
    assert!(place(&play).translation.y > 1000.0);
    // Also before one that is slow it stays 500 away.
    let mut nearest = f64::MAX;
    for _ in 0..120 {
        play.run(IDLE, 0.1);
        if (100.0..250.0).contains(&speed(&play)) {
            nearest = nearest.min(ahead(&play));
        }
    }
    assert!((400.0..900.0).contains(&nearest), "{nearest}");
    assert!(
        speed(&play) < 50.0 && ahead(&play).abs() < 150.0,
        "{}",
        ahead(&play)
    );
}

/// Whatever the boat runs over is taken, and not only what touches the player.
#[test]
fn things_are_picked_up_from_the_boat() {
    for (x, is_taken) in [("48", true), ("60", false)] {
        let origin = format!("{x} 400 4");
        let suit: Pairs = &[("classname", "item_suit"), ("origin", &origin)];
        let mut play = ashore(&[], Vec::new(), &[], &[suit]);
        play.wait(1.0);
        get_in(&mut play);
        play.run(drive(1.0, 0.0), 2.5);
        assert!(place(&play).translation.y > 500.0);
        assert_eq!(play.game.kit.has_suit, is_taken, "{x}");
    }
}

/// Its engine starts with whoever drives and stops with whoever gets out.
#[test]
fn its_engine_is_heard() {
    let mut play = afloat(&[("origin", "0 0 -3")]);
    let quiet = listen(&mut play, IDLE, 1.0);
    assert!(quiet.is_empty(), "{quiet:?}");
    let engine = |play: &Play| play.game.engines().next().unwrap().1;
    assert_eq!((engine(&play).runs, engine(&play).is_afloat), (None, true));
    use_boat(&mut play);
    let heard = listen(&mut play, IDLE, 3.0);
    assert_eq!(times(&heard, "Airboat_engine_start").len(), 1, "{heard:?}");
    assert!((1.0..3.0).contains(&engine(&play).runs.unwrap()));
    assert!(!engine(&play).has_gas && engine(&play).speed < 0.01);
    let heard = listen(&mut play, drive(1.0, 0.0), 4.0);
    assert!(heard.is_empty(), "{heard:?}");
    let now = engine(&play);
    assert!(now.has_gas && now.speed > 0.9 && now.is_afloat, "{now:?}");
    play.step(IDLE, true);
    let heard = listen(&mut play, IDLE, 2.0);
    assert_eq!(times(&heard, "Airboat_engine_stop").len(), 1, "{heard:?}");
    assert_eq!(engine(&play).runs, None);
}

/// A fall into the water from 64 and more is a hard one. On the floor it scrapes twice a second, and a wall
/// that stops it is heard.
#[test]
fn it_bangs_and_scrapes() {
    for (height, count) in [(100.0, 1), (30.0, 0)] {
        let edge = [[-60.0, -80.0, height - 8.0], [60.0, 200.0, height]];
        let origin = format!("0 0 {}", height + 1.0);
        let walls = vec![deep_floor(), PLATE, edge];
        let boat: Pairs = &[("origin", &origin)];
        let mut play = play_with(boat, Some(0.0), walls, Vec::new(), &[], &[]);
        play.wait(1.0);
        get_in(&mut play);
        let heard = listen(&mut play, drive(1.0, 0.0), 3.0);
        for sound in ["Airboat_impact_hard", "Airboat_impact_splash"] {
            assert_eq!(times(&heard, sound).len(), count, "{height}: {heard:?}");
        }
    }
    let wall = [[-300.0, 1500.0, 0.0], [300.0, 1520.0, 200.0]];
    let mut play = ashore(&[wall], Vec::new(), &[], &[]);
    play.wait(1.0);
    get_in(&mut play);
    let heard = listen(&mut play, drive(1.0, 0.0), 5.0);
    let scrapes = times(&heard, "Airboat_skid_rough");
    assert!((4..=8).contains(&scrapes.len()), "{heard:?}");
    let pauses = scrapes.windows(2).map(|pair| pair[1] - pair[0]);
    assert!(pauses.into_iter().all(|pause| pause > 0.49), "{scrapes:?}");
    assert_eq!(times(&heard, "ATV_impact_heavy").len(), 1, "{heard:?}");
}

/// Rings on the water behind a fast boat, the more the faster it is, and none on land.
#[test]
fn it_leaves_a_wake() {
    let count = |mut play: Play, gas: f32| {
        play.wait(1.0);
        get_in(&mut play);
        play.run(drive(gas, 0.0), 4.0);
        let all: Vec<_> = play.game.wakes().collect();
        let stern = place(&play).transform_point3(dvec3(0.0, -110.0, 0.0));
        for (there, _) in &all {
            assert!(there.as_dvec3().distance(stern) < 1000.0, "{there} {stern}");
            assert_near(there.z.into(), 0.0, 1e-3);
        }
        all.len()
    };
    let water: Pairs = &[("origin", "0 0 -3")];
    let fast = count(afloat(water), 1.0);
    assert!((34..=39).contains(&fast), "{fast}");
    assert_eq!(count(afloat(water), 0.0), 0);
    let dry = ashore(&[], Vec::new(), &[], &[]);
    assert_eq!(count(dry, 1.0), 0);
}

/// Temporary: birds cannot fly away yet, and one on a ramp stopped the boat.
#[test]
fn birds_stop_nobody() {
    let far = |class: &str| {
        let bird: Pairs = &[("classname", class), ("origin", "0 600 0")];
        let mut play = ashore(&[], Vec::new(), &[], &[bird]);
        play.wait(1.0);
        get_in(&mut play);
        play.run(drive(1.0, 0.0), 2.5);
        speed(&play)
    };
    assert_near(far("npc_crow"), 598.4, 6.0);
    assert!(far("npc_citizen") < 500.0);
}

/// Who should open the gate of the first boat may never get to it. Then it opens 40 seconds after the player
/// has sat down, and not a second time if it is open.
#[test]
fn the_gate_of_the_first_boat_opens_in_any_case() {
    let relay: Pairs = &[
        ("classname", "logic_relay"),
        ("targetname", "relay_airboat_gateopen"),
        ("OnTrigger", "case,FireUser1,,0,-1"),
    ];
    let opens = |name: &str, does_somebody: bool| {
        let plate = vec![deep_floor(), PLATE];
        let boat = &[("origin", "0 0 -3")];
        let mut play = play_on(name, boat, Some(0.0), plate, Vec::new(), &[], &[relay]);
        play.wait(1.0);
        let begun = play.game.time(1.0);
        get_in(&mut play);
        if does_somebody {
            play.game.signal("relay_airboat_gateopen", "Trigger");
        }
        play.wait(45.0);
        let heard = play.heard("case.fireuser1()").into_iter();
        heard.map(|time| time - begun).collect::<Vec<_>>()
    };
    let alone = opens("d1_canals_05", false);
    assert_eq!(alone.len(), 1);
    assert_near(alone[0], 40.0, 0.1);
    let helped = opens("d1_canals_05", true);
    assert_eq!(helped.len(), 1);
    assert_near(helped[0], 2.0, 0.1);
    assert!(opens("d1_canals_06", false).is_empty());
}

/// Temporary: the ramp of `d1_canals_11` rises by itself as soon as its lever is thrown.
#[test]
fn the_ramp_rises_with_its_lever() {
    let ramp: Pairs = &[
        ("classname", "func_physbox"),
        ("model", "*1"),
        ("targetname", "ramp"),
    ];
    let lever: Pairs = &[
        ("classname", "func_door_rotating"),
        ("model", "*2"),
        ("targetname", "lever_door1"),
        ("distance", "15"),
        ("speed", "100"),
        ("wait", "-1"),
    ];
    let boxes = [
        vec![floor()],
        vec![[[-250.0, -60.0, 0.0], [0.0, 60.0, 8.0]]],
        vec![[[300.0, 0.0, 0.0], [304.0, 30.0, 50.0]]],
    ];
    let climb = |name: &str| {
        let text = text(&[ramp, lever]);
        let mut map = Map::read(&map_of_boxes(&boxes, &text).encode()).unwrap();
        map.name = name.to_owned();
        let mut play = Play::with_map(map, [300.0, -300.0, 0.0], |_| Vec::new(), true);
        play.wait(1.0);
        let tilt = |play: &Play| (play.seen(1)[0].turn * DVec3::NEG_X).z.asin().to_degrees();
        assert_near(tilt(&play), 0.0, 0.1);
        play.game.signal("lever_door1", "Open");
        play.wait(3.0);
        tilt(&play)
    };
    assert_near(climb("d1_canals_11"), 33.0, 0.5);
    assert_near(climb("d1_canals_12"), 0.0, 0.1);
}

fn boat_look(play: &Play) -> String {
    boat(play).movement.unwrap().0.to_owned()
}

/// A boat with its nose along y, and 330 before it something that breaks from 100 points of harm.
fn with_target(gun: &'static str) -> Play {
    let target: Pairs = &[
        ("classname", "func_breakable"),
        ("model", "*1"),
        ("targetname", "target"),
        ("health", "100"),
        ("OnBreak", "case,FireUser1,,0,-1"),
    ];
    let box_there = vec![[[-60.0, 400.0, -20.0], [60.0, 420.0, 140.0]]];
    let mut play = play_with(
        &[
            ("origin", "0 0 -3"),
            ("targetname", "boat"),
            ("EnableGun", gun),
        ],
        Some(0.0),
        vec![deep_floor(), PLATE],
        Vec::new(),
        &[box_there],
        &[target],
    );
    play.wait(1.0);
    get_in(&mut play);
    play.wait(1.0);
    play
}

/// The driver looks so far to the left of the nose and so far down, and holds the key for so many seconds.
/// Returns what the bullets have met, and what was heard.
fn fire(play: &mut Play, [left, down]: [f32; 2], seconds: f64) -> (Vec<DVec3>, Vec<String>) {
    let (mut hits, mut heard) = (Vec::new(), Vec::new());
    for _ in 0..(seconds * 100.0).round() as usize {
        play.game.wants.attack = true;
        let yaw = course(play) as f32 + left;
        play.step(look(down, yaw, 0.0), false);
        for (_, event) in play.game.events() {
            match event {
                Event::Struck(strike) => hits.push(strike.place),
                Event::Plays(name) => heard.push(name.clone()),
                _ => {}
            }
        }
    }
    (hits, heard)
}

/// "До установки": the key does nothing, not with another weapon either. With the gun 66 bullets a second fly to
/// where the driver looks, and each of them harms by 3.
#[test]
fn the_gun_shoots_where_the_driver_looks() {
    let mut play = with_target("0");
    assert_eq!(play.game.cannon_is_free(), None);
    assert_eq!(fire(&mut play, [0.0, 0.0], 1.0).0, []);
    play.game.signal("boat", "EnableGun");
    play.wait(0.1);
    let (hits, heard) = fire(&mut play, [0.0, 0.0], 0.4);
    assert!((26..=28).contains(&hits.len()), "{}", hits.len());
    assert!(play.game.engines().next().unwrap().1.fires);
    assert_eq!(play.game.cannon_flashes(1.0).count(), 1);
    assert!(play.game.traces().count() > 0);
    assert!(
        !heard.iter().any(|name| name.starts_with("Airboat.")),
        "{heard:?}"
    );
    let eyes = play.player.eyes();
    for hit in &hits {
        // 1 degree on 340 units is 6.
        assert_near(hit.y, 400.0, 0.2);
        assert!(
            hit.with_y(0.0).distance(dvec3(eyes.x, 0.0, eyes.z)) < 7.0,
            "{hit} {eyes}"
        );
    }
    assert_eq!(play.count("case.fireuser1()"), 0);
    fire(&mut play, [0.0, 0.0], 0.2);
    assert_eq!(play.count("case.fireuser1()"), 1);
    // It stops at once, and that is heard.
    play.step(look(0.0, 90.0, 0.0), false);
    let stops = |(_, event): &(_, Event)| matches!(event, Event::Plays(name) if name == "Airboat.FireGunRevDown");
    assert_eq!(
        play.game.events().iter().filter(|own| stops(own)).count(),
        1
    );
    assert!(!play.game.engines().next().unwrap().1.fires);
    // The last one flies far past the target that is gone.
    play.wait(1.5);
    assert_eq!(play.game.traces().count(), 0);
}

/// Its barrel turns 75 degrees to the left and 165 to the right, 60 up and 10 down.
#[test]
fn the_gun_does_not_get_all_the_way_round() {
    let mut play = with_target("1");
    let mut at = |looks: [f32; 2]| {
        fire(&mut play, looks, 0.1);
        let turned = ["vehicle_weapon_yaw", "vehicle_weapon_pitch"].map(|name| dial(&play, name));
        let fires = play.game.engines().next().unwrap().1.fires;
        assert_eq!(play.game.cannon_is_free(), Some(fires));
        (turned.map(|angle| angle.round()), fires)
    };
    assert_eq!(at([70.0, 0.0]), ([70.0, 0.0], true));
    assert_eq!(at([85.0, 0.0]), ([75.0, 0.0], false));
    assert_eq!(at([-155.0, 5.0]), ([-155.0, 5.0], true));
    assert_eq!(at([170.0, 0.0]), ([-165.0, 0.0], false));
    assert_eq!(at([0.0, -50.0]), ([0.0, -50.0], true));
    assert_eq!(at([0.0, 30.0]), ([0.0, 10.0], false));
}

/// Five seconds in a row, and it is empty. After a second without the key it begins to fill up again.
#[test]
fn the_gun_needs_a_rest() {
    let mut play = with_target("1");
    let up = [0.0, -30.0];
    let rounds = |play: &mut Play, seconds| {
        let mut count = 0;
        for _ in 0..(seconds * 100.0) as usize {
            fire(play, up, 0.01);
            count += usize::from(play.game.engines().next().unwrap().1.fires);
        }
        count
    };
    assert!((499..=501).contains(&rounds(&mut play, 7.0)));
    // Whoever holds the key gets nothing.
    assert_eq!(rounds(&mut play, 3.0), 0);
    play.run(look(0.0, 90.0, 0.0), 2.0);
    let left = rounds(&mut play, 5.0);
    assert!((399..=501).contains(&left), "{left}");
    // Whoever gets out does not leave it firing.
    play.run(look(0.0, 90.0, 0.0), 7.0);
    fire(&mut play, up, 0.1);
    play.game.wants.attack = true;
    play.step(look(-30.0, 90.0, 0.0), true);
    play.step(look(-30.0, 90.0, 0.0), false);
    assert!(!play.game.engines().next().unwrap().1.fires);
}

/// Whoever builds the gun in locks the boat meanwhile. If the scene never comes to its end, the player is not
/// shut out for ever.
#[test]
fn the_boat_with_a_gun_opens_after_a_minute() {
    let mut play = afloat(&[("origin", "0 0 -3"), ("targetname", "boat")]);
    let gets_in = |play: &mut Play| {
        use_boat(play);
        play.wait(0.1);
        play.game.ridden().is_some()
    };
    play.game.signal("boat", "EnableGun");
    play.wait(10.0);
    play.game.signal("boat", "Lock");
    play.wait(49.0);
    assert!(!gets_in(&mut play));
    play.wait(1.5);
    assert!(gets_in(&mut play));
}
