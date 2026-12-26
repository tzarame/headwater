//! Scenarios "Дверь упёрлась в игрока", "Игрок в поезде" and "Лестница на складе вокзала" of
//! `openspec/changes/living-map/specs/map-logic/spec.md` in small worlds made for them.

use glam::{DAffine3, DQuat, DVec3, dvec3};
use headwater_movement::{
    Body, Collision, Controls, GAP, Numbers, PLACEHOLDERS, Player, TICK, Who,
};

const WIDE: Numbers = Numbers {
    width: 44.0,
    standing_height: 95.0,
    crouched_height: 33.0,
    walk_speed: 220.0,
    gravity: 450.0,
    step_height: 11.0,
    climb_speed: 170.0,
    ladder_reach: 30.0,
    ..PLACEHOLDERS
};
const TABLES: [Numbers; 2] = [PLACEHOLDERS, WIDE];

const IDLE: Controls = Controls {
    walk: [0.0; 2],
    is_fast: false,
    jump: false,
    crouch: false,
    up: 0.0,
    look: [0.0; 2],
};

fn cuboid(min: [f64; 3], max: [f64; 3]) -> Vec<DVec3> {
    let corner = |n: usize| [0, 1, 2].map(|axis| [min, max][n >> axis & 1][axis]);
    (0..8).map(|n| corner(n).into()).collect()
}

fn ground() -> Vec<DVec3> {
    cuboid([-4000.0, -4000.0, -16.0], [4000.0, 4000.0, 0.0])
}

fn walk(yaw: f32) -> Controls {
    Controls {
        walk: [1.0, 0.0],
        look: [0.0, yaw],
        ..IDLE
    }
}

struct Scene {
    world: Collision,
    player: Player,
}

impl Scene {
    /// The things that can move get the numbers 0, 1 and so on, and stand at zero.
    fn new(
        numbers: Numbers,
        fixed: Vec<Vec<DVec3>>,
        movers: &[Vec<Vec<DVec3>>],
        feet: DVec3,
    ) -> Self {
        let mut world = Collision::new(fixed);
        for shape in movers {
            world.add(shape.clone().into(), DAffine3::IDENTITY, true);
        }
        let mut scene = Self {
            world,
            player: Player::new(numbers, feet),
        };
        for _ in 0..100 {
            scene.tick(IDLE);
        }
        scene
    }

    fn tick(&mut self, controls: Controls) {
        self.player.tick(&controls, &self.world);
        self.check();
    }

    fn check(&self) {
        let (body, feet) = (self.player.body(), self.player.feet());
        assert!(
            self.world.is_free(body, feet),
            "inside of something at {feet}"
        );
    }

    /// Moves everything by this much together. Returns whether it could.
    fn shift(&mut self, movers: &[usize], way: DVec3, unstoppable: bool) -> bool {
        self.change(movers, unstoppable, |place| {
            DAffine3::from_translation(way) * place
        })
    }

    fn change(
        &mut self,
        movers: &[usize],
        unstoppable: bool,
        new: impl Fn(DAffine3) -> DAffine3,
    ) -> bool {
        let moves: Vec<_> = movers
            .iter()
            .map(|&n| (n, new(self.world.place(n))))
            .collect();
        let is_done = self.player.make_way(&mut self.world, &moves, unstoppable);
        self.check();
        is_done
    }
}

fn assert_near(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a} is not {b}");
}

/// Wagon with a floor, two walls across the way and a roof, open to the sides.
fn wagon() -> Vec<Vec<DVec3>> {
    vec![
        cuboid([-150.0, -80.0, 8.0], [150.0, 80.0, 16.0]),
        cuboid([-150.0, -80.0, 16.0], [-140.0, 80.0, 180.0]),
        cuboid([140.0, -80.0, 16.0], [150.0, 80.0, 180.0]),
        cuboid([-150.0, -80.0, 180.0], [150.0, 80.0, 190.0]),
    ]
}

