//! Runs every scene of the game, one after another, on a small made-up stage with the models of the
//! game, and tells how many run whole and why others do not. Needs an installed game and changes nothing
//! in it.
//!
//! cargo run --release -p headwater-game --example run_scenes -- <GAME_FOLDER> <GAME>
//!     [FIRST LAST | MAP...]
//!
//! FIRST, LAST: only the scenes with these numbers, to share the work.
//! MAP: everything in these maps that tells people what to do, each by itself: scenes, scripts and
//! schedules. One line tells what came of it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use glam::{DVec2, DVec3, Vec3};
use headwater_files::Game as Files;
use headwater_formats::GamePath;
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::scenes::{Action, Scene, Scenes};
use headwater_game::Game;
use headwater_movement::{Controls, PLACEHOLDERS, Player, TICK};
use headwater_test_game::map_of_boxes;
use headwater_world::figures::Figures;
use headwater_world::geometry::Geometry;
use headwater_world::items;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::placement;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

/// Scenes on one stage.
const BATCH: usize = 60;
/// Nobody waits longer for the end of a scene, in seconds. Endless circles are cut off.
const LONGEST: f64 = 400.0;

/// Parts of names and what somebody with such a name looks like. The first four are tried for people
/// whom only the map names.
const LOOKS: [(&str, &str, &str); 17] = [
    ("man", "npc_citizen", "models/humans/group01/male_07.mdl"),
    (
        "woman",
        "npc_citizen",
        "models/humans/group01/female_02.mdl",
    ),
    ("cop", "npc_metropolice", "models/police.mdl"),
    ("vort", "npc_vortigaunt", "models/vortigaunt.mdl"),
    ("alyx", "npc_alyx", "models/alyx.mdl"),
    ("barney", "npc_barney", "models/barney.mdl"),
    ("kleiner", "npc_kleiner", "models/kleiner.mdl"),
    ("eli", "npc_eli", "models/eli.mdl"),
    ("mossman", "npc_mossman", "models/mossman.mdl"),
    ("breen", "npc_breen", "models/breen.mdl"),
    ("dog", "npc_dog", "models/dog.mdl"),
    ("gman", "npc_gman", "models/gman.mdl"),
    (
        "female",
        "npc_citizen",
        "models/humans/group01/female_02.mdl",
    ),
    (
        "arlene",
        "npc_citizen",
        "models/humans/group01/female_02.mdl",
    ),
    ("mary", "npc_citizen", "models/humans/group01/female_02.mdl"),
    ("lamarr", "npc_headcrab", "models/lamarr.mdl"),
    ("", "npc_citizen", "models/humans/group01/male_07.mdl"),
];

fn entity(pairs: &[(&str, &str)]) -> String {
    let pairs = pairs
        .iter()
        .map(|(key, value)| format!("\"{key}\" \"{value}\"\n"));
    format!("{{\n{}}}\n", pairs.collect::<String>())
}

/// Everything that a scene asks the body of an actor for.
fn shown(action: &Action) -> Option<&str> {
    match action {
        Action::Sequence(name) | Action::Gesture { name, .. } => {
            Some(name).filter(|name| !name.is_empty() && !name.starts_with("null"))
        }
        _ => None,
    }
    .map(String::as_str)
}

/// What tells people what to do, with the signal that begins it, and the keys that name them.
const TASKS: [(&str, &str, &[&str]); 3] = [
    (
        "logic_choreographed_scene",
        "Start",
        &["target1", "target2"],
    ),
    ("scripted_sequence", "BeginSequence", &["m_iszEntity"]),
    ("aiscripted_schedule", "StartSchedule", &["m_iszEntity"]),
];

