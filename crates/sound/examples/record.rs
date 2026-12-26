//! Plays a map without a window and writes what one would hear into a WAV file. Needs an installed game and
//! changes nothing in it. The file holds sounds of the game, so it must not lie in the repository.
//!
//! cargo run --release -p headwater-sound --example record -- <GAME_FOLDER> <GAME> <MAP> <FILE.wav>
//!     [signal=SECONDS:NAME.INPUT]... [ACTION]...
//!
//! signal: sent so many seconds after the start, for example to a scene.
//!
//! Actions, one after another:
//!   at=X,Y,Z           puts the feet there. As the first one it is the start, and the map does not
//!                      begin its story then
//!   wait=SECONDS       stands still
//!   to=X,Y             walks there on a straight line
//!   run=X,Y, sneak=X,Y the same, faster or crouched
//!   look=PITCH,YAW     turns there at once
//!   use                presses the use key
//!   hit                presses the attack key
//!   jump               jumps and waits until it is over
//!
//! Whoever walks into an exit is in the next map after a second of silence, which stands for loading.
//! The action ends there, the next ones go on in that map.

use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use glam::{DVec2, DVec3};
use headwater_files::Game as Files;
use headwater_formats::bsp::{Entity, Map};
use headwater_game::{Exit, Game};
use headwater_movement::{Controls, PLACEHOLDERS, Player, TICK};
use headwater_sound::{Floors, Mixer, RATE, Sounds, Stage};
use headwater_world::items;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::pieces;
use headwater_world::placement;
use headwater_world::solid::Solids;
use headwater_world::talk;
use headwater_world::timing::Timing;

/// Frames mixed after each step of the game.
const FRAMES: usize = RATE as usize / 100;

struct Recorder {
    files: Files,
    game: Game,
    player: Player,
    /// `None` only between two maps.
    sounds: Option<Sounds>,
    /// How many maps came before this one.
    exits: usize,
    mixer: Mixer,
    look: [f32; 2],
    recorded: Vec<[f32; 2]>,
    scape: Option<String>,
    /// For mixing, and for deciding what is heard.
    times: [Duration; 2],
    most: [usize; 2],
}

impl Recorder {
    fn step(&mut self, controls: Controls, is_using: bool) {
        let controls = Controls {
            look: self.look,
            ..controls
        };
        if let Some(jump) = self.game.tick(&mut self.player, &controls, is_using) {
            self.look = jump.look.unwrap_or(self.look);
            println!("{:6.1} s  carried to {:.0}", self.now(), self.player.feet());
        }
        let start = Instant::now();
        let sounds = self.sounds.as_mut().expect("the map has sounds");
        sounds.tick(&self.game, &self.player, self.look[1]);
        self.times[1] += start.elapsed();
        let now = self.recorded.len() as f64 / f64::from(RATE);
        for name in sounds.started() {
            println!("{now:6.1} s  {name}");
        }
        if sounds.scape() != self.scape.as_deref() {
            self.scape = sounds.scape().map(str::to_owned);
            println!("{now:6.1} s  soundscape {:?}", self.scape);
        }
        self.mix();
        if let Some(exit) = self.game.exit.take() {
            self.go_on(&exit);
        }
    }

    fn mix(&mut self) {
        let start = Instant::now();
        let mut frames = [[0.0; 2]; FRAMES];
        self.mixer.mix(&mut frames);
        self.times[0] += start.elapsed();
        self.recorded.extend(frames);
        let counts = self.mixer.counts();
        self.most = [0, 1].map(|n| self.most[n].max(counts[n]));
    }

    fn go_on(&mut self, exit: &Exit) {
        println!("{:6.1} s  goes to {}", self.now(), exit.map);
        let mut map = self.files.open_map(exit.map.as_ref()).unwrap();
        items::add_patterns(&mut map);
        pieces::add_patterns(&self.files, &mut map);
        talk::add_scenes(&self.files, &mut map);
        let luggage = self.game.pack(exit, &mut map).unwrap();
        let stage = self.sounds.take().expect("the map has sounds").end();
        (0..100).for_each(|_| self.mix());
        let player = &mut self.player;
        let arrive = |map, solids| Game::arrive(map, solids, &luggage, player);
        let (game, sounds) = enter(&self.files, map, stage, arrive);
        self.game = game;
        self.sounds = Some(sounds);
        self.exits += 1;
        self.scape = None;
        println!("{:6.1} s  comes to {:.0}", self.now(), self.player.feet());
    }

    fn now(&self) -> f64 {
        self.recorded.len() as f64 / f64::from(RATE)
    }

    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds / TICK.as_secs_f64()) as usize {
            self.step(Controls::default(), false);
        }
    }

    fn walk(&mut self, to: DVec2, is_fast: bool, crouch: bool) {
        let mut stuck = 0;
        let exits = self.exits;
        while self.exits == exits {
            let before = self.player.feet();
            let way = to - before.truncate();
            // People let the player pass after a second.
            if way.length() < 4.0 || stuck > 200 {
                break;
            }
            self.look[1] = way.to_angle().to_degrees() as f32;
            let controls = Controls {
                walk: [1.0, 0.0],
                is_fast,
                crouch,
                ..Controls::default()
            };
            self.step(controls, false);
            let made = self.player.feet().distance(before);
            stuck = if made < 0.1 { stuck + 1 } else { 0 };
        }
        println!("{:6.1} s  at {:.0}", self.now(), self.player.feet());
    }

    fn act(&mut self, action: &str) {
        let (name, value) = action.split_once('=').unwrap_or((action, ""));
        let numbers: Vec<f64> = value.split(',').filter_map(|n| n.parse().ok()).collect();
        match (name, &numbers[..]) {
            ("wait", [seconds]) => self.wait(*seconds),
            ("to" | "run" | "sneak", [x, y]) => {
                self.walk(DVec2::new(*x, *y), name == "run", name == "sneak");
            }
            ("look", [pitch, yaw]) => self.look = [*pitch as f32, *yaw as f32],
            ("at", [x, y, z]) => {
                let feet = DVec3::new(*x, *y, *z);
                self.player.teleport(feet, DVec3::ZERO, &self.game.world);
            }
            ("use", _) => self.step(Controls::default(), true),
            ("hit", _) => {
                self.game.wants.attack = true;
                self.step(Controls::default(), false);
            }
            ("jump", _) => {
                let jump = Controls {
                    jump: true,
                    ..Controls::default()
                };
                self.step(jump, false);
                self.wait(1.0);
            }
            _ => panic!("not understood: {action}"),
        }
    }
}

