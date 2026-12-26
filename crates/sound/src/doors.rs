//! Doors and buttons. `docs/behaviour/sound.md`, sections 4.1 to 4.3.

use std::rc::Rc;

use headwater_formats::bsp::Entity;
use headwater_formats::keyvalues::{self, Pair, find_block, find_text};
use headwater_game::{Event, Game, Id};

use crate::keys::{flags, text};
use crate::library::{Cue, Library};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

/// Bit of `spawnflags` for a door without sounds.
const SILENT: u32 = 4096;

/// `None` where nothing is heard.
#[derive(Default)]
pub struct Sounds {
    moves: Option<Rc<Cue>>,
    /// Together with `moves`, when it sets out to open.
    opens: Option<Rc<Cue>>,
    /// In both ends.
    arrives: Option<Rc<Cue>>,
    /// Only in the closed one.
    closes: Option<Rc<Cue>>,
    pressed: Option<Rc<Cue>>,
    refuses: Option<Rc<Cue>>,
    unlocks: Option<Rc<Cue>>,
    /// Whether its arrival ends the sound of the movement in any case.
    is_brush: bool,
}

/// `func_door` and `func_door_rotating`.
pub fn read_brush(entity: &Entity, kind: &str, library: &mut Library) -> Sounds {
    if flags(entity) & SILENT != 0 {
        return Sounds::default();
    }
    let mut cue = |key: &str, usual: &str| {
        let name = text(entity, key);
        match name.as_str() {
            "" | "0" => library.cue(&format!("{kind}.{usual}")),
            name => library.cue(name),
        }
    };
    Sounds {
        moves: cue("noise1", "DefaultMove"),
        arrives: cue("noise2", "DefaultArrive"),
        refuses: cue("locked_sound", "DefaultLocked"),
        is_brush: true,
        ..Sounds::default()
    }
}

/// `func_button`: the map has numbers instead of names.
pub fn read_button(entity: &Entity, library: &mut Library) -> Sounds {
    let mut cue = |key| numbered(entity, key, library);
    Sounds {
        pressed: cue("sounds"),
        refuses: cue("locked_sound"),
        ..Sounds::default()
    }
}

pub fn numbered(entity: &Entity, key: &str, library: &mut Library) -> Option<Rc<Cue>> {
    let number: u32 = text(entity, key).parse().ok()?;
    (number > 0)
        .then(|| library.cue(&format!("Buttons.snd{number}")))
        .flatten()
}

/// The blocks for the skin and the handle of a door in the text of its model
/// (`docs/formats/sound.md`, section 9), and those for all others.
struct Notes<'a> {
    skin: Option<&'a [Pair]>,
    usual: Option<&'a [Pair]>,
    handle: Option<&'a [Pair]>,
    /// Whether the model describes any sounds.
    is_there: bool,
}

impl<'a> Notes<'a> {
    fn new(pairs: &'a [Pair], entity: &Entity) -> Self {
        // The text can have one more block around everything.
        let inner = pairs.iter().find_map(|pair| match &pair.value {
            keyvalues::Value::Block(block) => find_block(block, "door_options"),
            keyvalues::Value::Text(_) => None,
        });
        let options = find_block(pairs, "door_options").or(inner);
        let block = |name: &str| options.and_then(|options| find_block(options, name));
        let number = |key| match text(entity, key) {
            number if number.is_empty() => "0".to_owned(),
            number => number,
        };
        Self {
            skin: block(&format!("skin{}", number("skin"))),
            usual: block("default"),
            handle: block(&format!("hardware{}", number("hardware"))),
            is_there: options.is_some(),
        }
    }

    fn text(&self, key: &str) -> Option<&'a str> {
        let blocks = [self.skin, self.usual, self.handle].into_iter().flatten();
        blocks.filter_map(|block| find_text(block, key)).next()
    }
}

/// The surface that a door names for its skin.
pub fn surface(entity: &Entity, notes: &[u8]) -> Option<String> {
    let document = keyvalues::parse(notes).ok()?;
    let surface = Notes::new(&document.pairs, entity).text("surfaceprop")?;
    Some(surface.to_owned())
}

