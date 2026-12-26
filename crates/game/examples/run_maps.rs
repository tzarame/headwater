//! Runs the logic and the physics of maps without a window and without anybody walking, to find panics,
//! endless work, growing memory, things that never come to rest, and enemies that end up in a wall or
//! below the floor. Nothing harms the player. Needs an installed game and changes nothing in it.
//!
//! cargo run --release -p headwater-game --example run_maps -- <GAME_FOLDER> <GAME> <SECONDS> <MAP>... [visit]
//!
//! visit: all that templates hold is there from the start, and the player is put near one enemy after
//! another, for a share of the time each.

use std::collections::BTreeMap;
use std::rc::Rc;

use glam::{DVec3, IVec3};
use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_game::{Event, Game as Logic, Kit, PLAYER};
use headwater_movement::{Body, Controls, PLACEHOLDERS, Player, Who};
use headwater_world::models::Models;
use headwater_world::placement;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

#[path = "common/clock.rs"]
mod clock;

/// Each map is played so many times. The steps are always the same, so the shortest time of each is
/// that with the fewest other programs in between.
const PASSES: usize = 3;

/// What came out of playing a map once.
struct Report {
    /// Microseconds of each step.
    times: Vec<u128>,
    /// How many enemies there are at the end, and where everything is, exactly.
    enemies: usize,
    ends: BTreeMap<u32, DVec3>,
    /// Loose things at the start, those of them that move then and at the end, and the last step in
    /// which one did.
    loose: [usize; 2],
    moving: Vec<String>,
    last_move: usize,
    /// How many things are farther than 64 units from where they were.
    gone_far: usize,
    /// Those in a wall at the start and at the end.
    stuck: [Vec<(&'static str, IVec3)>; 2],
    happened: BTreeMap<&'static str, usize>,
    /// Things, signals and MiB.
    counts: Vec<([usize; 2], usize)>,
    warnings: Vec<String>,
    notes: Vec<String>,
}

/// Memory of this program in MiB, 0 where the system does not tell it this way.
fn memory() -> usize {
    let pages = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages = pages
        .split(' ')
        .nth(1)
        .and_then(|n| n.parse::<usize>().ok());
    (pages.unwrap_or_default() * 4096) >> 20
}

fn places(logic: &Logic) -> BTreeMap<u32, DVec3> {
    let placed = logic.placed(1.0);
    placed.map(|thing| (thing.id, thing.origin)).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, seconds, maps @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let does_visit = maps.last().is_some_and(|last| last == "visit");
    let maps = &maps[..maps.len() - usize::from(does_visit)];
    let steps = seconds.parse::<usize>().unwrap() * 100;
    let mut game = Game::open(folder.as_ref(), name).unwrap();
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    for name in maps {
        let map = match game.open_map(name.as_ref()) {
            Ok(mut map) => {
                if does_visit {
                    map.entities.retain(|own| own.class() != b"point_template");
                }
                headwater_world::items::add_patterns(&mut map);
                headwater_world::pieces::add_patterns(&game, &mut map);
                headwater_world::talk::add_scenes(&game, &mut map);
                Rc::new(map)
            }
            Err(error) => {
                println!("{name}: not read, {error}");
                continue;
            }
        };
        let models = Models::load(&game, &map);
        let timing = || Timing::load(&game, &map, &models);
        let run = || play(name, &map, &models, timing(), steps, does_visit);
        let mut report = run();
        for _ in 1..PASSES {
            let other = run();
            assert_eq!(report.ends, other.ends, "{name}: not the same again");
            for (time, other) in report.times.iter_mut().zip(other.times) {
                *time = other.min(*time);
            }
        }
        for note in report.notes {
            *unknown.entry(note).or_default() += 1;
        }
        let total: u128 = report.times.iter().sum();
        let slowest = report
            .times
            .iter()
            .enumerate()
            .max_by_key(|(_, time)| **time);
        let (step, time) = slowest.unwrap();
        println!(
            "{name}: steps {:.0} us, slowest {time} us at {:.2} s, enemies {}, {:?}, things, signals \
             and MiB {:?}, {:?}",
            total as f64 / steps as f64,
            step as f64 / 100.0,
            report.enemies,
            report.happened,
            report.counts,
            report.warnings
        );
        let [things, moving] = report.loose;
        println!(
            "    loose {things}, moving at the start {moving}, at the end {:?}, last move at {:.1} s, \
             farther than 64 units {}",
            report.moving,
            report.last_move as f64 / 100.0,
            report.gone_far
        );
        let [before, after] = report.stuck;
        println!("    in a wall at the start {before:?}, at the end {after:?}");
    }
    let mut unknown: Vec<_> = unknown.into_iter().collect();
    unknown.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    for (note, count) in unknown {
        println!("{count:>4} maps  {note}");
    }
}

fn play(
    name: &str,
    map: &Rc<Map>,
    models: &Models,
    timing: Timing,
    steps: usize,
    does_visit: bool,
) -> Report {
    let start = placement::start(map).map_or(DVec3::ZERO, |(feet, _)| feet.as_dvec3());
    let mut logic = Logic::new(map.clone(), Solids::new(map, models), true);
    logic.learn(timing);
    logic.arms = models.arsenal.clone();
    let mut player = Player::new(PLACEHOLDERS, start);
    player.stop_flying(&logic.world);
    let bottom = logic.world.bottom().unwrap_or(f64::NEG_INFINITY);
    let hosts: Vec<_> = logic.enemies().map(|own| (own.1, own.2)).collect();
    let stay = (steps / hosts.len().max(1)).max(1);
    let mut report = Report {
        times: Vec::new(),
        enemies: 0,
        ends: BTreeMap::new(),
        loose: logic.loose_things(),
        moving: Vec::new(),
        last_move: 0,
        gone_far: 0,
        stuck: [stuck(&mut logic), Vec::new()],
        happened: BTreeMap::new(),
        counts: Vec::new(),
        warnings: Vec::new(),
        notes: Vec::new(),
    };
    let first = places(&logic);
    for step in 0..steps {
        if does_visit && step % stay == 0 {
            let host = hosts.get(step / stay).copied();
            host.iter()
                .for_each(|host| visit(&logic, &mut player, *host));
        }
        logic.kit.health = Kit::default().health;
        report.times.push(clock::cost(|| {
            logic.tick(&mut player, &Controls::default(), false);
        }));
        // Nobody goes anywhere here.
        logic.exit = None;
        if logic.loose_things()[1] > 0 {
            report.last_move = step;
        }
        for (id, event) in logic.events() {
            let what = match event {
                Event::Hurt(_) => "blows",
                Event::Plays(sound) if *id != PLAYER && sound.ends_with(".Die") => "deaths",
                Event::Plays(sound) if *id != PLAYER && sound.ends_with(".Alert") => "alerts",
                Event::Plays(sound) if sound.ends_with("Zombie.Swat") => "swats",
                _ => continue,
            };
            *report.happened.entry(what).or_default() += 1;
        }
        for (_, class, feet, _) in logic.enemies() {
            let is_fine = feet.is_finite() && feet.z >= bottom;
            assert!(is_fine, "{name}: {class} at {feet}");
        }
        let (body, feet) = (player.body(), player.feet());
        assert!(feet.is_finite());
        assert!(
            player.is_apart() || logic.world.is_free(body, feet),
            "{name}: {feet}"
        );
        if step % (steps / 4).max(1) == 0 || step + 1 == steps {
            report.counts.push((logic.counts(), memory()));
        }
    }
    report.enemies = logic.enemies().count();
    report.ends = places(&logic);
    assert!(report.ends.values().all(|place| place.is_finite()));
    let gone =
        |(id, to): &(&u32, &DVec3)| first.get(id).is_some_and(|from| from.distance(**to) > 64.0);
    report.gone_far = report.ends.iter().filter(gone).count();
    let moving = logic.moving_things();
    report.moving = moving
        .map(|(name, place, speed)| format!("{name} at {place:.0}, {speed:.2} units/s"))
        .collect();
    report.stuck[1] = stuck(&mut logic);
    report.notes = std::mem::take(&mut logic.notes);
    report.warnings = std::mem::take(&mut logic.warnings);
    report
}

/// Enemies that are in a wall. Maps put some of them there, for example those that a script leads out.
fn stuck(logic: &mut Logic) -> Vec<(&'static str, IVec3)> {
    let enemies: Vec<_> = logic.enemies().collect();
    // Walls that only stop the player are none for them.
    logic.world.set_who(Who::Thing);
    let stuck = in_walls(logic, &enemies);
    logic.world.set_who(Who::Player);
    stuck
}

fn in_walls(
    logic: &mut Logic,
    enemies: &[(u32, &'static str, DVec3, Body)],
) -> Vec<(&'static str, IVec3)> {
    logic.without_people(|logic| {
        // Light things are no walls: they are pushed aside.
        let light = logic.yielding();
        light.iter().for_each(|n| logic.world.set_solid(*n, false));
        // Barnacles hang in the ceiling.
        let is_stuck = |own: &&(_, &str, DVec3, _)| {
            own.1 != "npc_barnacle" && !logic.world.is_free(own.3, own.2)
        };
        let stuck = enemies.iter().filter(is_stuck);
        let stuck = stuck.map(|own| (own.1, own.2.as_ivec3())).collect();
        light.iter().for_each(|n| logic.world.set_solid(*n, true));
        stuck
    })
}

/// Puts the player on the floor near an enemy, or right below a barnacle.
fn visit(logic: &Logic, player: &mut Player, (class, host): (&str, DVec3)) {
    let body = player.body();
    if class == "npc_barnacle" {
        let from = host - DVec3::Z * (body.height + 50.0);
        let way = DVec3::NEG_Z * 1000.0;
        if let Some(hit) = logic.world.sweep(body, from, way) {
            let feet = from + way * hit.share + DVec3::Z;
            player.teleport(feet, DVec3::ZERO, &logic.world);
        }
        return;
    }
    let around = (0..24).map(|n| {
        let angle = f64::from(n) * std::f64::consts::FRAC_PI_4;
        let distance = 150.0 - f64::from(n / 8) * 60.0;
        DVec3::new(angle.cos(), angle.sin(), 0.0) * distance
    });
    let above = host + DVec3::Z * 8.0;
    let places = around.map(|aside| above + aside);
    let mut places = places.filter(|place| logic.world.is_open(above, *place));
    if let Some(place) = places.find(|place| logic.world.is_free(body, *place)) {
        player.teleport(place, DVec3::ZERO, &logic.world);
    }
}
