//! Sounds: the files themselves and the texts that say how to play them.
//! Rules: `docs/formats/sound.md`.

mod adpcm;
mod mp3;
mod scapes;
mod scripts;
mod sentences;
mod surfaces;
mod wav;
mod words;

pub use mp3::Mp3Reader;
pub use scapes::{Place, Scape, ScapeLoop, ScapeRandom, Scapes};
pub use scripts::{Channel, Entry, Range, attenuation, read_entries};
pub use sentences::{Sentence, Sentences, Word, is_group};
pub use surfaces::Surfaces;
pub use words::{Phoneme, Visemes};

// What the description leaves to the engine.

/// No sound file of the game comes near to this.
pub const MAX_FILE: u64 = 64 << 20;
/// Longer sounds are refused, in seconds.
const MAX_LENGTH: usize = 20 * 60;
/// The level of everything that carries but does not say how far.
pub const USUAL_LEVEL: f64 = 75.0;
/// A lower pitch is a mistake of the author.
const LOWEST_PITCH: f64 = 10.0;
/// Soundscapes in each other. More than this many in a row do so in a circle.
const MOST_IN_A_ROW: usize = 16;
/// Of one soundscape with everything in it. A damaged text could ask for any number.
const MOST_IN_SCAPE: usize = 256;

/// A sound file in memory.
#[derive(Debug)]
pub struct Sound {
    /// Frames per second. A frame has one sample for each channel.
    pub rate: u32,
    /// 1 or 2.
    pub channels: usize,
    pub samples: Samples,
    /// The frame at which it goes on after its end. `None` if it plays once.
    pub loop_start: Option<usize>,
    /// What the mouth does meanwhile, in no order. Empty for everything but speech.
    pub words: Vec<Phoneme>,
}

/// Those of two channels take turns, the left one comes first.
#[derive(Debug)]
pub enum Samples {
    /// 128 is silence.
    Bytes(Vec<u8>),
    Words(Vec<i16>),
    /// Still packed: [`Mp3Reader`] unpacks it while it plays.
    Mp3(Vec<u8>),
}

impl Sound {
    /// Reads a whole file, a WAV or an MP3, and tells what is odd about it.
    pub fn read(data: Vec<u8>) -> Result<(Self, Vec<String>), String> {
        if data.starts_with(b"RIFF") {
            wav::read(&data)
        } else {
            Ok((mp3::read(data)?, Vec::new()))
        }
    }

    /// `None` for an MP3: nobody has counted them.
    pub fn frames(&self) -> Option<usize> {
        let samples = match &self.samples {
            Samples::Bytes(bytes) => bytes.len(),
            Samples::Words(words) => words.len(),
            Samples::Mp3(_) => return None,
        };
        Some(samples / self.channels)
    }

    /// Bytes in memory.
    pub fn size(&self) -> usize {
        match &self.samples {
            Samples::Bytes(bytes) | Samples::Mp3(bytes) => bytes.len(),
            Samples::Words(words) => words.len() * 2,
        }
    }
}
