//! Directory of a VPK archive. Layout and checks: `docs/formats/game-content.md`, section 3.
//!
//! Only the list of files is kept in memory, their data stays on disk.

use std::collections::HashMap;
use std::io::Read;

use crate::GamePath;
use crate::warnings::Warnings;

const SIGNATURE: u32 = 0x55aa_1234;
const IN_DIRECTORY: u16 = 0x7fff;
const RECORD_SIZE: usize = 18;
const RECORD_END: u16 = 0xffff;
const MAX_TEXT: usize = 1024;

/// Far above any sensible archive. The tree repeats names, so a small damaged file could otherwise
/// expand to many times its size in memory.
const MAX_MEMORY: u64 = 128 << 20;

#[derive(Debug)]
pub struct Vpk {
    entries: HashMap<Vec<u8>, Entry>,
    pub warnings: Vec<String>,
}

/// Where the data of one file lies: first the preload bytes, then the rest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry {
    pub crc32: u32,
    /// Position in the directory file.
    pub preload_offset: u64,
    pub preload_length: u16,
    /// Number of the archive part with the rest; `None` is the directory file.
    pub part: Option<u16>,
    pub offset: u64,
    pub length: u32,
}

impl Vpk {
    /// Reads the directory from the start of a file that is `file_size` bytes long.
    /// A truncated file is an error, never a shorter list.
    pub fn read(mut file: impl Read, file_size: u64) -> Result<Self, String> {
        let [signature, version, tree_size] = read_numbers(&mut file)?;
        if signature != SIGNATURE {
            return Err("not a VPK archive: wrong signature".to_owned());
        }
        let (header_size, sections_size) = match version {
            1 => (12, 0),
            2 => {
                let sizes: [u32; 4] = read_numbers(&mut file)?;
                (28, sizes.map(u64::from).iter().sum())
            }
            _ => return Err(format!("unsupported VPK version {version:#x}")),
        };
        let data_start = header_size + u64::from(tree_size);
        // The signature section may be longer than its stated size, so extra bytes are fine.
        let needed = data_start + sections_size;
        if needed > file_size {
            return Err(format!(
                "truncated: the header promises {needed} bytes, the file has {file_size}"
            ));
        }
        if u64::from(tree_size) > MAX_MEMORY {
            return Err(format!("list of files is too large: {tree_size} bytes"));
        }
        let mut tree = Vec::new();
        file.take(tree_size.into())
            .read_to_end(&mut tree)
            .map_err(|error| format!("cannot read: {error}"))?;
        if tree.len() as u64 != u64::from(tree_size) {
            return Err("truncated inside the list of files".to_owned());
        }
        read_tree(&tree, header_size, data_start, file_size)
    }

    pub fn get(&self, name: &GamePath) -> Option<&Entry> {
        self.entries.get(name.lowercase())
    }

    /// Names of all files, in lower case.
    pub fn names(&self) -> impl Iterator<Item = &[u8]> {
        self.entries.keys().map(Vec::as_slice)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn read_numbers<const N: usize>(file: &mut impl Read) -> Result<[u32; N], String> {
    let mut numbers = [0; N];
    for number in &mut numbers {
        let mut bytes = [0; 4];
        file.read_exact(&mut bytes)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::UnexpectedEof => "truncated inside the header".to_owned(),
                _ => format!("cannot read: {error}"),
            })?;
        *number = u32::from_le_bytes(bytes);
    }
    Ok(numbers)
}

fn read_tree(tree: &[u8], tree_start: u64, data_start: u64, file_size: u64) -> Result<Vpk, String> {
    let mut entries = HashMap::new();
    let mut memory = 0;
    let mut warnings = Warnings::default();
    let mut cursor = Cursor { tree, position: 0 };

    while let Some(extension) = cursor.text()? {
        while let Some(folder) = cursor.text()? {
            while let Some(name) = cursor.text()? {
                let full_name = join_name(folder, name, extension);
                memory += (full_name.len() + size_of::<Entry>()) as u64;
                if memory > MAX_MEMORY {
                    return Err("list of files is too large".to_owned());
                }
                let entry = cursor.entry(tree_start, data_start, file_size)?;
                match GamePath::new(&full_name) {
                    Err(reason) => warnings.add("skipped files with unsafe names", || reason),
                    Ok(path) => {
                        if entries.contains_key(path.lowercase()) {
                            warnings.add("repeated names, only the first copy is used", || {
                                path.to_string()
                            });
                        } else {
                            entries.insert(path.lowercase().to_owned(), entry);
                        }
                    }
                }
            }
        }
    }

    let extra = tree.len() - cursor.position;
    if extra > 0 {
        warnings.add("unused data after the list of files", || {
            format!("{extra} bytes")
        });
    }
    let warnings = warnings.into_lines();
    Ok(Vpk { entries, warnings })
}

/// A single space stands for "none".
fn join_name(folder: &[u8], name: &[u8], extension: &[u8]) -> Vec<u8> {
    let mut full = Vec::with_capacity(folder.len() + name.len() + extension.len() + 2);
    if folder != b" " {
        full.extend(folder);
        full.push(b'/');
    }
    full.extend(name);
    if extension != b" " {
        full.push(b'.');
        full.extend(extension);
    }
    full
}

struct Cursor<'a> {
    tree: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], String> {
        let position = self.position;
        let taken = self.tree[position..]
            .get(..length)
            .ok_or_else(|| format!("list of files is damaged: record {position} is cut off"))?;
        self.position += length;
        Ok(taken)
    }

    /// The next text, or `None` for the empty one that ends a level.
    fn text(&mut self) -> Result<Option<&'a [u8]>, String> {
        let position = self.position;
        let rest = &self.tree[position..];
        let length = rest
            .iter()
            .take(MAX_TEXT + 1)
            .position(|&byte| byte == 0)
            .ok_or_else(|| {
                format!("list of files is damaged: name at {position} is cut off or too long")
            })?;
        let text = self.take(length + 1)?;
        Ok((length > 0).then_some(&text[..length]))
    }

    fn entry(&mut self, tree_start: u64, data_start: u64, file_size: u64) -> Result<Entry, String> {
        let position = self.position;
        let record = self.take(RECORD_SIZE)?;
        let short = |at: usize| u16::from_le_bytes([record[at], record[at + 1]]);
        let long =
            |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|byte: usize| record[at + byte]));
        let damaged = |what| Err(format!("list of files is damaged: {what} at {position}"));

        if short(16) != RECORD_END {
            return damaged("wrong end of a record");
        }
        let preload_length = short(4);
        let preload_offset = tree_start + self.position as u64;
        self.take(preload_length.into())?;

        let length = long(12);
        let (part, offset) = match short(6) {
            // Checked against the size of the part when the file is read.
            index if index < IN_DIRECTORY => (Some(index), u64::from(long(8))),
            IN_DIRECTORY => (None, data_start + u64::from(long(8))),
            _ => return damaged("impossible part number"),
        };
        if part.is_none() && length > 0 && offset + u64::from(length) > file_size {
            return Err(format!(
                "truncated: data of a file ends at {}, the archive at {file_size}",
                offset + u64::from(length)
            ));
        }
        Ok(Entry {
            crc32: long(0),
            preload_offset,
            preload_length,
            part,
            offset,
            length,
        })
    }
}