/// Begins every task of a map by itself, each in a map that has just started and after whatever makes
/// the people for it. Prints a line for each: whom it is for, whether they are there, what they show
/// and how far they go, what the map hears of it, and what goes wrong.
fn run_on_map(files: &mut Files, name: &str) {
    let mut map = match files.open_map(name.as_ref()) {
        Ok(map) => map,
        Err(error) => {
            println!("{name}: not read, {error}");
            return;
        }
    };
    items::add_patterns(&mut map);
    let class_of = |entity: &Entity| String::from_utf8_lossy(entity.class()).to_ascii_lowercase();
    // Everything that such a thing can tell shows in the notes.
    for entity in &mut map.entities {
        if TASKS.iter().any(|(class, ..)| *class == class_of(entity)) {
            for output in [
                "OnBeginSequence",
                "OnEndSequence",
                "OnStart",
                "OnCompletion",
            ] {
                let value = format!("nobody,{output},,0,-1");
                entity.pairs.push((output.into(), value.into()));
            }
        }
    }
    let map = Rc::new(map);
    let models = Models::load(files, &map);
    let mut timing = Timing::load(files, &map, &models);
    println!("== {name}");
    for (number, entity) in map.entities.iter().enumerate() {
        let class = class_of(entity);
        let Some((_, input, keys)) = TASKS.iter().find(|(own, ..)| *own == class) else {
            continue;
        };
        let text = |entity: &Entity, key: &str| {
            String::from_utf8_lossy(entity.get(key).unwrap_or_default()).to_ascii_lowercase()
        };
        let own = text(entity, "targetname");
        let who = keys.iter().map(|key| text(entity, key));
        // A scene names its people itself.
        let actors = timing.scenes.get(&number).map(|scene| &scene.actors);
        let actors = actors.into_iter().flatten().cloned();
        let who = who.chain(actors.filter(|who| !who.starts_with('!')));
        let who: Vec<_> = who.filter(|who| !who.is_empty()).collect();
        let mut game = Game::new(map.clone(), Solids::new(&map, &models), false);
        game.learn(std::mem::take(&mut timing));
        game.is_traced = true;
        for maker in &map.entities {
            let makes = maker.pairs.iter().any(|(key, value)| {
                let value = String::from_utf8_lossy(value).to_ascii_lowercase();
                key.to_ascii_lowercase().starts_with(b"template")
                    && (value == own || who.contains(&value))
            });
            if makes {
                let input = match &*class_of(maker) {
                    "point_template" => "ForceSpawn",
                    _ => "Spawn",
                };
                game.signal(&text(maker, "targetname"), input);
            }
        }
        let there = placement::exact(entity).translation;
        let start = placement::start(&map).map_or(DVec3::ZERO, |(feet, _)| feet.as_dvec3());
        let mut player = Player::new(PLACEHOLDERS, start);
        player.stop_flying(&game.world);
        for _ in 0..30 {
            game.tick(&mut player, &Controls::default(), false);
        }
        // Somewhere near, but not in the way.
        let near = (0..32).map(|n| {
            let (turn, far) = (f64::from(n % 8), 260.0 - f64::from(n / 8) * 60.0);
            let way = DVec2::from_angle(turn * std::f64::consts::FRAC_PI_4) * far;
            there + way.extend(16.0)
        });
        let body = player.body();
        let near = near.into_iter().find(|feet| {
            game.world.is_free(body, *feet)
                && game.world.is_open(
                    *feet + DVec3::Z * PLACEHOLDERS.standing_eyes,
                    there + DVec3::Z * 40.0,
                )
        });
        if let Some(near) = near {
            player.teleport(near, DVec3::ZERO, &game.world);
        }
        let people: Vec<_> = who
            .iter()
            .map(|who| game.find(who).first().copied())
            .collect();
        let place = |game: &Game, id: u32| {
            game.placed(1.0)
                .find(|thing| thing.id == id)
                .map(|thing| thing.origin)
        };
        let from: Vec<_> = people.iter().map(|id| place(&game, (*id)?)).collect();
        game.notes.clear();
        game.signal(&own, input);
        let mut shown = BTreeSet::new();
        let mut seconds = 40.0;
        if let Some(scene) = game.timing.scenes.get(&number) {
            seconds = scene.length.min(60.0) + 10.0;
        }
        let mut notes = Vec::new();
        for _ in 0..(seconds * 100.0) as usize {
            game.tick(&mut player, &Controls::default(), false);
            game.kit.health = 100.0;
            notes.append(&mut game.notes);
            for thing in game
                .placed(1.0)
                .filter(|thing| people.contains(&Some(thing.id)))
            {
                shown.extend(thing.movement.map(|(name, _)| name.to_owned()));
                let stance = thing.stance.iter();
                let layers = stance.flat_map(|stance| &stance.layers);
                shown.extend(layers.map(|show| show.name.to_owned()));
            }
        }
        let far = people.iter().zip(&from).map(|(id, from)| {
            let now = id.and_then(|id| place(&game, id));
            match (from, now) {
                (Some(from), Some(now)) => format!("{:.0}", from.distance(now)),
                (None, _) => "not there".to_owned(),
                _ => "gone".to_owned(),
            }
        });
        let far: Vec<_> = far.collect();
        let heard = notes.iter().filter_map(|note| {
            let (from, to) = note.split_once(" -> ")?;
            let is_own = from.contains(&format!(" #{number}")) && to.starts_with("nobody.");
            let time = from.split(' ').next()?;
            is_own.then(|| format!("{time} {}", to[7..].split('(').next().unwrap_or_default()))
        });
        let heard: Vec<_> = heard.collect();
        let wrong = notes.iter().filter(|note| !note.contains(" -> "));
        let wrong: BTreeSet<_> = wrong.collect();
        let wants = [
            "m_iszPlay",
            "m_iszIdle",
            "m_iszPostIdle",
            "schedule",
            "goalent",
        ];
        let wants = wants.map(|key| text(entity, key)).join(" ");
        println!(
            "#{number} {class} {own} | {who:?} went {far:?} | wants {wants} | shows {shown:?} | hears {heard:?} | {wrong:?}"
        );
        timing = std::mem::take(&mut game.timing);
    }
}

