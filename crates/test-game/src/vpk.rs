//! Writes VPK archives as described in `docs/formats/game-content.md`, section 3.

use std::collections::BTreeMap;
use std::path::Path;

/// Archive index of data that lies in the directory file itself.
pub const DIRECTORY: u16 = 0x7fff;

pub struct Archive {
    pub version: u32,
    pub files: Vec<PackedFile>,
}

#[derive(Clone)]
pub struct PackedFile {
    pub name: String,
    pub data: Vec<u8>,
    pub preload: usize,
    pub part: u16,
}

impl PackedFile {
    pub fn new(name: &str, data: impl AsRef<[u8]>) -> Self {
        Self {
            name: name.to_owned(),
            data: data.as_ref().to_owned(),
            preload: 0,
            part: DIRECTORY,
        }
    }

    pub fn part(mut self, part: u16) -> Self {
        self.part = part;
        self
    }

    pub fn preload(mut self, bytes: usize) -> Self {
        self.preload = bytes;
        self
    }
}

pub struct EncodedArchive {
    pub directory: Vec<u8>,
    pub parts: BTreeMap<u16, Vec<u8>>,
}

impl Archive {
    pub fn encode(&self) -> EncodedArchive {
        let mut tree = Vec::new();
        let mut inside = Vec::new();
        let mut parts = BTreeMap::<u16, Vec<u8>>::new();
        // One extension and folder level per file. Repeated levels are valid and keep this simple.
        for file in &self.files {
            let (folder, rest) = file.name.rsplit_once('/').unwrap_or((" ", &file.name));
            let (name, extension) = rest.rsplit_once('.').unwrap_or((rest, " "));
            for text in [extension, folder, name] {
                tree.extend(text.as_bytes());
                tree.push(0);
            }
            let (preload, rest) = file.data.split_at(file.preload);
            let target = if file.part == DIRECTORY {
                &mut inside
            } else {
                parts.entry(file.part).or_default()
            };
            tree.extend(crc32(&file.data).to_le_bytes());
            tree.extend((preload.len() as u16).to_le_bytes());
            tree.extend(file.part.to_le_bytes());
            tree.extend((target.len() as u32).to_le_bytes());
            tree.extend((rest.len() as u32).to_le_bytes());
            tree.extend(0xffff_u16.to_le_bytes());
            tree.extend(preload);
            target.extend(rest);
            tree.extend([0, 0]); // End of the names, end of the folders.
        }
        tree.push(0);

        let mut directory = Vec::new();
        let mut header = vec![0x55aa_1234, self.version, tree.len() as u32];
        if self.version == 2 {
            header.extend([inside.len() as u32, 0, OTHER_MD5.len() as u32, 0]);
        }
        for number in header {
            directory.extend(number.to_le_bytes());
        }
        directory.extend(tree);
        directory.extend(inside);
        if self.version == 2 {
            directory.extend(OTHER_MD5);
        }
        EncodedArchive { directory, parts }
    }

    /// Writes `<name>_dir.vpk` and the numbered parts, or `<name>.vpk` if there are no parts.
    pub fn write(&self, folder: &Path, name: &str) {
        let encoded = self.encode();
        let suffix = if encoded.parts.is_empty() { "" } else { "_dir" };
        crate::write_file(
            &folder.join(format!("{name}{suffix}.vpk")),
            encoded.directory,
        );
        for (number, data) in encoded.parts {
            crate::write_file(&folder.join(format!("{name}_{number:03}.vpk")), data);
        }
    }
}

/// Placeholder: the engine does not check these hashes.
const OTHER_MD5: [u8; 48] = [0; 48];

pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
