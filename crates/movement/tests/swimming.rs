//! Scenarios of `openspec/changes/living-map/specs/swimming/spec.md` in small pools, with two different
//! tables of numbers: nobody has measured the real ones yet.

use glam::{DVec3, dvec3};
use headwater_movement::{Collision, Controls, Numbers, PLACEHOLDERS, Player, TICK, Water};

const OTHER: Numbers = Numbers {
    standing_height: 95.0,
    crouched_height: 33.0,
    standing_eyes: 80.0,
    crouched_eyes: 20.0,
    wading_depth: 55.0,
    swimming_speed: 240.0,
    sinking_speed: 35.0,
    dry_eyes: 6.0,
    highest_edge: 50.0,
    edge_reach: 30.0,
    edge_time: 0.5,
    ..PLACEHOLDERS
};
const TABLES: [Numbers; 2] = [PLACEHOLDERS, OTHER];

/// The surface is at height 0.
const DEEP: f64 = -700.0;

fn cuboid(min: [f64; 3], max: [f64; 3]) -> Vec<DVec3> {
    let corner = |n: usize| DVec3::from([0, 1, 2].map(|axis| [min, max][n >> axis & 1][axis]));
    (0..8).map(corner).collect()
}

struct Pool {
    world: Collision,
    player: Player,
    water: Water,
}

impl Pool {
    /// A bottom and more pieces. The player starts without any speed.
    fn new(numbers: Numbers, feet: DVec3, pieces: &[Vec<DVec3>]) -> Self {
        let far = 2000.0;
        let mut all = vec![cuboid([-far, -far, DEEP - 16.0], [far, far, DEEP])];
        all.extend_from_slice(pieces);
        Self {
            world: Collision::new(all),
            player: Player::new(numbers, feet),
            water: Water {
                surface: 0.0,
                flow: DVec3::ZERO,
            },
        }
    }

    fn tick(&mut self, controls: Controls) {
        let feet = self.player.feet();
        self.player.water = (feet.z < self.water.surface).then_some(self.water);
        self.player.tick(&controls, &self.world);
        let feet = self.player.feet();
        assert!(
            self.world.is_free(self.player.body(), feet),
            "inside at {feet}"
        );
    }

    fn run(&mut self, controls: Controls, seconds: f64) -> DVec3 {
        let before = self.player.feet();
        for _ in 0..(seconds / TICK.as_secs_f64()).round() as usize {
            self.tick(controls);
        }
        self.player.feet() - before
    }

    fn is_dry(&self) -> bool {
        self.player.eyes().z > self.water.surface
    }
}

const IDLE: Controls = Controls {
    walk: [0.0; 2],
    is_fast: false,
    jump: false,
    crouch: false,
    up: 0.0,
    look: [0.0; 2],
};

/// Forwards along x with this pitch, and up or down.
fn swim(pitch: f32, up: f32) -> Controls {
    Controls {
        walk: [1.0, 0.0],
        look: [pitch, 0.0],
        up,
        jump: up > 0.0,
        crouch: up < 0.0,
        ..IDLE
    }
}

#[track_caller]
fn assert_near(value: f64, expected: f64, tolerance: f64) {
    assert!(
        (value - expected).abs() <= tolerance,
        "{value} is not {expected}"
    );
}

#[test]
fn one_swims_where_one_looks() {
    for numbers in TABLES {
        let speed = numbers.swimming_speed;
        let start = dvec3(0.0, 0.0, -350.0);
        let way = |controls: Controls| {
            let mut pool = Pool::new(numbers, start, &[]);
            pool.run(controls, 0.5);
            assert!(pool.player.is_swimming() && !pool.player.is_on_floor());
            pool.run(controls, 0.5) * 2.0
        };
        let level = way(swim(0.0, 0.0));
        assert_near(level.x, speed, 0.02 * speed);
        assert_near(level.z, 0.0, 0.1);
        let down = way(swim(30.0, 0.0));
        assert_near(down.length(), speed, 0.02 * speed);
        assert_near(down.z, -speed / 2.0, 0.02 * speed);
        assert_near(way(swim(-30.0, 0.0)).z, speed / 2.0, 0.02 * speed);
        // The keys for jumping and crouching, and running makes nobody faster.
        for up in [1.0, -1.0] {
            let controls = Controls {
                walk: [0.0; 2],
                is_fast: true,
                ..swim(0.0, up)
            };
            let way = way(controls);
            assert_near(way.z, f64::from(up) * speed, 0.02 * speed);
        }
        assert_near(way(IDLE).z, -numbers.sinking_speed, 0.5);
    }
}

