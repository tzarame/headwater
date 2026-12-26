//! What people say in scenes, and what their movements sound like. `docs/behaviour/acting.md`, 6.1,
//! and `docs/formats/animation.md`, 4.9.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use headwater_formats::scenes::Action;
use headwater_formats::sound::{Entry, attenuation};
use headwater_game::{Event, Game, Id};
use headwater_world::faces::Words;
use headwater_world::models::{Model, Models};
use headwater_world::timing::Timing;

use crate::keys::parse;
use crate::library::{Cue, Gender, Library, Wave};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

/// The entries that say how somebody sounds, by what the names of his sentences begin with.
const BY_RADIO: [(&str, &str); 2] = [
    ("combine_", "NPC_Combine.SentenceParameters"),
    ("metropolice_", "NPC_MetroPolice.SentenceParameters"),
];

/// A sound, what the scene wants in place of its loudness, and whose voice it is.
type Line = (String, String, Gender);

pub struct Speech {
    lines: HashMap<Line, Rc<Cue>>,
    /// Numbers of the entities.
    women: HashSet<usize>,
    /// The last words of everybody.
    said: HashMap<Id, VoiceId>,
    /// How loud and how high phrases by radio are.
    by_radio: Vec<(&'static str, Entry)>,
}

impl Speech {
    /// Reads everything that is said in the scenes of a map, and the sounds of all movements.
    pub fn new(models: &Models, timing: &Timing, library: &mut Library) -> Self {
        let is_woman = |number: &usize| {
            let model = models.models[*number].as_ref();
            model.is_some_and(Model::is_woman)
        };
        let women = models
            .objects
            .iter()
            .filter(|object| is_woman(&object.model));
        let women: HashSet<_> = women.map(|object| object.entity).collect();
        let events = models.scenes.values().flat_map(|scene| &scene.events);
        let mut lines = HashMap::new();
        for event in events.filter(|event| event.actor.is_some()) {
            let Action::Speak { sound, volume, .. } = &event.action else {
                continue;
            };
            // Who plays a part is only known when the scene begins.
            for gender in [Gender::Man, Gender::Woman] {
                let line = (sound.clone(), volume.clone(), gender);
                if lines.contains_key(&line) {
                    continue;
                }
                if let Some(cue) = library.voice(sound, gender) {
                    lines.insert(line, as_wanted(&cue, volume));
                }
            }
        }
        for (entity, movements) in &timing.movements {
            for (_, sound) in movements.values().flat_map(|pace| &pace.sounds) {
                let line = (sound.clone(), String::new(), gender_of(&women, *entity));
                if let Some(cue) = library.voice(sound, line.2) {
                    lines.insert(line, cue);
                }
            }
        }
        Self {
            lines,
            women,
            said: HashMap::new(),
            by_radio: (BY_RADIO.iter())
                .filter_map(|(groups, name)| Some((*groups, library.entry(name)?.clone())))
                .collect(),
        }
    }

    /// What mouths do meanwhile.
    /// shortcut: if a sound has several recordings, that is the first one. Those of the scenes have
    /// one, ask the stage which one it plays if that changes.
    pub fn words(&self) -> Words {
        let mut words = Words::default();
        for ((sound, _, gender), cue) in &self.lines {
            let said = &cue.waves[0].sound.words;
            if !said.is_empty() {
                let of_gender = &mut words[usize::from(*gender == Gender::Woman)];
                of_gender.insert(sound.clone(), said.clone());
            }
        }
        words
    }

    fn line(&self, id: Id, sound: &str, volume: &str, game: &Game) -> Option<&Rc<Cue>> {
        let entity = game.whereabouts(id)?.entity;
        let gender = gender_of(&self.women, entity);
        self.lines.get(&(sound.into(), volume.into(), gender))
    }

    /// Whoever speaks in a save goes on with that.
    pub fn resume(&mut self, stage: &mut Stage, game: &Game) {
        for (id, sound, played) in game.speaking() {
            let entity = game.whereabouts(id).map(|own| own.entity);
            let gender = entity.map(|entity| gender_of(&self.women, entity));
            // How loud the scene wanted it is not kept.
            let is_it = |line: &&Line| *line.0 == *sound && Some(line.2) == gender;
            let mut lines: Vec<_> = self.lines.keys().filter(is_it).collect();
            lines.sort_by(|a, b| a.1.cmp(&b.1));
            if let Some(cue) = lines.first().and_then(|line| self.lines.get(*line)) {
                let start = Start {
                    played,
                    ..Start::new(cue, Source::Thing(id), Place::Mouth(id))
                };
                self.said
                    .extend(stage.start(start, game).map(|voice| (id, voice)));
            }
        }
    }

    pub fn hear(&mut self, id: Id, event: &Event, stage: &mut Stage, game: &Game) {
        match event {
            Event::Speaks { sound, volume, .. } => {
                if let Some(cue) = self.line(id, sound, volume, game) {
                    let start = Start::new(cue, Source::Thing(id), Place::Mouth(id));
                    self.said
                        .extend(stage.start(start, game).map(|voice| (id, voice)));
                }
            }
            Event::Radios { group, words, .. } => {
                let sound = Arc::new(game.timing.radio.join(words));
                let wave = Wave {
                    sound,
                    is_music: false,
                    has_distance: false,
                };
                let mut cue = Cue::new(group, vec![wave], [1.0; 2], [100.0; 2]);
                let mut entries = self.by_radio.iter();
                if let Some((_, entry)) = entries.find(|(own, _)| group.starts_with(own)) {
                    (cue.volume, cue.pitch) = (entry.volume, entry.pitch);
                    cue.attenuation = Some(entry.attenuation);
                    cue.channel = entry.channel;
                }
                let start = Start::new(&cue, Source::Thing(id), Place::Thing(id));
                self.said
                    .extend(stage.start(start, game).map(|voice| (id, voice)));
            }
            Event::Sounds { sound } => {
                if let Some(cue) = self.line(id, sound, "", game) {
                    stage.start(Start::new(cue, Source::Thing(id), Place::Thing(id)), game);
                }
            }
            Event::Hushes => {
                if let Some(voice) = self.said.remove(&id) {
                    stage.end(voice, HUSH);
                }
            }
            _ => {}
        }
    }
}

fn gender_of(women: &HashSet<usize>, entity: usize) -> Gender {
    if women.contains(&entity) {
        Gender::Woman
    } else {
        Gender::Man
    }
}

/// Words that are cut off fade within this time, in seconds.
const HUSH: f64 = 0.05;

/// A level in decibels or a loudness takes the place of that of the sound.
fn as_wanted(cue: &Rc<Cue>, volume: &str) -> Rc<Cue> {
    let mut wanted = Cue::clone(cue);
    if let Some(level) = volume.strip_suffix("db").and_then(parse) {
        wanted.attenuation = Some(attenuation(level));
    } else if let Some(loudness) = parse(volume) {
        wanted.volume = [loudness.clamp(0.0, 1.0); 2];
    } else if volume == "vol_norm" {
        wanted.volume = [1.0; 2];
    } else {
        return cue.clone();
    }
    wanted.into()
}
