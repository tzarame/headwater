//! Things that sound for as long as they move: trains, lifts, gates, wheels and what spins.
//! `docs/behaviour/sound.md`, sections 4.3 and 4.4.

use std::rc::Rc;

use headwater_formats::bsp::Entity;
use headwater_formats::sound::attenuation;
use headwater_game::{Game, Id};
use headwater_movement::TICK;

use crate::decisions::{HIGHEST_PITCH_AT, SLOWEST_ROTOR, STILL_AFTER};
use crate::doors::numbered;
use crate::keys::{flags, number, text};
use crate::library::{Cue, Library};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

pub struct Sounds {
    starts: Option<Rc<Cue>>,
    /// Goes on and on, whatever the file says.
    runs: Option<Rc<Cue>>,
    stops: Option<Rc<Cue>>,
    volume: f64,
    /// Instead of what the entries say.
    attenuation: Option<f64>,
    pitch: Pitch,
}

/// How the pitch follows the movement.
enum Pitch {
    Steady,
    /// While it stands, and at [`HIGHEST_PITCH_AT`].
    Train([f64; 2]),
    /// The full speed in degrees per second.
    Rotor(f64),
}

/// `None` for classes that make no such sounds.
pub fn read(class: &str, entity: &Entity, library: &mut Library) -> Option<Sounds> {
    let mut cue = |key| library.cue(&text(entity, key));
    let silent = Sounds {
        starts: None,
        runs: None,
        stops: None,
        volume: 1.0,
        attenuation: None,
        pitch: Pitch::Steady,
    };
    Some(match class {
        "func_tracktrain" => {
            let pitch = |key| number(entity, key).unwrap_or(100.0) / 100.0;
            Sounds {
                starts: cue("startsound"),
                runs: cue("movesound"),
                stops: cue("stopsound"),
                volume: match number(entity, "volume") {
                    // Some maps give a share, others a number up to 10.
                    Some(volume) if volume > 1.0 => (volume / 10.0).min(1.0),
                    volume => volume.unwrap_or(1.0).max(0.0),
                },
                pitch: Pitch::Train([pitch("movesoundminpitch"), pitch("movesoundmaxpitch")]),
                ..silent
            }
        }
        "func_movelinear" => Sounds {
            starts: cue("startsound"),
            stops: cue("stopsound"),
            ..silent
        },
        "func_rotating" => {
            let level = match flags(entity) {
                bits if bits & 128 != 0 => 60.0,
                bits if bits & 256 != 0 => 66.0,
                _ => 75.0,
            };
            let volume = number(entity, "volume").unwrap_or(10.0);
            Sounds {
                runs: cue("message"),
                volume: (volume / 10.0).clamp(0.0, 1.0),
                attenuation: Some(attenuation(level)),
                pitch: Pitch::Rotor(number(entity, "maxspeed").unwrap_or_default().abs()),
                ..silent
            }
        }
        "momentary_rot_button" => Sounds {
            runs: numbered(entity, "sounds", library),
            ..silent
        },
        _ => return None,
    })
}

/// One that is in the map now.
pub struct Mover {
    sounds: Rc<Sounds>,
    id: Id,
    runs: Option<VoiceId>,
    is_moving: bool,
    /// Seconds since it moved.
    still: f64,
}

impl Mover {
    pub fn new(sounds: Rc<Sounds>, id: Id) -> Self {
        Self {
            sounds,
            id,
            runs: None,
            is_moving: false,
            still: 0.0,
        }
    }

    pub fn tick(&mut self, stage: &mut Stage, game: &Game) {
        let Some(there) = game.whereabouts(self.id) else {
            return;
        };
        let sounds = self.sounds.clone();
        // Rounding turns nothing that anybody could see.
        let moves = there.speed > 0.01 || there.turning > 0.01;
        self.still = if moves {
            0.0
        } else {
            self.still + TICK.as_secs_f64()
        };
        let pitch = match sounds.pitch {
            Pitch::Steady => 1.0,
            Pitch::Train([low, high]) => low + (high - low) * there.speed / HIGHEST_PITCH_AT,
            Pitch::Rotor(full) => {
                let share = there.turning / full.max(f64::MIN_POSITIVE);
                SLOWEST_ROTOR + (1.0 - SLOWEST_ROTOR) * share.min(1.0)
            }
        };
        if moves && !self.is_moving {
            self.is_moving = true;
            self.play(&sounds.starts, 1.0, false, stage, game);
            self.runs = self.play(&sounds.runs, pitch, true, stage, game);
        } else if self.is_moving && self.still >= STILL_AFTER {
            self.is_moving = false;
            self.leave(stage);
            self.play(&sounds.stops, 1.0, false, stage, game);
        }
        if moves && let Some(runs) = self.runs {
            stage.set_pitch(runs, pitch, 0.0);
        }
    }

    fn play(
        &self,
        cue: &Option<Rc<Cue>>,
        pitch: f64,
        repeats: bool,
        stage: &mut Stage,
        game: &Game,
    ) -> Option<VoiceId> {
        let cue = cue.as_ref()?;
        let usual = Start::new(cue, Source::Thing(self.id), Place::Thing(self.id));
        let start = Start {
            volume: self.sounds.volume,
            pitch,
            attenuation: self.sounds.attenuation.unwrap_or(usual.attenuation),
            repeats,
            // The start of a train does not end the sound of its movement.
            adds: true,
            ..usual
        };
        stage.start(start, game)
    }

    /// Ends the sound of the movement.
    pub fn leave(&mut self, stage: &mut Stage) {
        if let Some(runs) = self.runs.take() {
            stage.stop(runs);
        }
    }
}
