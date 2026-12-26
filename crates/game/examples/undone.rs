//! Tells what maps ask for and the engine does not do yet: classes without any effect, and signals that nobody
//! understands. Each kind of signal of a map is sent once, whether or not a player would ever cause it, so
//! nothing that only happens late in a map is missed. Needs an installed game and changes nothing in it.
//!
//! cargo run --release -p headwater-game --example undone -- <GAME_FOLDER> <GAME> <MAP>...
//!
//! Lines: the map, `thing` or `signal`, the class, the signal or `-`, and how many things or connections there are.
//! `lost` instead of `signal`: nothing got it, not even in a new game.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use headwater_files::Game;
use headwater_game::Game as Logic;
use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_world::models::Models;
use headwater_world::placement;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

const THINGS: &str = "things that do nothing yet: ";
const SIGNAL: &str = "signal that does nothing yet: ";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, maps @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let mut files = Game::open(folder.as_ref(), name).unwrap();
    for name in maps {
        let mut map = files.open_map(name.as_ref()).unwrap();
        let texts = map.entities.clone();
        // All that templates hold is there from the start.
        map.entities.retain(|own| own.class() != b"point_template");
        headwater_world::items::add_patterns(&mut map);
        headwater_world::pieces::add_patterns(&files, &mut map);
        headwater_world::talk::add_scenes(&files, &mut map);
        let map = Rc::new(map);
        let models = Models::load(&files, &map);
        let start = || {
            let mut game = Logic::new(map.clone(), Solids::new(&map, &models), false);
            game.learn(Timing::load(&files, &map, &models));
            game.arms = models.arsenal.clone();
            game.is_traced = true;
            let (feet, _) = placement::start(&map).unwrap_or_default();
            (game, Player::new(PLACEHOLDERS, feet.as_dvec3()))
        };

        let word = |bytes: &[u8]| String::from_utf8_lossy(bytes).to_ascii_lowercase();
        let mut classes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for entity in &texts {
            let class = word(entity.class());
            let name = word(entity.get("targetname").unwrap_or_default());
            for name in [name, class.clone()] {
                classes.entry(name).or_default().insert(class.clone());
            }
        }
        // For each class and signal how often the map sends it, and one of the names to which it does, with
        // the parameter.
        let mut wanted: BTreeMap<(String, String), (usize, String, String)> = BTreeMap::new();
        for (_, value) in texts.iter().flat_map(|entity| &entity.pairs) {
            let value = String::from_utf8_lossy(value);
            let fields: Vec<_> = value.split(',').collect();
            let [target, input, parameter, delay, times] = fields[..] else {
                continue;
            };
            if delay.trim().parse::<f64>().is_err() || times.trim().parse::<i64>().is_err() {
                continue;
            }
            let target = target.to_ascii_lowercase();
            let of = match target.strip_suffix('*') {
                Some(start) => {
                    let all = classes.iter().filter(|(name, _)| name.starts_with(start));
                    all.flat_map(|(_, classes)| classes.clone()).collect()
                }
                None => classes.get(&target).cloned().unwrap_or_default(),
            };
            for class in of {
                let key = (class, input.to_ascii_lowercase());
                let new = || (0, target.clone(), parameter.to_owned());
                wanted.entry(key).or_insert_with(new).0 += 1;
            }
        }

        let (mut game, mut player) = start();
        for note in &game.notes {
            for own in note.strip_prefix(THINGS).unwrap_or_default().split(", ") {
                if let Some((class, count)) = own.rsplit_once(' ') {
                    println!("{name}\tthing\t{class}\t-\t{count}");
                }
            }
        }
        let mut unknown = BTreeSet::new();
        // What removes things comes last.
        let mut order: Vec<_> = wanted.iter().collect();
        order.sort_by_key(|((_, input), _)| input.contains("kill") || input == "break");
        for ((class, input), (count, target, parameter)) in order {
            let mut arrives = false;
            for _ in 0..2 {
                game.notes.clear();
                game.signal_with(target, input, parameter);
                for _ in 0..2 {
                    game.tick(&mut player, &Controls::default(), false);
                }
                let sent = format!("{target}.{input}(");
                for note in game.notes.drain(..) {
                    arrives |= note.contains(&sent) && !note.ends_with("receivers: 0");
                    unknown.extend(note.split_once(SIGNAL).map(|(_, own)| own.to_owned()));
                }
                if arrives && game.exit.is_none() {
                    break;
                }
                (game, player) = start();
            }
            if unknown.contains(&format!("{input} to {class}")) {
                println!("{name}\tsignal\t{class}\t{input}\t{count}");
            } else if !arrives {
                println!("{name}\tlost\t{class}\t{input}\t{count}");
            }
        }
    }
}