#[test]
fn whoever_swims_at_the_surface_has_air() {
    for numbers in TABLES {
        // Looking down a little is no wish to dive.
        for controls in [swim(0.0, 0.0), swim(10.0, 0.0), swim(-40.0, 0.0)] {
            let mut pool = Pool::new(numbers, dvec3(0.0, 0.0, -150.0), &[]);
            pool.run(swim(0.0, 1.0), 2.0);
            for _ in 0..300 {
                pool.tick(controls);
                assert!(pool.is_dry());
                // Nobody jumps out like a dolphin either.
                assert_near(pool.player.eyes().z, numbers.dry_eyes, 1.0);
            }
            assert!(pool.player.feet().x > 300.0);
            pool.run(swim(60.0, 0.0), 1.0);
            assert!(!pool.is_dry());
        }
        // Without any key one goes down.
        let mut pool = Pool::new(numbers, dvec3(0.0, 0.0, -150.0), &[]);
        pool.run(swim(0.0, 1.0), 2.0);
        pool.run(IDLE, 1.0);
        assert!(!pool.is_dry());
    }
}

#[test]
fn shallow_water_only_makes_slower() {
    for numbers in TABLES {
        let speed = |depth: f64, controls: Controls| {
            let bottom = cuboid([-900.0, -100.0, DEEP], [900.0, 100.0, -depth]);
            let mut pool = Pool::new(numbers, dvec3(0.0, 0.0, 0.1 - depth), &[bottom]);
            pool.run(controls, 1.0);
            assert!(pool.player.is_on_floor() && !pool.player.is_swimming());
            let speed = pool.run(controls, 1.0).x;
            let jump = Controls { jump: true, ..IDLE };
            pool.tick(jump);
            pool.run(IDLE, 0.3);
            assert!(
                pool.player.feet().z > -depth + 30.0,
                "a jump is the usual one"
            );
            speed
        };
        let walks = swim(0.0, 0.0);
        let runs = Controls {
            is_fast: true,
            ..walks
        };
        // From the usual speed at the shore evenly down to that of swimming.
        for share in [0.0, 0.25, 0.5, 0.99] {
            let expected = numbers.run_speed * (1.0 - share) + numbers.swimming_speed * share;
            assert_near(speed(share * numbers.wading_depth, runs), expected, 1.0);
        }
        assert_near(speed(-5.0, runs), numbers.run_speed, 1.0);
        // Whoever is no faster than a swimmer is not held up.
        let deep = 0.9 * numbers.wading_depth;
        assert_near(speed(deep, walks), numbers.walk_speed, 1.0);
    }
}

/// Down a slope into deep water and up the one on the other side, with the same key all the time.
#[test]
fn banks_lead_into_the_water_and_out_of_it() {
    for numbers in TABLES {
        let bank = |x: f64, to: f64| {
            let side = |y: f64| [dvec3(x, y, 40.0), dvec3(to, y, DEEP), dvec3(x, y, DEEP)];
            [side(-300.0), side(300.0)].concat()
        };
        let pieces = [bank(-800.0, 400.0), bank(1200.0, 420.0)];
        let mut pool = Pool::new(numbers, dvec3(-780.0, 0.0, 45.0), &pieces);
        pool.run(IDLE, 0.5);
        assert!(pool.player.is_on_floor());
        let (mut swum, mut wet) = (0, 0);
        for _ in 0..2500 {
            pool.tick(swim(0.0, 0.0));
            swum += usize::from(pool.player.is_swimming());
            wet += usize::from(!pool.is_dry());
            if pool.player.feet().x > 1185.0 {
                break;
            }
        }
        assert!(swum > 100 && !pool.player.is_swimming(), "{swum}");
        // A splash into the face is all.
        assert!(wet < 20, "{wet}");
        assert!(pool.player.is_on_floor() && pool.player.feet().z > 10.0);
        assert_eq!(pool.player.body().height, numbers.standing_height);
    }
}

/// A wall ahead that ends at this height above the water, with a ceiling so far above it.
fn before_an_edge(numbers: Numbers, height: f64, ceiling: Option<f64>) -> Pool {
    let mut pieces = vec![cuboid([100.0, -300.0, DEEP], [400.0, 300.0, height])];
    pieces.extend(ceiling.map(|above| {
        let bottom = height + above;
        cuboid([100.0, -300.0, bottom], [400.0, 300.0, bottom + 50.0])
    }));
    let mut pool = Pool::new(numbers, dvec3(0.0, 0.0, -100.0), &pieces);
    pool.run(swim(0.0, 1.0), 2.0);
    pool
}

