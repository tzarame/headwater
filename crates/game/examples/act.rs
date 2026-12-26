//! Sends signals on a map, for example to a scene, and tells and shows what people do then. Needs
//! an installed game and changes nothing in it. Pictures of the game do not belong into the repository.
//!
//! cargo run --release -p headwater-game --example act -- <GAME_FOLDER> <GAME> <MAP> <SECONDS>
//!     [at=X,Y,Z:PITCH,YAW] [look=SECONDS:PITCH,YAW]... [SECONDS:NAME.INPUT]... [who=NAME]...
//!     [step=SECONDS] [suit=CHARGE] [#NUMBER.KEY=VALUE]...
//!     [picture=SECONDS:NAME:FAR,SIDE,HEIGHT:FILE.png]... [captions=LANGUAGE]
//!
//! at: where the player stands and looks. Without it at the start, and the map begins its story.
//! look: where the player looks from then on.
//! who: tells every `step` seconds, or every half, where this person or `!player` is.
//! suit: the player wears it, with so much charge.
//! #NUMBER.KEY=VALUE: the thing with this number has this value.
//! picture: of a person, from so far away and so many degrees to the left of where the person looks.
//! captions: tells what is said.

use std::rc::Rc;
use std::time::Instant;

use glam::{DVec3, Vec3};
use headwater_files::Game as Files;
use headwater_formats::GamePath;
use headwater_formats::bsp::Entity;
use headwater_formats::captions::Captions;
use headwater_game::{Event, Game};
use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_render::{Gpu, Options, PictureRenderer, pixel, sees};
use headwater_world::figures::Figures;
use headwater_world::geometry::Geometry;
use headwater_world::items;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::placement::{self, View};
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

#[path = "common/change.rs"]
mod change;
#[path = "common/clock.rs"]
mod clock;

const SIZE: [u32; 2] = [1280, 720];

struct Shot {
    step: usize,
    who: String,
    from: [f64; 3],
    file: String,
}

