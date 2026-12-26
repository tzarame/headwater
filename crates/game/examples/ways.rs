//! How many of the places where scenes and scripts want people can be reached: the table in
//! `docs/behaviour/acting.md`, 5.3. Needs an installed game and changes nothing in it.
//!
//! cargo run --release -p headwater-game --example ways -- <GAME_FOLDER> <GAME> <MAP>...
//!
//! -v as the first map prints every way that is not found.

use std::time::Instant;

use glam::DVec3;
use headwater_files::Game as Files;
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::scenes::Action;
use headwater_game::Game;
use headwater_world::models::Models;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

fn text(entity: &Entity, key: &str) -> String {
    let text = entity.get(key).unwrap_or_default();
    String::from_utf8_lossy(text).to_ascii_lowercase()
}

/// The first entity with this name.
fn named(map: &Map, name: &str) -> Option<usize> {
    let mut entities = map.entities.iter();
    (!name.is_empty()).then_some(())?;
    entities.position(|entity| text(entity, "targetname") == name)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, maps @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let is_verbose = maps.first().is_some_and(|map| map == "-v");
    let mut files = Files::open(folder.as_ref(), name).unwrap();
    let kinds = [
        "to the first mark of a scene",
        "from mark to mark",
        "to a script",
    ];
    // Straight, along nodes, not at all.
    let mut counts = [[0; 3]; 3];
    let (mut slowest, mut total) = (0, 0);
    for name in maps.iter().skip(usize::from(is_verbose)) {
        let map = match files.open_map(name.as_ref()) {
            Ok(map) => std::rc::Rc::new(map),
            Err(error) => {
                println!("{name}: not read, {error}");
                continue;
            }
        };
        let models = Models::load(&files, &map);
        let solids = Solids::new(&map, &models);
        let timing = Timing::load(&files, &map, &models);
        if let Some(warning) = timing
            .warnings
            .iter()
            .find(|warning| warning.contains(".ain"))
        {
            println!("{name}: {warning}");
        }
        let has_graph = timing.graph.is_some();
        let scenes = timing.scenes.clone();
        let mut game = Game::new(map.clone(), solids, false);
        game.learn(timing);
        let place = |entity: usize| {
            let origin = map.entities[entity]
                .numbers::<3>("origin")
                .unwrap_or_default();
            DVec3::from(origin.map(f64::from))
        };
        let is_person = |entity: usize| {
            let class = text(&map.entities[entity], "classname");
            class.starts_with("npc_") && !class.contains("maker")
        };
        let mut wanted = Vec::new();
        let mut known = std::collections::BTreeSet::new();
        for (number, scene) in &scenes {
            let keys = &map.entities[*number];
            let find = |name: &str| match name.strip_prefix('!') {
                Some(key) => named(&map, &text(keys, key)),
                None => named(&map, name),
            };
            for (actor, name) in scene.actors.iter().enumerate() {
                let Some(person) = find(name).filter(|person| is_person(*person)) else {
                    continue;
                };
                let mut at = (person, 0);
                for event in scene
                    .events
                    .iter()
                    .filter(|event| event.actor == Some(actor))
                {
                    let Action::Walk { to, .. } = &event.action else {
                        continue;
                    };
                    let Some(goal) = find(to) else {
                        continue;
                    };
                    if at.0 != goal && known.insert((at.0, goal)) {
                        wanted.push((at.1, at.0, goal));
                    }
                    at = (goal, 1);
                }
            }
        }
        for (number, script) in map.entities.iter().enumerate() {
            // Those that walk, run or have a way of their own to walk: others are put there or stay.
            let is_script = text(script, "classname") == "scripted_sequence"
                && matches!(&text(script, "m_fMoveTo")[..], "1" | "2" | "3");
            let person = named(&map, &text(script, "m_iszEntity"));
            if let Some(person) = person.filter(|person| is_script && is_person(*person))
                && known.insert((person, number))
            {
                wanted.push((2, person, number));
            }
        }
        wanted.sort_unstable();
        for (kind, from, to) in wanted {
            let begin = Instant::now();
            let found = game.find_way(place(from), place(to));
            let time = begin.elapsed().as_micros();
            total += time;
            slowest = slowest.max(time);
            let how = match &found {
                Some((_, true)) => 0,
                Some(_) => 1,
                None => 2,
            };
            counts[kind][how] += 1;
            if is_verbose && how == 2 {
                let name = |entity: usize| text(&map.entities[entity], "targetname");
                println!(
                    "{}: {}, {} {:.0} to {} {:.0}, graph {has_graph}",
                    map.name,
                    kinds[kind],
                    name(from),
                    place(from),
                    name(to),
                    place(to)
                );
            }
        }
    }
    println!(
        "{:<30} {:>6} {:>8} {:>6} {:>5}",
        "", "all", "straight", "nodes", "none"
    );
    for (kind, [straight, nodes, none]) in kinds.iter().zip(counts) {
        let all = straight + nodes + none;
        println!("{kind:<30} {all:>6} {straight:>8} {nodes:>6} {none:>5}");
    }
    let all: usize = counts.iter().flatten().sum();
    println!(
        "a way takes {} us, the slowest one {slowest} us",
        total / all.max(1) as u128
    );
}
