//! MP3, unpacked while it plays. `docs/formats/sound.md`, section 4.

use nanomp3_core::{Decoder, MAX_SAMPLES_PER_FRAME};

use super::{Samples, Sound};

/// The decoder looks at this much at once. It needs several of its own frames, of which none is
/// longer than 1441 bytes.
const WINDOW: usize = 16 << 10;
/// After so many windows without any sound the file counts as over.
const MOST_FAILURES: usize = 8;

/// Unpacks a piece of sound at a time. Never waits and never asks for memory after it is made.
pub struct Mp3Reader {
    decoder: Decoder,
    /// Where the next frame begins in the file.
    at: usize,
    samples: [f32; MAX_SAMPLES_PER_FRAME],
    /// Those not taken yet.
    ready: std::ops::Range<usize>,
}

impl Mp3Reader {
    pub fn new() -> Box<Self> {
        Box::new(Self {
            decoder: Decoder::new(),
            at: 0,
            samples: [0.0; MAX_SAMPLES_PER_FRAME],
            ready: 0..0,
        })
    }

    pub fn restart(&mut self) {
        self.decoder = Decoder::new();
        self.at = 0;
        self.ready = 0..0;
    }

    /// Fills as many frames as it can. Fewer than wanted means the end. `data` is always that of the
    /// same [`Samples::Mp3`]; a file with one channel leaves the second one at 0.
    pub fn read(&mut self, data: &[u8], channels: usize, frames: &mut [[f32; 2]]) -> usize {
        let mut filled = 0;
        while filled < frames.len() {
            if self.ready.is_empty() && !self.refill(data, channels) {
                break;
            }
            let count = (self.ready.len() / channels).min(frames.len() - filled);
            let samples = &self.samples[self.ready.start..][..count * channels];
            for (frame, samples) in frames[filled..].iter_mut().zip(samples.chunks(channels)) {
                *frame = [samples[0], samples.get(1).copied().unwrap_or_default()];
            }
            self.ready.start += count * channels;
            filled += count;
        }
        filled
    }

    fn refill(&mut self, data: &[u8], channels: usize) -> bool {
        for _ in 0..MOST_FAILURES {
            let window = &data[self.at.min(data.len())..];
            if window.is_empty() {
                break;
            }
            let window = &window[..window.len().min(WINDOW)];
            let (used, result) = self.decoder.decode(window, &mut self.samples);
            // It always gets on, or a damaged file could hold it forever.
            self.at += used.max(1);
            if let Ok(info) = result
                && usize::from(info.channels.num()) == channels
                && info.samples_produced > 0
            {
                self.ready = 0..info.samples_produced * channels;
                return true;
            }
        }
        self.at = data.len();
        false
    }
}

pub fn read(mut data: Vec<u8>) -> Result<Sound, String> {
    // The block with the title and the author.
    if let [b'I', b'D', b'3', _, _, _, a, b, c, d, ..] = data[..] {
        let size = [a, b, c, d]
            .iter()
            .fold(0, |size, byte| size << 7 | usize::from(byte & 127));
        data.drain(..(10 + size).min(data.len()));
    }
    // The same in an older form. The decoder would take the frame before it for damaged.
    if let Some(end) = data.len().checked_sub(128)
        && data[end..].starts_with(b"TAG")
    {
        data.truncate(end);
    }
    let mut reader = Mp3Reader::new();
    let mut start = 0;
    for _ in 0..MOST_FAILURES {
        let window = &data[start..data.len().min(start + WINDOW)];
        let (used, result) = reader.decoder.decode(window, &mut reader.samples);
        let frame = &window[..used];
        start += used;
        let Ok(info) = result else {
            continue;
        };
        // The first frame can hold notes about the file instead of sound.
        let is_note = |name: &[u8]| frame.windows(4).take(64).any(|bytes| bytes == name);
        if !is_note(b"Info") && !is_note(b"Xing") {
            start -= used;
        }
        data.drain(..start);
        return Ok(Sound {
            rate: info.sample_rate,
            channels: info.channels.num().into(),
            samples: Samples::Mp3(data),
            loop_start: None,
            words: Vec::new(),
        });
    }
    Err("it is neither a WAV nor an MP3 file".to_owned())
}
