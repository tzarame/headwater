//! What is said by radio, put together from single words: `scripts/sentences.txt`.
//! `docs/formats/sound.md`, 6.6.

use std::collections::HashMap;

use crate::printable;

/// All sentences of a game by the name of their group, in lower case and in the order of their numbers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sentences {
    groups: HashMap<String, Vec<Sentence>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sentence {
    /// Where its words lie, from `sound/` on, with a slash at the end. Empty for a group whose words
    /// others borrow.
    pub folder: String,
    pub words: Vec<Word>,
    /// The name under which its text is found.
    pub caption: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    /// A file, or a group one of whose words takes its place. In lower case.
    pub name: String,
    /// All three are shares: of the usual loudness, of the usual pitch, and how much of it is heard.
    pub volume: f64,
    pub pitch: f64,
    pub part: f64,
}

/// Those of the game are between 80 and 160. These keep a broken file from making hours of sound.
const PITCHES: [f64; 2] = [10.0, 400.0];
/// Files that are heard after a word with such a sign.
const PAUSES: [(char, &str); 2] = [(',', "_comma"), ('.', "_period")];
/// Before the name of a caption.
const CAPTION: &str = "closecaption";

/// What brackets say, in shares.
#[derive(Clone, Copy)]
struct Marks {
    volume: f64,
    pitch: f64,
    part: f64,
}

impl Marks {
    /// Whatever is not a letter and a number is left out.
    fn read(&mut self, text: &str) {
        for mark in text.split_whitespace() {
            let letter = mark.chars().next().unwrap_or_default();
            let number = mark[letter.len_utf8()..].parse::<f64>();
            let Some(number) = number.ok().filter(|number| number.is_finite()) else {
                continue;
            };
            match letter.to_ascii_lowercase() {
                'v' => self.volume = number.clamp(0.0, 100.0) / 100.0,
                'p' => self.pitch = number.clamp(PITCHES[0], PITCHES[1]) / 100.0,
                'e' => self.part = number.clamp(0.0, 100.0) / 100.0,
                _ => {}
            }
        }
    }
}

impl Sentences {
    /// Tells what is odd about the file too.
    pub fn read(data: &[u8]) -> (Self, Vec<String>) {
        let text = String::from_utf8_lossy(data);
        let mut result = Self::default();
        let mut warnings = Vec::new();
        for line in text.lines() {
            let line = line.split("//").next().unwrap_or_default().trim();
            let Some((name, words)) = line.split_once(char::is_whitespace) else {
                continue;
            };
            let sentence = Sentence::read(words);
            let group = name.trim_end_matches(|sign: char| sign.is_ascii_digit());
            let group = group.to_ascii_lowercase();
            if sentence.folder.is_empty() && !is_group(&group) {
                let name = printable(name.as_bytes());
                warnings.push(format!(
                    "{name} is left out, it does not say where its words are"
                ));
                continue;
            }
            result.groups.entry(group).or_default().push(sentence);
        }
        (result, warnings)
    }

    pub fn groups(&self) -> impl Iterator<Item = (&String, &Vec<Sentence>)> {
        self.groups.iter()
    }

    /// `group` in lower case. Empty if there is none.
    pub fn group(&self, group: &str) -> &[Sentence] {
        self.groups.get(group).map_or(&[], Vec::as_slice)
    }
}

/// Whether one of its words takes the place of this one.
pub fn is_group(word: &str) -> bool {
    word.starts_with("v_")
}

impl Sentence {
    fn read(text: &str) -> Self {
        let (text, notes) = text.split_once('{').unwrap_or((text, ""));
        let mut notes = notes
            .split(['}', ' ', '\t'])
            .filter(|note| !note.is_empty());
        let caption = notes.find(|note| note.eq_ignore_ascii_case(CAPTION));
        let mut sentence = Self {
            caption: caption
                .and_then(|_| notes.next())
                .unwrap_or_default()
                .to_owned(),
            ..Self::default()
        };
        let mut all = Marks {
            volume: 1.0,
            pitch: 1.0,
            part: 1.0,
        };
        let mut rest = text.trim_start();
        // Counted once, or a line of nothing but opened brackets takes minutes.
        let mut closing = text.matches(')').count();
        while !rest.is_empty() {
            let mut own = all;
            let mut name = String::new();
            // Up to the next space that is not inside of brackets.
            while let Some(sign) = rest.chars().next().filter(|sign| !sign.is_whitespace()) {
                rest = &rest[sign.len_utf8()..];
                match sign {
                    '(' => {
                        // One that never closes is only a slip.
                        let ends = if closing > 0 {
                            rest.split_once(')')
                        } else {
                            None
                        };
                        let Some((marks, after)) = ends else {
                            continue;
                        };
                        closing -= 1;
                        rest = after;
                        if name.is_empty() {
                            all.read(marks);
                            own = all;
                        } else {
                            own.read(marks);
                        }
                    }
                    ')' => closing -= 1,
                    '/' if sentence.words.is_empty() => {
                        sentence.folder += &name;
                        sentence.folder.push('/');
                        name.clear();
                    }
                    sign => name.push(sign.to_ascii_lowercase()),
                }
            }
            rest = rest.trim_start();
            let word = name.trim_end_matches(|sign: char| !sign.is_alphanumeric());
            let after = &name[word.len()..];
            let pause = PAUSES.iter().find(|(sign, _)| after.contains(*sign));
            if word.is_empty() {
                continue;
            }
            // Its own brackets do not count for the pause.
            let pause = pause.map(|(_, file)| (*file, all));
            for (name, marks) in [(word, own)].into_iter().chain(pause) {
                sentence.words.push(Word {
                    name: name.to_owned(),
                    volume: marks.volume,
                    pitch: marks.pitch,
                    part: marks.part,
                });
            }
        }
        sentence
    }
}