/// Scenario "Высокий край".
#[test]
fn a_high_edge_leads_out_of_the_water() {
    for numbers in TABLES {
        for height in [-10.0, 0.0, 20.0, 49.0, numbers.highest_edge] {
            let mut pool = before_an_edge(numbers, height, None);
            pool.run(swim(0.0, 1.0), 1.0);
            let feet = pool.player.feet();
            assert!(feet.x > 90.0, "{height}: {feet}");
            pool.run(IDLE, 0.5);
            assert!(pool.player.is_on_floor() && !pool.player.is_swimming());
            assert_near(pool.player.feet().z, height, 0.2);
            assert_eq!(pool.player.body().height, numbers.standing_height);
        }
        // A walkway that hangs in the air above the head.
        let walkway = cuboid(
            [100.0, -300.0, numbers.highest_edge - 16.0],
            [400.0, 300.0, numbers.highest_edge - 8.0],
        );
        let mut pool = Pool::new(numbers, dvec3(70.0, 0.0, -60.0), &[walkway]);
        pool.run(
            Controls {
                walk: [0.0; 2],
                ..swim(0.0, 1.0)
            },
            1.0,
        );
        while pool.player.is_swimming() {
            pool.tick(swim(0.0, 1.0));
        }
        pool.run(IDLE, 0.8);
        assert_near(pool.player.feet().z, numbers.highest_edge - 8.0, 0.2);
        // The edge of the pit of `d1_canals_03` reaches a little over the water.
        let lip = cuboid([94.0, -300.0, 32.0], [400.0, 300.0, 40.0]);
        let wall = cuboid([100.0, -300.0, DEEP], [400.0, 300.0, 40.0]);
        let mut pool = Pool::new(numbers, dvec3(0.0, 0.0, -60.0), &[wall, lip]);
        // Against the wall, and the head is below the lip.
        pool.run(swim(0.0, 0.0), 2.0);
        for _ in 0..300 {
            if pool.player.is_swimming() {
                pool.tick(swim(0.0, 1.0));
            }
        }
        pool.run(IDLE, 0.8);
        assert!(pool.player.is_on_floor());
        assert_near(pool.player.feet().z, 40.0, 0.2);
        let mut pool = before_an_edge(numbers, numbers.highest_edge + 3.0, None);
        pool.run(swim(0.0, 1.0), 2.0);
        assert!(pool.player.is_swimming() && pool.is_dry());
        // Swimming against an edge alone does not lift anybody either.
        let mut pool = before_an_edge(numbers, 20.0, None);
        // The first two seconds have already got the player out.
        pool.run(IDLE, 0.1);
        assert!(!pool.player.is_swimming());
        let wall = cuboid([100.0, -300.0, DEEP], [400.0, 300.0, 20.0]);
        let mut pool = Pool::new(numbers, dvec3(0.0, 0.0, -40.0), &[wall]);
        pool.run(swim(0.0, 0.0), 3.0);
        assert!(pool.player.is_swimming());
    }
}

/// Scenario "Нет места".
#[test]
fn without_room_above_an_edge_one_stays_in_the_water() {
    for numbers in TABLES {
        let mut pool = before_an_edge(numbers, 30.0, Some(numbers.crouched_height - 2.0));
        pool.run(swim(0.0, 1.0), 3.0);
        assert!(pool.player.is_swimming() && pool.player.feet().x < 100.0);
        // With a little more one gets there, and cannot stand up.
        let mut pool = before_an_edge(numbers, 30.0, Some(numbers.crouched_height + 2.0));
        pool.run(swim(0.0, 1.0), 1.0);
        pool.run(swim(0.0, 0.0), 1.0);
        assert!(!pool.player.is_swimming() && pool.player.feet().x > 100.0);
        assert_eq!(pool.player.body().height, numbers.crouched_height);
    }
}

#[test]
fn the_player_goes_with_the_water() {
    for numbers in TABLES {
        // It rises, and lifts whoever does nothing against sinking faster than this.
        let mut pool = Pool::new(numbers, dvec3(0.0, 0.0, -100.0), &[]);
        pool.run(swim(0.0, 1.0), 2.0);
        pool.water.flow = DVec3::Z * 40.0;
        let hold = Controls {
            walk: [0.0; 2],
            ..swim(0.0, 1.0)
        };
        let before = pool.player.feet().z;
        for _ in 0..300 {
            pool.water.surface += 0.4;
            pool.tick(hold);
            assert!(pool.is_dry());
        }
        assert_near(pool.player.feet().z - before, 120.0, 1.0);
        // It falls and leaves nobody in the air.
        pool.water.flow = DVec3::Z * -40.0;
        for _ in 0..300 {
            pool.water.surface -= 0.4;
            pool.tick(hold);
        }
        assert_near(
            pool.player.eyes().z,
            pool.water.surface + numbers.dry_eyes,
            2.0,
        );
        // Also if it is lower all of a sudden.
        pool.water.flow = DVec3::ZERO;
        pool.water.surface -= 12.0;
        pool.run(hold, 0.5);
        assert_near(
            pool.player.eyes().z,
            pool.water.surface + numbers.dry_eyes,
            0.5,
        );
        // Against a current one gets on slowly, and without a key it takes one along.
        pool.water.flow = DVec3::X * -100.0;
        pool.run(swim(0.0, 0.0), 1.0);
        let way = pool.run(swim(0.0, 0.0), 1.0).x;
        assert_near(way, numbers.swimming_speed - 100.0, 5.0);
        pool.run(IDLE, 1.0);
        assert_near(pool.run(IDLE, 1.0).x, -100.0, 2.0);
    }
}

