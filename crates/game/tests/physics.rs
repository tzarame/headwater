//! Loose things: scenarios of `openspec/changes/living-map/specs/map-physics/spec.md` and the checks
//! of `docs/behaviour/map-physics.md`, 6.5, on small maps.

mod common;

use common::{Boxes, IDLE, Play, assert_near, look, text, walk};
use glam::{DVec3, dvec3};
use headwater_game::{Blow, Event, PLAYER, harm};
use headwater_movement::PLACEHOLDERS;
use headwater_test_game::map_of_boxes;

type Keys<'a> = &'a [(&'a str, &'a str)];

const HALF: f64 = PLACEHOLDERS.width / 2.0;
const CRATE: (&str, &str) = ("classname", "func_physbox");

/// A cube of 16 units around the origin of its thing.
fn cube() -> Boxes {
    vec![[[-8.0; 3], [8.0; 3]]]
}

/// Models with their weight, on the floor at height 0.
fn play(feet: [f64; 3], walls: Boxes, models: &[(Boxes, f64)], entities: &[Keys]) -> Play {
    let mut all = vec![walls];
    all[0].push(common::floor());
    all.extend(models.iter().map(|(boxes, _)| boxes.clone()));
    let mut file = map_of_boxes(&all, &text(entities));
    let weights = models.iter().zip(1..);
    let weights: Vec<_> = weights.map(|((_, mass), n)| (n, *mass, "wood")).collect();
    file.weigh(&weights);
    Play::of_map(&file, feet, |_| Vec::new(), true)
}

fn place(play: &Play, entity: usize) -> DVec3 {
    let seen = play.seen(entity);
    assert_eq!(seen.len(), 1, "{seen:?}");
    seen[0].origin
}

/// How far a thing leans, in degrees.
fn lean(play: &Play, entity: usize) -> f64 {
    let up = play.seen(entity)[0].turn * DVec3::Z;
    up.z.clamp(-1.0, 1.0).acos().to_degrees()
}

const FAR: [f64; 3] = [-500.0, 0.0, 0.0];

#[test]
fn a_crate_on_the_floor_stays_where_it_is() {
    let at = [CRATE, ("model", "*1"), ("origin", "0 0 8")];
    let above = [CRATE, ("model", "*1"), ("origin", "100 0 11")];
    let mut play = play(FAR, Vec::new(), &[(cube(), 30.0)], &[&at, &above]);
    // It has fallen before anybody could see it.
    let first = [1, 2].map(|n| place(&play, n));
    assert_near(first[1].z, 8.0, 0.1);
    assert_eq!(play.game.loose_things(), [2, 0]);
    play.wait(5.0);
    assert_eq!([1, 2].map(|n| place(&play, n)), first);
    assert!(first[0].distance(dvec3(0.0, 0.0, 8.0)) < 0.05, "{first:?}");
}

#[test]
fn things_inside_of_each_other_part_without_a_jump() {
    let one = [CRATE, ("model", "*1"), ("origin", "0 0 8")];
    let other = [CRATE, ("model", "*1"), ("origin", "8 0 8")];
    // They wait until they are told to go, so that the way can be seen.
    let mut entities = [one.to_vec(), other.to_vec()];
    for (entity, name) in entities.iter_mut().zip(["a", "b"]) {
        entity.extend([("targetname", name), ("spawnflags", "32768")]);
    }
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "a,EnableMotion,,1,-1"),
        ("OnMapSpawn", "b,EnableMotion,,1,-1"),
    ];
    let mut play = play(
        FAR,
        Vec::new(),
        &[(cube(), 30.0)],
        &[&entities[0], &entities[1], &auto],
    );
    play.wait(0.9);
    let gap = |play: &Play| place(play, 2).x - place(play, 1).x;
    assert_eq!(gap(&play), 8.0);
    let mut before = gap(&play);
    for _ in 0..400 {
        play.wait(0.01);
        let now = gap(&play);
        // Both at once, at 20 units per second.
        assert!(now - before < 0.45, "{before} {now}");
        assert!([1, 2].iter().all(|n| place(&play, *n).z < 9.0));
        before = now;
    }
    assert!((15.8..18.0).contains(&before), "{before}");
    assert_eq!(play.game.loose_things(), [2, 0]);
}

#[test]
fn sleeping_and_frozen_things_wait_for_their_signals() {
    let thing = |x: &'static str, name: &'static str, flags: &'static str| {
        [
            CRATE,
            ("model", "*1"),
            ("origin", x),
            ("targetname", name),
            ("spawnflags", flags),
        ]
    };
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "frozen,Wake,,1,-1"),
        ("OnMapSpawn", "asleep,Wake,,2,-1"),
        ("OnMapSpawn", "frozen,EnableMotion,,3,-1"),
        ("OnMapSpawn", "stopped,DisableMotion,,0.5,-1"),
        ("OnMapSpawn", "stopped,EnableMotion,,0.4,-1"),
    ];
    let mut play = play(
        FAR,
        Vec::new(),
        &[(cube(), 30.0)],
        &[
            &thing("0 0 100", "asleep", "4096"),
            &thing("50 0 100", "frozen", "32768"),
            &thing("100 0 100", "stopped", "32768"),
            &auto,
        ],
    );
    let heights = |play: &Play| [1, 2, 3].map(|n| place(play, n).z);
    play.wait(0.3);
    assert_eq!(heights(&play), [100.0; 3]);
    play.wait(1.6);
    let [asleep, frozen, stopped] = heights(&play);
    assert_eq!([asleep, frozen], [100.0; 2]);
    assert!((90.0..99.9).contains(&stopped), "{stopped}");
    play.wait(1.0);
    let [asleep, frozen, still] = heights(&play);
    assert_near(asleep, 8.0, 0.1);
    assert_eq!([frozen, still], [100.0, stopped]);
    play.wait(1.5);
    assert_near(heights(&play)[1], 8.0, 0.1);
}

/// Something that falls wakes what sleeps below it, but does not free what is frozen.
#[test]
fn a_hit_wakes_a_sleeper_and_leaves_a_frozen_thing() {
    for (flags, moves) in [("4096", true), ("32768", false)] {
        let below = [
            CRATE,
            ("model", "*1"),
            ("origin", "0 0 60"),
            ("spawnflags", flags),
        ];
        let above = [
            CRATE,
            ("model", "*1"),
            ("origin", "3 0 100"),
            ("targetname", "a"),
            ("spawnflags", "32768"),
        ];
        let auto = [
            ("classname", "logic_auto"),
            ("OnMapSpawn", "a,EnableMotion,,0.5,-1"),
        ];
        let models = [(cube(), 30.0)];
        let mut play = play(FAR, Vec::new(), &models, &[&below, &above, &auto]);
        play.wait(0.4);
        assert_eq!(place(&play, 1).z, 60.0);
        play.wait(3.0);
        assert_eq!(place(&play, 1).z < 30.0, moves);
    }
    // Unless it says how hard a hit has to be.
    for (force, moves) in [("1000", true), ("1e30", false)] {
        let below = [
            CRATE,
            ("model", "*1"),
            ("origin", "0 0 60"),
            ("forcetoenablemotion", force),
        ];
        // It lies there before anybody counts hits, and lying is not a hit.
        let lies = [CRATE, ("model", "*1"), ("origin", "0 0 77")];
        let above = [
            CRATE,
            ("model", "*1"),
            ("origin", "3 0 140"),
            ("targetname", "a"),
            ("spawnflags", "32768"),
        ];
        let auto = [
            ("classname", "logic_auto"),
            ("OnMapSpawn", "a,EnableMotion,,1,-1"),
            ("OnMapSpawn", "b,Kill,,0.8,-1"),
        ];
        let mut lying = lies.to_vec();
        lying.push(("targetname", "b"));
        let models = [(cube(), 30.0)];
        let mut play = play(FAR, Vec::new(), &models, &[&below, &lying, &above, &auto]);
        play.wait(0.9);
        assert_eq!(place(&play, 1).z, 60.0);
        play.wait(3.0);
        assert_eq!(place(&play, 1).z < 30.0, moves);
    }
}

/// Scenario "Ящик на пути".
#[test]
fn the_player_pushes_light_things_and_not_heavy_ones() {
    let crate_ = [CRATE, ("model", "*1"), ("origin", "60 0 24")];
    let wall = vec![[[400.0, -100.0, 0.0], [420.0, 100.0, 100.0]]];
    let big = vec![[[-24.0; 3], [24.0; 3]]];
    let push = |mass: f64| {
        let mut play = play([0.0; 3], wall.clone(), &[(big.clone(), mass)], &[&crate_]);
        play.run(walk(0.0), 1.2);
        let speed = play.player.velocity().x;
        (place(&play, 1).x, speed, play)
    };
    let (x, speed, mut light) = push(30.0);
    assert!(speed > 0.85 * PLACEHOLDERS.walk_speed, "{speed}");
    assert!((140.0..215.0).contains(&x), "{x}");
    // It does not turn away and it does not go through the wall.
    assert!(lean(&light, 1) < 1.0);
    light.run(walk(0.0), 4.0);
    let x = place(&light, 1).x;
    assert_near(x, 400.0 - 24.0, 0.3);
    assert_near(light.player.feet().x, x - 24.0 - HALF, 0.3);
    // Up to 3 s, if the game is saved and loaded meanwhile.
    light.wait(4.0);
    assert_eq!(light.game.loose_things()[1], 0);

    // It creeps, but less than a fifth of a unit.
    let (x, _, heavy) = push(300.0);
    assert_near(x, 60.0, 0.2);
    assert_near(heavy.player.feet().x, 60.0 - 24.0 - HALF, 0.2);
}

