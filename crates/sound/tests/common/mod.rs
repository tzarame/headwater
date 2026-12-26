//! A small game with own sounds and a player in one of its maps. Everything is mixed into memory.
#![allow(dead_code)]

use std::rc::Rc;

use glam::DVec3;
use headwater_files::Game as Files;
use headwater_formats::bsp::Map;
use headwater_game::{Exit, Game};
use headwater_movement::{Controls, Numbers, PLACEHOLDERS, Player};
use headwater_sound::{Floors, Kept, Mixer, RATE, Sounds, Stage};
use headwater_test_game::{GAME, MapFile, TempDir, WavFile, map_of_boxes, temporary, write_file};
use headwater_world::keep::{Keep, Reader, Writer};
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

pub const IDLE: Controls = Controls {
    walk: [0.0; 2],
    is_fast: false,
    jump: false,
    crouch: false,
    up: 0.0,
    look: [0.0; 2],
};

/// Looks and walks along a yaw.
pub fn walk(yaw: f32) -> Controls {
    Controls {
        walk: [1.0, 0.0],
        look: [0.0, yaw],
        ..IDLE
    }
}

pub fn look(yaw: f32) -> Controls {
    Controls {
        look: [0.0, yaw],
        ..IDLE
    }
}

/// So loud is a tone of [`steady`] in one channel when it is in full loudness and has no side.
pub const FULL: f64 = 0.5 * 0.72 * std::f64::consts::FRAC_1_SQRT_2;

/// Half as loud as a file can be, from the first sample on. Its loudness is the same at any moment,
/// so it can be measured in a few samples.
pub fn steady(seconds: f64, repeats: bool) -> Vec<u8> {
    let frames = (seconds * 44_100.0) as usize;
    let wave = |n: usize| {
        if (n / 50).is_multiple_of(2) {
            16_384
        } else {
            -16_384
        }
    };
    WavFile {
        smpl: repeats.then_some(0),
        ..WavFile::new(1, (0..frames).map(wave).collect())
    }
    .encode()
}

/// Entries that most tests need.
pub const SCRIPT: &str = r#"
"Test.Loop" { "wave" "loop.wav" "soundlevel" "SNDLVL_70dB" "channel" "CHAN_BODY" }
"Test.Everywhere" { "wave" "loop.wav" "soundlevel" "SNDLVL_NONE" }
"Test.Once" { "wave" "once.wav" "soundlevel" "SNDLVL_70dB" "channel" "CHAN_BODY" }
"Test.Quiet" { "wave" "loop.wav" "volume" "0.1" "soundlevel" "SNDLVL_70dB" }
"Any.Left" { "wave" "step.wav" }
"Any.Right" { "wave" "step.wav" }
"Metal.Left" { "wave" "step.wav" }
"Metal.Right" { "wave" "step.wav" }
"Ladder.Left" { "wave" "step.wav" }
"Wood.Left" { "wave" "step.wav" }
"Wood.Break" { "wave" "once.wav" "soundlevel" "SNDLVL_70dB" }
"Water.Left" { "wave" "step.wav" }
"Wade.Left" { "wave" "step.wav" }
"DoorSound.DefaultMove" { "wave" "once.wav" }
"DoorSound.DefaultArrive" { "wave" "once.wav" }
"DoorSound.DefaultLocked" { "wave" "once.wav" }
"RotDoorSound.DefaultMove" { "wave" "once.wav" }
"Player.Swim" { "wave" "once.wav" }
"Buttons.snd2" { "wave" "once.wav" }
"Buttons.snd9" { "wave" "once.wav" }
"#;

const SURFACES: &str = r#"
"default" { "stepleft" "Any.Left" "stepright" "Any.Right" }
"metal" { "stepleft" "Metal.Left" "stepright" "Metal.Right" }
"wood" { "stepleft" "Wood.Left" "stepright" "Wood.Left" "break" "Wood.Break" }
"ladder" { "stepleft" "Ladder.Left" "stepright" "Ladder.Left" }
"water" { "stepleft" "Water.Left" "stepright" "Water.Left" }
"wade" { "stepleft" "Wade.Left" "stepright" "Wade.Left" }
"#;