#[test]
fn a_lift_carries_the_player_up_and_down_and_stops_below_a_beam() {
    for numbers in TABLES {
        let lift = vec![cuboid([-60.0, -60.0, 0.0], [60.0, 60.0, 8.0])];
        let beam = cuboid([10.0, -60.0, 300.0], [60.0, 60.0, 320.0]);
        let mut scene = Scene::new(numbers, vec![ground(), beam], &[lift], dvec3(0.0, 0.0, 9.0));
        let start = scene.player.feet().z;
        for speed in [1.0, -1.0, 9.0, -9.0] {
            for _ in 0..90 {
                assert!(scene.shift(&[0], DVec3::Z * speed / 9.0 * 2.0, false));
                scene.tick(IDLE);
                assert!(scene.player.is_on_floor());
                let height = scene.world.place(0).translation.z;
                assert_near(scene.player.feet().z - start, height, 0.05);
            }
        }
        // Under the beam nothing is left to give way.
        let mut height = 0.0;
        while scene.shift(&[0], DVec3::Z * 2.0, false) {
            scene.tick(IDLE);
            height += 2.0;
            assert!(height < 400.0, "the beam does not stop it");
        }
        assert_near(height + 8.0 + numbers.standing_height, 300.0, 2.5);
        assert_near(scene.world.place(0).translation.z, height, 1e-9);
    }
}

#[test]
fn one_can_walk_in_a_train_and_does_not_fall_through() {
    for numbers in TABLES {
        // A longer jump would lead out through the open sides.
        let numbers = Numbers {
            jump_height: 40.0,
            ..numbers
        };
        let mut scene = Scene::new(numbers, vec![ground()], &[wagon()], dvec3(0.0, 0.0, 17.0));
        let mut turn = 0.0_f64;
        let mut origin = DVec3::ZERO;
        for tick in 0..1200 {
            // 500 units in a second along a curve that also climbs.
            turn += 0.1;
            origin += DQuat::from_rotation_z(turn.to_radians()) * dvec3(5.0, 0.0, 0.3);
            let place = DAffine3::from_rotation_translation(
                DQuat::from_rotation_z(turn.to_radians()),
                origin,
            );
            assert!(scene.change(&[0], true, |_| place));
            // Across the wagon and back, against the walls and along them. A jump now and then.
            let controls = Controls {
                jump: tick % 100 == 50,
                ..walk(turn as f32 + if tick % 400 < 200 { 0.0 } else { 180.0 })
            };
            scene.tick(controls);
            let inside = place.inverse().transform_point3(scene.player.feet());
            assert!(inside.x.abs() < 141.0 && inside.y.abs() < 81.0, "{inside}");
            assert!((15.9..100.0).contains(&inside.z), "{inside}");
        }
    }
}

#[test]
fn a_jump_in_a_train_ends_where_it_began() {
    let mut scene = Scene::new(
        PLACEHOLDERS,
        vec![ground()],
        &[wagon()],
        dvec3(20.0, 30.0, 17.0),
    );
    let way = DVec3::X * 3.0;
    for _ in 0..100 {
        assert!(scene.shift(&[0], way, true));
        scene.tick(IDLE);
    }
    let place = |scene: &Scene| scene.player.feet() - scene.world.place(0).translation;
    let before = place(&scene);
    assert!(
        (before - dvec3(20.0, 30.0, 16.0)).length() < 0.1,
        "{before}"
    );
    assert_eq!(scene.player.velocity(), DVec3::ZERO);
    let mut highest: f64 = 0.0;
    for tick in 0..100 {
        scene.shift(&[0], way, true);
        scene.tick(Controls {
            jump: tick == 0,
            ..IDLE
        });
        highest = highest.max(place(&scene).z);
    }
    assert!(highest > 40.0);
    assert!((place(&scene) - before).length() < 0.2, "{}", place(&scene));
    // And still without a velocity of its own.
    assert_eq!(scene.player.velocity().truncate().length(), 0.0);
}

/// A door that hangs on its edge and swings over the floor.
fn swing(degrees: f64) -> impl Fn(DAffine3) -> DAffine3 {
    move |_| DAffine3::from_rotation_z(degrees.to_radians())
}

