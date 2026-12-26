//! Unpacks DXT1, DXT3 and DXT5 blocks. Rules: `docs/formats/textures.md`, section 5.

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Dxt1 { is_black_transparent: bool },
    Dxt3,
    Dxt5,
}

/// `blocks` must hold every block of the image. The result is RGBA, one byte each.
pub fn unpack(kind: Kind, width: usize, height: usize, blocks: &[u8]) -> Vec<u8> {
    let block_size = if matches!(kind, Kind::Dxt1 { .. }) {
        8
    } else {
        16
    };
    let mut pixels = vec![0; width * height * 4];
    for (number, block) in blocks.chunks_exact(block_size).enumerate() {
        let left = number % width.div_ceil(4) * 4;
        let top = number / width.div_ceil(4) * 4;
        let unpacked = unpack_block(kind, block);
        // Small levels and uneven sides do not use the whole block.
        for y in top..height.min(top + 4) {
            for x in left..width.min(left + 4) {
                let at = (y * width + x) * 4;
                pixels[at..at + 4].copy_from_slice(&unpacked[(y - top) * 4 + x - left]);
            }
        }
    }
    pixels
}

fn unpack_block(kind: Kind, block: &[u8]) -> [[u8; 4]; 16] {
    let (alpha, color) = block.split_at(block.len() - 8);
    let palette = palette(kind, color);
    let codes = little_endian(&color[4..]);
    let alpha_bits = little_endian(alpha);
    std::array::from_fn(|k| {
        let [r, g, b, a] = palette[(codes >> (2 * k) & 3) as usize];
        let a = match kind {
            Kind::Dxt1 { .. } => a,
            Kind::Dxt3 => share(alpha_bits >> (4 * k) & 15, 15),
            Kind::Dxt5 => smooth_alpha(alpha[0], alpha[1], alpha_bits >> (16 + 3 * k) & 7),
        };
        [r, g, b, a]
    })
}

fn palette(kind: Kind, color: &[u8]) -> [[u8; 4]; 4] {
    const MAX: [u64; 3] = [31, 63, 31];
    let [c0, c1] = [0, 2].map(|at| little_endian(&color[at..at + 2]));
    let channels = |c: u64| [c >> 11, c >> 5 & 63, c & 31];
    let (from, to) = (channels(c0), channels(c1));
    // The mix is made before rounding to 8 bits.
    let mix = |a: u64, b: u64| {
        let channel = |i: usize| share(a * from[i] + b * to[i], (a + b) * MAX[i]);
        [channel(0), channel(1), channel(2), 255]
    };
    match kind {
        Kind::Dxt1 {
            is_black_transparent,
        } if c0 <= c1 => {
            let alpha = if is_black_transparent { 0 } else { 255 };
            [mix(1, 0), mix(0, 1), mix(1, 1), [0, 0, 0, alpha]]
        }
        _ => [mix(1, 0), mix(0, 1), mix(2, 1), mix(1, 2)],
    }
}

fn smooth_alpha(a0: u8, a1: u8, code: u64) -> u8 {
    let mix = |steps: u64| {
        let sum = (steps + 1 - code) * u64::from(a0) + (code - 1) * u64::from(a1);
        share(sum, steps * 255)
    };
    match code {
        0 => a0,
        1 => a1,
        _ if a0 > a1 => mix(7),
        2..=5 => mix(5),
        6 => 0,
        _ => 255,
    }
}

/// `part / whole` as a byte, rounded to the nearest.
fn share(part: u64, whole: u64) -> u8 {
    ((part * 255 + whole / 2) / whole) as u8
}

fn little_endian(bytes: &[u8]) -> u64 {
    let join = |number, &byte| number << 8 | u64::from(byte);
    bytes.iter().rev().fold(0, join)
}
