//! Files that people need besides their models: the nodes of a map and the texts of what they say.
//! Layout: `docs/behaviour/acting.md`, 5.1 and 6.2.

use crate::vpk::crc32;

#[derive(Clone, Default)]
pub struct GraphFile {
    /// Place, how much higher a person stands there, and kind: 2 is on the ground.
    pub nodes: Vec<([f32; 3], f32, u8)>,
    /// Two nodes, and the ways for a person: 1 is on foot.
    pub links: Vec<(i16, i16, u8)>,
}

impl GraphFile {
    pub fn encode(&self) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend(
            [37_u32, 5, self.nodes.len() as u32]
                .map(u32::to_le_bytes)
                .as_flattened(),
        );
        for (number, (place, higher, kind)) in self.nodes.iter().enumerate() {
            data.extend(place.map(f32::to_le_bytes).as_flattened());
            data.extend(90.0_f32.to_le_bytes());
            // Other bodies stand at other heights.
            let heights = (0..10).map(|size| if size == 0 { *higher } else { 1000.0 });
            data.extend(heights.flat_map(f32::to_le_bytes));
            data.push(*kind);
            data.extend(0_u16.to_le_bytes());
            data.extend((2 + number as i16).to_le_bytes());
        }
        data.extend((self.links.len() as u32).to_le_bytes());
        for (a, b, ways) in &self.links {
            data.extend([*a, *b].map(i16::to_le_bytes).as_flattened());
            data.push(*ways);
            data.extend([!*ways; 9]);
        }
        let keys = (0..self.nodes.len() as u32).map(|n| n + 100);
        data.extend(keys.flat_map(u32::to_le_bytes));
        data
    }
}

/// Names of sounds and what is said, with marks as `<cr>`. Each lies in a block of its own.
pub fn captions(texts: &[(&str, &str)]) -> Vec<u8> {
    const BLOCK: usize = 8192;
    let start = 24 + 12 * texts.len() + 40;
    let mut data = b"VCCD".to_vec();
    let numbers = [1, texts.len(), BLOCK, texts.len(), start];
    data.extend(numbers.map(|n| (n as u32).to_le_bytes()).as_flattened());
    let mut blocks = Vec::new();
    for (number, (name, text)) in texts.iter().enumerate() {
        let units = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes);
        let units: Vec<u8> = units.collect();
        let place = 10 * number;
        data.extend(crc32(name.to_lowercase().as_bytes()).to_le_bytes());
        data.extend((number as i32).to_le_bytes());
        data.extend(
            [place, units.len()]
                .map(|n| (n as u16).to_le_bytes())
                .as_flattened(),
        );
        let mut block = vec![0x55; BLOCK];
        block[place..place + units.len()].copy_from_slice(&units);
        blocks.extend(block);
    }
    data.resize(start, 0);
    data.extend(blocks);
    data
}