#[test]
fn a_door_pushes_the_player_aside_or_stops_at_one_who_has_no_room() {
    for numbers in TABLES {
        let half = numbers.width / 2.0;
        let door = vec![cuboid([0.0, -2.0, 0.0], [64.0, 2.0, 112.0])];
        let feet = dvec3(40.0, half + 12.0, 0.1);
        let mut scene = Scene::new(numbers, vec![ground()], std::slice::from_ref(&door), feet);
        let mut degrees = 0.0;
        while degrees < 90.0 {
            degrees += 2.0;
            assert!(scene.change(&[0], false, swing(degrees)), "at {degrees}");
            scene.tick(IDLE);
        }
        // Off its edge or around it.
        let pushed = scene.player.feet().distance(feet);
        assert!(pushed > 20.0, "{}", scene.player.feet());

        // A wall behind the player leaves no room between it and the door.
        let wall = cuboid([-80.0, 60.0, 0.0], [80.0, 70.0, 112.0]);
        let side = cuboid([-20.0, 0.0, 0.0], [-10.0, 60.0, 112.0]);
        let mut scene = Scene::new(numbers, vec![ground(), wall, side], &[door], feet);
        let mut degrees = 0.0;
        while scene.change(&[0], false, swing(degrees + 2.0)) {
            degrees += 2.0;
            scene.tick(IDLE);
            assert!(degrees < 90.0, "nobody can be there");
        }
        assert!(degrees > 5.0);
        // It goes back, the player walks out, and it closes behind.
        while degrees > 0.0 {
            degrees -= 2.0;
            assert!(scene.change(&[0], false, swing(degrees)));
            scene.tick(IDLE);
        }
        for _ in 0..200 {
            scene.tick(walk(0.0));
        }
        while degrees < 90.0 {
            degrees += 2.0;
            assert!(scene.change(&[0], false, swing(degrees)));
        }
    }
}

/// The queries use a body that is smaller by 1/4096 on each side. Something can end right beside that one or a
/// rounding error inside of it, and has to stop it then like anything else.
#[test]
fn what_is_touched_already_stops_a_way_into_it() {
    let body = Player::new(PLACEHOLDERS, DVec3::ZERO).body();
    let half = body.width / 2.0 - 1.0 / 4096.0;
    for turn in (0..90).map(f64::from) {
        let turned = DQuat::from_rotation_z(turn.to_radians());
        let (sin, cos) = turn.to_radians().sin_cos();
        for distance in [1e-3, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9, 0.0, -1e-7, -5e-5] {
            let from = half * (sin + cos) + distance;
            let wall = cuboid([from, -100.0, -10.0], [from + 9.0, 100.0, 100.0]);
            let wall = wall.into_iter().map(|corner| turned * corner).collect();
            let world = Collision::new(vec![wall]);
            let [into, along] = [DVec3::X, DVec3::Y].map(|way| turned * way);
            for way in [into * 2.0, into * 0.01, into + along * 2.0] {
                let hit = world.sweep(body, DVec3::ZERO, way);
                let hit = hit.unwrap_or_else(|| panic!("{turn} {distance}: {way}"));
                let made = hit.share * way.dot(into);
                assert!(
                    made <= distance.max(0.0) + 1e-6,
                    "{turn} {distance}: {made}"
                );
                assert!(hit.normal.dot(into) < -0.999, "{}", hit.normal);
            }
            // Out of it and past it nothing is in the way.
            let passes = (distance > 1e-6).then_some(along);
            for way in [-into, DVec3::Z - into * 0.01].into_iter().chain(passes) {
                let hit = world.sweep(body, DVec3::ZERO, way);
                assert!(hit.is_none(), "{turn} {distance}: {way}");
            }
            assert_eq!(world.is_free(body, DVec3::ZERO), distance > -1e-6);
        }
    }
}

/// Somebody comes nearer in every step, and behind the player is a wall or a corner. Each time the player gives
/// way a little, up to the wall, and never gets into it.
#[test]
fn whoever_is_pressed_against_a_wall_does_not_get_into_it() {
    let body = cuboid([-76.0, -16.0, 0.0], [-44.0, 16.0, 72.0]);
    let turns = (0..18).map(|n| f64::from(n) * 5.0);
    let all = turns.flat_map(|turn| [0.0, 20.0, 40.0, 60.0].map(|corner| (turn, corner)));
    for ((turn, corner), room) in all.flat_map(|own| [0.5, 0.5043, 0.5086].map(|room| (own, room)))
    {
        let turned = |degrees: f64| DQuat::from_rotation_z(degrees.to_radians());
        let wall = |turn: f64| -> Vec<_> {
            let (sin, cos) = turn.to_radians().sin_cos();
            let from = PLACEHOLDERS.width / 2.0 * (sin.abs() + cos.abs()) + room;
            let wall = cuboid([from, -100.0, 0.0], [from + 9.0, 100.0, 100.0]);
            wall.into_iter()
                .map(|corner| turned(turn) * corner)
                .collect()
        };
        let him = body.iter().map(|corner| turned(turn) * *corner).collect();
        let mut scene = Scene::new(
            PLACEHOLDERS,
            vec![ground(), wall(turn - corner), wall(turn + corner)],
            &[vec![him]],
            DVec3::Z * 0.1,
        );
        let mut place = DVec3::ZERO;
        for step in 0..400 {
            let feet = scene.player.feet();
            let wide = Body {
                width: scene.player.body().width + GAP,
                ..scene.player.body()
            };
            // First quickly, and then by a hair.
            for stride in [0.5, 0.05, 0.005] {
                let next = place + turned(turn) * DVec3::X * stride;
                scene.world.put(0, DAffine3::from_translation(next));
                if scene.world.meet(0, wide, feet, DVec3::ZERO).is_none() {
                    place = next;
                }
            }
            scene.world.put(0, DAffine3::from_translation(place));
            scene.player.tick(&IDLE, &scene.world);
            let is_free = scene
                .world
                .is_free(scene.player.body(), scene.player.feet());
            assert!(is_free, "{turn} {corner} {room} {step}");
        }
        assert!(place.length() > 20.0, "nobody has pressed: {place}");
    }
}