/// Scenario "Турникет вокзала", with the shape and the numbers of `map-physics.md`, 3.3.
#[test]
fn a_turnstile_lets_the_player_through_from_both_sides() {
    let mut shape: Boxes = vec![[[-1.5, -1.5, -30.0], [1.5, 1.5, 84.0]]];
    for height in [-20.0, 0.0, 20.0, 40.0, 60.0] {
        for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let along = |v: f64| {
                if v == 0.0 {
                    [-0.5, 0.5]
                } else {
                    [v.min(v * 39.5), v.max(v * 39.5)]
                }
            };
            let ([x0, x1], [y0, y1]) = (along(x), along(y));
            shape.push([[x0, y0, height], [x1, y1, height + 1.0]]);
        }
    }
    let turnstile = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 31"),
        ("targetname", "t"),
    ];
    let hinge = [
        ("classname", "phys_hinge"),
        ("origin", "0 0 70"),
        ("hingeaxis", "0 0 30"),
        ("attach1", "t"),
        ("spawnflags", "9"),
    ];
    // The way leads past the axis on one side: 52 units wide, and closed on the other.
    let walls = vec![
        [[-60.0, 50.0, 0.0], [60.0, 58.0, 100.0]],
        [[-8.0, -100.0, 0.0], [8.0, -3.0, 100.0]],
        [[-60.0, -8.0, 0.0], [-42.0, -3.0, 100.0]],
    ];
    for (from, yaw) in [(-100.0, 0.0), (100.0, 180.0)] {
        let mut walls = walls.clone();
        // The blades go through the closed side, so there it is only for the player.
        walls.remove(1);
        let mut play = play(
            [from, 22.0, 0.0],
            walls,
            &[(shape.clone(), 35.19)],
            &[&turnstile, &hinge],
        );
        assert_near(play.yaw(1), 0.0, 1e-9);
        play.run(walk(yaw), 3.0);
        let x = play.player.feet().x;
        assert!(
            x * from < 0.0 && x.abs() > 60.0,
            "stuck at {}",
            play.player.feet()
        );
        assert!(place(&play, 1).distance(dvec3(0.0, 0.0, 31.0)) < 0.1);
        assert!(lean(&play, 1) < 0.5);
        // It does not turn forever.
        play.wait(20.0);
        assert_eq!(play.game.loose_things()[1], 0);
    }
}

/// The plank of `map-physics.md`, 3.5.
#[test]
fn a_plank_on_a_hinge_weighs_what_lies_on_it() {
    let plank = vec![[[-172.0, -40.0, -1.5], [173.0, 39.0, 1.5]]];
    let block = vec![[[-8.0, -4.0, -4.0], [8.0, 4.0, 4.0]]];
    let seesaw = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 60"),
        ("targetname", "plank"),
        ("spawnflags", "0"),
    ];
    let hinge = [
        ("classname", "phys_hinge"),
        ("origin", "-8.5 0 60"),
        ("hingeaxis", "-8.5 100 60"),
        ("attach1", "plank"),
    ];
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "plank,DisableMotion,,6,-1"),
    ];
    // How far the end along x is up after 3 seconds, and then with the player on the other end, before
    // and after the plank is told to stop.
    let tilt = |blocks: usize, end: f64| {
        let places: Vec<_> = (0..blocks)
            .map(|n| {
                format!(
                    "{} {} 80",
                    -128 - 10 * (n as i32 / 3),
                    n as i32 % 3 * 20 - 20
                )
            })
            .collect();
        let blocks: Vec<Vec<_>> = places
            .iter()
            .map(|place| vec![CRATE, ("model", "*2"), ("origin", place.as_str())])
            .collect();
        let mut entities: Vec<Keys> = vec![&seesaw, &hinge, &auto];
        entities.extend(blocks.iter().map(Vec::as_slice));
        let mut play = play(
            [-800.0, 0.0, 0.0],
            Vec::new(),
            &[(plank.clone(), 937.9), (block.clone(), 33.0)],
            &entities,
        );
        let slope = |play: &Play| (play.seen(1)[0].turn * DVec3::X).z;
        let first = slope(play.wait(3.0));
        let above = dvec3(end, 0.0, 65.0 + first * end);
        play.player = headwater_movement::Player::new(PLACEHOLDERS, above);
        let second = slope(play.wait(2.9));
        [first, second, slope(play.wait(2.0))]
    };
    // The far end is heavier by itself; one block does not change it, four do.
    assert!(tilt(0, 160.0)[0] < -0.1);
    assert!(tilt(1, 160.0)[0] < -0.1);
    assert!(tilt(4, 160.0)[0] > 0.1);
    // The player weighs more than what is missing for a balance.
    let [first, with_player, _] = tilt(0, -160.0);
    assert!(with_player > first + 0.1, "{first} {with_player}");
    // Told to stop, the plank carries the player on either end.
    let [_, stopped, later] = tilt(4, 160.0);
    assert!(
        stopped < 0.35 && (later - stopped).abs() < 0.05,
        "{stopped} {later}"
    );
}

/// How far a thing has turned around z since the start, in degrees.
fn turn(play: &Play, entity: usize) -> f64 {
    let ahead = play.seen(entity)[0].turn * DVec3::X;
    ahead.y.atan2(ahead.x).to_degrees()
}

/// `map-physics.md`, 3.7.
#[test]
fn motors_turn_their_things() {
    let blade = vec![[[-40.0, -5.0, -5.0], [40.0, 5.0, 5.0]]];
    let thing = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 50"),
        ("targetname", "blade"),
    ];
    let motor = |flags: &'static str, speed: &'static str| {
        [
            ("classname", "phys_motor"),
            ("targetname", "motor"),
            ("origin", "0 0 50"),
            ("axis", "0 0 60"),
            ("attach1", "blade"),
            ("spinup", "1"),
            ("speed", speed),
            ("spawnflags", flags),
        ]
    };
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "motor,TurnOn,,1,-1"),
        ("OnMapSpawn", "motor,SetSpeed,-90,4,-1"),
        ("OnMapSpawn", "motor,TurnOff,,7,-1"),
    ];
    let models = [(blade, 300.0)];
    let make = |motor: Keys| play(FAR, Vec::new(), &models, &[&thing, motor, &auto]);
    // It waits for its signal, and takes a second to get to its speed.
    let mut late = make(&motor("4", "30"));
    late.wait(0.9);
    assert_near(turn(&late, 1), 0.0, 0.1);
    late.wait(3.0);
    assert_near(turn(&late, 1), 15.0 + 1.9 * 30.0, 1.5);
    let before = turn(late.wait(1.6), 1);
    let after = turn(late.wait(1.0), 1);
    assert_near(after - before, -90.0, 2.0);
    // Switched off it goes on for a while.
    late.wait(0.5);
    let before = turn(late.wait(0.2), 1);
    let after = turn(late.wait(0.1), 1);
    let slower = (after - before + 540.0) % 360.0 - 180.0;
    assert!((-9.0..-6.0).contains(&slower), "{slower}");
    assert_near(place(&late, 1).z, 50.0, 0.1);

    // The first bit: it turns from the start on. Nothing is faster than ten turns in a second.
    let mut early = make(&motor("5", "1e9"));
    let mut whole = 0.0;
    let mut last = turn(early.wait(1.5), 1);
    for _ in 0..200 {
        let now = turn(early.wait(0.01), 1);
        whole += (now - last + 360.0) % 360.0;
        last = now;
    }
    assert_near(whole / 2.0, 3600.0, 60.0);

    // Without the third bit it only turns its thing and holds it nowhere.
    let mut free = make(&motor("1", "30"));
    assert_near(place(&free, 1).z, 5.0, 0.2);
    free.wait(1.0);
    assert!(turn(&free, 1).abs() > 20.0);
}

/// The second bit: its thing passes through the world.
#[test]
fn a_motor_can_let_its_thing_through_the_world() {
    let wall: Boxes = vec![[[-10.0, 25.0, 0.0], [10.0, 60.0, 100.0]]];
    let turned = |flags: &str| {
        let thing = [
            CRATE,
            ("model", "*1"),
            ("origin", "0 0 50"),
            ("targetname", "blade"),
        ];
        let motor = [
            ("classname", "phys_motor"),
            ("origin", "0 0 50"),
            ("axis", "0 0 60"),
            ("attach1", "blade"),
            ("speed", "60"),
            ("spawnflags", flags),
        ];
        let blade = vec![[[-40.0, -5.0, -5.0], [40.0, 5.0, 5.0]]];
        let mut play = play(FAR, wall.clone(), &[(blade, 300.0)], &[&thing, &motor]);
        play.wait(0.5);
        (0..100).any(|_| turn(play.wait(0.02), 1) > 100.0)
    };
    assert!(turned("7"));
    assert!(!turned("5"));
}

