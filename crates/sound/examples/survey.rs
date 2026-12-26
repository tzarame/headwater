//! Tries out the sounds of an installed game and changes nothing in it. Meant for a limit of memory and time,
//! see `AGENTS.md`.
//!
//! cargo run --release -p headwater-sound --example survey -- <GAME_FOLDER> <GAME> <MAP>...
//!     plays each map for some seconds from its start and tells what it asks for in vain
//! cargo run --release -p headwater-sound --example survey -- <GAME_FOLDER> <GAME> < NAMES
//!     reads every sound file named in a line of the input, for example `sound/a.wav`, and unpacks it,
//!     and looks up all entries of the scripts

use std::io::BufRead;
use std::rc::Rc;
use std::time::Instant;

use headwater_files::Game as Files;
use headwater_formats::GamePath;
use headwater_formats::sound::{MAX_FILE, Mp3Reader, Samples, Sound};
use headwater_game::Game;
use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_sound::{Floors, Library, RATE, Sounds, Stage};
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::placement;
use headwater_world::solid::Solids;

const SECONDS: usize = 5;

fn read_files(files: &Files) {
    let mut counts = [0; 4];
    let mut seconds = 0.0;
    for name in std::io::stdin().lock().lines() {
        let name = name.unwrap();
        let path = GamePath::new(&name).unwrap();
        let data = files
            .find(&path)
            .ok_or_else(|| "not found".to_owned())
            .and_then(|found| files.read_limited(&found, MAX_FILE));
        match data.and_then(Sound::read) {
            Ok((sound, warnings)) => {
                counts[0] += 1;
                counts[1] += usize::from(sound.loop_start.is_some());
                counts[2] += usize::from(!warnings.is_empty());
                if let Some(warning) = warnings.first() {
                    println!("{name}: {warning}");
                }
                let frames = match &sound.samples {
                    Samples::Mp3(data) => {
                        let mut reader = Mp3Reader::new();
                        let mut part = vec![[0.0; 2]; 4096];
                        let mut frames = 0;
                        loop {
                            let count = reader.read(data, sound.channels, &mut part);
                            frames += count;
                            if count < part.len() {
                                break frames;
                            }
                        }
                    }
                    _ => sound.frames().unwrap(),
                };
                seconds += frames as f64 / f64::from(sound.rate);
            }
            Err(reason) => {
                counts[3] += 1;
                println!("{name}: {reason}");
            }
        }
    }
    let [read, looped, odd, refused] = counts;
    println!(
        "files: {read} read, {:.0} minutes, {looped} of them repeat, {odd} odd, {refused} refused",
        seconds / 60.0
    );
    let mut library = Library::open(files);
    let names: Vec<_> = library.entries().cloned().collect();
    let found = names.iter().filter(|name| library.cue(name).is_some());
    let found = found.count();
    println!(
        "entries: {}, {found} with files, {} without; {} surfaces, {} soundscapes",
        names.len(),
        library.missing.len(),
        library.surfaces.len(),
        library.scapes.names().count()
    );
    for warning in &library.warnings {
        println!("warning: {warning}");
    }
}

fn play(files: &mut Files, name: &str) {
    let map = Rc::new(files.open_map(name.as_ref()).unwrap());
    let models = Models::load(files, &map);
    let materials = Materials::load(files, &map, &models);
    let mut solids = Solids::new(&map, &models);
    let floors = Floors::new(&map, &models, &materials, &mut solids);
    drop(materials);
    let mut game = Game::new(map.clone(), solids, true);
    let start = Instant::now();
    let (stage, mut mixer) = Stage::new(1.0);
    let mut sounds = Sounds::new(stage, files, &map, &models, floors, &game);
    let time = start.elapsed().as_millis();
    let place = placement::start(&map).map_or(glam::DVec3::ZERO, |(feet, _)| feet.as_dvec3());
    let mut player = Player::new(PLACEHOLDERS, place);
    player.stop_flying(&game.world);
    let mut peak = 0.0_f32;
    let mut most = [0; 2];
    let controls = Controls {
        walk: [1.0, 0.0],
        ..Controls::default()
    };
    let start = Instant::now();
    for _ in 0..SECONDS * 100 {
        game.tick(&mut player, &controls, false);
        sounds.tick(&game, &player, 0.0);
        let mut frames = [[0.0; 2]; RATE as usize / 100];
        mixer.mix(&mut frames);
        assert!(frames.as_flattened().iter().all(|s| s.abs() <= 1.0));
        let samples = frames.as_flattened().iter();
        peak = samples.fold(peak, |peak, sample| peak.max(sample.abs()));
        let counts = mixer.counts();
        most = [0, 1].map(|n| most[n].max(counts[n]));
    }
    let played = start.elapsed().as_millis();
    let [on, heard] = most;
    println!(
        "{name}: read in {time} ms, played {SECONDS} s in {played} ms, {on} at once, {heard} \
         heard, peak {peak:.2}, soundscape {}",
        sounds.scape().unwrap_or("none")
    );
    for note in &sounds.notes {
        println!("  {note}");
    }
    for warning in sounds
        .warnings
        .iter()
        .filter(|w| !w.starts_with("scripts/"))
    {
        println!("  warning: {warning}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, game, maps @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let mut files = Files::open(folder.as_ref(), game).unwrap();
    if maps.is_empty() {
        read_files(&files);
    }
    for map in maps {
        play(&mut files, map);
    }
}
