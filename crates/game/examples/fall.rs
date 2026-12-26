//! Puts enemies into a map, kills one after another and tells how they fall: how long until they lie
//! still, how far their joints bend beyond what the files allow, whether a part goes through the floor,
//! and what a step costs. Needs an installed game and changes nothing in it.
//!
//! cargo run --release -p headwater-game --example fall -- <GAME_FOLDER> <GAME> <MAP> <CLASS> <X,Y,Z>
//!     <COUNT> <EVERY> [push=X,Y,Z] [seconds=N] [picture=SECONDS:X,Y,Z:PITCH,YAW:FILE.png]...
//!
//! X,Y,Z: the feet of the first one, the others stand in rows of eight behind. EVERY: seconds between
//! two deaths. push: the direction and the harm of the shot. picture: what one sees from there. Pictures of
//! the game do not belong into the repository.

use std::rc::Rc;

use glam::{DAffine3, DVec3};
use headwater_files::Game;
use headwater_formats::bsp::Entity;
use headwater_game::{Blow, Game as Logic, PLAYER, harm};
use headwater_movement::{Body, Controls, PLACEHOLDERS, Player};
use headwater_world::models::Models;
use headwater_world::placement::View;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

#[path = "common/camera.rs"]
mod camera;
#[path = "common/clock.rs"]
mod clock;

fn numbers(text: &str) -> DVec3 {
    let numbers: Vec<f64> = text.split(',').map(|n| n.parse().unwrap()).collect();
    DVec3::from_slice(&numbers)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, game, map, class, place, count, every, more @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let option = |name: &str| more.iter().find_map(|own| own.strip_prefix(name));
    let push = option("push=").map_or(DVec3::X * 5.0, numbers);
    let seconds: f64 = option("seconds=").map_or(12.0, |n| n.parse().unwrap());
    let (place, count) = (numbers(place), count.parse::<usize>().unwrap());
    let every = (every.parse::<f64>().unwrap() * 100.0) as usize;

    let mut game = Game::open(folder.as_ref(), game).unwrap();
    let mut map = game.open_map(map.as_ref()).unwrap();
    let first = map.entities.len();
    for n in 0..count {
        let at = place + DVec3::new((n % 8) as f64 * 40.0, (n / 8) as f64 * 40.0, 1.0);
        let origin = format!("{} {} {}", at.x, at.y, at.z);
        let pairs = [("classname", class.clone()), ("origin", origin)];
        let pairs = pairs.map(|(key, value)| (key.into(), value.into()));
        map.entities.push(Entity {
            pairs: pairs.into(),
            model: None,
        });
    }
    headwater_world::items::add_patterns(&mut map);
    let map = Rc::new(map);
    let models = Models::load(&game, &map);
    let mut logic = Logic::new(map.clone(), Solids::new(&map, &models), false);
    logic.learn(Timing::load(&game, &map, &models));
    logic.arms = models.arsenal.clone();
    let mut player = Player::new(PLACEHOLDERS, place - DVec3::X * 200.0);
    let mut camera = camera::Camera::new(&game, &map, more);
    let limp_of = |logic: &Logic, n: usize| -> Option<Vec<DAffine3>> {
        let mut all = logic.placed(1.0);
        all.find(|own| own.entity == first + n)?
            .limp
            .map(|limp| limp.parts)
    };
    let mut lies = vec![None; count];
    let mut before: Vec<Option<Vec<DAffine3>>> = vec![None; count];
    let mut worst = vec![[[0.0_f64; 2]; 2]; count];
    let mut lowest = vec![f64::MAX; count];
    let mut costs = Vec::new();
    for step in 0..(seconds * 100.0) as usize + every * count {
        logic.kit.health = 100.0;
        for n in (0..count).filter(|n| n * every == step) {
            let id = logic
                .things()
                .find(|(_, entity)| *entity == first + n)
                .unwrap()
                .0;
            let middle = logic.whereabouts(id).unwrap().bounds;
            let at = middle[0].midpoint(middle[1]) + DVec3::Z * 12.0;
            let blow = Blow {
                amount: push.length().max(1000.0),
                kind: harm::BULLET,
                from: Some(at - push),
                at: Some(at),
                by: PLAYER,
            };
            // Only the shot that the user names pushes.
            logic.hurt(
                id,
                Blow {
                    amount: push.length(),
                    ..blow
                },
            );
            logic.hurt(id, Blow { from: None, ..blow });
        }
        costs.push(clock::cost(|| {
            logic.tick(&mut player, &Controls::default(), false);
        }));
        if let Some(camera) = &mut camera {
            let eyes = View {
                position: player.eyes().as_vec3(),
                angles: [0.0; 3],
            };
            camera.look(&logic, step as f64 / 100.0, &eyes);
        }
        for n in 0..count {
            let Some(parts) = limp_of(&logic, n) else {
                continue;
            };
            let body = &logic.timing.bodies[&(first + n)];
            let ragdoll = body.ragdoll.as_ref().unwrap();
            let is_still = before[n].as_ref() == Some(&parts);
            // Of all axes, and of those that do not turn at all, like the two others of a hinge.
            for (n, worst) in worst[n].iter_mut().enumerate() {
                let excess = ragdoll.ties.iter().flat_map(|tie| {
                    let bend = tie.bend(&parts).to_array();
                    [0, 1, 2].map(|axis| {
                        let [min, max] = tie.limits[axis];
                        let excess = (min - bend[axis]).max(bend[axis] - max);
                        if n == 0 || min == max { excess } else { 0.0 }
                    })
                });
                let excess = excess.fold(0.0, f64::max).to_degrees();
                *worst = [worst[0].max(excess), excess];
            }
            let low = parts
                .iter()
                .map(|part| part.translation.z)
                .fold(f64::MAX, f64::min);
            lowest[n] = lowest[n].min(low);
            if is_still {
                lies[n].get_or_insert(step);
            } else {
                lies[n] = None;
            }
            before[n] = Some(parts);
        }
    }
    for n in 0..count.min(12) {
        let Some(parts) = &before[n] else {
            println!("{n}: is gone");
            continue;
        };
        let point = Body {
            width: 1.0,
            height: 1.0,
        };
        let sunk = parts
            .iter()
            .filter(|part| !logic.world.is_free(point, part.translation));
        println!(
            "{n}: still after {:?} s, joints beyond their limits by {:.1} degrees at most and {:.1} at the \
             end, axes that do not turn by {:.1} and {:.1}, lowest part {:.1} below the feet, parts in \
             walls {}, middle at {:.0}",
            lies[n].map(|step: usize| (step - n * every) as f64 / 100.0),
            worst[n][0][0],
            worst[n][0][1],
            worst[n][1][0],
            worst[n][1][1],
            place.z - lowest[n],
            sunk.count(),
            parts[0].translation,
        );
    }
    let [fallen, moving] = logic.fallen();
    let mut last = costs.split_off(costs.len().saturating_sub(100));
    last.sort_unstable();
    costs.sort_unstable();
    println!(
        "{fallen} bodies, {moving} of them move, a step takes {} us in the middle, 99 of 100 less than {}, the longest {}, and {} in \
         the last second",
        costs[costs.len() / 2],
        costs[costs.len() * 99 / 100],
        costs[costs.len() - 1],
        last[last.len() / 2],
    );
}