/// Scenario "Мешалка в трубе", with the numbers of `stinky_stirrer` of `d1_canals_03`: a pipe comes out
/// of the wall behind it, and there is room before it for 2.3 of 3 seconds.
#[test]
fn a_stirrer_pushes_the_player_and_leaves_time_to_swim_by() {
    let wall: Boxes = vec![[[-400.0, 152.0, 0.0], [400.0, 200.0, 300.0]]];
    let stirrer = vec![
        [[-128.0, -7.0, -100.0], [128.0, 7.0, 100.0]],
        [[-7.0, -128.0, -100.0], [7.0, 128.0, 100.0]],
    ];
    let thing = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 101"),
        ("targetname", "stirrer"),
    ];
    let motor = [
        ("classname", "phys_motor"),
        ("origin", "0 0 101"),
        ("axis", "0 0 78"),
        ("attach1", "stirrer"),
        ("spinup", "1"),
        ("speed", "-30"),
        ("spawnflags", "5"),
    ];
    let models = [(stirrer, 3737.0)];
    let make = |feet: [f64; 3]| play(feet, wall.clone(), &models, &[&thing, &motor]);
    let mut alone = make([600.0, 0.0, 0.0]);
    alone.wait(1.5);
    let before = turn(&alone, 1);
    let body = alone.player.body();
    let place = dvec3(0.0, 152.0 - HALF - 0.1, 1.0);
    let free = (0..1200).filter(|_| alone.wait(0.01).game.world.is_free(body, place));
    let free = free.count() as f64 / 1200.0 * 3.0;
    assert_near(free, 2.3, 0.1);
    // Minus and an axis that looks down: against the clock from above, one turn in 12 seconds.
    assert_near(turn(&alone, 1), before, 1.0);
    let way = (turn(alone.wait(1.0), 1) - before + 360.0) % 360.0;
    assert_near(way, 30.0, 1.0);

    // Whoever stands in its way in the open is taken along as fast as the blade is there.
    let mut pushed = make([100.0, 60.0, 0.0]);
    let start = pushed.player.feet();
    let mut fastest = 0.0_f64;
    for _ in 0..300 {
        let before = pushed.player.feet();
        pushed.wait(0.01);
        fastest = fastest.max(pushed.player.feet().distance(before) * 100.0);
    }
    assert!(pushed.player.feet().distance(start) > 20.0);
    assert!((30.0..90.0).contains(&fastest), "{fastest}");
    assert_eq!(pushed.game.kit.health, 100.0);

    // There is no way out of a corner that the blades just reach. They wait until the player is gone.
    let corner: Boxes = vec![
        [[-400.0, 152.0, 0.0], [400.0, 200.0, 300.0]],
        [[-100.0, 116.0, 0.0], [-60.0, 152.0, 300.0]],
    ];
    let feet = [-60.0 + HALF + 0.1, 152.0 - HALF - 0.1, 0.0];
    let mut held = play(feet, corner, &models, &[&thing, &motor]);
    held.wait(6.0);
    let stuck = turn(&held, 1);
    held.wait(3.0);
    assert_near(turn(&held, 1), stuck, 1.0);
    assert_eq!(held.game.kit.health, 100.0);
    held.player
        .teleport(dvec3(600.0, 0.0, 0.0), DVec3::ZERO, &held.game.world);
    let after = turn(held.wait(1.0), 1);
    assert_near((after - stuck + 360.0) % 360.0, 30.0, 4.0);
}

/// Something wedged stops a motor, and nothing flies apart.
#[test]
fn a_motor_does_not_win_against_everything() {
    let post: Boxes = vec![[[20.0, 20.0, 0.0], [40.0, 40.0, 100.0]]];
    let thing = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 50"),
        ("targetname", "blade"),
    ];
    let motor = [
        ("classname", "phys_motor"),
        ("origin", "0 0 50"),
        ("axis", "0 0 60"),
        ("attach1", "blade"),
        ("speed", "720"),
        ("spawnflags", "5"),
    ];
    let blade = vec![[[-60.0, -5.0, -5.0], [60.0, 5.0, 5.0]]];
    let mut play = play(FAR, post, &[(blade, 300.0)], &[&thing, &motor]);
    let first = turn(play.wait(2.0), 1);
    for _ in 0..200 {
        assert_near(turn(play.wait(0.01), 1), first, 3.0);
        assert_near(place(&play, 1).distance(dvec3(0.0, 0.0, 50.0)), 0.0, 2.0);
    }
}

#[test]
fn a_joint_with_bit_1_lets_its_ends_pass_and_a_lost_name_ties_nothing() {
    // A crate halfway in the wall, held by a joint to the world.
    let wall = vec![[[6.0, -50.0, 0.0], [40.0, 50.0, 100.0]]];
    let held = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 50"),
        ("targetname", "a"),
    ];
    for (attach, other, falls) in [("a", "", false), ("b", "", true), ("a", "b", true)] {
        let joint = [
            ("classname", "phys_constraint"),
            ("targetname", "joint"),
            ("origin", "0 0 50"),
            ("attach1", attach),
            ("attach2", other),
            ("spawnflags", "1"),
            ("breaksound", "Rope.Tears"),
        ];
        let auto = [
            ("classname", "logic_auto"),
            ("OnMapSpawn", "joint,Break,,1,-1"),
        ];
        let models = [(cube(), 30.0)];
        let mut play = play(FAR, wall.clone(), &models, &[&held, &joint, &auto]);
        play.wait(0.9);
        let at = place(&play, 1);
        assert_eq!(at.distance(dvec3(0.0, 0.0, 50.0)) > 1.0, falls, "{at}");
        let mut sounds = 0;
        for _ in 0..300 {
            play.wait(0.01);
            let is_it = |event: &Event| matches!(event, Event::Plays(name) if name == "Rope.Tears");
            sounds += play
                .game
                .events()
                .iter()
                .filter(|(_, event)| is_it(event))
                .count();
        }
        assert_eq!(sounds, usize::from(!falls));
        let at = place(&play, 1);
        assert_near(at.z, 8.0, 0.2);
        assert!(at.x < -1.5, "it is out of the wall: {at}");
    }
}

#[test]
fn ropes_balls_and_rails_hold_what_they_should() {
    let thing = |origin: &'static str| {
        [
            CRATE,
            ("model", "*1"),
            ("origin", origin),
            ("targetname", "a"),
        ]
    };
    let after = |origin: &'static str, joint: Keys, seconds: f64| {
        let mut all = vec![("attach1", "a")];
        all.extend(joint);
        // The name of a class comes first in a map, but nothing depends on it.
        let mut play = play(FAR, Vec::new(), &[(cube(), 30.0)], &[&thing(origin), &all]);
        play.wait(seconds);
        play
    };
    // Hangs 50 below its hook, wherever it began.
    let rope = [
        ("classname", "phys_lengthconstraint"),
        ("origin", "0 0 208"),
        ("attachpoint", "0 0 248"),
        ("addlength", "10"),
    ];
    let play = after("0 0 200", &rope, 1.0);
    assert_near(place(&play, 1).z, 248.0 - 50.0 - 8.0, 0.5);
    // Swings around a point beside it and ends below.
    let ball = [("classname", "phys_ballsocket"), ("origin", "40 0 200")];
    let play = after("0 0 200", &ball, 15.0);
    let at = place(&play, 1);
    assert!(at.distance(dvec3(40.0, 0.0, 160.0)) < 3.0, "{at}");
    // The same, but the angles are limited to 30 degrees.
    let limits = [
        ("classname", "phys_ragdollconstraint"),
        ("origin", "40 0 200"),
        ("xmin", "-30"),
        ("xmax", "30"),
        ("ymin", "-30"),
        ("ymax", "30"),
        ("zmin", "-30"),
        ("zmax", "30"),
    ];
    let play = after("0 0 200", &limits, 10.0);
    assert_near(lean(&play, 1), 30.0, 3.0);
    // Down along the rail and no farther than its end.
    let rail = [
        ("classname", "phys_slideconstraint"),
        ("origin", "0 0 200"),
        ("slideaxis", "30 0 160"),
        ("spawnflags", "2"),
    ];
    let play = after("0 0 200", &rail, 5.0);
    let at = place(&play, 1);
    assert!(at.distance(dvec3(30.0, 0.0, 160.0)) < 1.0, "{at}");
}

/// The beam of d1_canals_07, which has to reach a gate on the other side: 30 tons, 745 units from its hinge. Its
/// `overridescript` says that it loses nothing, and then it gets nearly as high there as it began.
#[test]
fn what_hangs_on_a_joint_loses_only_what_the_map_says() {
    let other_side = |more: Keys| {
        let own = [
            CRATE,
            ("model", "*1"),
            ("origin", "0 0 2000"),
            ("targetname", "beam"),
            ("spawnflags", "32768"),
        ];
        let hinge = [
            ("classname", "phys_ballsocket"),
            ("origin", "551 -207 2456"),
            ("attach1", "beam"),
        ];
        let auto = [
            ("classname", "logic_auto"),
            ("OnMapSpawn", "beam,EnableMotion,,0.1,-1"),
        ];
        let beam = vec![[[-100.0, -14.0, -18.0], [100.0, 14.0, 18.0]]];
        let things = [&[&own, more].concat()[..], &hinge, &auto];
        let mut play = play([4096.0; 3], Vec::new(), &[(beam, 30000.0)], &things);
        play.wait(0.1);
        let from = place(&play, 1);
        assert_near(from.z, 2000.0, 0.1);
        let (mut fastest, mut highest) = (0.0_f64, 0.0_f64);
        let mut last = from;
        for _ in 0..400 {
            play.wait(0.01);
            let now = place(&play, 1);
            fastest = fastest.max((now - last).length() * 100.0);
            last = now;
            if now.x > 700.0 {
                highest = highest.max(now.z);
            }
        }
        (fastest, highest)
    };
    // It falls by 289 units.
    let (fastest, highest) = other_side(&[("overridescript", "drag,0,damping,0")]);
    assert_near(fastest, 636.0, 15.0);
    assert!(highest > 1970.0, "{highest}");
    // Others come to rest some time, and what the map says of the spin alone does not change that.
    for more in [&[][..], &[("overridescript", "rotdamping,0")]] {
        let (fastest, highest) = other_side(more);
        assert!(fastest < 550.0 && highest < 1900.0, "{fastest} {highest}");
    }
}

