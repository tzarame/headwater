//! Puts a map file together: header, table, packing, GAME_LUMP and PAKFILE.
//! Layout: `docs/formats/bsp-v20.md`, sections 1, 2, 13.1 and 14.

use lzma_rs::compress::{Options, UnpackedSize};

const HEADER: usize = 1036;
const ENTITIES: usize = 0;
const LEAFS: usize = 10;
const GAME_LUMP: usize = 35;
const PAKFILE: usize = 40;
const PHYSCOLLIDE: usize = 29;
/// `sprp` as a number.
const STATIC_PROPS: i32 = 1_936_749_168;

/// A map before it is put into one file. Tests may change any part of it.
#[derive(Clone)]
pub struct MapFile {
    pub version: i32,
    /// By number. GAME_LUMP and PAKFILE are made from the fields below, unless they are filled.
    pub lumps: Vec<Vec<u8>>,
    pub static_props_version: u16,
    pub static_props: Vec<u8>,
    pub embedded: Vec<EmbeddedFile>,
}

#[derive(Clone)]
pub struct EmbeddedFile {
    pub name: String,
    pub data: Vec<u8>,
}

impl MapFile {
    pub fn encode(&self) -> Vec<u8> {
        self.put_together(false)
    }

    /// The same map with every lump, part and embedded file packed that may be.
    pub fn encode_packed(&self) -> Vec<u8> {
        self.put_together(true)
    }

    /// The same map as an older compiler writes it: light for models lies inside the leaves, and
    /// static models have shorter records.
    pub fn into_version_19(mut self) -> Self {
        const LEAF: usize = 32;
        const LIGHT_INDEX: usize = 52;
        const LIGHT: usize = 56;
        self.version = 19;
        let index = std::mem::take(&mut self.lumps[LIGHT_INDEX]);
        let light = std::mem::take(&mut self.lumps[LIGHT]);
        let leaves = std::mem::take(&mut self.lumps[LEAFS]);
        for (leaf, index) in leaves.chunks(LEAF).zip(index.chunks(4)) {
            let first = 28 * usize::from(u16::from_le_bytes([index[2], index[3]]));
            let cube = match index[0] {
                0 => &[0; 24],
                _ => &light[first..first + 24],
            };
            self.lumps[LEAFS].extend([&leaf[..30], cube, &[0; 2]].concat());
        }
        // The only record comes last. It loses the scale of fading and the levels of DirectX.
        self.static_props_version = 4;
        self.static_props.truncate(self.static_props.len() - 8);
        self
    }

    /// Tells what models weigh, `docs/behaviour/map-physics.md`, 2.2: the number of each, kilograms and
    /// the kind of its surface. In place of its body there are bytes without a meaning.
    pub fn weigh(&mut self, weights: &[(i32, f64, &str)]) {
        let mut lump = Vec::new();
        for (number, mass, surface) in weights {
            let body = [&12_i32.to_le_bytes()[..], &[0xee; 12]].concat();
            let text = format!(
                "solid {{\n\"index\" \"0\"\n\"mass\" \"{mass:.6}\"\n\"surfaceprop\" \"{surface}\"\n\
                 \"volume\" \"1.0\"\n}}\n\0"
            );
            for value in [*number, body.len() as i32, text.len() as i32, 1] {
                lump.extend(value.to_le_bytes());
            }
            lump.extend(body);
            lump.extend(text.as_bytes());
        }
        lump.extend(
            [-1_i32, -1, 0, 0]
                .iter()
                .flat_map(|value| value.to_le_bytes()),
        );
        self.lumps[PHYSCOLLIDE] = lump;
    }

    fn put_together(&self, is_packed: bool) -> Vec<u8> {
        let mut file = vec![0; HEADER];
        put(&mut file, 0, b"VBSP");
        put(&mut file, 4, &self.version.to_le_bytes());
        put(&mut file, 1032, &7_i32.to_le_bytes());
        // Backwards, because the order in the file means nothing. ENTITIES come last without
        // padding, so that no byte at the end is unused.
        for number in (ENTITIES..self.lumps.len()).rev() {
            file.resize(file.len().next_multiple_of(4), 0);
            let start = file.len();
            let lump = &self.lumps[number];
            let mut unpacked_size = 0;
            match number {
                GAME_LUMP if lump.is_empty() => {
                    let lump = self.game_lump(start, is_packed);
                    file.extend(lump);
                }
                PAKFILE if lump.is_empty() => file.extend(zip(&self.embedded, is_packed)),
                GAME_LUMP | PAKFILE => file.extend(lump),
                _ if is_packed && !lump.is_empty() => {
                    unpacked_size = lump.len() as u32;
                    file.extend(pack(lump));
                }
                _ => file.extend(lump),
            }
            let length = file.len() - start;
            if length > 0 {
                let entry = 8 + number * 16;
                put(&mut file, entry, &(start as u32).to_le_bytes());
                put(&mut file, entry + 4, &(length as u32).to_le_bytes());
                // The other lumps have versions too, but nobody can rely on them.
                let version = i32::from(number == LEAFS && self.version == 20);
                put(&mut file, entry + 8, &version.to_le_bytes());
                put(&mut file, entry + 12, &unpacked_size.to_le_bytes());
            }
        }
        file
    }

