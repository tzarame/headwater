//! `ambient_generic`: any sound that the author of a map puts somewhere.
//! `docs/behaviour/sound.md`, section 3.

use std::rc::Rc;

use headwater_formats::bsp::Entity;
use headwater_formats::sound::attenuation;
use headwater_game::{Game, Id};
use headwater_world::keep;

use crate::decisions::{ATTENUATIONS, FADE_UNIT, RADIUS_TIMES_ATTENUATION, USUAL_LEVEL};
use crate::keys::{flags, number, parse, text};
use crate::library::{Cue, Library};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

const EVERYWHERE: u32 = 1;
const STARTS_SILENT: u32 = 16;
/// A new sound does not cut off the one before.
const ADDS: u32 = 32;

/// What the map says about it.
pub struct Keys {
    cue: Rc<Cue>,
    flags: u32,
    /// From 0 to 1.
    volume: f64,
    attenuation: f64,
    radius: Option<f64>,
    /// Name of the thing that sounds instead, in lower case.
    source: String,
    /// In seconds.
    fade_in: f64,
    fade_out: f64,
    first_volume: f64,
    /// Only for a file: an entry has its own pitch.
    pitch: Option<Pitch>,
}

#[derive(Clone, Copy)]
struct Pitch {
    usual: f64,
    first: f64,
    spin_up: f64,
    spin_down: f64,
}

/// `None` if it can never be heard.
pub fn read(entity: &Entity, library: &mut Library) -> Option<Keys> {
    let cue = library.cue(&text(entity, "message"))?;
    let number = |key| number(entity, key).unwrap_or_default().max(0.0);
    let seconds = |key| number(key) * FADE_UNIT;
    let flags = flags(entity);
    let radius = Some(number("radius")).filter(|radius| *radius > 0.0);
    let [least, most] = ATTENUATIONS;
    let attenuation = match (cue.attenuation, radius) {
        _ if flags & EVERYWHERE != 0 => 0.0,
        (Some(attenuation), _) => attenuation,
        (None, Some(radius)) => (RADIUS_TIMES_ATTENUATION / radius).clamp(least, most),
        (None, None) => attenuation(USUAL_LEVEL),
    };
    let share = |key, usual| self::number(entity, key).unwrap_or(usual) / 100.0;
    let pitch = Pitch {
        usual: share("pitch", 100.0),
        first: share("pitchstart", 100.0),
        spin_up: seconds("spinup"),
        spin_down: seconds("spindown"),
    };
    Some(Keys {
        flags,
        volume: tenths(self::number(entity, "health").unwrap_or(10.0)),
        attenuation,
        radius: radius.filter(|_| attenuation > 0.0),
        source: text(entity, "sourceentityname").to_ascii_lowercase(),
        fade_in: seconds("fadein"),
        fade_out: seconds("fadeout"),
        first_volume: tenths(number("volstart")),
        pitch: cue.attenuation.is_none().then_some(pitch),
        cue,
    })
}

fn tenths(volume: f64) -> f64 {
    (volume / 10.0).clamp(0.0, 1.0)
}

/// One that is in the map now.
pub struct Ambient {
    keys: Rc<Keys>,
    id: Id,
    place: Place,
    volume: f64,
    pitch: f64,
    /// With the time of the game in which they began.
    voices: Vec<(VoiceId, f64)>,
}

/// What a save keeps of it: volume, pitch, and for how many seconds its sounds go on already.
#[derive(Clone)]
pub struct Kept {
    volume: f64,
    pitch: f64,
    played: Vec<f64>,
}
keep!(struct Kept { volume, pitch, played });

impl Ambient {
    /// `kept`: how it was in the save that the game goes on from.
    pub fn new(
        keys: Rc<Keys>,
        id: Id,
        kept: Option<&Kept>,
        stage: &mut Stage,
        game: &Game,
    ) -> Self {
        let source = Some(&keys.source).filter(|name| !name.is_empty());
        let source = source.and_then(|name| game.find(name).first().copied());
        let mut ambient = Self {
            id,
            place: match keys.attenuation {
                0.0 => Place::Everywhere,
                _ => Place::Thing(source.unwrap_or(id)),
            },
            volume: keys.volume,
            pitch: keys.pitch.map_or(1.0, |pitch| pitch.usual),
            voices: Vec::new(),
            keys,
        };
        if let Some(kept) = kept {
            ambient.resume(kept, stage, game);
        } else if ambient.keys.flags & (STARTS_SILENT | ADDS) == 0 {
            ambient.play(stage, game);
        }
        ambient
    }

