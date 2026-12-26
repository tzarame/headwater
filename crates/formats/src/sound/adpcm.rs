//! MS ADPCM. `docs/formats/sound.md`, section 3.

use crate::record::Record;

/// How the step changes after each number of four bits.
const STEPS: [i32; 16] = [
    230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230,
];
const SMALLEST_STEP: i32 = 16;
/// Bytes at the start of a block for each channel.
const HEAD: usize = 7;

pub struct Layout {
    /// In bytes.
    block: usize,
    /// How much the last two samples count for the next one.
    pairs: Vec<[i32; 2]>,
}

impl Layout {
    pub fn read(chunk: Record, block: usize, channels: usize) -> Result<Self, String> {
        let fail = |reason: &str| Err(format!("its ADPCM is damaged: {reason}"));
        if chunk.0.len() < 22 {
            return fail("its description is cut off");
        }
        if block <= HEAD * channels {
            return fail("its blocks are too small");
        }
        let frames = (block - HEAD * channels) * 2 / channels + 2;
        if usize::from(chunk.u16(18)) != frames {
            return fail("its blocks have a wrong length");
        }
        let count = usize::from(chunk.u16(20));
        if !(1..=256).contains(&count) || chunk.0.len() < 22 + 4 * count {
            return fail("its table is cut off");
        }
        let pair = |n: usize| [0, 2].map(|at| i32::from(chunk.i16(22 + 4 * n + at)));
        Ok(Self {
            block,
            pairs: (0..count).map(pair).collect(),
        })
    }

    pub fn decode(&self, data: &[u8], channels: usize) -> Result<Vec<i16>, String> {
        let mut samples = Vec::with_capacity(data.len() * 2);
        for block in data.chunks(self.block) {
            if block.len() <= HEAD * channels {
                break;
            }
            let head = Record(block);
            let mut states = [State::default(); 2];
            for (channel, state) in states[..channels].iter_mut().enumerate() {
                let word = |field: usize| {
                    let at = channels + (field * channels + channel) * 2;
                    i32::from(head.i16(at))
                };
                let pair = self.pairs.get(usize::from(head.u8(channel)));
                *state = State {
                    pair: *pair.ok_or("its ADPCM is damaged: a block asks for a missing pair")?,
                    step: word(0),
                    last: word(1),
                    before: word(2),
                };
            }
            let states = &mut states[..channels];
            samples.extend(states.iter().map(|state| state.before as i16));
            samples.extend(states.iter().map(|state| state.last as i16));
            for byte in &block[HEAD * channels..] {
                // With one channel both halves belong to it, with two the first one is the left.
                samples.push(states[0].next(byte >> 4));
                samples.push(states[channels - 1].next(byte & 15));
            }
        }
        Ok(samples)
    }
}

#[derive(Clone, Copy, Default)]
struct State {
    pair: [i32; 2],
    step: i32,
    last: i32,
    before: i32,
}

impl State {
    fn next(&mut self, four_bits: u8) -> i16 {
        let four_bits = i32::from(four_bits);
        let signed = if four_bits > 7 {
            four_bits - 16
        } else {
            four_bits
        };
        // Wraps only in damaged files.
        let [last, before] = self.pair;
        let guess = (self.last.wrapping_mul(last)).wrapping_add(self.before.wrapping_mul(before));
        let sample = (guess / 256).wrapping_add(self.step.wrapping_mul(signed));
        let sample = sample.clamp(i16::MIN.into(), i16::MAX.into());
        let step = self.step.wrapping_mul(STEPS[four_bits as usize]) / 256;
        self.step = step.max(SMALLEST_STEP);
        self.before = self.last;
        self.last = sample;
        sample as i16
    }
}