/// `prop_door_rotating`. `notes` is the text of its model.
pub fn read_model(entity: &Entity, notes: &[u8], library: &mut Library) -> Sounds {
    if flags(entity) & SILENT != 0 {
        return Sounds::default();
    }
    let document = keyvalues::parse(notes);
    let pairs = document.map(|document| document.pairs).unwrap_or_default();
    let notes = Notes::new(&pairs, entity);
    let mut cue = |own: &str, inner: &str, usual: &str| {
        let own = text(entity, own);
        if !own.is_empty() {
            return library.cue(&own);
        }
        match notes.text(inner) {
            Some(name) => library.cue(name),
            None if usual.is_empty() => None,
            None => library.cue(usual),
        }
    };
    // A handle that the model leaves out makes no sound.
    let locked = if notes.is_there {
        ""
    } else {
        "DoorSound.DefaultLocked"
    };
    Sounds {
        opens: cue("soundopenoverride", "open", ""),
        moves: cue("soundmoveoverride", "move", "DoorSound.DefaultMove"),
        closes: cue("soundcloseoverride", "close", "DoorSound.DefaultArrive"),
        refuses: cue("soundlockedoverride", "locked", locked),
        unlocks: cue("soundunlockedoverride", "unlocked", ""),
        ..Sounds::default()
    }
}

/// Whether a door with a model has keys that the engine does not follow (4.2).
pub fn has_old_keys(entity: &Entity) -> bool {
    ["soundopen", "soundmove", "soundclose", "soundlocked"]
        .iter()
        .any(|key| !text(entity, key).is_empty())
}

/// One that is in the map now.
pub struct Door {
    sounds: Rc<Sounds>,
    id: Id,
    /// And since when, in the time of the game.
    moves: Option<(VoiceId, f64)>,
}

impl Door {
    pub fn new(sounds: Rc<Sounds>, id: Id) -> Self {
        Self {
            sounds,
            id,
            moves: None,
        }
    }

    /// For how many seconds the sound of its movement goes on already.
    pub fn played(&self, stage: &Stage, game: &Game) -> Option<f64> {
        let (_, begin) = self.moves.filter(|(voice, _)| stage.is_on(*voice))?;
        Some(game.time(1.0) - begin)
    }

    /// Goes on with it as in a save.
    pub fn resume(&mut self, played: f64, stage: &mut Stage, game: &Game) {
        let cue = self.sounds.moves.as_ref();
        self.moves = cue.and_then(|cue| {
            let start = Start {
                played,
                ..Start::new(cue, Source::Thing(self.id), Place::Thing(self.id))
            };
            let voice = stage.start(start, game)?;
            Some((voice, game.time(1.0) - played))
        });
    }

    pub fn hear(&mut self, event: &Event, stage: &mut Stage, game: &Game) {
        let id = self.id;
        let sounds = self.sounds.clone();
        match event {
            Event::Opens | Event::Closes => {
                if let Some((before, _)) = self.moves.take() {
                    stage.stop(before);
                }
            }
            Event::Opened | Event::Closed => self.quiet(stage),
            _ => {}
        }
        let now = game.time(1.0);
        let mut play = |cue: &Option<Rc<Cue>>, adds: bool| {
            let cue = cue.as_ref()?;
            let start = Start {
                adds,
                ..Start::new(cue, Source::Thing(id), Place::Thing(id))
            };
            stage.start(start, game)
        };
        match event {
            Event::Opens => {
                self.moves = play(&sounds.moves, false).map(|voice| (voice, now));
                // Often in the same channel, and still both are heard.
                play(&sounds.opens, true);
            }
            Event::Closes => self.moves = play(&sounds.moves, false).map(|voice| (voice, now)),
            Event::Opened => _ = play(&sounds.arrives, false),
            Event::Closed => {
                play(&sounds.arrives, false);
                play(&sounds.closes, false);
            }
            Event::Pressed => _ = play(&sounds.pressed, false),
            Event::Refused => _ = play(&sounds.refuses, false),
            Event::Unlocked => _ = play(&sounds.unlocks, false),
            _ => {}
        }
    }

    /// It has arrived: the sound of the movement ends. That of a door with a model may fade away if
    /// it would end by itself.
    fn quiet(&mut self, stage: &mut Stage) {
        let sound = |cue: &Rc<Cue>| cue.waves.iter().any(|w| w.sound.loop_start.is_some());
        let is_endless = self.sounds.moves.as_ref().is_some_and(sound);
        if let Some((moves, _)) = self.moves.take()
            && (self.sounds.is_brush || is_endless)
        {
            stage.stop(moves);
        }
    }

    /// It is gone.
    pub fn leave(&mut self, stage: &mut Stage) {
        self.quiet(stage);
    }
}