fn print(reasons: BTreeMap<String, usize>) {
    let mut reasons: Vec<_> = reasons.into_iter().collect();
    reasons.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    for (reason, count) in reasons {
        println!("{count:>5}  {reason}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, range @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let mut files = Files::open(folder.as_ref(), name).unwrap();
    if range
        .first()
        .is_some_and(|first| first.parse::<usize>().is_err())
    {
        for map in range {
            run_on_map(&mut files, map);
        }
        return;
    }
    let found = files.find(&GamePath::new("scenes/scenes.image").unwrap());
    let data = files.read(&found.expect("the game has scenes")).unwrap();
    let scenes = Scenes::read(data).unwrap();
    let all: Vec<Rc<Scene>> = scenes.all().map(|scene| Rc::new(scene.unwrap())).collect();
    let numbers: Vec<usize> = range.iter().map(|number| number.parse().unwrap()).collect();
    let (first, last) = match numbers[..] {
        [first, last] => (first, last.min(all.len())),
        _ => (0, all.len()),
    };
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    let (mut whole, mut partly, mut stuck, mut steps) = (0, 0, 0, 0);
    let mut largest = 0;
    for start in (first..last).step_by(BATCH) {
        let batch = &all[start..(start + BATCH).min(last)];
        // One stage for all of them: people by name, and marks wherever a scene wants something.
        let mut people = BTreeSet::new();
        let mut marks = BTreeSet::new();
        for scene in batch {
            people.extend(scene.actors.iter().filter(|name| !name.starts_with('!')));
        }
        for scene in batch {
            for event in &scene.events {
                if let Action::Walk { to, .. } | Action::Look(to) | Action::Face(to) = &event.action
                    && !people.contains(to)
                    && !to.starts_with('!')
                {
                    marks.insert(to);
                }
            }
        }
        let mut text = entity(&[("classname", "worldspawn")]);
        let mut add = |pairs: &[(&str, &str)]| text += &entity(pairs);
        let place = |n: usize| {
            let angle = n as f64 * 2.4;
            let far = 60.0 + 25.0 * (n as f64).sqrt() * 5.0;
            format!("{:.0} {:.0} 8", angle.cos() * far, angle.sin() * far)
        };
        let guests = LOOKS[..4].iter().map(|(name, ..)| format!("guest_{name}"));
        let guests: Vec<_> = guests.collect();
        let cast: Vec<_> = people.iter().copied().chain(&guests).collect();
        for (n, name) in cast.iter().enumerate() {
            let own = name.strip_prefix("guest_").unwrap_or(name);
            let look = LOOKS.iter().skip(if own == *name { 2 } else { 0 });
            let (_, class, model) = look.clone().find(|(part, ..)| own.contains(part)).unwrap();
            add(&[
                ("classname", class),
                ("model", model),
                ("targetname", name),
                ("origin", &place(n)),
            ]);
        }
        for (n, name) in marks.iter().enumerate() {
            let origin = place(n + cast.len());
            add(&[
                ("classname", "info_target"),
                ("targetname", name),
                ("origin", &origin),
            ]);
        }
        // Each scene once for each kind of guest.
        let first_scene = 1 + cast.len() + marks.len();
        let mut played = HashMap::new();
        for (n, scene) in batch.iter().enumerate() {
            for (k, guest) in guests.iter().enumerate() {
                let number = first_scene + 4 * n + k;
                played.insert(number, scene.clone());
                let name = format!("scene{number}");
                let mut pairs = vec![
                    ("classname", "logic_choreographed_scene"),
                    ("targetname", &name[..]),
                ];
                let keys = (1..=8).map(|n| format!("target{n}")).collect::<Vec<_>>();
                // A second one, if somebody else is needed.
                let other = &guests[(k + 1) % 2];
                pairs.extend(
                    keys.iter().enumerate().map(|(n, key)| {
                        (&key[..], if n % 2 == 0 { &guest[..] } else { &other[..] })
                    }),
                );
                add(&pairs);
            }
        }
        let floor = [[-3000.0, -3000.0, -16.0], [3000.0, 3000.0, 0.0]];
        let map = Rc::new(Map::read(&map_of_boxes(&[vec![floor]], &text).encode()).unwrap());
        let models = Models::with_scenes(&files, &map, played);
        let solids = Solids::new(&map, &models);
        let timing = Timing::load(&files, &map, &models);
        // Of everybody whom a scene of the map could name, the one who can do the most.
        let number_of = |name: &str| 1 + cast.iter().position(|own| *own == name).unwrap();
        let best = batch.iter().map(|scene| {
            let lacks = |k: &usize| {
                let own = &timing.movements[&number_of(&guests[*k])];
                let wanted = scene.events.iter().filter_map(|event| shown(&event.action));
                wanted.filter(|name| !own.contains_key(*name)).count()
            };
            (0..4).min_by_key(lacks).unwrap()
        });
        let best: Vec<_> = best.collect();
        let materials = Materials::load(&files, &map, &models);
        let geometry = Geometry::new(&map, &models, &materials);
        let mut figures = Figures::new(&map, models, &geometry);
        let mut game = Game::new(map.clone(), solids, false);
        game.learn(timing);
        let mut player = Player::new(PLACEHOLDERS, DVec3::new(0.0, 0.0, 0.1));
        player.stop_flying(&game.world);
        for (n, scene) in batch.iter().enumerate() {
            let entity = first_scene + 4 * n + best[n];
            let name = format!("scene{entity}");
            game.signal(&name, "Start");
            // Not over the edge of the stage: people would follow.
            player.teleport(DVec3::new(0.0, 0.0, 0.1), DVec3::ZERO, &game.world);
            let has_circle = scene.events.iter().any(|event| {
                matches!(event.action, Action::Loop { to, times: None } if to < event.start)
            });
            let end = if has_circle {
                3.0 * scene.length
            } else {
                LONGEST
            };
            let mut notes = Vec::new();
            let mut step = 0;
            let is_over = loop {
                // The player walks through all of it.
                let controls = Controls {
                    walk: [1.0, 0.0],
                    look: [0.0, (step / 300 * 100) as f32],
                    ..Controls::default()
                };
                game.tick(&mut player, &controls, false);
                notes.append(&mut game.notes);
                if step % 25 == 0 {
                    let frame = figures.frame(game.placed(0.5), game.time(0.5), |_: Vec3, _| true);
                    for figure in &frame.figures {
                        let bones = figure.pose.iter().flatten().flatten().flatten();
                        let is_fine = bones.copied().all(|v| v.is_finite() && v.abs() < 1e5);
                        let origin = figure.instance.origin;
                        assert!(
                            is_fine,
                            "scene {}: somebody at {origin} is broken",
                            start + n
                        );
                    }
                }
                step += 1;
                let is_over = step > 1 && !game.is_playing(&name);
                if is_over || step as f64 * TICK.as_secs_f64() > end {
                    break is_over;
                }
            };
            steps += step;
            largest = largest.max(step);
            if !is_over {
                game.signal(&name, "Cancel");
            }
            if !is_over && !has_circle {
                stuck += 1;
                println!("scene {} of {:.1} s does not end", start + n, scene.length);
            }
            let wrong: BTreeSet<_> = notes
                .iter()
                .filter(|note| note.contains(&format!("{name} #")))
                .map(|note| {
                    let (_, reason) = note.split_once('#').unwrap();
                    reason.split_once(' ').unwrap().1.to_owned()
                })
                .collect();
            if wrong.is_empty() {
                whole += 1;
            } else {
                partly += 1;
                for reason in wrong {
                    *reasons.entry(reason).or_default() += 1;
                }
            }
        }
        for warning in &game.warnings {
            println!("warning: {warning}");
        }
    }
    println!(
        "scenes {first} to {last}: {whole} whole, {partly} with something left out, {stuck} without an \
         end; {:.0} s played, the longest one {:.0} s",
        steps as f64 / 100.0,
        largest as f64 / 100.0
    );
    print(reasons);
}