#[test]
fn a_train_stops_or_passes_as_it_is_told() {
    for numbers in TABLES {
        let half = numbers.width / 2.0;
        let front = vec![cuboid([-200.0, -40.0, 0.0], [0.0, 40.0, 100.0])];
        // The end of the line is a wall, with room to its left.
        let wall = cuboid([200.0, -400.0, 0.0], [210.0, 400.0, 200.0]);
        for is_unstoppable in [false, true] {
            let fixed = vec![ground(), wall.clone()];
            let feet = dvec3(100.0, 0.0, 0.1);
            let mut scene = Scene::new(numbers, fixed, std::slice::from_ref(&front), feet);
            let mut way = 0.0;
            while way < 198.0 && scene.shift(&[0], DVec3::X * 6.0, is_unstoppable) {
                way += 6.0;
                scene.tick(IDLE);
            }
            if is_unstoppable {
                assert_eq!(way, 198.0);
                // Beside it or on its roof, but not behind the wall.
                let feet = scene.player.feet();
                assert!(feet.y.abs() > 40.0 + half || feet.z > 99.0, "{feet}");
                assert!(feet.x < 200.0 - half, "{feet}");
            } else {
                assert_near(way + 2.0 * half, 200.0, 7.0);
            }
        }
    }
}

#[test]
fn only_a_thing_that_cannot_find_room_stays() {
    // A shaft as wide as the player: even what nobody can stop waits above.
    let half = PLACEHOLDERS.width / 2.0 + 1.0;
    let wall =
        |min: [f64; 2], max: [f64; 2]| cuboid([min[0], min[1], -16.0], [max[0], max[1], 2000.0]);
    let shaft = vec![
        cuboid([-half, -half, -16.0], [half, half, 0.0]),
        wall([-900.0, -900.0], [-half, 900.0]),
        wall([half, -900.0], [900.0, 900.0]),
        wall([-half, -900.0], [half, -half]),
        wall([-half, half], [half, 900.0]),
    ];
    let lid = vec![cuboid([-half, -half, 300.0], [half, half, 900.0])];
    let mut scene = Scene::new(PLACEHOLDERS, shaft, &[lid], dvec3(0.0, 0.0, 0.1));
    let mut way = 0.0;
    while scene.shift(&[0], -DVec3::Z * 3.0, true) {
        way += 3.0;
        scene.tick(IDLE);
        assert!(way < 300.0);
    }
    // There was still room for one who crouches.
    assert_near(300.0 - way, PLACEHOLDERS.crouched_height, 3.5);
}

/// The player stands in the middle of the room that is left, and the slab stops while there is some.
#[test]
fn a_slab_that_comes_down_slowly_does_not_press_the_player_into_the_floor() {
    let height = PLACEHOLDERS.standing_height;
    let start = height + 0.05;
    let slab = vec![cuboid([-50.0, -50.0, start], [50.0, 50.0, start + 10.0])];
    let mut scene = Scene::new(PLACEHOLDERS, vec![ground()], &[slab], DVec3::Z * 0.01);
    let mut way = 0.0;
    let mut stops = 0;
    for _ in 0..400 {
        if scene.shift(&[0], -DVec3::Z * 0.0003, false) {
            way += 0.0003;
        } else {
            stops += 1;
        }
        scene.tick(IDLE);
        let below = scene.player.feet().z;
        let above = start - way - height - below;
        assert!(below.min(above) > -GAP / 32.0, "{below} {above}");
        if above < GAP / 2.0 {
            assert_near(below, above, GAP / 4.0);
        }
    }
    assert!(stops > 50 && start - way < height + GAP, "{stops} {way}");
}

