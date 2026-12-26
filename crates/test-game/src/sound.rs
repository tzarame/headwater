//! Writes sound files. Layout: `docs/formats/sound.md`, sections 2 to 4. Shares no code with the
//! readers.

/// A WAV file before it is encoded. Tests may change any part of it.
#[derive(Clone)]
pub struct WavFile {
    pub rate: u32,
    pub channels: u16,
    /// 8, 16, or 4 for MS ADPCM.
    pub bits: u16,
    /// Of all channels in turn, always as if they had 16 bits.
    pub samples: Vec<i16>,
    /// The frame at which it goes on after its end, as two kinds of programs write it.
    pub smpl: Option<u32>,
    /// Position and offset of the first mark.
    pub cue: Option<[u32; 2]>,
    /// The size of a block, if it is not the right one.
    pub block: Option<u16>,
    /// A chunk of odd size that nobody knows stands before the sound.
    pub has_odd_chunk: bool,
    /// The byte that makes the size of the sound even is missing.
    pub is_cut: bool,
    /// What [`said`](crate::face::said) gives.
    pub said: Option<String>,
}

/// Bytes in a block of MS ADPCM for each channel.
const BLOCK: usize = 128;
const PAIRS: [[i16; 2]; 7] = [
    [256, 0],
    [512, -256],
    [0, 0],
    [192, 64],
    [240, 0],
    [460, -208],
    [392, -232],
];
const STEPS: [i32; 16] = [
    230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230,
];

