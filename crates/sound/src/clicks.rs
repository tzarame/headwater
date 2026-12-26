//! The sounds of a menu. They have a mixer of their own, because those of the map stand still behind
//! a menu.

use std::f32::consts::FRAC_1_SQRT_2;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use headwater_files::Game;
use headwater_formats::sound::{MAX_FILE, Sound};

use crate::decisions::{NO_MUSIC, RATE};
use crate::mixer::{Command, Mixer, Voice};

/// So many go on at once at most.
const MOST: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Another line is chosen.
    Over,
    /// A button goes down on it, and up again.
    Press,
    Release,
}

/// In the order of [`Click`]: `docs/behaviour/menu-saves.md`, 1.2.
const FILES: [&str; 3] = ["buttonrollover", "buttonclick", "buttonclickrelease"];

pub struct Clicks {
    /// `None` for those that the game does not have.
    sounds: [Option<Arc<Sound>>; 3],
    commands: SyncSender<Command>,
    over: Receiver<Box<Voice>>,
    /// Those that go on.
    count: usize,
}

impl Clicks {
    /// `volume`: 1 is the usual one. Also gives what is wrong with the files.
    pub fn new(files: &Game, volume: f32) -> (Self, Mixer, Vec<String>) {
        let mut wrong = Vec::new();
        let sounds = FILES.map(|name| {
            let name = format!("sound/ui/{name}.wav");
            let sound = files.load(&name, MAX_FILE).and_then(Sound::read);
            let sound = sound.map_err(|reason| wrong.push(format!("{name}: {reason}")));
            Some(Arc::new(sound.ok()?.0))
        });
        let (commands, taken) = sync_channel(MOST);
        let (give, over) = sync_channel(MOST);
        let clicks = Self {
            sounds,
            commands,
            over,
            count: 0,
        };
        (clicks, Mixer::new(taken, give, volume), wrong)
    }

    /// `volume` is what the user wants to hear of everything but music.
    pub fn play(&mut self, click: Click, volume: f64) {
        self.count -= self.over.try_iter().count();
        let Some(sound) = &self.sounds[click as usize] else {
            return;
        };
        let gains = match sound.channels {
            1 => [FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2, 0.0],
            _ => [1.0, 0.0, 0.0, 1.0],
        };
        let gains = gains.map(|gain| gain * (NO_MUSIC * volume) as f32);
        let speed = f64::from(sound.rate) / f64::from(RATE);
        let voice = Voice::new(0, sound.clone(), None, gains, speed);
        if self.count < MOST && self.commands.try_send(Command::Start(voice)).is_ok() {
            self.count += 1;
        }
    }
}
