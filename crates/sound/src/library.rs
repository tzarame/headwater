//! From the name of a sound to the files. `docs/formats/sound.md`, sections 5 and 6.

use std::cell::Cell;
use std::collections::hash_map::Entry::{Occupied, Vacant};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use headwater_files::Game;
use headwater_formats::keyvalues::{self, Pair, Value};
use headwater_formats::sound::{
    Channel, Entry, MAX_FILE, Range, Samples, Scapes, Sound, Surfaces, attenuation, read_entries,
};
use headwater_formats::{GamePath, printable};

use crate::decisions::USUAL_LEVEL;
use crate::random::Random;

const MAX_TEXT: u64 = 1 << 20;
/// Signs before the name of a file.
const SIGNS: &str = "*#@><^)}$!?";
/// Stands for the files of men and women.
const GENDER: &str = "$gender01";

/// Whose voice to look for first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gender {
    Man,
    Woman,
}

/// Everything that a name stands for.
#[derive(Clone)]
pub struct Cue {
    /// As the map or a script has it, in lower case.
    pub name: Rc<str>,
    /// At least one.
    pub waves: Vec<Wave>,
    pub volume: Range,
    pub pitch: Range,
    /// `None` if the name was that of a file.
    pub attenuation: Option<f64>,
    pub channel: Channel,
    last: Cell<usize>,
}

#[derive(Clone)]
pub struct Wave {
    pub sound: Arc<Sound>,
    pub is_music: bool,
    /// Its left channel is for someone near, the right one for someone far away.
    pub has_distance: bool,
}

impl Cue {
    pub fn new(name: &str, waves: Vec<Wave>, volume: Range, pitch: Range) -> Self {
        Self {
            name: name.into(),
            waves,
            volume,
            pitch,
            attenuation: None,
            channel: Channel::Shared,
            last: Cell::new(usize::MAX),
        }
    }

    /// Another file than the last time, if there is one.
    pub fn pick(&self, random: &mut Random) -> &Wave {
        let count = self.waves.len();
        let last = self.last.get();
        let number = if last < count && count > 1 {
            let other = random.below(count - 1);
            other + usize::from(other >= last)
        } else {
            random.below(count)
        };
        self.last.set(number);
        &self.waves[number]
    }

    pub fn attenuation(&self) -> f64 {
        self.attenuation.unwrap_or_else(|| attenuation(USUAL_LEVEL))
    }
}

/// What the sounds of a map take up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub files: usize,
    pub bytes: usize,
    /// Of `files` those that are unpacked while they play.
    pub packed: usize,
}

pub struct Library<'a> {
    files: &'a Game,
    /// By name in lower case.
    entries: HashMap<String, Entry>,
    pub surfaces: Surfaces,
    pub scapes: Scapes,
    cues: HashMap<(String, Gender), Option<Rc<Cue>>>,
    /// By file name in lower case.
    sounds: HashMap<Vec<u8>, Option<Arc<Sound>>>,
    /// Names for which the game has nothing.
    pub missing: BTreeSet<String>,
    /// Names of sentences, which the engine does not read.
    pub unsupported: BTreeSet<String>,
    pub warnings: Vec<String>,
}

impl<'a> Library<'a> {
    pub fn open(files: &'a Game) -> Self {
        let mut library = Self {
            files,
            entries: HashMap::new(),
            surfaces: Surfaces::default(),
            scapes: Scapes::default(),
            cues: HashMap::new(),
            sounds: HashMap::new(),
            missing: BTreeSet::new(),
            unsupported: BTreeSet::new(),
            warnings: Vec::new(),
        };
        library.listed("scripts/game_sounds_manifest.txt", |library, data| {
            let (entries, mut warnings) = read_entries(data)?;
            for (name, entry) in entries {
                // New steps of the dog come before the old ones in the lists of both episodes, and would
                // never be heard otherwise.
                match library.entries.entry(name.to_ascii_lowercase()) {
                    Occupied(_) => {
                        warnings.push(format!("{name} is there twice, the first one is used"));
                    }
                    Vacant(place) => drop(place.insert(entry)),
                }
            }
            Ok(warnings)
        });
        library.listed("scripts/surfaceproperties_manifest.txt", |library, data| {
            library.surfaces.add(data)
        });
        library.listed("scripts/soundscapes_manifest.txt", |library, data| {
            library.scapes.add(data)
        });
        library
    }