#[test]
fn volumes_that_are_not_solid_push_nobody() {
    let volume = vec![cuboid([-50.0, -50.0, 0.0], [50.0, 50.0, 100.0])];
    let mut scene = Scene::new(PLACEHOLDERS, vec![ground()], &[], dvec3(0.0, 0.0, 0.1));
    let number = scene.world.add(volume.into(), DAffine3::IDENTITY, false);
    let feet = scene.player.feet();
    let body = scene.player.body();
    assert_eq!(scene.world.meet(number, body, feet, DVec3::ZERO), Some(0.0));
    assert!(scene.shift(&[number], DVec3::X * 300.0, false));
    assert_eq!(scene.player.feet(), feet);
    assert_eq!(scene.world.meet(number, body, feet, DVec3::X * 50.0), None);
    let share = scene
        .world
        .meet(number, body, feet, DVec3::X * 1000.0)
        .unwrap();
    assert_near(share * 1000.0, 250.0 - body.width / 2.0, 0.1);
    // A place that became free is used again, and the old thing is gone.
    scene.world.remove(number);
    let shape = vec![cuboid([-1.0; 3], [1.0; 3])];
    assert_eq!(
        scene.world.add(shape.into(), DAffine3::IDENTITY, false),
        number
    );
}

/// A shaft in the middle of a room, with a ladder on its southern wall that leads to an upper floor
/// around the shaft.
fn tower() -> Vec<Vec<DVec3>> {
    let half = 25.0;
    vec![
        ground(),
        cuboid([-300.0, -300.0, 200.0], [300.0, -half, 216.0]),
        cuboid([-300.0, half, 200.0], [300.0, 300.0, 216.0]),
        cuboid([-300.0, -half, 200.0], [-half, half, 216.0]),
        cuboid([half, -half, 200.0], [300.0, half, 216.0]),
        // What the ladder hangs on.
        cuboid([-60.0, -half - 8.0, 0.0], [60.0, -half, 300.0]),
    ]
}

#[test]
fn a_ladder_leads_up_and_down_without_flying() {
    for numbers in TABLES {
        // The lower end first and last: maps have both.
        for is_reversed in [false, true] {
            let start = dvec3(0.0, 150.0, 0.1);
            let mut scene = Scene::new(numbers, tower(), &[], start);
            let mut ends = [dvec3(0.0, 0.0, 0.0), dvec3(0.0, 0.0, 216.0)];
            if is_reversed {
                ends.reverse();
            }
            scene.world.ladders = vec![ends];
            let look = |pitch: f32, yaw: f32| Controls {
                look: [pitch, yaw],
                ..walk(yaw)
            };
            // South into the ladder, looking up.
            let mut ticks = 0;
            while !(scene.player.is_on_floor() && scene.player.feet().z > 200.0) {
                scene.tick(look(-30.0, 270.0));
                ticks += 1;
                assert!(ticks < 1000, "{}", scene.player.feet());
            }
            assert!(!scene.player.is_on_ladder());
            // Straight ahead is the wall, so beside the shaft.
            let feet = scene.player.feet();
            assert_near(feet.z, 216.0, 0.1);

            // Back to the shaft, looking down.
            let yaw = (-feet).truncate().to_angle().to_degrees() as f32;
            let mut ticks = 0;
            while !(scene.player.is_on_floor() && scene.player.feet().z < 10.0) {
                let before = scene.player.feet().z;
                scene.tick(look(60.0, yaw));
                let speed = (before - scene.player.feet().z) / TICK.as_secs_f64();
                assert!(speed <= numbers.climb_speed * 1.2, "it is a fall: {speed}");
                ticks += 1;
                assert!(ticks < 1000, "{}", scene.player.feet());
            }
            assert!(!scene.player.is_on_ladder());
        }
    }
}

