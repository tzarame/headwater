//! Decides what is heard in a map and mixes it. Rules: `docs/behaviour/sound.md`; what they leave
//! open is in `decisions`.
//!
//! [`Sounds`] goes on in the steps of the game and belongs to its thread. The [`Mixer`] can be on any
//! other one: both only send each other messages and never wait. Neither knows where the sound
//! goes. The same steps always give the same sound.

mod ambient;
mod boats;
mod buggies;
mod clatter;
mod clicks;
mod combat;
mod cranes;
mod decisions;
mod doors;
mod floors;
mod keys;
mod library;
mod mixer;
mod movers;
mod random;
mod scapes;
mod speech;
mod stage;
mod steps;

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use headwater_files::Game as Files;
use headwater_formats::bsp::{Entity, Map};
use headwater_game::{Event, Game, Id, PLAYER};
use headwater_movement::Player;
use headwater_world::faces::Words;
use headwater_world::keep;
use headwater_world::models::Models;
use headwater_world::timing::Timing;
use headwater_world::vehicles::{AIRBOAT, CRANE, is_driven};

pub use clicks::{Click, Clicks};
pub use decisions::RATE;
pub use floors::Floors;
pub use library::{Counts, Library};
pub use mixer::Mixer;
pub use stage::Stage;

/// What an entity of the map sounds like.
enum Definition {
    Ambient(Rc<ambient::Keys>),
    Door(Rc<doors::Sounds>),
    Mover(Rc<movers::Sounds>),
    Scape(Rc<scapes::Keys>),
}

/// A thing that sounds and is in the map now.
enum Thing {
    Ambient(ambient::Ambient),
    Door(doors::Door),
    Mover(movers::Mover),
}

/// What a save keeps of the sounds: those that signals have switched on or changed. All others follow
/// from the game.
/// shortcut: a sound that is over within seconds, like that of a shot, ends with loading. Keep those too if
/// anybody misses one.
#[derive(Clone)]
pub struct Kept {
    ambients: Vec<(Id, ambient::Kept)>,
    /// Doors that move, and for how many seconds they are heard already.
    doors: Vec<(Id, f64)>,
    /// What manhacks, fires, chargers and others do until they are told to be quiet.
    hums: Vec<(Id, String)>,
    scapes: scapes::Kept,
}
keep!(struct Kept { ambients, doors, hums, scapes });

impl Kept {
    /// The player leaves the map: what hums there of what the player does ends.
    pub fn without_player(mut self) -> Self {
        self.hums.retain(|(id, _)| *id != PLAYER);
        self
    }
}

/// Everything that is heard in a map.
pub struct Sounds {
    stage: Stage,
    /// By number of the entity.
    definitions: HashMap<usize, Definition>,
    things: BTreeMap<Id, Thing>,
    /// Those that were there from the start. They wait for the first step: only then it is known
    /// where the player hears them.
    first: Vec<(Id, usize)>,
    /// How they were in a save, until that step.
    kept: Option<Kept>,
    scapes: scapes::Scapes,
    steps: steps::Steps,
    speech: speech::Speech,
    combat: combat::Combat,
    boats: boats::Boats,
    buggies: buggies::Buggies,
    cranes: cranes::Cranes,
    clatter: clatter::Clatters,
    /// What the log should know, one line for each kind.
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
    pub counts: Counts,
}

/// What the mouths of people do while they speak in the scenes of a map, for pictures without sound.
pub fn words(files: &Files, models: &Models, timing: &Timing) -> Words {
    speech::Speech::new(models, timing, &mut Library::open(files)).words()
}

