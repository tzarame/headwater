//! Finds ways for the player on foot by trying the ordinary movement out: what is found can be played as it
//! is, as long as nothing in the world has moved.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use glam::DVec3;
use headwater_movement::{Collision, Controls, Player};

/// Two places closer than this count as one, and so long one part of the way takes. With small steps it gets
/// past a door that leaves little room.
const STEPS: [(f64, usize); 2] = [(32.0, 16), (12.0, 6)];
const DIRECTIONS: usize = 8;
/// Whoever climbs, swims or has only begun to walk needs longer to get into the next place.
const TICKS_IF_SLOW: usize = 48;
/// The longest jump or fall.
const MOST_TICKS: usize = 150;
/// Nobody falls farther than this, but for into water.
const DEEPEST: f64 = 200.0;
const MOST_PLACES: usize = 30_000;
/// Units in a tick.
const FASTEST: f64 = 3.0;

/// The controls of each tick on the way to somewhere, or how near it gets.
pub fn way(
    player: &Player,
    world: &Collision,
    there: DVec3,
    is_there: impl Fn(&Player) -> bool,
) -> Result<Vec<Controls>, DVec3> {
    let [wide, small] = STEPS;
    search(player, world, there, &is_there, wide)
        .or_else(|_| search(player, world, there, &is_there, small))
}

fn search(
    player: &Player,
    world: &Collision,
    there: DVec3,
    is_there: impl Fn(&Player) -> bool,
    step: (f64, usize),
) -> Result<Vec<Controls>, DVec3> {
    let cell = |player: &Player| {
        let place = (player.feet() / DVec3::new(step.0, step.0, 16.0)).round();
        let place = [place.x, place.y, place.z].map(|n| n as i64);
        (place, player.is_on_ladder(), player.is_crouched())
    };
    let rest = |player: &Player| player.feet().distance(there) / FASTEST * 1.5;
    // Whoever is there, the ticks until there, the place before and what led from there to here.
    let mut known = vec![(player.clone(), 0, 0, Vec::new())];
    let mut waiting = BinaryHeap::from([(Reverse(rest(player) as usize), 0)]);
    let mut costs = HashMap::from([(cell(player), 0)]);
    let mut done = HashSet::new();
    while let Some((_, at)) = waiting.pop() {
        let (from, cost, ..) = known[at].clone();
        if !done.insert(cell(&from)) {
            continue;
        }
        if is_there(&from) && stops(&from, world).is_some_and(|own| is_there(&own)) {
            let mut parts = Vec::new();
            let mut at = at;
            while at != 0 {
                let (_, _, before, controls) = &known[at];
                parts.push(controls.clone());
                at = *before;
            }
            return Ok(parts.into_iter().rev().flatten().collect());
        }
        if done.len() > MOST_PLACES {
            break;
        }
        for direction in 0..DIRECTIONS {
            for (next, controls) in tries(&from, world, direction, step) {
                let cost = cost + controls.len();
                let old = costs.entry(cell(&next)).or_insert(usize::MAX);
                if cost < *old {
                    *old = cost;
                    waiting.push((Reverse(cost + rest(&next) as usize), known.len()));
                    known.push((next, cost, at, controls));
                }
            }
        }
    }
    let feet = known.iter().map(|own| own.0.feet());
    let nearest = feet.min_by(|a, b| a.distance(there).total_cmp(&b.distance(there)));
    Err(nearest.expect("the player is somewhere"))
}

/// The player after a moment without any key, unless that ends in a fall.
fn stops(from: &Player, world: &Collision) -> Option<Player> {
    let mut player = from.clone();
    for _ in 0..TICKS_IF_SLOW {
        player.tick(&Controls::default(), world);
    }
    let is_safe = player.is_on_floor() || player.is_swimming() || player.is_on_ladder();
    is_safe.then_some(player)
}

/// Where the player gets in this direction: on foot, crouched and with a jump if something is in the way or
/// ends, along a ladder, or in water.
fn tries(
    from: &Player,
    world: &Collision,
    direction: usize,
    (cell, ticks): (f64, usize),
) -> Vec<(Player, Vec<Controls>)> {
    let ahead = |pitch: f32| Controls {
        walk: [1.0, 0.0],
        is_fast: true,
        look: [pitch, 360.0 / DIRECTIONS as f32 * direction as f32],
        ..Controls::default()
    };
    let run = |controls: Controls, jumps: bool| {
        let mut player = from.clone();
        let mut all = Vec::new();
        for tick in 0..MOST_TICKS {
            let in_air = !player.is_on_floor() && !player.is_swimming() && !player.is_on_ladder();
            let is_next = player.feet().distance(from.feet()) > cell;
            if !in_air && (tick >= TICKS_IF_SLOW || tick >= ticks && is_next) {
                break;
            }
            let controls = Controls {
                jump: jumps && tick == 0,
                ..controls
            };
            player.tick(&controls, world);
            all.push(controls);
        }
        let falls = from.feet().z - player.feet().z;
        let is_well = player.is_swimming() || player.is_on_floor() && falls < DEEPEST;
        let has_moved = player.feet().distance(from.feet()) > 2.0;
        (has_moved && (is_well || player.is_on_ladder())).then_some((player, all))
    };
    if from.is_swimming() {
        let up = |up| Controls { up, ..ahead(0.0) };
        return [1.0, -1.0]
            .iter()
            .filter_map(|own| run(up(*own), false))
            .collect();
    }
    if from.is_on_ladder() {
        let up = [-80.0, 80.0]
            .iter()
            .filter_map(|own| run(ahead(*own), false));
        return up.chain(run(ahead(0.0), true)).collect();
    }
    let walked = run(ahead(0.0), false);
    let is_easy = walked.as_ref().is_some_and(|(player, _)| {
        let way = player.feet() - from.feet();
        way.truncate().length() > ticks as f64 * FASTEST * 0.6 && way.z > -20.0
    });
    let mut all: Vec<_> = walked.into_iter().collect();
    if !is_easy {
        let crouch = Controls {
            crouch: true,
            ..ahead(0.0)
        };
        all.extend(run(ahead(0.0), true));
        all.extend(run(crouch, false));
        all.extend(run(crouch, true));
        // Down a ladder.
        all.extend(run(ahead(80.0), false));
    }
    all
}