#[test]
fn a_thing_falls_freely_once_its_last_joint_is_gone() {
    // The first one has two joints.
    let thing = |origin: &'static str, name: &'static str| {
        [
            CRATE,
            ("model", "*1"),
            ("origin", origin),
            ("targetname", name),
            ("spawnflags", "0"),
        ]
    };
    let joint = |origin: &'static str, thing: &'static str, name: &'static str| {
        [
            ("classname", "phys_ballsocket"),
            ("origin", origin),
            ("attach1", thing),
            ("targetname", name),
        ]
    };
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "one,Break,,1,-1"),
        ("OnMapSpawn", "two,Break,,1.5,-1"),
        ("OnMapSpawn", "other,Break,,1.5,-1"),
    ];
    let mut play = play(
        [4096.0; 3],
        Vec::new(),
        &[(cube(), 30.0)],
        &[
            &thing("0 0 2000", "a"),
            &thing("200 0 2000", "b"),
            &joint("0 0 2000", "a", "one"),
            &joint("0 0 2000", "a", "two"),
            &joint("200 0 2000", "b", "other"),
            &auto,
        ],
    );
    play.wait(1.45);
    for number in [1, 2] {
        assert_near(place(&play, number).z, 2000.0, 1.0);
    }
    let heights = [0.55, 0.25, 0.25].map(|seconds| {
        play.wait(seconds);
        [1, 2].map(|number| place(&play, number).z)
    });
    for number in [0, 1] {
        let [first, second, third] = heights.map(|both| both[number]);
        // 700 units a second more in each second. What a joint takes would leave two thirds of it.
        assert_near(
            (second - third) - (first - second),
            700.0 * 0.25 * 0.25,
            2.0,
        );
    }
}

/// It swings on two ropes that are alike. When one of them breaks, the other one still slows it.
#[test]
fn a_joint_that_is_left_still_slows() {
    let swings = |breaks: bool| {
        let block = [
            CRATE,
            ("model", "*1"),
            ("origin", "100 0 300"),
            ("targetname", "a"),
        ];
        let rope = |name: &'static str| {
            [
                ("classname", "phys_lengthconstraint"),
                ("origin", "100 0 300"),
                ("attachpoint", "0 0 300"),
                ("attach1", "a"),
                ("targetname", name),
            ]
        };
        let ropes = [rope("one"), rope("two")];
        let all: Vec<Keys> = vec![&block, &ropes[0], &ropes[1]];
        let mut play = play(FAR, Vec::new(), &[(cube(), 30.0)], &all);
        play.wait(0.2);
        if breaks {
            play.game.signal("two", "Break");
        }
        let mut lowest = f64::MAX;
        play.wait(3.0);
        for _ in 0..300 {
            play.wait(0.01);
            lowest = lowest.min(place(&play, 1).x);
        }
        lowest
    };
    let [both, one] = [false, true].map(swings);
    assert!(both < -5.0, "{both}");
    assert_near(one, both, 2.0);
}

const USE: (&str, &str) = ("OnPhysGunPickup", "x,Lifted,,0,-1");

fn lifted(play: &mut Play, controls: headwater_movement::Controls) -> bool {
    play.step(controls, true);
    play.step(controls, false);
    play.game.is_holding()
}

#[test]
fn hands_lift_what_is_light_enough_and_in_reach() {
    // Straight ahead of the eyes.
    let eyes = PLACEHOLDERS.standing_eyes;
    let at = format!("60 0 {eyes}");
    let thing = |mass: f64, keys: &[(&'static str, &'static str)], walls: Boxes| {
        let mut all = vec![
            CRATE,
            ("model", "*1"),
            ("origin", at.as_str()),
            ("spawnflags", "4096"),
        ];
        all.push(USE);
        all.retain(|(key, _)| !keys.iter().any(|(other, _)| other == key));
        all.extend(keys);
        let mut play = play([0.0; 3], walls, &[(cube(), mass)], &[&all]);
        let is_held = lifted(&mut play, IDLE);
        assert_eq!(play.count("x.lifted()"), usize::from(is_held));
        is_held
    };
    assert!(thing(35.0, &[], Vec::new()));
    assert!(!thing(36.0, &[], Vec::new()));
    assert!(
        !thing(30.0, &[("spawnflags", "12288")], Vec::new()),
        "bit 8192"
    );
    assert!(
        !thing(30.0, &[("spawnflags", "32768")], Vec::new()),
        "frozen"
    );
    let far = format!("{} 0 {eyes}", 100 + 9);
    assert!(!thing(
        30.0,
        &[("origin", Box::leak(far.into_boxed_str()))],
        Vec::new()
    ));
    let wall = vec![[[40.0, -50.0, 0.0], [44.0, 50.0, 100.0]]];
    assert!(!thing(30.0, &[], wall));
}

/// Scenario "Высокое окно склада": a crate 40 high, and from there as high as the player jumps.
#[test]
fn a_crate_put_under_a_window_is_a_step_up_to_it() {
    let crate_ = vec![[[-20.0; 3], [20.0; 3]]];
    let height = 40.0 + PLACEHOLDERS.jump_height - 3.0;
    let sill = vec![
        [[200.0, -200.0, 0.0], [216.0, 200.0, height]],
        [[216.0, -200.0, 0.0], [600.0, 200.0, 70.0]],
    ];
    let at = [
        CRATE,
        ("model", "*1"),
        ("origin", "60 0 20.5"),
        ("targetname", "crate"),
        USE,
    ];
    let climb = |play: &mut Play| {
        play.run(walk(180.0), 0.3);
        for _ in 0..4 {
            play.step(
                headwater_movement::Controls {
                    jump: true,
                    ..walk(0.0)
                },
                false,
            );
            play.run(walk(0.0), 0.8);
        }
        play.player.feet()
    };
    let mut without = play([170.0, 0.0, 0.0], sill.clone(), &[], &[]);
    assert!(climb(&mut without).x < 190.0);
    let mut play = play([0.0; 3], sill, &[(crate_, 25.0)], &[&at]);
    // Looks at it, lifts it, and carries it over the way to the wall.
    assert!(lifted(&mut play, look(35.0, 0.0, 0.0)));
    play.run(look(10.0, 0.0, 0.0), 0.5);
    assert!(place(&play, 1).z > 30.0, "{}", place(&play, 1));
    play.run(look(20.0, 0.0, 1.0), 0.85);
    // It is in front of the player and does not go into the wall.
    let at = place(&play, 1);
    assert!(at.x > play.player.feet().x + 30.0 && at.x < 180.5, "{at}");
    assert!(play.game.is_holding());
    play.press(20.0, 0.0);
    assert!(!play.game.is_holding());
    play.wait(1.5);
    let at = place(&play, 1);
    assert_near(at.z, 20.0, 0.2);
    assert!(at.x > 150.0, "{at}");
    // Up onto the crate, and from there up to the window.
    let feet = climb(&mut play);
    assert!(feet.z > 69.0 && feet.x > 216.0, "{feet}");
}

#[test]
fn a_held_thing_follows_the_look_and_stays_out_of_the_player_until_there_is_room() {
    let at = [
        CRATE,
        ("model", "*1"),
        ("origin", "50 0 40"),
        USE,
        ("OnPhysGunDrop", "x,Put,,0,-1"),
    ];
    let mut play = play([0.0; 3], Vec::new(), &[(cube(), 10.0)], &[&at]);
    assert!(lifted(&mut play, look(50.0, 0.0, 0.0)));
    for yaw in [0.0_f32, 60.0, 120.0, 180.0, 240.0] {
        play.run(look(0.0, yaw, 1.0), 0.6);
        let way = place(&play, 1) - play.player.eyes();
        let ahead = DVec3::new(
            f64::from(yaw).to_radians().cos(),
            f64::from(yaw).to_radians().sin(),
            0.0,
        );
        assert!(way.normalize().dot(ahead) > 0.98, "{way} at {yaw}");
        assert!((25.0..45.0).contains(&way.length()), "{way}");
        // It keeps the side to the player that it had.
        let own = play.seen(1)[0].turn * DVec3::X;
        assert!(own.dot(ahead) > 0.98, "{own}");
    }
    // Put down while the player walks into it: `step` checks that nobody is inside of anything.
    play.step(look(80.0, 240.0, 1.0), true);
    play.run(look(80.0, 240.0, 1.0), 1.0);
    assert_eq!(play.count("x.put()"), 1);
    // Thrown, it goes far.
    let mut other = self::play([0.0; 3], Vec::new(), &[(cube(), 10.0)], &[&at]);
    assert!(lifted(&mut other, look(50.0, 0.0, 0.0)));
    other.run(IDLE, 0.5);
    other.game.wants.attack = true;
    other.wait(2.0);
    assert!(place(&other, 1).x > 200.0, "{}", place(&other, 1));
    assert_eq!(other.count("x.put()"), 1);
    // What the hands hold does not keep the player away from a wall.
    let wall = vec![[[150.0, -300.0, 0.0], [160.0, 300.0, 200.0]]];
    let mut near = self::play([0.0; 3], wall, &[(cube(), 10.0)], &[&at]);
    assert!(lifted(&mut near, look(50.0, 0.0, 0.0)));
    near.run(look(0.0, 0.0, 1.0), 2.0);
    assert!(near.player.feet().x > 133.0, "{}", near.player.feet());
    // The hands open when the thing cannot follow.
    let wall = vec![[[30.0, -300.0, 0.0], [34.0, 300.0, 28.0]]];
    let behind = [CRATE, ("model", "*1"), ("origin", "60 0 8")];
    let mut stuck = self::play([0.0; 3], wall, &[(cube(), 10.0)], &[&behind]);
    assert!(lifted(&mut stuck, look(41.0, 0.0, 0.0)));
    stuck.run(look(89.0, 180.0, 1.0), 2.0);
    assert!(!stuck.game.is_holding());
    // And when it is gone.
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "a,Kill,,0.5,-1"),
    ];
    let mut gone = at.to_vec();
    gone.push(("targetname", "a"));
    let mut play = self::play([0.0; 3], Vec::new(), &[(cube(), 10.0)], &[&gone, &auto]);
    assert!(lifted(&mut play, look(50.0, 0.0, 0.0)));
    play.wait(1.0);
    assert!(!play.game.is_holding());
}