    /// `start` is the place of the lump in the file: the directory counts from there.
    fn game_lump(&self, start: usize, is_packed: bool) -> Vec<u8> {
        let mut entries = vec![(STATIC_PROPS, self.static_props_version, &self.static_props)];
        let nothing = Vec::new();
        if is_packed {
            // An empty entry tells where the packed part before it ends.
            entries.push((0, 0, &nothing));
        }
        let mut lump = Vec::new();
        let mut content = Vec::new();
        let content_start = start + 4 + entries.len() * 16;
        lump.extend((entries.len() as i32).to_le_bytes());
        for (id, version, data) in entries {
            let is_packed = is_packed && !data.is_empty();
            lump.extend(id.to_le_bytes());
            lump.extend(u16::from(is_packed).to_le_bytes());
            lump.extend(version.to_le_bytes());
            lump.extend(((content_start + content.len()) as u32).to_le_bytes());
            lump.extend((data.len() as u32).to_le_bytes());
            if is_packed {
                content.extend(pack(data));
            } else {
                content.extend(data);
            }
        }
        lump.extend(content);
        lump
    }
}

fn put(file: &mut [u8], at: usize, bytes: &[u8]) {
    file[at..at + bytes.len()].copy_from_slice(bytes);
}

/// Five bytes of properties, then the stream.
fn lzma(data: &[u8]) -> Vec<u8> {
    let mut packed = Vec::new();
    let options = Options {
        unpacked_size: UnpackedSize::SkipWritingToHeader,
    };
    lzma_rs::lzma_compress_with_options(&mut &*data, &mut packed, &options)
        .expect("packing into memory works");
    packed
}

/// The way lumps are packed.
pub fn pack(data: &[u8]) -> Vec<u8> {
    let packed = lzma(data);
    let mut result = b"LZMA".to_vec();
    result.extend((data.len() as u32).to_le_bytes());
    result.extend((packed.len() as u32 - 5).to_le_bytes());
    result.extend(packed);
    result
}

/// A ZIP archive with files stored as they are, or packed with method 14.
/// Fields that the description does not mention are zero.
pub fn zip(files: &[EmbeddedFile], is_packed: bool) -> Vec<u8> {
    let mut archive = Vec::new();
    let mut directory = Vec::new();
    for file in files {
        let start = archive.len() as u32;
        let (method, content) = if is_packed {
            let mut content = vec![9, 20, 5, 0]; // Version, length of the properties.
            content.extend(lzma(&file.data));
            (14_u16, content)
        } else {
            (0, file.data.clone())
        };

        let mut local = [0; 30];
        put(&mut local, 0, &0x0403_4b50_u32.to_le_bytes());
        put(&mut local, 26, &(file.name.len() as u16).to_le_bytes());
        archive.extend(local);
        archive.extend(file.name.as_bytes());
        archive.extend(&content);

        let mut entry = [0; 46];
        put(&mut entry, 0, &0x0201_4b50_u32.to_le_bytes());
        put(&mut entry, 10, &method.to_le_bytes());
        put(&mut entry, 16, &crate::vpk::crc32(&file.data).to_le_bytes());
        put(&mut entry, 20, &(content.len() as u32).to_le_bytes());
        put(&mut entry, 24, &(file.data.len() as u32).to_le_bytes());
        put(&mut entry, 28, &(file.name.len() as u16).to_le_bytes());
        put(&mut entry, 42, &start.to_le_bytes());
        directory.extend(entry);
        directory.extend(file.name.as_bytes());
    }
    let mut end = [0; 22];
    put(&mut end, 0, &0x0605_4b50_u32.to_le_bytes());
    put(&mut end, 10, &(files.len() as u16).to_le_bytes());
    put(&mut end, 12, &(directory.len() as u32).to_le_bytes());
    put(&mut end, 16, &(archive.len() as u32).to_le_bytes());
    archive.extend(directory);
    archive.extend(end);
    archive
}