impl Sounds {
    /// Reads every sound that the map can ask for. `map` and `models` are those of `game`, and no
    /// step of it has been made yet.
    pub fn new(
        stage: Stage,
        files: &Files,
        map: &Map,
        models: &Models,
        floors: impl Into<Rc<Floors>>,
        game: &Game,
    ) -> Self {
        let mut library = Library::open(files);
        let mut of_model = HashMap::new();
        for object in &models.objects {
            of_model.insert(object.entity, object.model);
        }
        let mut old_keys = 0;
        let mut definitions = HashMap::new();
        for (number, entity) in map.entities.iter().enumerate() {
            let class = String::from_utf8_lossy(entity.class()).to_ascii_lowercase();
            let definition = match class.as_str() {
                "ambient_generic" => ambient::read(entity, &mut library)
                    .map(|keys| Definition::Ambient(Rc::new(keys))),
                "env_soundscape" => {
                    scapes::read(entity, &mut library).map(|keys| Definition::Scape(Rc::new(keys)))
                }
                "func_door" | "func_door_rotating" | "func_button" | "func_rot_button"
                | "prop_door_rotating" => {
                    let sounds = match class.as_str() {
                        "func_door" => doors::read_brush(entity, "DoorSound", &mut library),
                        "func_door_rotating" => {
                            doors::read_brush(entity, "RotDoorSound", &mut library)
                        }
                        "func_button" | "func_rot_button" => {
                            doors::read_button(entity, &mut library)
                        }
                        _ => {
                            old_keys += usize::from(doors::has_old_keys(entity));
                            let model = of_model.get(&number);
                            let model = model.and_then(|model| models.models[*model].as_ref());
                            let notes = model.map_or(&[][..], |model| &model.notes);
                            doors::read_model(entity, notes, &mut library)
                        }
                    };
                    Some(Definition::Door(Rc::new(sounds)))
                }
                _ => movers::read(&class, entity, &mut library)
                    .map(|sounds| Definition::Mover(Rc::new(sounds))),
            };
            if let Some(definition) = definition {
                definitions.insert(number, definition);
            }
        }
        let floors = floors.into();
        // Also one that only comes later.
        let has_boat = (map.entities.iter()).any(|own| own.class() == AIRBOAT.as_bytes());
        let combat = combat::Combat::new(floors.clone(), game, &mut library);
        let boats = boats::Boats::new(has_boat, &mut library);
        let is_buggy = |own: &Entity| is_driven(own) && own.class() != AIRBOAT.as_bytes();
        let buggies = buggies::Buggies::new(map.entities.iter().any(is_buggy), &mut library);
        let has_crane = map
            .entities
            .iter()
            .any(|own| own.class() == CRANE.as_bytes());
        let cranes = cranes::Cranes::new(has_crane, &mut library);
        let clatter = clatter::Clatters::new(floors.clone(), &mut library);
        let steps = steps::Steps::new(floors, &mut library);
        let speech = speech::Speech::new(models, &game.timing, &mut library);
        Self {
            stage,
            definitions,
            things: BTreeMap::new(),
            first: game.things().collect(),
            kept: None,
            scapes: scapes::Scapes::default(),
            steps,
            speech,
            combat,
            boats,
            buggies,
            cranes,
            clatter,
            notes: notes(&library, old_keys),
            counts: library.counts(),
            warnings: library.warnings,
        }
    }

    /// What the mouths of people do while they speak, for the pictures of the map.
    pub fn words(&self) -> Words {
        self.speech.words()
    }

    /// See [`Stage::volumes`]. Counts from the next step on.
    pub fn set_volumes(&mut self, volumes: [f64; 2]) {
        self.stage.volumes = volumes;
    }

    /// Ends every sound of this map without a click and frees their memory. The next map goes on with
    /// the same stage, so that the output does not notice.
    pub fn end(mut self) -> Stage {
        self.stage.end_all();
        self.stage
    }

    fn add(&mut self, id: Id, entity: usize, game: &Game) {
        let thing = match self.definitions.get(&entity) {
            Some(Definition::Ambient(keys)) => {
                let mut kept = self.kept.iter().flat_map(|kept| &kept.ambients);
                let own = kept.find(|(other, _)| *other == id);
                let (keys, own) = (keys.clone(), own.map(|(_, own)| own));
                Thing::Ambient(ambient::Ambient::new(keys, id, own, &mut self.stage, game))
            }
            Some(Definition::Door(sounds)) => {
                let mut door = doors::Door::new(sounds.clone(), id);
                let mut kept = self.kept.iter().flat_map(|kept| &kept.doors);
                if let Some((_, played)) = kept.find(|(other, _)| *other == id) {
                    door.resume(*played, &mut self.stage, game);
                }
                Thing::Door(door)
            }
            Some(Definition::Mover(sounds)) => Thing::Mover(movers::Mover::new(sounds.clone(), id)),
            Some(Definition::Scape(keys)) => {
                self.scapes.add(keys.clone(), id);
                return;
            }
            None => return,
        };
        self.things.insert(id, thing);
    }

