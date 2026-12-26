//! What soldiers and policemen can say to each other by radio: sentences out of single recorded words.
//! `docs/formats/sound.md`, 6.6.

use std::collections::{BTreeSet, HashMap};

use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::bsp::Map;
use headwater_formats::sound::{MAX_FILE, Samples, Sentence, Sentences, Sound, is_group};

use crate::enemies::fighter;

const SENTENCES: &str = "scripts/sentences.txt";
/// That of the game has 0.1 MB.
const MAX_TEXT: u64 = 1 << 20;
/// Who speaks, and what the names of all groups for them begin with.
const SPEAKERS: [(&str, &str); 2] = [
    ("npc_combine_s", "combine_"),
    ("npc_metropolice", "metropolice_"),
];
/// Parts of the names of maps. Which one it is, counted from 0, takes the place of these signs in the names
/// of groups.
const PLACES: &str = "v_mapname";
const PLACE: &str = "map__";
/// Frames of a phrase per second. The recordings have 22050 or 44100.
const RATE: u32 = 44_100;
/// The groups of soldiers and of policemen for what somebody is called: a name and a number.
pub const NAMES: [[&str; 2]; 2] = [["v_mynames", "v_mynums"], ["v_mynamep", "v_mynump"]];

/// A word that is to be heard. All three numbers are shares.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// From `sound/` on.
    pub file: String,
    pub volume: f64,
    pub pitch: f64,
    /// How much of it is heard, from its start.
    pub part: f64,
}

#[derive(Default)]
pub struct Radio {
    pub sentences: Sentences,
    /// The recordings by their names, from `sound/` on. Those that the game does not have are missing.
    pub files: HashMap<String, Sound>,
    /// Which of the parts of the game this map belongs to.
    pub place: usize,
}

/// What the names of all groups for somebody of this class begin with. `None` for whoever has no radio.
pub fn groups_of(class: &str) -> Option<&'static str> {
    let own = SPEAKERS.iter().find(|(own, _)| *own == class);
    own.map(|(_, groups)| *groups)
}

/// The groups out of which the engine makes the words for one that is not there itself.
pub fn made_of(group: &str) -> &'static [&'static str] {
    match group {
        "v_dists" | "v_dirs" | "v_sectors" | "v_gridxs" | "v_gridys" => &["v_numberss"],
        "v_distp" | "v_gridxp" => &["v_numbersp"],
        "v_whodieds" => &NAMES[0],
        "v_whodiedp" => &NAMES[1],
        _ => &[],
    }
}

impl Radio {
    /// Reads what somebody in this map can say.
    pub fn load(game: &Game, map: &Map, warnings: &mut Vec<String>) -> Self {
        let is_there = |class: &str| map.entities.iter().any(|entity| fighter(entity) == class);
        let speakers = SPEAKERS.iter().filter(|(class, _)| is_there(class));
        let speakers: Vec<_> = speakers.map(|(_, groups)| *groups).collect();
        if speakers.is_empty() {
            return Self::default();
        }
        let read = || {
            let path = GamePath::new(SENTENCES)?;
            let found = game.find(&path).ok_or("the file is not found")?;
            game.read_limited(&found, MAX_TEXT)
        };
        let (sentences, odd) = match read() {
            Ok(data) => Sentences::read(&data),
            Err(reason) => {
                warnings.push(format!("nobody speaks by radio, {SENTENCES}: {reason}"));
                return Self::default();
            }
        };
        warnings.extend(odd.iter().map(|what| format!("{SENTENCES}: {what}")));
        let mut radio = Self {
            sentences,
            files: HashMap::new(),
            place: 0,
        };
        let name = map.name.to_ascii_lowercase();
        let mut places = radio.sentences.group(PLACES).iter();
        let is_here = |own: &Sentence| own.words.iter().any(|word| name.contains(&word.name));
        radio.place = places.position(is_here).unwrap_or_default();
        let is_spoken = |group: &str| speakers.iter().any(|own| group.starts_with(own));
        let mut missing = Vec::new();
        for file in radio.wanted(is_spoken) {
            match read_file(game, &file) {
                Ok(Some(sound)) => {
                    radio.files.insert(file, sound);
                }
                Ok(None) => missing.push(file),
                Err(reason) => warnings.push(format!("{SENTENCES}: sound/{file}: {reason}")),
            }
        }
        if !missing.is_empty() {
            let missing = missing.join(", ");
            warnings.push(format!(
                "{SENTENCES}: words that the game does not have: {missing}"
            ));
        }
        radio
    }