fn numbers<const N: usize>(text: &str) -> [f64; N] {
    let numbers: Vec<f64> = text.split(',').map(|n| n.parse().unwrap()).collect();
    numbers.try_into().expect("so many numbers")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, map_name, seconds, rest @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let all = |start: &'static str| rest.iter().filter_map(move |text| text.strip_prefix(start));
    let steps = (seconds.parse::<f64>().unwrap() * 100.0) as usize;
    let who: Vec<&str> = all("who=").collect();
    let every: f64 = all("step=")
        .next()
        .map_or(0.5, |step| step.parse().unwrap());
    let mut shots: Vec<Shot> = all("picture=")
        .map(|text| {
            let [time, who, from, file] = text.split(':').collect::<Vec<_>>()[..] else {
                panic!("not understood: {text}");
            };
            Shot {
                step: (time.parse::<f64>().unwrap() * 100.0) as usize,
                who: who.to_owned(),
                from: numbers(from),
                file: file.to_owned(),
            }
        })
        .collect();
    shots.sort_by_key(|shot| shot.step);

    let mut files = Files::open(folder.as_ref(), name).unwrap();
    let mut map = files.open_map(map_name.as_ref()).unwrap();
    change::change(&mut map, rest);
    items::add_patterns(&mut map);
    let mut pairs = vec![("classname".into(), "logic_auto".into())];
    for text in rest.iter().filter(|text| !text.contains('=')) {
        let (time, signal) = text.split_once(':').expect("SECONDS:NAME.INPUT");
        let (name, input) = signal.rsplit_once('.').expect("SECONDS:NAME.INPUT");
        let value = format!("{name},{input},,{time},-1");
        pairs.push(("OnMapSpawn".into(), value.into()));
    }
    map.entities.push(Entity { pairs, model: None });
    let start = Instant::now();
    let models = Models::load(&files, &map);
    let solids = Solids::new(&map, &models);
    let timing = Timing::load(&files, &map, &models);
    println!(
        "models and scenes read in {:.1} s",
        start.elapsed().as_secs_f64()
    );
    for warning in models.warnings.iter().chain(&timing.warnings) {
        println!("warning: {warning}");
    }
    let captions = all("captions=").next().map(|language| {
        let path = GamePath::new(format!("resource/closecaption_{language}.dat")).unwrap();
        let found = files.find(&path).expect("there is such a language");
        Captions::read(files.read(&found).unwrap()).unwrap()
    });
    let place = all("at=").next().map(|text| {
        let (feet, look) = text.split_once(':').expect("at=X,Y,Z:PITCH,YAW");
        (DVec3::from(numbers::<3>(feet)), numbers::<2>(look))
    });
    let (first, angles) = placement::start(&map).unwrap();
    let (feet, look) = place.unwrap_or((first.as_dvec3(), [angles[0].into(), angles[1].into()]));
    let map = Rc::new(map);
    let mut game = Game::new(map.clone(), solids, place.is_none());
    game.learn(timing);
    game.arms = models.arsenal.clone();
    game.is_traced = true;
    if let Some(charge) = all("suit=").next() {
        game.kit.has_suit = true;
        game.kit.armor = charge.parse().unwrap();
    }
    let mut player = Player::new(PLACEHOLDERS, feet);
    println!("player: {:?}", player.stop_flying(&game.world));

    let gpu = (!shots.is_empty()).then(|| Rc::new(Gpu::open(Options::default(), None).unwrap()));
    let mut camera = gpu.map(|gpu| {
        let materials = Materials::load(&files, &map, &models);
        let geometry = Geometry::new(&map, &models, &materials);
        let renderer = PictureRenderer::new(&gpu, &geometry, &materials, SIZE).unwrap();
        let words = headwater_sound::words(&files, &models, &game.timing);
        let mut figures = Figures::new(&map, models, &geometry);
        figures.words = words;
        (renderer, figures)
    });
    let mut controls = Controls {
        look: look.map(|angle| angle as f32),
        ..Controls::default()
    };
    let turns: Vec<_> = all("look=")
        .map(|text| {
            let (time, look) = text.split_once(':').expect("look=SECONDS:PITCH,YAW");
            (time.parse::<f64>().unwrap(), numbers::<2>(look))
        })
        .collect();
    let (mut total, mut slowest) = (0, (0, 0));
    for step in 0..=steps {
        for (time, look) in &turns {
            if step == (time * 100.0) as usize {
                controls.look = look.map(|angle| angle as f32);
            }
        }
        let time = clock::cost(|| {
            game.tick(&mut player, &controls, false);
        });
        total += time;
        slowest = slowest.max((time, step));
        for note in std::mem::take(&mut game.notes) {
            println!("{note}");
        }
        for (id, event) in game.events() {
            if let (Event::Speaks { caption, .. }, Some(captions)) = (event, &captions) {
                let said = captions.get(caption).unwrap_or_default();
                println!(
                    "{:7.2} s  {id} says {caption}: {said:?}",
                    step as f64 / 100.0
                );
            }
        }
        if step % (every * 100.0).max(1.0) as usize == 0 {
            for name in &who {
                if *name == "!player" {
                    let (feet, time) = (player.feet(), step as f64 / 100.0);
                    let health = game.kit.health;
                    println!("{time:7.2} s  the player at {feet:.1}, health {health:.0}");
                }
                for id in game.find(name) {
                    let mut placed = game.placed(1.0);
                    let Some(thing) = placed.find(|thing| thing.id == id) else {
                        continue;
                    };
                    let ahead = thing.turn * DVec3::X;
                    let stance = thing.stance.as_ref();
                    let layers = stance.iter().flat_map(|stance| &stance.layers);
                    let layers: Vec<_> = layers
                        .map(|show| format!("{} {:.2}/{:.2}", show.name, show.time, show.share))
                        .collect();
                    let walk = stance.and_then(|stance| stance.walk.as_ref());
                    let walk = walk.map(|walk| {
                        format!("{} {:.2} side {:.0}", walk.name, walk.share, walk.side)
                    });
                    let looks: Vec<_> = stance
                        .iter()
                        .flat_map(|stance| &stance.looks)
                        .map(|(place, share)| format!("{place:.0} {share:.2}"))
                        .collect();
                    println!(
                        "{:7.2} s  {name} at {:.1}, yaw {:.0}, {walk:?} {layers:?} looks {looks:?}",
                        step as f64 / 100.0,
                        thing.origin,
                        ahead.y.atan2(ahead.x).to_degrees()
                    );
                }
            }
        }
        while let Some(shot) = shots.first().filter(|shot| shot.step <= step) {
            let id = game.find(&shot.who).first().copied();
            let found = id.and_then(|id| game.placed(1.0).find(|thing| thing.id == id));
            match (found, &mut camera) {
                (Some(thing), Some((renderer, figures))) => {
                    let [far, side, height] = shot.from;
                    let ahead = thing.turn * DVec3::X;
                    let angle = ahead.y.atan2(ahead.x) + side.to_radians();
                    let middle = thing.origin + DVec3::Z * height;
                    let place = middle + DVec3::new(angle.cos(), angle.sin(), 0.1) * far;
                    let way = middle - place;
                    let pitch = -way.z.atan2(way.truncate().length()).to_degrees();
                    let yaw = way.y.atan2(way.x).to_degrees();
                    let view = View {
                        position: Vec3::new(place.x as f32, place.y as f32, place.z as f32),
                        angles: [pitch as f32, yaw as f32, 0.0],
                    };
                    figures.eyes = view.position;
                    figures.switch(game.lamps());
                    let is_seen = |center, radius| sees(&view, SIZE, center, radius);
                    let mut frame = figures.frame(game.placed(1.0), game.time(1.0), is_seen);
                    let now = game.time(1.0);
                    figures.add_air(
                        &mut frame,
                        game.fog(),
                        &view,
                        pixel(SIZE),
                        now,
                        |eyes, lamp, near| game.hides(eyes, lamp, near),
                    );
                    figures.move_particles(game.flames(1.0), view.position, now);
                    figures.add_particles(&mut frame, &view, is_seen);
                    let pixels = renderer.draw(&view, frame).unwrap();
                    let output = std::fs::File::create(&shot.file).unwrap();
                    let mut encoder = png::Encoder::new(output, SIZE[0], SIZE[1]);
                    encoder.set_color(png::ColorType::Rgb);
                    let mut writer = encoder.write_header().unwrap();
                    writer.write_image_data(&pixels).unwrap();
                    println!("saved {}", shot.file);
                }
                _ => println!("{} is not there for a picture", shot.who),
            }
            shots.remove(0);
        }
    }
    println!(
        "steps {:.0} us, slowest {} us at {:.2} s",
        total as f64 / steps as f64,
        slowest.0,
        slowest.1 as f64 / 100.0
    );
    for warning in &game.warnings {
        println!("warning: {warning}");
    }
}