    pub fn kept(&self, stage: &Stage, game: &Game) -> Kept {
        let voices = self.voices.iter().filter(|(id, _)| stage.is_on(*id));
        Kept {
            volume: self.volume,
            pitch: self.pitch,
            played: voices.map(|(_, begin)| game.time(1.0) - begin).collect(),
        }
    }

    /// shortcut: where it is in its file does not count changes of its pitch. Ask the mixer if anybody
    /// hears that.
    fn resume(&mut self, kept: &Kept, stage: &mut Stage, game: &Game) {
        (self.volume, self.pitch) = (kept.volume, kept.pitch);
        for played in &kept.played {
            // What gets louder or higher in its first seconds is on its way there.
            let on_the_way = |(from, seconds): (f64, f64), to: f64| {
                let left = (seconds - played).max(0.0);
                (left > 0.0).then(|| (to + (from - to) * left / seconds, left))
            };
            let usual = self.start(&self.keys);
            let spin = self.keys.pitch.map(|pitch| (pitch.first, pitch.spin_up));
            let spin = spin.and_then(|spin| on_the_way(spin, self.pitch));
            let start = Start {
                fade: usual.fade.and_then(|fade| on_the_way(fade, 1.0)),
                pitch: spin.map_or(self.pitch, |(now, _)| now),
                played: *played,
                ..usual
            };
            let voice = stage.start(start, game);
            if let Some((voice, (_, left))) = voice.zip(spin) {
                stage.set_pitch(voice, self.pitch, left);
            }
            self.voices
                .extend(voice.map(|id| (id, game.time(1.0) - played)));
        }
    }

    pub fn told(&mut self, input: &str, parameter: &str, stage: &mut Stage, game: &Game) {
        let given = parse(parameter);
        self.voices.retain(|(id, _)| stage.is_on(*id));
        match (input, given) {
            ("playsound", _) => self.play(stage, game),
            ("stopsound", _) => self.stop(stage),
            ("togglesound", _) if self.voices.is_empty() => self.play(stage, game),
            ("togglesound", _) => self.stop(stage),
            ("volume", Some(volume)) => {
                self.volume = tenths(volume);
                for (id, _) in &self.voices {
                    stage.set_volume(*id, self.volume);
                }
                if self.volume == 0.0 {
                    self.cut(stage);
                }
            }
            ("pitch", Some(pitch)) if self.keys.pitch.is_some() => {
                self.pitch = pitch / 100.0;
                for (id, _) in &self.voices {
                    stage.set_pitch(*id, self.pitch, 0.0);
                }
            }
            ("fadeout", _) => {
                let seconds = given.unwrap_or_default();
                let voices = self.voices.drain(..);
                voices.for_each(|(id, _)| stage.end(id, seconds));
            }
            _ => {}
        }
    }

    fn play(&mut self, stage: &mut Stage, game: &Game) {
        let keys = self.keys.clone();
        if keys.flags & ADDS == 0 {
            self.cut(stage);
        }
        if self.volume == 0.0 {
            self.volume = keys.volume;
        }
        let start = self.start(&keys);
        let spin = keys.pitch.filter(|pitch| pitch.spin_up > 0.0);
        let start = Start {
            pitch: spin.map_or(start.pitch, |pitch| pitch.first),
            ..start
        };
        let Some(id) = stage.start(start, game) else {
            return;
        };
        if let Some(pitch) = spin {
            stage.set_pitch(id, self.pitch, pitch.spin_up);
        }
        self.voices.push((id, game.time(1.0)));
    }

    fn start<'a>(&self, keys: &'a Keys) -> Start<'a> {
        let first = keys.first_volume / self.volume.max(f64::MIN_POSITIVE);
        Start {
            volume: self.volume,
            pitch: self.pitch,
            attenuation: keys.attenuation,
            radius: keys.radius,
            fade: (keys.fade_in > 0.0).then_some((first.min(1.0), keys.fade_in)),
            // It cuts off only what it has started itself.
            adds: true,
            ..Start::new(&keys.cue, Source::Thing(self.id), self.place)
        }
    }

    fn stop(&mut self, stage: &mut Stage) {
        let fade = self.keys.fade_out;
        let spin = self.keys.pitch.filter(|pitch| pitch.spin_down > 0.0);
        for (id, _) in self.voices.drain(..) {
            if let Some(pitch) = spin {
                stage.set_pitch(id, pitch.first, pitch.spin_down);
                stage.end_with_pitch(id);
            }
            if fade > 0.0 {
                stage.end(id, fade);
            } else if spin.is_none() {
                stage.stop(id);
            }
        }
    }

    /// Ends everything at once.
    pub fn cut(&mut self, stage: &mut Stage) {
        self.voices.drain(..).for_each(|(id, _)| stage.stop(id));
    }
}