    /// Reads every text that another one lists. A bad one costs only what is in it.
    fn listed(
        &mut self,
        list: &str,
        mut add: impl FnMut(&mut Self, &[u8]) -> Result<Vec<String>, String>,
    ) {
        let document = self.text(list).and_then(|data| keyvalues::parse(&data));
        let pairs = match document {
            Ok(document) => document.pairs,
            Err(reason) => {
                self.warnings.push(format!("{list}: {reason}"));
                return;
            }
        };
        let blocks = pairs.iter().filter_map(|pair| match &pair.value {
            Value::Block(block) => Some(block),
            Value::Text(_) => None,
        });
        for Pair { key, value, .. } in blocks.flatten() {
            let is_file = ["precache_file", "file"]
                .iter()
                .any(|known| key.eq_ignore_ascii_case(known));
            let (Value::Text(name), true) = (value, is_file) else {
                continue;
            };
            let added = self.text(name).and_then(|data| add(self, &data));
            let warnings = added.unwrap_or_else(|reason| vec![reason]);
            self.warnings
                .extend(warnings.iter().map(|warning| format!("{name}: {warning}")));
        }
    }

    fn text(&self, name: &str) -> Result<Vec<u8>, String> {
        self.files.load(name, MAX_TEXT)
    }

    pub fn entries(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }

    /// What a script says about a sound, whether it has files or not.
    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.get(&name.to_ascii_lowercase())
    }

    /// What a name in a map stands for. `None` if that is nothing one can hear.
    pub fn cue(&mut self, name: &str) -> Option<Rc<Cue>> {
        // Whoever speaks is not known, so men come first.
        self.voice(name, Gender::Man)
    }

    /// The same for the words of a man or a woman.
    pub fn voice(&mut self, name: &str, gender: Gender) -> Option<Rc<Cue>> {
        let name = name.trim();
        let key = name.to_ascii_lowercase();
        if key.is_empty() {
            return None;
        }
        let known = (key.clone(), gender);
        if let Some(cue) = self.cues.get(&known) {
            return cue.clone();
        }
        let cue = match self.entries.get(&key).cloned() {
            Some(entry) => {
                let waves = self.waves_of(&entry.waves, gender);
                (!waves.is_empty()).then(|| Cue {
                    attenuation: Some(entry.attenuation),
                    channel: entry.channel,
                    ..Cue::new(&key, waves, entry.volume, entry.pitch)
                })
            }
            None if key.ends_with(".wav") || key.ends_with(".mp3") => {
                let waves = self.waves(std::slice::from_ref(&key));
                (!waves.is_empty()).then(|| Cue::new(&key, waves, [1.0; 2], [100.0; 2]))
            }
            None => None,
        };
        let cue = cue.map(Rc::new);
        if cue.is_none() {
            let list = if key.starts_with('!') {
                &mut self.unsupported
            } else {
                &mut self.missing
            };
            list.insert(printable(name.as_bytes()));
        }
        self.cues.insert(known, cue.clone());
        cue
    }

    /// Those of the files that are there.
    pub fn waves(&mut self, names: &[String]) -> Vec<Wave> {
        self.waves_of(names, Gender::Man)
    }

    fn waves_of(&mut self, names: &[String], gender: Gender) -> Vec<Wave> {
        let genders = match gender {
            Gender::Man => ["male01", "female01"],
            Gender::Woman => ["female01", "male01"],
        };
        let wave = |name: &String| {
            let file = name.trim_start_matches(|sign| SIGNS.contains(sign));
            let signs = &name[..name.len() - file.len()];
            let sound = if file.contains(GENDER) {
                let mut files = genders.iter().map(|gender| file.replace(GENDER, gender));
                files.find_map(|file| self.sound(&file))
            } else {
                self.sound(file)
            };
            let sound = sound?;
            Some(Wave {
                is_music: signs.contains('#'),
                has_distance: signs.contains('^') && sound.channels == 2,
                sound,
            })
        };
        names.iter().filter_map(wave).collect()
    }

    /// `None` if there is no such file or it cannot be read.
    fn sound(&mut self, name: &str) -> Option<Arc<Sound>> {
        let path = GamePath::new(format!("sound/{name}")).ok()?;
        if let Some(sound) = self.sounds.get(path.lowercase()) {
            return sound.clone();
        }
        let sound = self.files.find(&path).and_then(|found| {
            let data = self.files.read_limited(&found, MAX_FILE);
            match data.and_then(Sound::read) {
                Ok((sound, warnings)) => {
                    let warnings = warnings.iter().map(|warning| format!("{path}: {warning}"));
                    self.warnings.extend(warnings);
                    Some(Arc::new(sound))
                }
                Err(reason) => {
                    self.warnings.push(format!("{path} is not heard: {reason}"));
                    None
                }
            }
        });
        self.sounds
            .insert(path.lowercase().to_owned(), sound.clone());
        sound
    }

    pub fn counts(&self) -> Counts {
        let sounds = || self.sounds.values().flatten();
        let is_packed = |sound: &&Arc<Sound>| matches!(sound.samples, Samples::Mp3(_));
        Counts {
            files: sounds().count(),
            bytes: sounds().map(|sound| sound.size()).sum(),
            packed: sounds().filter(is_packed).count(),
        }
    }
}