#[test]
fn a_ladder_holds_who_stops_and_lets_go_who_jumps() {
    let mut scene = Scene::new(PLACEHOLDERS, tower(), &[], dvec3(0.0, 40.0, 0.1));
    scene.world.ladders = vec![[dvec3(0.0, 0.0, 0.0), dvec3(0.0, 0.0, 216.0)]];
    let up = Controls {
        look: [-30.0, 270.0],
        ..walk(270.0)
    };
    for _ in 0..150 {
        scene.tick(up);
    }
    let height = scene.player.feet().z;
    assert!((50.0..180.0).contains(&height) && scene.player.is_on_ladder());
    for _ in 0..50 {
        scene.tick(IDLE);
    }
    assert_eq!(scene.player.feet().z, height);
    scene.tick(Controls { jump: true, ..up });
    let mut ticks = 0;
    while !scene.player.is_on_floor() {
        scene.tick(up);
        ticks += 1;
        assert!(ticks < 200 && scene.player.feet().z <= height + 0.1);
    }
    // Whoever only passes by with the back or the side to it does not climb.
    let mut scene = Scene::new(PLACEHOLDERS, vec![ground()], &[], dvec3(-100.0, 10.0, 0.1));
    scene.world.ladders = vec![[dvec3(0.0, 0.0, 0.0), dvec3(0.0, 0.0, 216.0)]];
    for _ in 0..200 {
        scene.tick(Controls {
            walk: [0.0, 1.0],
            look: [0.0, -90.0],
            ..IDLE
        });
        assert!(scene.player.is_on_floor());
    }
    assert!(scene.player.feet().x > 100.0);
}

/// The ladder in the pit of `d1_canals_03` ends 12 below a pipe, and a slab touches whoever gets up there
/// at the back of the head.
#[test]
fn a_slab_at_the_back_does_not_keep_anybody_on_a_ladder() {
    const TOP: f64 = 200.0;
    let half = PLACEHOLDERS.width / 2.0;
    let head = TOP + PLACEHOLDERS.standing_height;
    let pipe = cuboid([half + 20.0, -40.0, 90.0], [300.0, 40.0, TOP + 12.0]);
    let slab = cuboid([-90.0, -40.0, head + 3.0], [3.0 - half, 40.0, head + 90.0]);
    let pieces = vec![ground(), pipe, slab];
    let mut scene = Scene::new(PLACEHOLDERS, pieces, &[], dvec3(-10.0, 0.0, 0.1));
    scene.world.ladders = vec![[dvec3(0.0, 0.0, 0.0), dvec3(0.0, 0.0, TOP)]];
    let up = Controls {
        look: [-30.0, 0.0],
        ..walk(0.0)
    };
    for _ in 0..300 {
        scene.tick(up);
    }
    assert!(!scene.player.is_on_ladder() && scene.player.is_on_floor());
    assert_near(scene.player.feet().z, TOP + 12.0, 0.1);
}

/// The ladder on the water tower of `d1_town_02` has a rail on both sides, and a roof hangs over it.
#[test]
fn a_rail_does_not_keep_anybody_beside_a_ladder() {
    let half = PLACEHOLDERS.width / 2.0;
    let rail = |side: f64| {
        let [near, far] = [half + 1.0, half + 5.0].map(|y| y * side);
        cuboid([2.0, near.min(far), 0.0], [6.0, near.max(far), 100.0])
    };
    let roof = cuboid([half + 1.0, -90.0, 110.0], [90.0, 90.0, 114.0]);
    let landing = cuboid([-90.0, -40.0, 90.0], [-half - 20.0, 40.0, 112.0]);
    let pieces = vec![ground(), rail(1.0), rail(-1.0), roof, landing];
    let mut scene = Scene::new(PLACEHOLDERS, pieces, &[], dvec3(23.0, 7.0, 0.1));
    scene.world.ladders = vec![[dvec3(0.0, 0.0, 0.0), dvec3(0.0, 0.0, 112.0)]];
    let up = Controls {
        look: [-30.0, 197.0],
        ..walk(197.0)
    };
    let mut ticks = 0;
    while !(scene.player.is_on_floor() && scene.player.feet().z > 111.0) {
        scene.tick(up);
        ticks += 1;
        assert!(ticks < 500, "{}", scene.player.feet());
    }
}