impl WavFile {
    pub fn new(channels: u16, samples: Vec<i16>) -> Self {
        Self {
            rate: 44_100,
            channels,
            bits: 16,
            samples,
            smpl: None,
            cue: None,
            block: None,
            has_odd_chunk: false,
            is_cut: false,
            said: None,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let channels = usize::from(self.channels);
        let mut data = Vec::new();
        let mut format = Vec::new();
        let (kind, block) = match self.bits {
            8 => {
                let bytes = self.samples.iter().map(|s| ((s >> 8) + 128) as u8);
                data.extend(bytes);
                (1_u16, channels)
            }
            16 => {
                data.extend(self.samples.iter().flat_map(|s| s.to_le_bytes()));
                (1, 2 * channels)
            }
            _ => {
                data = adpcm(channels, &self.samples);
                (2, BLOCK * channels)
            }
        };
        let block = self.block.unwrap_or(block as u16);
        format.extend(kind.to_le_bytes());
        format.extend(self.channels.to_le_bytes());
        format.extend(self.rate.to_le_bytes());
        format.extend((self.rate * u32::from(block)).to_le_bytes());
        format.extend(block.to_le_bytes());
        format.extend(self.bits.to_le_bytes());
        let mut chunks = Vec::new();
        let mut chunk = |name: &[u8; 4], data: &[u8]| {
            chunks.extend(name);
            chunks.extend((data.len() as u32).to_le_bytes());
            chunks.extend(data);
            chunks.extend(vec![0; data.len() % 2]);
        };
        if kind == 2 {
            format.extend(32_u16.to_le_bytes());
            format.extend((frames_in_block() as u16).to_le_bytes());
            format.extend(7_u16.to_le_bytes());
            format.extend(PAIRS.as_flattened().iter().flat_map(|n| n.to_le_bytes()));
        }
        chunk(b"fmt ", &format);
        if kind == 2 {
            let frames = (self.samples.len() / channels) as u32;
            chunk(b"fact", &frames.to_le_bytes());
        }
        if self.has_odd_chunk {
            chunk(b"odd ", b"abc");
        }
        // Marks can stand on both sides of the sound.
        if let Some([position, offset]) = self.cue {
            let mut data = Vec::new();
            for number in [1, 1, position, u32::from_le_bytes(*b"data"), 0, 0, offset] {
                data.extend(number.to_le_bytes());
            }
            chunk(b"cue ", &data);
        }
        chunk(b"data", &data);
        if let Some(said) = &self.said {
            chunk(b"VDAT", said.as_bytes());
        }
        let cut = chunks.len();
        if let Some(start) = self.smpl {
            let mut chunk = |name: &[u8; 4], data: &[u8]| {
                chunks.extend(name);
                chunks.extend((data.len() as u32).to_le_bytes());
                chunks.extend(data);
            };
            let mut data = vec![0xee; 28];
            let end = (self.samples.len() / channels) as u32 - 1;
            for number in [1, 0, 7, 0, start, end, 0, 0] {
                data.extend(u32::to_le_bytes(number));
            }
            chunk(b"smpl", &data);
        }
        if self.is_cut && data.len() % 2 == 1 && cut == chunks.len() {
            chunks.pop();
        }
        let mut file = b"RIFF".to_vec();
        file.extend((chunks.len() as u32 + 4).to_le_bytes());
        file.extend(b"WAVE");
        file.extend(chunks);
        file
    }
}

fn frames_in_block() -> usize {
    (BLOCK - 7) * 2 + 2
}

/// Packs each sample into four bits. Always guesses with the second pair, a straight line.
fn adpcm(channels: usize, samples: &[i16]) -> Vec<u8> {
    let mut file = Vec::new();
    for block in samples.chunks(frames_in_block() * channels) {
        let sample = |frame: usize, channel: usize| -> i32 {
            block
                .get(frame * channels + channel)
                .copied()
                .unwrap_or(0)
                .into()
        };
        let all = 0..channels;
        file.extend(all.clone().map(|_| 1_u8));
        let mut steps = vec![0; channels];
        for channel in all.clone() {
            let bend = sample(2, channel) - 2 * sample(1, channel) + sample(0, channel);
            steps[channel] = (bend.abs() / 4).max(16);
            file.extend((steps[channel] as i16).to_le_bytes());
        }
        for frame in [1, 0] {
            all.clone()
                .for_each(|c| file.extend((sample(frame, c) as i16).to_le_bytes()));
        }
        // The last two samples as the reader will have them.
        let mut last: Vec<_> = all.clone().map(|c| [sample(1, c), sample(0, c)]).collect();
        let mut halves = Vec::new();
        for frame in 2..frames_in_block() {
            for channel in all.clone() {
                let [a, b] = last[channel];
                let guess = (a * 512 - b * 256) / 256;
                let step = steps[channel];
                let error = (sample(frame, channel) - guess) as f64 / f64::from(step);
                let four_bits = (error.round() as i32).clamp(-8, 7);
                let made = (guess + step * four_bits).clamp(-32768, 32767);
                last[channel] = [made, a];
                let four_bits = (four_bits & 15) as usize;
                steps[channel] = (step * STEPS[four_bits] / 256).max(16);
                halves.push(four_bits as u8);
            }
        }
        file.extend(halves.chunks(2).map(|pair| pair[0] << 4 | pair[1]));
    }
    file
}

/// A tone with one channel, 44100 frames per second and 1152 frames in each frame of the file.
/// `line` chooses the pitch, from 0 to 287, about 77 Hz for each.
pub fn mp3(frames: usize, line: usize) -> Vec<u8> {
    let mut file = Vec::new();
    // The title that programs put before the sound.
    file.extend(b"ID3\x03\0\0\0\0\x01\x02");
    file.extend([b'x'; 130]);
    file.extend(mp3_frame(None));
    let place = file.len() - MP3_FRAME + 4 + 17;
    file[place..place + 4].copy_from_slice(b"Info");
    for _ in 0..frames {
        file.extend(mp3_frame(Some(line)));
    }
    file.extend(b"TAG");
    file.extend([b'x'; 125]);
    file
}

/// 64 kbit/s: `144 * 64000 / 44100`.
const MP3_FRAME: usize = 208;

fn mp3_frame(line: Option<usize>) -> Vec<u8> {
    // Two granules with the same: zeros, then a single one. Of the first table a pair of zeros is
    // `1`, and a one with a zero after it is `01` and the sign.
    let mut sound = Vec::new();
    if let Some(line) = line {
        sound.resize(line, 1);
        sound.extend([0, 1, 0]);
    }
    let mut bits = Vec::new();
    let mut add = |value: usize, count: usize| {
        bits.extend((0..count).rev().map(|n| (value >> n & 1) as u8));
    };
    // MPEG 1, layer III, no checksum; 64 kbit/s, 44100 Hz; one channel.
    add(0xfffb_50c0, 32);
    // Nothing is kept in earlier frames.
    add(0, 9 + 5 + 4);
    for _ in 0..2 {
        add(sound.len(), 12);
        add(line.map_or(0, |line| line + 1), 9);
        // The loudness, and no scale factors.
        add(200, 8);
        add(0, 4 + 1);
        add(0b00001_00001_00001, 15);
        add(7, 4);
        add(7, 3);
        add(0, 3);
    }
    bits.extend(&sound);
    bits.extend(&sound);
    bits.resize(8 * MP3_FRAME, 0);
    let byte = |bits: &[u8]| bits.iter().fold(0, |byte, bit| byte << 1 | bit);
    bits.chunks(8).map(byte).collect()
}