/// `map-physics.md`, 5.4.
#[test]
fn walls_for_the_player_and_walls_for_things() {
    const PLAYERCLIP: u32 = 0x10000;
    let block: Boxes = vec![[[-30.0, -50.0, 0.0], [30.0, 50.0, 100.0]]];
    let thing = [CRATE, ("model", "*1"), ("origin", "0 0 8.5")];
    let barrier = [
        ("classname", "func_clip_vphysics"),
        ("model", "*2"),
        ("origin", "300 0 0"),
    ];
    let mut barrier_with_filter = barrier.to_vec();
    let filter = [
        ("classname", "filter_activator_name"),
        ("targetname", "heavy"),
        ("filtername", "stone"),
    ];
    let falls = |barrier: Keys, name: &'static str| {
        let above = [
            CRATE,
            ("model", "*1"),
            ("origin", "300 0 130"),
            ("targetname", name),
        ];
        let all = [common::floor()].to_vec();
        let mut file = map_of_boxes(
            &[all, cube(), block.clone(), block.clone()],
            &text(&[
                &thing,
                barrier,
                &[("classname", "func_brush"), ("model", "*3")],
                &above,
                &filter,
            ]),
        );
        file.weigh(&[(1, 30.0, "wood")]);
        // The last brush of the map is the one around the first crate.
        *file.lumps[18].last_chunk_mut::<4>().unwrap() = PLAYERCLIP.to_le_bytes();
        let mut play = Play::of_map(&file, [-150.0, 0.0, 0.0], |_| Vec::new(), true);
        play.wait(1.0);
        let at = place(&play, 1);
        assert!(at.distance(dvec3(0.0, 0.0, 8.0)) < 0.1, "{at}");
        play.run(walk(0.0), 2.0);
        assert_near(play.player.feet().x, -30.0 - HALF, 0.1);
        place(&play, 4).z < 50.0
    };
    assert!(!falls(&barrier, "wood"));
    // Only what its filter names is held.
    barrier_with_filter.push(("filtername", "heavy"));
    assert!(falls(&barrier_with_filter, "wood"));
    assert!(!falls(&barrier_with_filter, "stone"));
    // The player walks through it.
    let mut play = play(
        [0.0; 3],
        Vec::new(),
        &[(cube(), 1.0), (block, 1.0)],
        &[&barrier],
    );
    play.run(walk(0.0), 3.0);
    assert!(play.player.feet().x > 400.0);
}

#[test]
fn doors_push_things_and_give_way_to_those_that_are_stuck() {
    let panel: Boxes = vec![[[0.0, 0.0, 0.0], [8.0, 100.0, 100.0]]];
    let door = |forward: &'static str| {
        [
            ("classname", "func_door"),
            ("model", "*2"),
            ("targetname", "door"),
            ("movedir", forward),
            ("speed", "100"),
            ("lip", "0"),
            ("wait", "-1"),
            ("OnBlockedOpening", "x,Blocked,,0,-1"),
        ]
    };
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "door,Open,,0.5,-1"),
    ];
    let crate_ = [CRATE, ("model", "*1"), ("origin", "0 140 8")];
    let run = |walls: Boxes| {
        let models = [(cube(), 30.0), (panel.clone(), 1.0)];
        let mut play = play(FAR, walls, &models, &[&crate_, &door("0 90 0"), &auto]);
        play.wait(3.0);
        play
    };
    // It opens to y 200 and pushes the crate along.
    let free = run(Vec::new());
    assert_near(free.shift(2).y, 100.0, 0.1);
    let y = place(&free, 1).y;
    assert!((207.9..222.0).contains(&y), "{y}");
    assert_eq!(free.count("x.blocked()"), 0);
    // With a wall behind the crate the door has to go back.
    let stuck = run(vec![[[-50.0, 160.0, 0.0], [50.0, 170.0, 100.0]]]);
    assert!(stuck.count("x.blocked()") > 0);
    assert_near(stuck.shift(2).y, 0.0, 0.1);
    let y = place(&stuck, 1).y;
    assert!((145.0..152.1).contains(&y), "{y}");
}

#[test]
fn a_lift_takes_things_up_and_down_and_the_player_on_them() {
    let plate: Boxes = vec![[[-60.0, -60.0, -8.0], [60.0, 60.0, 0.0]]];
    let lift = [
        ("classname", "func_tracktrain"),
        ("model", "*2"),
        ("origin", "0 0 10"),
        ("targetname", "lift"),
        ("target", "low"),
        ("startspeed", "80"),
        ("spawnflags", "1"),
    ];
    let stop = |name: &'static str, next: &'static str, origin: &'static str| {
        [
            ("classname", "path_track"),
            ("targetname", name),
            ("target", next),
            ("origin", origin),
        ]
    };
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "lift,StartForward,,0.5,-1"),
        ("OnMapSpawn", "lift,StartBackward,,5,-1"),
    ];
    let box_ = vec![[[-20.0, -20.0, 0.0], [20.0, 20.0, 30.0]]];
    let crate_ = [CRATE, ("model", "*1"), ("origin", "0 0 11")];
    let mut play = play(
        [0.0, 0.0, 42.0],
        Vec::new(),
        &[(box_, 30.0), (plate, 1.0)],
        &[
            &crate_,
            &lift,
            &stop("low", "high", "0 0 10"),
            &stop("high", "", "0 0 210"),
            &auto,
        ],
    );
    play.wait(4.0);
    assert_near(place(&play, 1).z, 210.0, 0.2);
    assert_near(play.player.feet().z, 240.0, 0.2);
    play.wait(5.0);
    assert_near(place(&play, 1).z, 10.0, 0.2);
    assert_near(play.player.feet().z, 40.0, 0.2);
    assert_eq!(play.game.loose_things()[1], 0);
}

#[test]
fn a_train_carries_things_and_leaves_none_of_them_inside_of_itself() {
    // A wagon with walls in front and behind.
    let wagon: Boxes = vec![
        [[-100.0, -50.0, -8.0], [100.0, 50.0, 0.0]],
        [[-100.0, -50.0, 0.0], [-92.0, 50.0, 80.0]],
        [[92.0, -50.0, 0.0], [100.0, 50.0, 80.0]],
    ];
    let train = [
        ("classname", "func_tracktrain"),
        ("model", "*2"),
        ("origin", "-1500 0 20"),
        ("targetname", "train"),
        ("target", "a"),
        ("startspeed", "400"),
        ("spawnflags", "513"),
    ];
    let stop = |name: &'static str, next: &'static str, origin: &'static str| {
        [
            ("classname", "path_track"),
            ("targetname", name),
            ("target", next),
            ("origin", origin),
        ]
    };
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "train,StartForward,,0.2,-1"),
    ];
    let inside = [CRATE, ("model", "*1"), ("origin", "-1500 0 29")];
    // And one that lies on the way.
    let ahead = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 22"),
        ("spawnflags", "4096"),
    ];
    let mut play = play(
        [-1000.0, 500.0, 0.0],
        Vec::new(),
        &[(cube(), 30.0), (wagon, 1.0)],
        &[
            &inside,
            &ahead,
            &train,
            &stop("a", "b", "-1500 0 20"),
            &stop("b", "", "1500 0 20"),
            &auto,
        ],
    );
    play.wait(12.0);
    let [inside, ahead] = [1, 2].map(|n| place(&play, n));
    assert_near(inside.x, 1500.0, 85.0);
    assert_near(inside.z, 28.0, 0.3);
    assert!(
        ahead.x > 1600.0 || ahead.y.abs() > 58.0 || ahead.z < 12.0,
        "{ahead}"
    );
    assert_eq!(play.game.loose_things()[1], 0);
}