    /// The group that stands for this one in this map.
    pub fn local(&self, group: &str) -> String {
        group.replace(PLACE, &format!("map{:02}", self.place))
    }

    /// All files that these groups can ask for.
    fn wanted(&self, is_spoken: impl Fn(&str) -> bool) -> BTreeSet<String> {
        let mut files = BTreeSet::new();
        for (_, sentences) in self.sentences.groups().filter(|(name, _)| is_spoken(name)) {
            for sentence in sentences {
                let mut add = |word: &str| files.insert(file_of(&sentence.folder, word));
                for word in &sentence.words {
                    if !is_group(&word.name) {
                        add(&word.name);
                        continue;
                    }
                    let own = self.local(&word.name);
                    for group in made_of(&own).iter().chain([&own.as_str()]) {
                        let words = self.sentences.group(group).iter();
                        words.flat_map(|one| &one.words).for_each(|word| {
                            add(&word.name);
                        });
                    }
                }
            }
        }
        files
    }

    /// How long a word is heard. `None` if the game does not have it.
    pub fn seconds(&self, word: &Said) -> Option<f64> {
        let sound = self.files.get(&word.file)?;
        Some(sound.frames()? as f64 * word.part / f64::from(sound.rate) / word.pitch)
    }

    /// One recording of a whole phrase, a word directly after the other.
    pub fn join(&self, words: &[Said]) -> Sound {
        let mut samples = Vec::new();
        for word in words {
            let Some(sound) = self.files.get(&word.file) else {
                continue;
            };
            let count = self.seconds(word).unwrap_or_default() * f64::from(RATE);
            let step = f64::from(sound.rate) * word.pitch / f64::from(RATE);
            samples.extend((0..count as usize).map(|n| {
                let at = n as f64 * step;
                let [a, b] = [0, 1].map(|next| frame(sound, at as usize + next));
                ((a + (b - a) * at.fract()) * word.volume) as i16
            }));
        }
        Sound {
            rate: RATE,
            channels: 1,
            samples: Samples::Words(samples),
            loop_start: None,
            words: Vec::new(),
        }
    }
}

/// Between -32768 and 32767, silence after the end.
fn frame(sound: &Sound, number: usize) -> f64 {
    let samples = number * sound.channels..(number + 1) * sound.channels;
    let sum: f64 = match &sound.samples {
        Samples::Bytes(bytes) => {
            let own = bytes.get(samples).unwrap_or_default().iter();
            own.map(|byte| (f64::from(*byte) - 128.0) * 256.0).sum()
        }
        Samples::Words(words) => {
            let own = words.get(samples).unwrap_or_default().iter();
            own.map(|word| f64::from(*word)).sum()
        }
        // `load` leaves these out.
        Samples::Mp3(_) => 0.0,
    };
    sum / sound.channels as f64
}

pub fn file_of(folder: &str, word: &str) -> String {
    format!("{folder}{word}.wav")
}

fn read_file(game: &Game, file: &str) -> Result<Option<Sound>, String> {
    let path = GamePath::new(format!("sound/{file}"))?;
    let Some(found) = game.find(&path) else {
        return Ok(None);
    };
    let (sound, _) = Sound::read(game.read_limited(&found, MAX_FILE)?)?;
    if sound.frames().is_none() {
        return Err("words that are packed as MP3 are not supported".to_owned());
    }
    Ok(Some(sound))
}
