//! Weapons, things for the player, blows and what breaks. `docs/behaviour/weapons.md`, sections 2.3
//! and 5.1.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use headwater_game::{Event, Game, Id};

use crate::floors::Floors;
use crate::library::{Cue, Library};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

/// On metal one bullet of so many whistles away.
const RICOCHETS: usize = 4;
const RICOCHET: &str = "FX_RicochetSound.Ricochet";
/// Letters of the surfaces on which they do (section 5.1).
const METAL: [&str; 3] = ["M", "G", "V"];

/// What a kind of surface sounds like.
#[derive(Default)]
struct Surface {
    hit: Option<Rc<Cue>>,
    breaks: Option<Rc<Cue>>,
    is_metal: bool,
}

pub struct Combat {
    floors: Rc<Floors>,
    /// By name in lower case.
    cues: HashMap<String, Rc<Cue>>,
    surfaces: HashMap<String, Surface>,
    ricochet: Option<Rc<Cue>>,
    /// Sounds that go on until they are told to end.
    humming: BTreeMap<(Id, String), VoiceId>,
}

impl Combat {
    pub fn new(floors: Rc<Floors>, game: &Game, library: &mut Library) -> Self {
        let mut combat = Self {
            cues: HashMap::new(),
            surfaces: HashMap::new(),
            ricochet: None,
            humming: BTreeMap::new(),
            floors,
        };
        let names = game.sound_names();
        if names.is_empty() {
            // A game without weapons.
            return combat;
        }
        for name in names {
            if let Some(cue) = library.cue(&name) {
                combat.cues.insert(name.to_ascii_lowercase(), cue);
            }
        }
        for name in combat.floors.names() {
            if combat.surfaces.contains_key(name) {
                continue;
            }
            let own = &library.surfaces;
            // Metal and stone have no sound of their own for their end.
            let breaks = own.breaks(name).or(own.text(name, "impacthard"));
            let [hit, breaks] = [own.impact(name), breaks].map(|n| n.map(str::to_owned));
            let letter = own.letter(name).unwrap_or_default();
            let is_metal = METAL.iter().any(|metal| letter.eq_ignore_ascii_case(metal));
            let surface = Surface {
                hit: hit.and_then(|name| library.cue(&name)),
                breaks: breaks.and_then(|name| library.cue(&name)),
                is_metal,
            };
            combat.surfaces.insert(name.to_owned(), surface);
        }
        if combat.surfaces.values().any(|surface| surface.is_metal) {
            combat.ricochet = library.cue(RICOCHET);
        }
        combat
    }

    /// What hums now, for a save.
    pub fn kept(&self) -> Vec<(Id, String)> {
        self.humming.keys().cloned().collect()
    }

    /// shortcut: a hum begins at the start of its file. Keep where it was if anybody hears that.
    pub fn resume(&mut self, kept: &[(Id, String)], stage: &mut Stage, game: &Game) {
        for (id, name) in kept {
            self.hum(*id, name, stage, game);
        }
    }

    fn hum(&mut self, id: Id, name: &str, stage: &mut Stage, game: &Game) {
        if let Some(voice) = self.play(name, id, true, stage, game) {
            self.humming.insert((id, name.to_owned()), voice);
        }
    }

    pub fn tick(&mut self, stage: &mut Stage, game: &Game) {
        for (id, event) in game.events() {
            match event {
                Event::Plays(name) => {
                    self.play(name, *id, false, stage, game);
                }
                Event::Hums(name) => self.hum(*id, name, stage, game),
                Event::Quiet(name) => {
                    if let Some(voice) = self.humming.remove(&(*id, name.clone())) {
                        stage.stop(voice);
                    }
                }
                // Whatever leaves its own mark has its own sound too.
                Event::Struck(strike) if strike.leaves.is_none() => {
                    let Some(surface) = self.surfaces.get(self.floors.struck(strike)) else {
                        continue;
                    };
                    let place = Place::Point(strike.place);
                    meet(surface.hit.as_ref(), place, stage, game);
                    if strike.is_bullet && surface.is_metal && stage.random.below(RICOCHETS) == 0 {
                        meet(self.ricochet.as_ref(), place, stage, game);
                    }
                }
                Event::Exploded { place, sound, .. } => {
                    let cue = sound.and_then(|name| self.cues.get(&name.to_ascii_lowercase()));
                    meet(cue, Place::Point(*place), stage, game);
                }
                Event::Broke { entity, place } => {
                    let surface = self.surfaces.get(self.floors.of_thing(*entity));
                    let cue = surface.and_then(|surface| surface.breaks.as_ref());
                    let own = self.floors.brush_sounds(*entity);
                    let own = own.and_then(|[_, end]| self.cues.get(&end.to_ascii_lowercase()));
                    let cue = own.or(cue);
                    meet(cue, Place::Point(*place), stage, game);
                }
                _ => {}
            }
        }
        self.humming.retain(|(id, _), voice| {
            let is_there = game.whereabouts(*id).is_some();
            if !is_there {
                stage.stop(*voice);
            }
            is_there
        });
    }

    fn play(
        &self,
        name: &str,
        id: Id,
        repeats: bool,
        stage: &mut Stage,
        game: &Game,
    ) -> Option<VoiceId> {
        let cue = self.cues.get(&name.to_ascii_lowercase())?;
        let start = Start {
            repeats,
            ..Start::new(cue, Source::Thing(id), Place::Thing(id))
        };
        stage.start(start, game)
    }
}

fn meet(cue: Option<&Rc<Cue>>, place: Place, stage: &mut Stage, game: &Game) {
    if let Some(cue) = cue {
        let start = Start {
            // Two blows in different places do not end each other.
            adds: true,
            ..Start::new(cue, Source::Impact, place)
        };
        stage.start(start, game);
    }
}