#[test]
fn triggers_notice_things_with_their_bits() {
    let area: Boxes = vec![[[-40.0, -40.0, 0.0], [40.0, 40.0, 60.0]]];
    let seen = |bits: &'static str, flags: &'static str, entities: &[Keys]| {
        let thing = [
            CRATE,
            ("model", "*1"),
            ("origin", "0 0 150"),
            ("targetname", "a"),
            ("spawnflags", flags),
        ];
        let trigger = [
            ("classname", "trigger_multiple"),
            ("model", "*2"),
            ("spawnflags", bits),
            ("OnStartTouch", "x,In,,0,-1"),
            ("OnEndTouch", "x,Out,,0,-1"),
            ("wait", "1"),
        ];
        let mut all: Vec<Keys> = vec![&thing, &trigger];
        all.extend(entities);
        let mut play = play(
            FAR,
            Vec::new(),
            &[(cube(), 30.0), (area.clone(), 1.0)],
            &all,
        );
        play.wait(4.0);
        [play.count("x.in()"), play.count("x.out()")]
    };
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "a,EnableMotion,,0.5,-1"),
    ];
    let gone = [("classname", "logic_auto"), ("OnMapSpawn", "a,Kill,,3,-1")];
    assert_eq!(seen("8", "32768", &[&auto]), [1, 0]);
    assert_eq!(seen("8", "32768", &[&auto, &gone]), [1, 1]);
    assert_eq!(seen("64", "32768", &[&auto]), [1, 0]);
    assert_eq!(seen("1", "32768", &[&auto]), [0, 0]);
    // Debris is no thing for bit 64.
    assert_eq!(seen("64", "49152", &[&auto]), [0, 0]);
    assert_eq!(seen("8", "49152", &[&auto]), [1, 0]);
}

#[test]
fn what_leaves_the_map_is_stopped_and_reported_once() {
    let mut file = map_of_boxes(
        &[vec![[[-100.0, -100.0, -16.0], [100.0, 100.0, 0.0]]], cube()],
        &text(&[
            &[
                CRATE,
                ("model", "*1"),
                ("origin", "300 0 100"),
                ("targetname", "lost"),
            ],
            &[CRATE, ("model", "*1"), ("origin", "0 0 100")],
        ])
        .replacen(
            '}',
            "\"world_mins\" \"-500 -500 -500\"\n\"world_maxs\" \"500 500 500\"\n}",
            1,
        ),
    );
    file.weigh(&[(1, 30.0, "wood")]);
    let mut play = Play::of_map(&file, [0.0; 3], |_| Vec::new(), true);
    play.wait(5.0);
    assert_eq!(play.notes_with("left the map").len(), 1);
    assert!(play.notes_with("left the map")[0].contains("lost"));
    assert!(play.seen(1).is_empty());
    assert_eq!(play.seen(2).len(), 1);
    assert_eq!(play.game.loose_things(), [1, 0]);
}

/// The same steps give the same places, to the last bit.
#[test]
fn a_heap_falls_the_same_way_every_time() {
    let places: Vec<_> = (0..24)
        .map(|n| format!("{} {} {}", n % 3 * 9, n % 2 * 7, 20 + 17 * n))
        .collect();
    let run = || {
        let things: Vec<Vec<_>> = places
            .iter()
            .map(|at| vec![CRATE, ("model", "*1"), ("origin", at.as_str())])
            .collect();
        let things: Vec<Keys> = things.iter().map(Vec::as_slice).collect();
        let mut play = play([-100.0, 0.0, 0.0], Vec::new(), &[(cube(), 30.0)], &things);
        // A heap under somebody who stands on it comes to rest late.
        play.run(walk(0.0), 2.0).wait(8.0);
        let ends: Vec<_> = (1..=things.len()).map(|n| place(&play, n)).collect();
        (ends, play.player.feet(), play.game.loose_things()[1])
    };
    let (ends, feet, moving) = run();
    assert_eq!((ends.clone(), feet, moving), run());
    assert_eq!(moving, 0);
    assert!(ends.iter().all(|end| end.z > 7.5), "{ends:?}");
}

/// What hangs on a lift and is not solid goes along in the simulation too: as soon as it is solid, things
/// meet it where it is seen.
#[test]
fn parts_that_are_not_solid_go_along_with_a_lift() {
    let entities: [&[(&str, &str)]; 3] = [
        &[
            ("classname", "func_movelinear"),
            ("model", "*1"),
            ("targetname", "lift"),
            ("movedir", "-90 0 0"),
            ("movedistance", "300"),
            ("speed", "300"),
        ],
        &[
            ("classname", "func_brush"),
            ("model", "*2"),
            ("targetname", "shelf"),
            ("parentname", "lift"),
            ("StartDisabled", "1"),
        ],
        &[
            ("classname", "func_physbox"),
            ("model", "*3"),
            ("targetname", "block"),
            ("spawnflags", "32768"),
        ],
    ];
    let models = [
        vec![[[-100.0, -100.0, 0.0], [100.0, 100.0, 8.0]]],
        vec![[[200.0, -50.0, 0.0], [300.0, 50.0, 8.0]]],
        vec![[[240.0, -10.0, 500.0], [260.0, 10.0, 520.0]]],
    ];
    let mut play = Play::new([-400.0, 0.0, 0.0], vec![], &models, &entities);
    play.game.signal("lift", "Open");
    play.wait(1.5);
    play.game.signal("shelf", "Enable");
    play.game.signal("block", "EnableMotion");
    play.wait(2.0);
    // The shelf is at 300 now, and the block began at 500.
    assert_near(play.shift(3).z, 308.0 - 500.0, 1.0);
}

/// Scenario "Доски поперёк пути": the strength of the boards stands only in the file of their model. The
/// use key lifts what hands can lift, and two blows of a crowbar meet the rest.
#[test]
fn boards_across_the_way_break_and_crates_are_lifted() {
    let dir = headwater_test_game::temporary();
    let press = |mass: f64, strength: &str, keys: Keys| {
        let mut model = headwater_test_game::crate_model();
        // A board across the way at the height of the eyes.
        let board = [[-2.0, -60.0, 50.0], [2.0, 60.0, 64.0]];
        model.meshes[0].boxes = vec![board];
        model.bodies = vec![board];
        model.matter = Some((mass, strength.to_owned()));
        model.write(dir.path(), headwater_test_game::CRATE);
        let mut all = vec![
            ("classname", "prop_physics"),
            ("model", headwater_test_game::CRATE),
            ("origin", "50 0 0"),
            ("OnBreak", "x,Broken,,0,-1"),
        ];
        all.extend(keys);
        let mut file = map_of_boxes(&[vec![common::floor()]], &text(&[&all]));
        file.weigh(&[]);
        let path = format!("{}/maps/boards.bsp", headwater_test_game::GAME);
        headwater_test_game::write_file(&dir.path().join(path), file.encode());
        let mut game = headwater_files::Game::open(dir.path(), headwater_test_game::GAME).unwrap();
        let map = game.open_map("boards".as_ref()).unwrap();
        let models = headwater_world::models::Models::load(&game, &map);
        let solids = headwater_world::solid::Solids::new(&map, &models);
        assert_eq!([&models.warnings[..], &solids.warnings].concat(), [""; 0]);
        let mut play = Play::of_solids(map, solids, [0.0; 3]);
        play.game.arms = models.arsenal.clone();
        play.press(0.0, 0.0).wait(0.1);
        let is_held = play.game.is_holding();
        let board = play.seen(1)[0].id;
        let mut is_broken = false;
        for _ in 0..if is_held { 0 } else { 2 } {
            assert!(!is_broken, "one blow is not enough");
            let blow = Blow {
                amount: 5.0,
                kind: harm::CLUB,
                from: Some(play.player.eyes()),
                at: Some(DVec3::new(48.0, 0.0, 57.0)),
                by: PLAYER,
            };
            is_broken = play.game.hurt(board, blow);
        }
        let has_passed = play.run(walk(0.0), 1.0).player.feet().x > 60.0;
        assert_eq!(play.count("x.broken()") == 1, play.seen(1).is_empty());
        (play.seen(1).is_empty(), is_held, has_passed)
    };
    const FROZEN: Keys = &[("spawnflags", "8")];
    let thin = "\"base\" \"Plank.Thin\"";
    assert_eq!(press(20.0, thin, FROZEN), (true, false, true));
    // The key `health` of the map means nothing for this class.
    let keys = [("spawnflags", "8"), ("health", "5")];
    assert_eq!(press(20.0, "", &keys), (false, false, false));
    let lifted = press(20.0, thin, &[("spawnflags", "72")]);
    assert!(!lifted.0 && lifted.1);
    // One that is loose breaks as well.
    assert!(press(100.0, thin, &[]).0);
}

/// `map-physics.md`, 4.3.
#[test]
fn things_deep_inside_of_something_wait_for_somebody() {
    let deep = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 2"),
        ("targetname", "a"),
    ];
    let auto = [("classname", "logic_auto"), ("OnMapSpawn", "a,Wake,,1,-1")];
    let mut play = play(FAR, Vec::new(), &[(cube(), 30.0)], &[&deep, &auto]);
    play.wait(0.9);
    // It has moved for one step before that was found out.
    assert_near(place(&play, 1).z, 2.0, 0.5);
    assert_eq!(play.game.loose_things(), [1, 0]);
    // Then it comes out slowly.
    play.wait(0.2);
    assert!(place(&play, 1).z < 5.0);
    play.wait(2.0);
    assert_near(place(&play, 1).z, 8.0, 0.1);
}