/// Loads what belongs to a map.
fn enter(
    files: &Files,
    map: Map,
    stage: Stage,
    begin: impl FnOnce(Rc<Map>, Solids) -> Game,
) -> (Game, Sounds) {
    let map = Rc::new(map);
    let models = Models::load(files, &map);
    let materials = Materials::load(files, &map, &models);
    let mut solids = Solids::new(&map, &models);
    let floors = Floors::new(&map, &models, &materials, &mut solids);
    drop(materials);
    let mut game = begin(map.clone(), solids);
    game.learn(Timing::load(files, &map, &models));
    game.arms = models.arsenal.clone();
    let start = Instant::now();
    let sounds = Sounds::new(stage, files, &map, &models, floors, &game);
    println!("sounds read in {:.0?}", start.elapsed());
    for note in &sounds.notes {
        println!("{note}");
    }
    for warning in files.take_warnings().iter().chain(&sounds.warnings) {
        println!("warning: {warning}");
    }
    (game, sounds)
}

/// 16 bits, two channels.
fn save(file: &Path, frames: &[[f32; 2]]) {
    let samples = frames.as_flattened().iter();
    let samples = samples.map(|sample| (sample.clamp(-1.0, 1.0) * 32767.0) as i16);
    let samples: Vec<u8> = samples.flat_map(i16::to_le_bytes).collect();
    let size = samples.len() as u32;
    let mut data = Vec::new();
    data.extend(b"RIFF");
    data.extend((36 + size).to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(16_u32.to_le_bytes());
    data.extend([1_u16, 2].map(u16::to_le_bytes).as_flattened());
    data.extend([RATE, RATE * 4].map(u32::to_le_bytes).as_flattened());
    data.extend([4_u16, 16].map(u16::to_le_bytes).as_flattened());
    data.extend(b"data");
    data.extend(size.to_le_bytes());
    data.extend(samples);
    std::fs::write(file, data).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, map, file, actions @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let file = std::path::absolute(file).unwrap();
    let place = file.parent().unwrap().canonicalize().unwrap();
    assert!(
        !place.ancestors().any(|folder| folder.join(".git").exists()),
        "sounds of the game do not belong into a repository"
    );

    let mut files = Files::open(folder.as_ref(), name).unwrap();
    let mut map = files.open_map(map.as_ref()).unwrap();
    let count = actions.partition_point(|action| action.starts_with("signal="));
    let (signals, actions) = actions.split_at(count);
    let mut pairs = vec![("classname".into(), "logic_auto".into())];
    for signal in signals {
        let (time, signal) = signal[7..].split_once(':').expect("SECONDS:NAME.INPUT");
        let (name, input) = signal.rsplit_once('.').expect("SECONDS:NAME.INPUT");
        let value = format!("{name},{input},,{time},-1");
        pairs.push(("OnMapSpawn".into(), value.into()));
    }
    map.entities.push(Entity { pairs, model: None });
    items::add_patterns(&mut map);
    pieces::add_patterns(&files, &mut map);
    talk::add_scenes(&files, &mut map);
    let (at, actions) = match actions.split_first() {
        Some((first, rest)) if first.starts_with("at=") => (Some(&first[3..]), rest),
        _ => (None, actions),
    };
    let (feet, angles) = placement::start(&map).unwrap();
    let (stage, mixer) = Stage::new(1.0);
    let begin = |map, solids| Game::new(map, solids, at.is_none());
    let (game, sounds) = enter(&files, map, stage, begin);
    let feet = match at {
        Some(text) => {
            let numbers: Vec<f64> = text.split(',').map(|n| n.parse().unwrap()).collect();
            DVec3::from_slice(&numbers)
        }
        None => feet.as_dvec3(),
    };
    let mut player = Player::new(PLACEHOLDERS, feet);
    println!("start: {:?}", player.stop_flying(&game.world));
    let mut recorder = Recorder {
        files,
        game,
        player,
        sounds: Some(sounds),
        exits: 0,
        mixer,
        look: [angles[0], angles[1]],
        recorded: Vec::new(),
        scape: None,
        times: [Duration::ZERO; 2],
        most: [0; 2],
    };
    for action in actions {
        recorder.act(action);
    }
    save(&file, &recorder.recorded);
    let seconds = recorder.now();
    let [mixing, deciding] = recorder
        .times
        .map(|time| time.as_secs_f64() * 1000.0 / seconds);
    let [on, heard] = recorder.most;
    println!(
        "{seconds:.0} s written to {}; for each of them {mixing:.1} ms of mixing and \
         {deciding:.1} ms of deciding; at most {on} sounds at once, {heard} of them heard",
        file.display()
    );
}