/// `docs/behaviour/map-logic.md`, 3.13.
#[test]
fn a_jump_leads_from_a_ladder_to_the_floor_beside_it() {
    let landing = cuboid([30.0, -40.0, 90.0], [200.0, 40.0, 100.0]);
    // Where the player ends who climbs to a height and jumps to a side.
    let jumps_off = |yaw: f32, exits: &[DVec3], more: &[Vec<DVec3>]| {
        let pieces = [&[ground(), landing.clone()], more].concat();
        let mut scene = Scene::new(PLACEHOLDERS, pieces, &[], dvec3(-10.0, 0.0, 0.1));
        scene.world.ladders = vec![[dvec3(0.0, 0.0, 0.0), dvec3(0.0, 0.0, 300.0)]];
        scene.world.ladder_exits = exits.to_vec();
        while scene.player.feet().z < 95.0 {
            scene.tick(walk(0.0));
        }
        let jump = Controls {
            jump: true,
            ..walk(yaw)
        };
        scene.tick(jump);
        for _ in 0..200 {
            scene.tick(IDLE);
        }
        assert!(scene.player.is_on_floor() && !scene.player.is_on_ladder());
        scene.player.feet()
    };
    let exits = [dvec3(48.0, 0.0, 105.0), dvec3(60.0, 0.0, 105.0)];
    let there = jumps_off(0.0, &exits, &[]);
    assert_near(there.distance(dvec3(48.0, 0.0, 100.0)), 0.0, 1.5);
    // To the other side, without a place to get off and with a wall before it one only lets go.
    assert_near(jumps_off(180.0, &exits, &[]).z, 0.0, 0.1);
    assert_near(jumps_off(0.0, &[], &[]).z, 0.0, 0.1);
    let wall = cuboid([24.0, -40.0, 100.0], [28.0, 40.0, 180.0]);
    assert_near(jumps_off(0.0, &exits, &[wall]).z, 0.0, 0.1);
}

/// Places to get off at other heights do not count, even if the eyes look there.
#[test]
fn a_ladder_ends_at_the_place_beside_its_top() {
    let landing = cuboid([-200.0, -40.0, 190.0], [-30.0, 40.0, 200.0]);
    let start = dvec3(-10.0, 0.0, 0.1);
    let mut scene = Scene::new(PLACEHOLDERS, vec![ground(), landing], &[], start);
    scene.world.ladders = vec![[dvec3(0.0, 0.0, 0.0), dvec3(0.0, 0.0, 200.0)]];
    scene.world.ladder_exits = vec![dvec3(48.0, 0.0, 145.0), dvec3(-48.0, 0.0, 205.0)];
    for _ in 0..200 {
        scene.tick(walk(0.0));
    }
    while scene.player.is_on_ladder() {
        scene.tick(walk(0.0));
    }
    scene.tick(IDLE);
    assert_near(
        scene.player.feet().distance(dvec3(-48.0, 0.0, 200.0)),
        0.0,
        6.0,
    );
}

/// The library for collisions panics about these numbers.
#[test]
fn a_way_along_a_slanted_wall_ends_somewhere() {
    // Its corners are off by some rounding errors, as those of a wall in a map are.
    let wall = vec![
        dvec3(-2032.0, -1664.0000728297618, -32.0),
        dvec3(-2032.0, -1664.0000728297614, 32.00000000033788),
        dvec3(-1999.999985164309, -1632.0, -32.0),
        dvec3(-1999.9999851643092, -1632.0, 32.00000000004604),
        dvec3(-1824.0000728297614, -1872.0, -32.0),
        dvec3(-1824.000072829761, -1872.0000000000005, 32.00000000009186),
        dvec3(-1760.0, -1872.0, -32.0),
        dvec3(-1760.0, -1872.0, 32.00000000038972),
    ];
    let world = Collision::new(vec![wall]);
    let body = Body {
        width: 30.0,
        height: 70.0,
    };
    let feet = dvec3(-1856.9211723806918, -1714.0356979829826, 26.819475634971468);
    let way = dvec3(0.41473764367439786, -15.34526259977777, 2.488423344027665);
    let share = world.sweep(body, feet, way).map(|hit| hit.share);
    // The same as for a way that is a little different.
    let near = world.sweep(body, feet, way + DVec3::X * 1e-6);
    let near = near.map(|hit| hit.share);
    assert!(
        (share.unwrap_or(1.0) - near.unwrap_or(1.0)).abs() < 1e-3,
        "{share:?} {near:?}"
    );
}

