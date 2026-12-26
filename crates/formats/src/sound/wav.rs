//! WAV. `docs/formats/sound.md`, sections 2 and 11.

use std::ops::Range;

use super::{MAX_LENGTH, Samples, Sound, adpcm, words};
use crate::printable;
use crate::record::Record;

const PLAIN: u16 = 1;
const ADPCM: u16 = 2;
/// Size of a record in the chunks `smpl` and `cue `.
const MARK: usize = 24;

pub fn read(data: &[u8]) -> Result<(Sound, Vec<String>), String> {
    if data.len() < 12 || &data[8..12] != b"WAVE" {
        return Err("it is not a WAV file".to_owned());
    }
    let mut warnings = Vec::new();
    let (mut format, mut samples, mut length) = (None, None, None);
    // What `smpl` says wins over `cue `.
    let (mut repeats, mut mark) = (None, None);
    let mut said = Vec::new();
    let mut at = 12;
    while let Some(head) = data.get(at..at + 8) {
        let size = Record(head).u32(4) as usize;
        let start = at + 8;
        let is_samples = head.starts_with(b"data");
        let end = match start.checked_add(size) {
            Some(end) if end <= data.len() => end,
            _ if is_samples => {
                let left = data.len() - start;
                warnings.push(format!("it has {left} bytes of sound instead of {size}"));
                data.len()
            }
            _ => {
                let name = printable(&head[..4]);
                warnings.push(format!("chunk `{name}` is cut off, the rest is ignored"));
                break;
            }
        };
        let chunk = Record(&data[start..end]);
        match &head[..4] {
            b"fmt " => format = Some(Format::read(chunk)?),
            b"data" if samples.is_none() => samples = Some(start..end),
            b"fact" if size >= 4 => length = Some(chunk.u32(0) as usize),
            b"smpl" if size >= 36 => repeats = first_mark(chunk, 28, 36, 8, &mut warnings),
            b"VDAT" => said = words::phonemes(chunk.0),
            b"cue " if size >= 4 => mark = first_mark(chunk, 0, 4, 20, &mut warnings),
            _ => {}
        }
        if is_samples && format.is_none() {
            return Err("its sound comes before the description of the format".to_owned());
        }
        // The byte that makes the size even is often missing at the end.
        at = end + size % 2;
    }
    let format = format.ok_or("it does not describe its format")?;
    let samples = &data[samples.ok_or("there is no sound in it")?];
    let samples = format.decode(samples, length)?;
    let mut sound = Sound {
        rate: format.rate,
        channels: format.channels,
        samples,
        loop_start: None,
        words: said,
    };
    let frames = sound.frames().unwrap_or_default();
    if frames / format.rate as usize >= MAX_LENGTH {
        return Err(format!("it is longer than {MAX_LENGTH} seconds"));
    }
    sound.loop_start = repeats.or(mark).filter(|_| frames > 0);
    if let Some(start) = sound.loop_start.filter(|start| *start >= frames) {
        warnings.push(format!(
            "it repeats from frame {start} of {frames}, 0 is used"
        ));
        sound.loop_start = Some(0);
    }
    Ok((sound, warnings))
}

/// A number from the first record of a chunk: the frame where the sound goes on after its end.
fn first_mark(
    chunk: Record,
    count: usize,
    first: usize,
    field: usize,
    warnings: &mut Vec<String>,
) -> Option<usize> {
    let count = chunk.u32(count) as usize;
    if count.saturating_mul(MARK) > chunk.0.len() - first {
        warnings.push(format!("there is no room for its {count} marks"));
        return None;
    }
    (count > 0).then(|| chunk.u32(first + field) as usize)
}

struct Format {
    channels: usize,
    rate: u32,
    encoding: Encoding,
}

enum Encoding {
    Bytes,
    Words,
    Adpcm(adpcm::Layout),
}

impl Format {
    fn read(chunk: Record) -> Result<Self, String> {
        if chunk.0.len() < 16 {
            return Err("the description of its format is cut off".to_owned());
        }
        let (kind, channels, rate) = (chunk.u16(0), chunk.u16(2), chunk.u32(4));
        let (block, bits) = (usize::from(chunk.u16(12)), chunk.u16(14));
        if !(1..=2).contains(&channels) {
            return Err(format!("it has {channels} channels"));
        }
        if !(4000..=96_000).contains(&rate) {
            return Err(format!("it has {rate} frames per second"));
        }
        let channels = usize::from(channels);
        let encoding = match (kind, bits) {
            (PLAIN, 8) => Encoding::Bytes,
            (PLAIN, 16) => Encoding::Words,
            (ADPCM, 4) => Encoding::Adpcm(adpcm::Layout::read(chunk, block, channels)?),
            _ => return Err(format!("format {kind} with {bits} bits is not supported")),
        };
        Ok(Self {
            channels,
            rate,
            encoding,
        })
    }

    /// Drops an incomplete frame at the end. The size of a block is not asked: the game has files
    /// where it is wrong.
    fn decode(&self, data: &[u8], length: Option<usize>) -> Result<Samples, String> {
        let whole = |size: usize| -> Range<usize> { 0..data.len() - data.len() % size };
        Ok(match &self.encoding {
            Encoding::Bytes => Samples::Bytes(data[whole(self.channels)].to_vec()),
            Encoding::Words => {
                let (words, _) = data[whole(2 * self.channels)].as_chunks::<2>();
                Samples::Words(words.iter().map(|word| i16::from_le_bytes(*word)).collect())
            }
            // shortcut: unpacked at once, 4 times the size of the file. The game has ten such files; keep
            // the blocks and unpack them while they play if one of them ever is long.
            Encoding::Adpcm(layout) => {
                let mut samples = layout.decode(data, self.channels)?;
                if let Some(length) = length {
                    // The rest of the last block is silence.
                    samples.truncate(length.saturating_mul(self.channels));
                }
                Samples::Words(samples)
            }
        })
    }
}