/// An axle inside of its bearing: hinge and wall would fight forever.
#[test]
fn a_hinge_wins_against_the_wall_that_its_thing_is_in() {
    let bearing = vec![[[-60.0, -20.0, 40.0], [-5.0, 20.0, 80.0]]];
    let wheel = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 60"),
        ("targetname", "a"),
    ];
    let hinge = [
        ("classname", "phys_hinge"),
        ("origin", "0 0 60"),
        ("hingeaxis", "10 0 60"),
        ("attach1", "a"),
    ];
    let mut play = play(FAR, bearing, &[(cube(), 30.0)], &[&wheel, &hinge]);
    play.wait(1.0);
    assert_eq!(play.game.loose_things(), [1, 0]);
    assert!(place(&play, 1).distance(dvec3(0.0, 0.0, 60.0)) < 0.2);
}

fn stop<'a>(
    name: &'a str,
    next: &'a str,
    origin: &'a str,
    flags: &'a str,
) -> [(&'a str, &'a str); 5] {
    [
        ("classname", "path_track"),
        ("targetname", name),
        ("target", next),
        ("origin", origin),
        ("spawnflags", flags),
    ]
}

#[test]
fn what_hangs_on_a_train_or_lies_on_it_goes_where_it_goes() {
    let plate: Boxes = vec![[[-60.0, -60.0, -8.0], [60.0, 60.0, 0.0]]];
    let train = [
        ("classname", "func_tracktrain"),
        ("model", "*2"),
        ("origin", "0 0 100"),
        ("targetname", "train"),
        ("target", "one"),
        ("startspeed", "100"),
        ("spawnflags", "1"),
    ];
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "train,StartForward,,0.5,-1"),
    ];
    // Below the plate, in the air.
    let hung = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 60"),
        ("parentname", "train"),
    ];
    let lies = [CRATE, ("model", "*1"), ("origin", "20 0 108")];
    // The third stop is somewhere else, and whoever goes there is there at once: the path goes on after it.
    let stops = [
        stop("one", "two", "0 0 100", "0"),
        stop("two", "three", "100 0 100", "0"),
        stop("three", "four", "100 1000 300", "16"),
        stop("four", "", "100 1000 300", "0"),
    ];
    let mut play = play(
        FAR,
        Vec::new(),
        &[(cube(), 30.0), (plate, 1.0)],
        &[
            &hung, &lies, &train, &stops[0], &stops[1], &stops[2], &stops[3], &auto,
        ],
    );
    let ends = |play: &Play| [1, 2, 3].map(|n| place(play, n));
    play.wait(1.2);
    let [hung, lies, train] = ends(&play);
    assert!((60.0..80.0).contains(&train.x), "{train}");
    assert!((hung - train).distance(dvec3(0.0, 0.0, -40.0)) < 1e-6);
    // It has slid a little when the train started.
    let shift = lies - train;
    assert!(
        shift.x > -12.0 && shift.y.abs() < 1.0 && (shift.z - 8.0).abs() < 0.1,
        "{shift}"
    );
    play.wait(2.0);
    let [hung, lies, train] = ends(&play);
    assert!(
        train.distance(dvec3(100.0, 1000.0, 300.0)) < 1e-6,
        "{train}"
    );
    assert!((hung - train).distance(dvec3(0.0, 0.0, -40.0)) < 1e-6);
    let shift = lies - train;
    assert!(
        shift.length() < 60.0 && (shift.z - 8.0).abs() < 0.1,
        "{shift}"
    );
}

/// A screen on a loose television: it cannot give way, so it must not push.
#[test]
fn what_hangs_on_a_thing_does_not_push_it() {
    let screen: Boxes = vec![[[-3.0; 3], [3.0; 3]]];
    let thing = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 30"),
        ("targetname", "tv"),
    ];
    let child = [
        ("classname", "func_brush"),
        ("model", "*2"),
        ("origin", "7 0 30"),
        ("parentname", "tv"),
    ];
    let mut play = play(
        FAR,
        Vec::new(),
        &[(cube(), 30.0), (screen, 1.0)],
        &[&thing, &child],
    );
    play.wait(1.0);
    assert_eq!(play.game.loose_things(), [1, 0]);
    let [tv, screen] = [1, 2].map(|n| place(&play, n));
    assert!(tv.distance(dvec3(0.0, 0.0, 8.0)) < 1.0, "{tv}");
    assert!((screen - tv).distance(DVec3::X * 7.0) < 0.2, "{screen}");
}

/// Debris (bit 16384) never stops the player, also not after a signal took it out of the hands.
#[test]
fn a_signal_opens_the_hands_and_debris_stays_debris() {
    let drops = |flags: &'static str| {
        let thing = [
            CRATE,
            ("model", "*1"),
            ("origin", "50 0 8"),
            ("targetname", "a"),
            ("spawnflags", flags),
            ("OnPhysGunDrop", "x,Put,,0,-1"),
        ];
        let auto = [
            ("classname", "logic_auto"),
            ("OnMapSpawn", "a,ForceDrop,,1,-1"),
        ];
        let models = [(cube(), 10.0)];
        let wall = vec![[[80.0, -50.0, 0.0], [90.0, 50.0, 100.0]]];
        let mut play = play([0.0; 3], wall, &models, &[&thing, &auto]);
        assert!(lifted(&mut play, look(46.0, 0.0, 0.0)));
        play.run(look(10.0, 0.0, 0.0), 2.0);
        assert!(!play.game.is_holding() && play.count("x.put()") == 1);
        assert_near(place(&play, 1).z, 8.0, 0.1);
        // Straight on to the wall, or up onto the crate and over it.
        let heights = (0..15).map(|_| play.run(walk(0.0), 0.1).player.feet().z);
        heights.fold(0.0, f64::max)
    };
    assert_near(drops("16384"), 0.0, 0.1);
    assert_near(drops("0"), 16.0, 0.1);
}

/// And what hangs on it does not come down through the player: `step` checks that.
#[test]
fn what_hangs_on_a_thing_stops_at_the_player() {
    let roof: Boxes = vec![[[-150.0, -40.0, 0.0], [0.0, 40.0, 8.0]]];
    let thing = [
        CRATE,
        ("model", "*1"),
        ("origin", "100 0 120"),
        ("targetname", "a"),
        ("spawnflags", "32768"),
    ];
    let child = [
        ("classname", "func_brush"),
        ("model", "*2"),
        ("origin", "90 0 120"),
        ("parentname", "a"),
    ];
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "a,EnableMotion,,0.2,-1"),
    ];
    let models = [(cube(), 30.0), (roof, 1.0)];
    let mut play = play([0.0; 3], Vec::new(), &models, &[&thing, &child, &auto]);
    play.wait(2.0);
    assert!(place(&play, 2).z > PLACEHOLDERS.standing_height - 0.1);
    play.run(walk(180.0), 1.0).wait(2.0);
    assert!(place(&play, 1).z < 9.0, "{}", place(&play, 1));
}

#[test]
fn things_tell_what_happens_to_them() {
    let thing = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 100"),
        ("targetname", "a"),
        ("spawnflags", "557056"),
        ("health", "20"),
        ("OnMotionEnabled", "x,Free,,0,-1"),
        ("OnAwakened", "x,Awake,,0,-1"),
        ("OnHealthChanged", "x,Health,,0,-1"),
        ("OnBreak", "x,Broken,,0,-1"),
        ("OnPlayerUse", "x,Used,,0,-1"),
    ];
    let auto = [
        ("classname", "logic_auto"),
        ("OnMapSpawn", "a,EnableMotion,,1,-1"),
        ("OnMapSpawn", "a,SetHealth,7,2.5,-1"),
        ("OnMapSpawn", "a,SetHealth,0,3,-1"),
    ];
    let models = [(cube(), 60.0)];
    let mut tells = play([-40.0, 0.0, 0.0], Vec::new(), &models, &[&thing, &auto]);
    tells.wait(2.4);
    let counts = |play: &Play| {
        ["free", "awake", "health", "broken", "used"].map(|what| {
            let of_value = ["", "7", "0"].map(|value| play.count(&format!("x.{what}({value})")));
            of_value.iter().sum::<usize>()
        })
    };
    assert_eq!(counts(&tells), [1, 1, 0, 0, 0]);
    // Too heavy for the hands, but it notices the key.
    tells.press(50.0, 0.0);
    assert_eq!(counts(&tells), [1, 1, 0, 0, 1]);
    tells.wait(0.2);
    assert_eq!(tells.count("x.health(7)"), 1);
    tells.wait(0.5);
    assert_eq!(counts(&tells), [1, 1, 2, 1, 1]);
    assert!(tells.seen(1).is_empty());

    // Bit 4: whoever steps on it breaks it.
    let plate = [
        CRATE,
        ("model", "*1"),
        ("origin", "0 0 8"),
        ("spawnflags", "4"),
    ];
    let mut breaks = play([0.0, 0.0, 40.0], Vec::new(), &models, &[&plate]);
    breaks.wait(0.1);
    assert_eq!(breaks.seen(1).len(), 1);
    breaks.wait(1.0);
    assert!(breaks.seen(1).is_empty());
}

/// How far a cube with this weight goes after a bullet from behind, and whether that breaks it.
fn shot(mass: f64, keys: &[(&'static str, &'static str)]) -> (f64, bool) {
    harmed(harm::BULLET, mass, keys)
}