    /// Follows one step of the game. `yaw` in degrees: where the player looks.
    pub fn tick(&mut self, game: &Game, player: &Player, yaw: f32) {
        let (ears, yaw) = game.ears(player, yaw);
        self.stage.listen(ears, yaw.into());
        for (id, entity) in std::mem::take(&mut self.first) {
            self.add(id, entity, game);
        }
        if let Some(kept) = self.kept.take() {
            self.scapes.resume(&kept.scapes, &mut self.stage, game);
            self.speech.resume(&mut self.stage, game);
            self.combat.resume(&kept.hums, &mut self.stage, game);
        }
        for (id, event) in game.events() {
            if *event == Event::Made {
                if let Some(there) = game.whereabouts(*id) {
                    self.add(*id, there.entity, game);
                }
                continue;
            }
            self.speech.hear(*id, event, &mut self.stage, game);
            match (self.things.get_mut(id), event) {
                (Some(Thing::Ambient(ambient)), Event::Told { input, parameter }) => {
                    ambient.told(input, parameter, &mut self.stage, game);
                }
                (Some(Thing::Door(door)), event) => door.hear(event, &mut self.stage, game),
                (None, Event::Told { input, .. }) => self.scapes.told(*id, input),
                _ => {}
            }
        }
        let stage = &mut self.stage;
        self.things.retain(|id, thing| {
            let is_there = game.whereabouts(*id).is_some();
            match thing {
                Thing::Mover(mover) if is_there => mover.tick(stage, game),
                Thing::Mover(mover) => mover.leave(stage),
                Thing::Ambient(ambient) if !is_there => ambient.cut(stage),
                Thing::Door(door) if !is_there => door.leave(stage),
                _ => {}
            }
            is_there
        });
        self.scapes.tick(stage, game, ears);
        self.steps.tick(stage, game, player);
        self.combat.tick(stage, game);
        self.boats.tick(stage, game);
        self.buggies.tick(stage, game);
        self.cranes.tick(stage, game);
        self.clatter.tick(stage, game);
        stage.tick(game);
    }

    pub fn kept(&self, game: &Game) -> Kept {
        let ambients = self.things.iter().filter_map(|(id, thing)| match thing {
            Thing::Ambient(own) => Some((*id, own.kept(&self.stage, game))),
            _ => None,
        });
        let doors = self.things.iter().filter_map(|(id, thing)| match thing {
            Thing::Door(own) => Some((*id, own.played(&self.stage, game)?)),
            _ => None,
        });
        Kept {
            ambients: ambients.collect(),
            doors: doors.collect(),
            hums: self.combat.kept(),
            scapes: self.scapes.kept(),
        }
    }

    /// So much has happened without sound that nothing of before is heard any more.
    pub fn begin_again(&mut self, game: &Game) {
        self.stage.end_all();
        self.things.clear();
        self.scapes = scapes::Scapes::default();
        self.first = game.things().collect();
    }

    /// Goes on as in a save. No step has been made yet, and the game is that of the save.
    pub fn resume(&mut self, kept: Kept) {
        self.kept = Some(kept);
    }

    /// Names of the sounds that began in the last step: entries, or files where the map names those.
    pub fn started(&self) -> &[Rc<str>] {
        &self.stage.started
    }

    /// The name of the soundscape around the player.
    pub fn scape(&self) -> Option<&str> {
        self.scapes.name()
    }

    /// Sounds that go on, heard or not.
    pub fn count(&self) -> usize {
        self.stage.count()
    }
}

fn notes(library: &Library, old_keys: usize) -> Vec<String> {
    let Counts {
        files,
        bytes,
        packed,
    } = library.counts();
    let mut notes = vec![format!(
        "sounds: {files} files, {:.1} MB, {packed} of them are unpacked while they play",
        bytes as f64 / 1e6
    )];
    let mut list = |names: &std::collections::BTreeSet<String>, what: &str| {
        if !names.is_empty() {
            let count = names.len();
            let names: Vec<_> = names.iter().map(String::as_str).collect();
            notes.push(format!("{what}: {count}: {}", names.join(", ")));
        }
    };
    list(&library.missing, "sounds that the game does not have");
    list(&library.unsupported, "sentences, which are not supported");
    if old_keys > 0 {
        notes.push(format!(
            "doors with sound keys that are not followed, those of the model are used: {old_keys}"
        ));
    }
    notes
}
