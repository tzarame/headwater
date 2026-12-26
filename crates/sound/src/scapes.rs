//! Soundscapes: the hum, the drops and the far trains of a place.
//! `docs/behaviour/sound.md`, section 5.

use std::rc::Rc;

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_formats::sound::{Place as Where, Range, ScapeLoop};
use headwater_game::{Game, Id};
use headwater_movement::TICK;
use headwater_world::keep;

use crate::decisions::{SCAPE_CHANGE, SCAPE_EVERY, SHORTEST_PAUSE};
use crate::floors::POINT;
use crate::keys::{number, text};
use crate::library::{Cue, Library};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

/// An `env_soundscape`: what it plays and where one hears it.
pub struct Keys {
    name: String,
    loops: Vec<Part>,
    randoms: Vec<(Part, Range)>,
    /// `None` without a limit.
    radius: Option<f64>,
    starts_off: bool,
}

impl Keys {
    /// Whether nobody could hear a difference.
    fn is_same(&self, other: &Self) -> bool {
        let parts = |keys: &Self| -> Vec<Spot> {
            let randoms = keys.randoms.iter().map(|(part, _)| part);
            let all = keys.loops.iter().chain(randoms);
            all.map(|part| part.place.clone()).collect()
        };
        self.name.eq_ignore_ascii_case(&other.name) && parts(self) == parts(other)
    }
}

struct Part {
    cue: Rc<Cue>,
    place: Spot,
    attenuation: f64,
}

#[derive(Clone, PartialEq)]
enum Spot {
    Around,
    /// The name of a thing in lower case.
    Named(String),
    Random,
}

/// `None` if nobody describes its soundscape.
pub fn read(entity: &Entity, library: &mut Library) -> Option<Keys> {
    let name = text(entity, "soundscape");
    let mut warnings = Vec::new();
    let scape = library.scapes.get(&name, &mut warnings);
    library.warnings.extend(warnings);
    let Some(scape) = scape else {
        library.warnings.push(format!(
            "soundscape {name:?} is not described anywhere, its places are left out"
        ));
        return None;
    };
    let mut part = |sound: &ScapeLoop| {
        let place = match sound.place {
            Where::Around => Spot::Around,
            Where::Random => Spot::Random,
            // Without a name the author did not want it here.
            Where::Numbered(number) => match text(entity, &format!("position{number}")) {
                name if name.is_empty() => return None,
                name => Spot::Named(name.to_ascii_lowercase()),
            },
        };
        let waves = library.waves(&sound.waves);
        if waves.is_empty() {
            library.missing.extend(sound.waves.iter().cloned());
            return None;
        }
        Some(Part {
            cue: Rc::new(Cue::new(&sound.waves[0], waves, sound.volume, sound.pitch)),
            attenuation: match place {
                Spot::Named(_) => sound.attenuation,
                _ => 0.0,
            },
            place,
        })
    };
    let randoms = scape.randoms.iter();
    Some(Keys {
        name,
        loops: scape.loops.iter().filter_map(&mut part).collect(),
        randoms: randoms
            .filter_map(|random| Some((part(&random.sound)?, random.time)))
            .collect(),
        radius: number(entity, "radius").filter(|radius| *radius >= 0.0),
        starts_off: number(entity, "StartDisabled").is_some_and(|number| number != 0.0),
    })
}

/// One that is in the map now.
struct Spring {
    id: Id,
    keys: Rc<Keys>,
    is_on: bool,
}

/// A sound that goes on.
struct Running {
    voice: VoiceId,
    file: *const headwater_formats::sound::Sound,
    place: Spot,
}

#[derive(Default)]
pub struct Scapes {
    springs: Vec<Spring>,
    /// What plays now. It goes on even when the thing it came from is gone.
    current: Option<(Id, Rc<Keys>)>,
    running: Vec<Running>,
    /// Seconds until each of the random sounds.
    pauses: Vec<f64>,
    until_choice: f64,
}

/// What a save keeps: which of them are on, and which one plays.
#[derive(Clone)]
pub struct Kept {
    on: Vec<(Id, bool)>,
    current: Option<Id>,
}
keep!(struct Kept { on, current });

impl Scapes {
    pub fn kept(&self) -> Kept {
        Kept {
            on: self.springs.iter().map(|own| (own.id, own.is_on)).collect(),
            current: self.current.as_ref().map(|(id, _)| *id),
        }
    }

    /// Goes on as in a save. All that is random begins anew.
    pub fn resume(&mut self, kept: &Kept, stage: &mut Stage, game: &Game) {
        for spring in &mut self.springs {
            let own = kept.on.iter().find(|(id, _)| *id == spring.id);
            spring.is_on = own.map_or(spring.is_on, |(_, is_on)| *is_on);
        }
        let mut springs = self.springs.iter();
        let own = springs.find(|own| Some(own.id) == kept.current);
        if let Some(chosen) = own.map(|own| (own.id, own.keys.clone())) {
            self.change(chosen, stage, game);
        }
    }