/// Only pieces near a way are asked whether they are met. None may be left out: the same boxes are looked
/// at one by one as things, which does without that.
#[test]
fn a_way_meets_the_same_whether_pieces_are_fixed_or_not() {
    let mut state = 0x1234_5678_9abc_def1_u64;
    let mut random = |low: f64, high: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        low + (high - low) * ((state >> 11) as f64 / (1_u64 << 53) as f64)
    };
    let mut met = 0;
    for round in 0..120 {
        let boxes: Vec<Vec<DVec3>> = (0..30)
            .map(|_| {
                let low = DVec3::from([0; 3].map(|_| random(-200.0, 200.0)));
                let size = DVec3::from([0; 3].map(|_| random(1.0, 60.0)));
                let corner = |n: usize| [0, 1, 2].map(|axis| (n >> axis & 1) as f64);
                (0..8)
                    .map(|n| low + DVec3::from(corner(n)) * size)
                    .collect()
            })
            .collect();
        let mut things = Collision::new(Vec::new());
        let numbers: Vec<_> = boxes
            .iter()
            .map(|own| things.add(vec![own.clone()].into(), DAffine3::IDENTITY, false))
            .collect();
        let fixed = Collision::new(boxes);
        for _ in 0..40 {
            let body = Body {
                width: random(0.1, 30.0),
                height: random(0.1, 70.0),
            };
            let from = DVec3::from([0; 3].map(|_| random(-250.0, 250.0)));
            let mut way = DVec3::from([0; 3].map(|_| random(-400.0, 400.0)));
            // Many ways lead along an axis.
            if round % 3 == 0 {
                way = DVec3::Z * way.z;
            }
            if !fixed.is_free(body, from) {
                continue;
            }
            let shares = numbers.iter();
            let shares = shares.filter_map(|own| things.meet(*own, body, from, way));
            let expected = shares.reduce(f64::min);
            let share = fixed.sweep(body, from, way).map(|hit| hit.share);
            let is_near = match (expected, share) {
                (Some(a), Some(b)) => (a - b).abs() < 1e-6,
                (None, None) => true,
                _ => false,
            };
            assert!(is_near, "{expected:?} {share:?} from {from} by {way}");
            met += usize::from(share.is_some());
        }
    }
    assert!(met > 500, "{met}");
}

/// A wall that only stops the player is not there while somebody else moves, and is there again then.
#[test]
fn a_wall_for_the_player_lets_others_through() {
    let wall = |x: f64| {
        let corner = |n: usize| {
            let pick = |axis: usize, low, high| if n >> axis & 1 == 0 { low } else { high };
            DVec3::new(
                pick(0, x, x + 10.0),
                pick(1, -50.0, 50.0),
                pick(2, 0.0, 100.0),
            )
        };
        (0..8).map(corner).collect::<Vec<_>>()
    };
    let mut world = Collision::new(vec![wall(200.0), wall(100.0)]);
    world.set_player_walls(1);
    // One that the map can take away.
    let other = world.add(vec![wall(150.0)].into(), DAffine3::IDENTITY, true);
    world.set_holds(other, Some([true, false]));
    let body = Body {
        width: 20.0,
        height: 40.0,
    };
    let far = |world: &Collision| {
        let hit = world.sweep(body, DVec3::Z, DVec3::X * 300.0);
        hit.unwrap().share * 300.0
    };
    assert!((far(&world) - 90.0).abs() < 0.1);
    assert_eq!(world.set_who(Who::Thing), Who::Player);
    assert!((far(&world) - 190.0).abs() < 0.1);
    assert_eq!(world.set_who(Who::Player), Who::Thing);
    assert!((far(&world) - 90.0).abs() < 0.1);
    // For everybody else: one that is for people only, and one that is for whoever walks.
    for (holds, ways) in [
        (Some([false, true]), [90.0, 140.0, 190.0]),
        (Some([true, true]), [90.0, 140.0, 190.0]),
        (Some([true, false]), [90.0, 190.0, 190.0]),
        (None, [90.0, 140.0, 140.0]),
    ] {
        world.set_holds(other, holds);
        for (who, way) in [Who::Player, Who::Person, Who::Thing].into_iter().zip(ways) {
            world.set_who(who);
            assert!((far(&world) - way).abs() < 0.1, "{holds:?} {who:?}");
        }
    }
    world.set_who(Who::Player);
    // Nobody sees it at any time.
    let eyes = DVec3::Z * 50.0;
    assert!(world.is_open(eyes, eyes + DVec3::X * 190.0));
    assert!(!world.is_open(eyes, eyes + DVec3::X * 250.0));
    // Nor does it change for a body which way is open for good, whoever goes.
    for who in [Who::Player, Who::Person, Who::Thing] {
        world.set_who(who);
        assert!(world.is_open_for(body, DVec3::Z, DVec3::X * 185.0));
        assert!(!world.is_open_for(body, DVec3::Z, DVec3::X * 195.0));
    }
}