fn harmed(kind: u32, mass: f64, keys: &[(&'static str, &'static str)]) -> (f64, bool) {
    let mut all = vec![CRATE, ("model", "*1"), ("origin", "0 0 8")];
    all.push(("OnMotionEnabled", "x,Freed,,0,-1"));
    all.extend(keys);
    let mut play = play(FAR, Vec::new(), &[(cube(), mass)], &[&all]);
    play.wait(0.1);
    let id = play.seen(1)[0].id;
    let blow = Blow {
        amount: 5.0,
        kind,
        from: Some(dvec3(-100.0, 0.0, 8.0)),
        at: Some(dvec3(-8.0, 0.0, 8.0)),
        by: PLAYER,
    };
    if play.game.hurt(id, blow) {
        return (0.0, true);
    }
    play.wait(1.0);
    let is_freed = keys.iter().any(|(key, _)| *key == "forcetoenablemotion");
    assert_eq!(play.count("x.freed()"), usize::from(is_freed));
    (place(&play, 1).x, false)
}

#[test]
fn blows_push_light_things_along() {
    let near = |mass: f64, way: f64| {
        let (gone, _) = shot(mass, &[]);
        assert!((gone / way - 1.0).abs() < 0.35, "{gone} for {mass} kg");
    };
    // 50 units per second, and friction stops it with 560 units per second each second.
    near(10.0, 2.2);
    // Nothing gets faster than 300.
    near(1.0, 80.0);
    assert!(shot(300.0, &[]).0 < 0.1);
    assert!(shot(10.0, &[("nodamageforces", "1")]).0 < 0.01);
    assert!(harmed(harm::BLAST, 10.0, &[]).0 > 1.0);
    assert!(harmed(harm::FIRE, 10.0, &[]).0 < 0.01);
    assert!(shot(10.0, &[("spawnflags", "32768")]).0 < 0.01);
    // A blow is a hit that can free a thing, if it is hard enough.
    let weak = shot(
        10.0,
        &[("spawnflags", "32768"), ("forcetoenablemotion", "1000")],
    );
    assert!(weak.0 > 1.0, "{weak:?}");
}

#[test]
fn blows_break_loose_things_unless_only_signals_do() {
    assert!(shot(10.0, &[("health", "5")]).1);
    assert!(!shot(10.0, &[("health", "6")]).1);
    let (gone, is_broken) = shot(10.0, &[("health", "5"), ("spawnflags", "1")]);
    assert!(gone > 1.0 && !is_broken);
}

/// `docs/behaviour/acting.md`, 7.9: Barney does not throw the crowbar by himself. 4 units of strength
/// give 8 kg about 150 units in a second, twice the weight gets half of it, and nothing more than 300. The
/// second push of the same kind changes nothing (`docs/behaviour/map-physics.md`, 2.12).
#[test]
fn a_blast_throws_what_it_names_away_from_itself() {
    let thrown_by = |mass: f64, magnitude: &str, name: &str, [target, radius]: [&str; 2]| {
        let thing = [
            CRATE,
            ("targetname", name),
            ("model", "*1"),
            ("origin", "0 0 300"),
            ("spawnflags", "32768"),
        ];
        let blast = [
            ("classname", "env_physexplosion"),
            ("targetname", "blast"),
            ("targetentityname", target),
            ("radius", radius),
            ("origin", "-40 0 300"),
            ("magnitude", magnitude),
            ("spawnflags", "1"),
        ];
        let signals = [
            ("classname", "logic_auto"),
            ("OnMapSpawn", "thing,EnableMotion,,0.1,-1"),
            ("OnMapSpawn", "other,EnableMotion,,0.1,-1"),
            ("OnMapSpawn", "blast,Explode,,0.1,-1"),
            ("OnMapSpawn", "blast,Explode,,0.11,-1"),
        ];
        let mut play = play(
            FAR,
            Vec::new(),
            &[(cube(), mass)],
            &[&thing, &blast, &signals],
        );
        play.wait(0.13);
        let from = place(&play, 1);
        play.wait(0.1);
        ((place(&play, 1) - from) * 10.0, lean(&play, 1), play)
    };
    let thrown = |mass, magnitude, name| thrown_by(mass, magnitude, name, ["thing", "0"]);
    let (speed, lean, play) = thrown(8.0, "4", "thing");
    assert_near(speed.x, 148.0, 5.0);
    assert!(speed.y.abs() < 5.0 && speed.z.abs() < 100.0, "{speed}");
    assert!(play.notes_with("does nothing").is_empty());
    // It turns a little.
    let turned = play.yaw(1).abs() + lean;
    assert!((0.1..45.0).contains(&turned), "{turned}");
    assert_near(thrown(16.0, "4", "thing").0.x, 74.0, 4.0);
    assert_near(thrown(8.0, "4000", "thing").0.x, 300.0, 9.0);
    assert_near(thrown(5000.0, "99926666", "thing").0.x, 300.0, 9.0);
    // Others are not meant.
    assert_near(thrown(8.0, "4", "other").0.x, 0.0, 1.0);
    // Without a name everything near is meant. It is 40 units away.
    for (whom, pushes) in [
        (["", "0"], true),
        (["", "50"], true),
        (["", "30"], false),
        (["thing", "50"], true),
        (["thing", "30"], false),
    ] {
        let speed = thrown_by(8.0, "4", "thing", whom).0.x;
        assert_near(speed, if pushes { 148.0 } else { 0.0 }, 5.0);
    }
}

/// The swings of `d1_trainstation_02` (`docs/behaviour/map-physics.md`, 2.12): a little push makes what hangs on
/// ropes swing by 11 degrees, though it weighs 240 kg. Without a rope it hardly moves.
#[test]
fn a_little_push_makes_a_swing_swing() {
    let farthest = |rope: Keys| {
        let seat = [
            CRATE,
            ("targetname", "seat"),
            ("model", "*1"),
            ("origin", "0 0 300"),
            ("spawnflags", "0"),
        ];
        let push = [
            ("classname", "env_physexplosion"),
            ("targetname", "push"),
            ("targetentityname", "seat"),
            ("origin", "-110 0 300"),
            ("magnitude", "0.25"),
        ];
        let auto = [
            ("classname", "logic_auto"),
            ("OnMapSpawn", "push,Explode,,0.1,-1"),
        ];
        let floor: Boxes = vec![[[-60.0, -60.0, 280.0], [60.0, 60.0, 292.0]]];
        let walls = if rope.is_empty() { floor } else { Vec::new() };
        let things = [&seat[..], &push, &auto, rope];
        let things: Vec<_> = things.into_iter().filter(|own| !own.is_empty()).collect();
        let mut play = play(FAR, walls, &[(cube(), 240.0)], &things);
        let from = place(&play, 1);
        let ways = (0..300).map(|_| {
            play.wait(0.01);
            (place(&play, 1).x - from.x).abs()
        });
        ways.fold(0.0, f64::max)
    };
    let rope = [
        ("classname", "phys_lengthconstraint"),
        ("origin", "0 0 412"),
        ("attachpoint", "0 0 308"),
        ("attach2", "seat"),
    ];
    assert_near(farthest(&rope), 19.0, 4.0);
    assert!(farthest(&[]) < 1.0);
}

/// `docs/behaviour/map-logic.md`, 3.14: whatever has a weight falls when it is let go, also because what held
/// it is broken.
#[test]
fn a_loose_thing_hangs_until_it_is_let_go() {
    for signal in ["thing,ClearParent,,1,-1", "hook,Break,,1,-1"] {
        hangs_until(signal);
    }
}

fn hangs_until(signal: &str) {
    let thing = [
        CRATE,
        ("targetname", "thing"),
        ("parentname", "hook"),
        ("model", "*1"),
        ("origin", "0 0 100"),
    ];
    let hook = [
        ("classname", "func_breakable"),
        ("targetname", "hook"),
        ("model", "*1"),
        ("origin", "0 0 200"),
    ];
    let signals = [("classname", "logic_auto"), ("OnMapSpawn", signal)];
    let mut play = play(
        FAR,
        Vec::new(),
        &[(cube(), 10.0)],
        &[&thing, &hook, &signals],
    );
    play.wait(0.9);
    assert_near(place(&play, 1).z, 100.0, 1e-6);
    play.wait(2.0);
    assert_near(place(&play, 1).z, 8.0, 0.3);
}

/// Whoever stands with the corners on three crates of one height weighs on one of them, and all come to rest.
/// When the weight went from one to the other in each step they never did, and two of them sank into the floor
/// as soon as the third one slept.
#[test]
fn crates_below_somebody_come_to_rest_on_the_floor() {
    let places = ["-20 -4 8", "0 -17 8", "-21 17 8"];
    let things = places.map(|at| [CRATE, ("model", "*1"), ("origin", at)]);
    let things: Vec<Keys> = things.iter().map(|own| &own[..]).collect();
    let mut play = play([0.0, 0.0, 16.0], Vec::new(), &[(cube(), 30.0)], &things);
    for _ in 0..12 {
        play.wait(1.0);
        for n in 1..=3 {
            assert!(place(&play, n).z > 7.9, "{n}: {}", place(&play, n));
        }
    }
    assert!(play.player.feet().z > 15.9);
    assert_eq!(play.game.loose_things(), [3, 0]);
}