    pub fn add(&mut self, keys: Rc<Keys>, id: Id) {
        self.springs.push(Spring {
            id,
            is_on: !keys.starts_off,
            keys,
        });
    }

    /// The name of the soundscape that plays now, as the map has it.
    pub fn name(&self) -> Option<&str> {
        Some(&self.current.as_ref()?.1.name)
    }

    pub fn told(&mut self, id: Id, input: &str) {
        for spring in self.springs.iter_mut().filter(|spring| spring.id == id) {
            spring.is_on = match input {
                "enable" => true,
                "disable" => false,
                _ => !spring.is_on,
            };
        }
    }

    pub fn tick(&mut self, stage: &mut Stage, game: &Game, ears: DVec3) {
        let time = TICK.as_secs_f64();
        self.until_choice -= time;
        if self.until_choice <= 0.0 {
            self.until_choice += SCAPE_EVERY;
            if let Some(chosen) = self.choose(game, ears) {
                self.change(chosen, stage, game);
            }
        }
        let Some((_, keys)) = self.current.clone() else {
            return;
        };
        for ((part, range), pause) in keys.randoms.iter().zip(&mut self.pauses) {
            *pause -= time;
            if *pause <= 0.0 {
                *pause += stage.random.within(*range).max(SHORTEST_PAUSE);
                play(part, None, false, stage, game);
            }
        }
    }

    /// The nearest one that is in sight, closed doors block it too. Nobody: everything stays as it is.
    fn choose(&mut self, game: &Game, eyes: DVec3) -> Option<(Id, Rc<Keys>)> {
        let place = |spring: &Spring| Some(game.whereabouts(spring.id)?.bounds[0]);
        self.springs.retain(|spring| place(spring).is_some());
        let near = self.springs.iter().filter_map(|spring| {
            let there = place(spring).filter(|_| spring.is_on)?;
            let distance = there.distance(eyes);
            let is_near = spring.keys.radius.is_none_or(|radius| distance <= radius);
            is_near.then_some((distance, there, spring))
        });
        let mut near: Vec<_> = near.collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let from = eyes - DVec3::Z * POINT.height / 2.0;
        let seen = |(_, there, _): &(f64, DVec3, &Spring)| {
            game.world.sweep(POINT, from, *there - eyes).is_none()
        };
        let (_, _, spring) = near.into_iter().find(seen)?;
        Some((spring.id, spring.keys.clone()))
    }

    fn change(&mut self, (id, keys): (Id, Rc<Keys>), stage: &mut Stage, game: &Game) {
        // Several can stand for the same soundscape: then the pauses go on too.
        if let Some((now, before)) = &mut self.current
            && (*now == id || before.is_same(&keys))
        {
            *now = id;
            return;
        }
        // From silence it begins at once.
        let seconds = match self.current {
            Some(_) => SCAPE_CHANGE,
            None => 0.0,
        };
        let mut before = std::mem::take(&mut self.running);
        for part in &keys.loops {
            // The same file in the same place goes on, only its loudness changes.
            let file = std::sync::Arc::as_ptr(&part.cue.waves[0].sound);
            let same = |old: &Running| old.file == file && old.place == part.place;
            let volume = part.cue.volume;
            if let Some(old) = before.iter().position(same) {
                let old = before.swap_remove(old);
                let volume = stage.random.within(volume);
                stage.change_loudness(old.voice, volume, seconds);
                self.running.push(old);
            } else if let Some(voice) = play(part, Some(seconds), true, stage, game) {
                self.running.push(Running {
                    voice,
                    file,
                    place: part.place.clone(),
                });
            }
        }
        for old in before {
            stage.end(old.voice, seconds);
        }
        let pause = |(_, range): &(Part, Range)| stage.random.within(*range).max(SHORTEST_PAUSE);
        self.pauses = keys.randoms.iter().map(pause).collect();
        self.current = Some((id, keys));
    }
}

/// `None` if the thing that names its place is not there.
fn play(
    part: &Part,
    fade: Option<f64>,
    repeats: bool,
    stage: &mut Stage,
    game: &Game,
) -> Option<VoiceId> {
    let place = match &part.place {
        Spot::Around => Place::Everywhere,
        Spot::Random => Place::Direction(stage.random.within([0.0, std::f64::consts::TAU])),
        Spot::Named(name) => Place::Thing(*game.find(name).first()?),
    };
    let start = Start {
        attenuation: part.attenuation,
        repeats,
        fade: fade.map(|seconds| (0.0, seconds)),
        ..Start::new(&part.cue, Source::Scape, place)
    };
    stage.start(start, game)
}