pub struct Play {
    /// The files are read when the map is opened.
    dir: TempDir,
    files: Files,
    pub game: Game,
    pub player: Player,
    pub sounds: Sounds,
    pub mixer: Mixer,
    /// Seconds since the start and the name of each sound that began.
    pub started: Vec<(f64, String)>,
    /// What was mixed since [`Play::clear`].
    pub heard: Vec<[f32; 2]>,
    steps: usize,
    /// Mixing takes most of the time, and some tests only ask what begins.
    pub is_mixed: bool,
}

/// What a test adds to the usual game: files below its folder.
pub type Extra<'a> = &'a [(&'a str, Vec<u8>)];

impl Play {
    /// A floor at height 0 and some walls. `models` are what the entities name `*1` and so on. The
    /// eyes are 60 above the feet.
    pub fn new(
        feet: [f64; 3],
        walls: &[[[f64; 3]; 2]],
        models: &[[[f64; 3]; 2]],
        entities: &str,
        extra: Extra,
    ) -> Self {
        let floor = [[-3000.0, -3000.0, -16.0], [3000.0, 3000.0, 0.0]];
        let mut all = vec![[&[floor], walls].concat()];
        all.extend(models.iter().map(|corners| vec![*corners]));
        let text = format!("{{\n\"classname\" \"worldspawn\"\n}}\n{entities}");
        Self::of_map(&map_of_boxes(&all, &text), feet, PLACEHOLDERS, extra)
    }

    /// Goes on in another map with the same floor. Both need the landmark `mark`. Loading takes 0.2
    /// seconds.
    pub fn go_on(mut self, entities: &str) -> Self {
        let floor = [[-3000.0, -3000.0, -16.0], [3000.0, 3000.0, 0.0]];
        let text = format!("{{\n\"classname\" \"worldspawn\"\n}}\n{entities}");
        let path = self.dir.path().join("next.bsp");
        write_file(&path, map_of_boxes(&[vec![floor]], &text).encode());
        let mut map = self.files.open_map(path.as_ref()).unwrap();
        let exit = Exit {
            map: "next".to_owned(),
            landmark: "mark".to_owned(),
        };
        let luggage = self.game.pack(&exit, &mut map).unwrap();
        let stage = self.sounds.end();
        let mut frames = vec![[0.0; 2]; RATE as usize / 5];
        self.mixer.mix(&mut frames);
        self.heard.extend(frames);
        let player = &mut self.player;
        let arrive = |map, solids| Game::arrive(map, solids, &luggage, player);
        let (game, sounds) = enter(&self.files, map, stage, arrive);
        Self {
            game,
            sounds,
            started: Vec::new(),
            ..self
        }
    }

    /// Goes on from a save of this moment. The sounds of before end while it loads, in 0.2 seconds.
    pub fn save_and_load(mut self) -> Self {
        let data = self.game.save(&self.player).unwrap();
        let mut to = Writer::default();
        self.sounds.kept(&self.game).put(&mut to);
        let kept = Kept::take(&mut Reader { bytes: &to.bytes }).unwrap();
        let path = self.dir.path().join("own.bsp");
        let map = self.files.open_map(path.as_ref()).unwrap();
        let stage = self.sounds.end();
        let mut frames = vec![[0.0; 2]; RATE as usize / 5];
        self.mixer.mix(&mut frames);
        let begin = |map, solids| {
            let (timing, arms) = (Timing::default(), Rc::default());
            Game::restore(map, solids, timing, arms, &data).unwrap().0
        };
        let (game, mut sounds) = enter(&self.files, map, stage, begin);
        sounds.resume(kept);
        Self {
            game,
            sounds,
            started: Vec::new(),
            heard: Vec::new(),
            ..self
        }
    }

    pub fn of_map(map: &MapFile, feet: [f64; 3], numbers: Numbers, extra: Extra) -> Self {
        let dir = temporary();
        let write = |name: &str, content: &[u8]| {
            write_file(&dir.path().join(GAME).join(name), content);
        };
        let list = |key: &str, name: &str| format!("list {{ {key} {name} }}");
        for (name, text) in [
            (
                "scripts/game_sounds_manifest.txt",
                &*list("precache_file", "scripts/sounds.txt"),
            ),
            ("scripts/sounds.txt", SCRIPT),
            (
                "scripts/surfaceproperties_manifest.txt",
                &list("file", "scripts/surfaces.txt"),
            ),
            ("scripts/surfaces.txt", SURFACES),
            (
                "scripts/soundscapes_manifest.txt",
                &list("file", "scripts/scapes.txt"),
            ),
            ("scripts/scapes.txt", ""),
        ] {
            write(name, text.as_bytes());
        }
        write("sound/loop.wav", &steady(1.0, true));
        write("sound/once.wav", &steady(0.5, false));
        write("sound/step.wav", &steady(0.05, false));
        for (name, content) in extra {
            write(name, content);
        }
        let path = dir.path().join("own.bsp");
        write_file(&path, map.encode());
        let mut files = Files::open(dir.path(), GAME).unwrap();
        let map = files.open_map(path.as_ref()).unwrap();
        let (stage, mixer) = Stage::new(1.0);
        let begin = |map, solids| Game::new(map, solids, true);
        let (game, sounds) = enter(&files, map, stage, begin);
        let mut player = Player::new(numbers, DVec3::from(feet) + DVec3::Z * 0.05);
        player.stop_flying(&game.world);
        Self {
            dir,
            files,
            game,
            player,
            sounds,
            mixer,
            started: Vec::new(),
            heard: Vec::new(),
            steps: 0,
            is_mixed: true,
        }
    }

    pub fn step(&mut self, controls: Controls, is_using: bool) {
        self.game.tick(&mut self.player, &controls, is_using);
        self.sounds.tick(&self.game, &self.player, controls.look[1]);
        self.steps += 1;
        let time = self.steps as f64 / 100.0;
        let names = self.sounds.started().iter();
        self.started
            .extend(names.map(|name| (time, name.to_string())));
        if !self.is_mixed {
            return;
        }
        let mut frames = [[0.0; 2]; RATE as usize / 100];
        self.mixer.mix(&mut frames);
        self.heard.extend(frames);
    }

    pub fn run(&mut self, controls: Controls, seconds: f64) -> &mut Self {
        for _ in 0..(seconds * 100.0).round() as usize {
            self.step(controls, false);
        }
        self
    }

    pub fn wait(&mut self, seconds: f64) -> &mut Self {
        self.run(IDLE, seconds)
    }

    /// Presses the use key for a moment.
    pub fn press(&mut self, yaw: f32) -> &mut Self {
        self.step(look(yaw), true);
        self
    }

    /// Puts the feet somewhere.
    pub fn go(&mut self, feet: [f64; 3]) -> &mut Self {
        let feet = DVec3::from(feet) + DVec3::Z * 0.05;
        self.player.teleport(feet, DVec3::ZERO, &self.game.world);
        self
    }

    /// Loudness of the left and the right channel within the last hundredth of a second.
    pub fn loudness(&self) -> [f64; 2] {
        let last = &self.heard[self.heard.len() - 441..];
        [0, 1].map(|side| {
            let squares = last.iter().map(|f| f64::from(f[side]).powi(2));
            (squares.sum::<f64>() / 441.0).sqrt()
        })
    }

    /// How often a sound began.
    pub fn count(&self, name: &str) -> usize {
        self.started.iter().filter(|(_, own)| own == name).count()
    }

    pub fn names(&self) -> Vec<&str> {
        self.started.iter().map(|(_, name)| &**name).collect()
    }
}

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
    let mut game = begin(map.clone(), solids);
    game.learn(Timing::load(files, &map, &models));
    game.arms = models.arsenal.clone();
    let sounds = Sounds::new(stage, files, &map, &models, floors, &game);
    (game, sounds)
}

/// Keys of an entity and their values.
pub type Keys<'a> = &'a [(&'a str, &'a str)];

/// An entity as text.
pub fn entity(pairs: Keys) -> String {
    let pairs = pairs.iter();
    let pairs = pairs.map(|(key, value)| format!("\"{key}\" \"{value}\"\n"));
    format!("{{\n{}}}\n", pairs.collect::<String>())
}

pub fn assert_near(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a} is not {b}");
}