#[test]
fn a_fall_into_the_water_ends_there() {
    for numbers in TABLES {
        let mut pool = Pool::new(numbers, dvec3(0.0, 0.0, 600.0), &[]);
        while pool.player.water.is_none() {
            pool.tick(IDLE);
        }
        assert!(pool.player.velocity().z < -700.0);
        pool.run(IDLE, 1.0);
        assert!(pool.player.is_swimming());
        assert_near(pool.player.velocity().z, -numbers.sinking_speed, 1.0);
        assert!(pool.player.feet().z > -200.0, "{}", pool.player.feet());
    }
}

/// A ladder that begins below the water and ends above it, as the one in the pool of `d1_canals_03`.
#[test]
fn a_ladder_leads_out_of_deep_water() {
    for numbers in TABLES {
        let wall = cuboid([100.0, -300.0, DEEP], [400.0, 300.0, 70.0]);
        for from in [-150.0, -30.0] {
            let mut pool = Pool::new(numbers, dvec3(0.0, 0.0, from), std::slice::from_ref(&wall));
            pool.world.ladders = vec![[dvec3(84.0, 0.0, -160.0), dvec3(84.0, 0.0, 70.0)]];
            pool.run(swim(0.0, 0.0), 4.0);
            pool.run(IDLE, 0.5);
            let feet = pool.player.feet();
            assert!(pool.player.is_on_floor() && feet.x > 90.0, "{feet}");
            assert_near(feet.z, 70.0, 0.2);
        }
    }
}

/// One can let go of a ladder below water and swim away from it.
#[test]
fn a_ladder_below_water_lets_go() {
    for numbers in TABLES {
        let mut pool = Pool::new(numbers, dvec3(0.0, 0.0, -150.0), &[]);
        pool.world.ladders = vec![[dvec3(84.0, 0.0, -300.0), dvec3(84.0, 0.0, 70.0)]];
        while !pool.player.is_on_ladder() {
            pool.tick(swim(0.0, 0.0));
        }
        pool.tick(Controls {
            jump: true,
            ..swim(0.0, 0.0)
        });
        let away = swim(0.0, 0.0);
        pool.run(away, 1.0);
        assert!(pool.player.is_swimming() && !pool.player.is_on_ladder());
        assert!(pool.player.feet().x > 160.0, "{}", pool.player.feet());
        // Back again it holds as before.
        pool.run(
            Controls {
                look: [0.0, 180.0],
                ..away
            },
            1.5,
        );
        assert!(pool.player.is_on_ladder());
    }
}

/// Whatever anybody does among walls, ledges and ceilings: nobody ends up inside of something.
#[test]
fn nobody_swims_into_a_wall() {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = |low: f64, high: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        low + (high - low) * ((state >> 11) as f64 / (1_u64 << 53) as f64)
    };
    let mut edges = 0;
    for round in 0..60 {
        let mut pieces = Vec::new();
        for _ in 0..25 {
            let low = [
                random(-300.0, 300.0),
                random(-300.0, 300.0),
                random(-200.0, 80.0),
            ];
            let size = [random(8.0, 200.0), random(8.0, 200.0), random(4.0, 120.0)];
            pieces.push(cuboid(low, [0, 1, 2].map(|axis| low[axis] + size[axis])));
        }
        let mut pool = Pool::new(TABLES[round % 2], dvec3(0.0, 0.0, -100.0), &pieces);
        pool.player.stop_flying(&pool.world);
        for _ in 0..40 {
            let controls = Controls {
                walk: [random(-0.3, 1.0) as f32, random(-1.0, 1.0) as f32],
                look: [random(-80.0, 80.0) as f32, random(-180.0, 180.0) as f32],
                up: random(-1.0, 2.0).clamp(-1.0, 1.0) as f32,
                ..IDLE
            };
            let was_swimming = pool.player.is_swimming();
            pool.run(controls, 0.4);
            edges += usize::from(was_swimming && pool.player.is_on_floor());
        }
    }
    assert!(edges > 20, "{edges}");
}
