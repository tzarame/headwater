//! Files embedded in a map: a ZIP archive. Rules: `docs/formats/bsp-v20.md`, section 14.

use std::collections::HashMap;
use std::ops::Range;

use crate::record::Record;
use crate::warnings::Warnings;
use crate::{GamePath, crc32, lzma, printable};

const END_SIGNATURE: u32 = 0x0605_4b50;
const END_SIZE: usize = 22;
const MAX_COMMENT: usize = 65535;
const ENTRY_SIGNATURE: u32 = 0x0201_4b50;
const ENTRY_SIZE: usize = 46;
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
const LOCAL_SIZE: usize = 30;

const STORED: u16 = 0;
const LZMA: u16 = 14;

const MAX_FILE: u64 = 256 << 20;

/// Files stay packed in memory until they are read.
#[derive(Debug, Default)]
pub struct Pakfile {
    data: Vec<u8>,
    entries: HashMap<Vec<u8>, Entry>,
}

#[derive(Debug)]
struct Entry {
    data: Range<usize>,
    /// How the file is packed: `STORED` or `LZMA`.
    method: u16,
    size: usize,
    crc32: u32,
}

impl Pakfile {
    /// Reads an archive that is no part of a map, with no more than `most` bytes when it is unpacked.
    pub fn open(data: &[u8], most: u64) -> Result<Self, String> {
        Self::read(data, &mut { most }, &mut Warnings::default())
    }

    /// Reads the list of files. Unusable files are reported and left out. The sizes of the others
    /// are taken from `left`, the number of unpacked bytes this map may still have.
    pub(crate) fn read(
        data: &[u8],
        left: &mut u64,
        warnings: &mut Warnings,
    ) -> Result<Self, String> {
        if data.is_empty() {
            return Ok(Self::default());
        }
        let end = find_end(data).ok_or("the end of the ZIP archive is not found")?;
        let count = usize::from(end.u16(10));
        let directory = slice(data, end.u32(16).into(), end.u32(12).into())
            .ok_or("the list of files lies outside the archive")?;
        if count > directory.len() / ENTRY_SIZE {
            return Err(format!("the list of files is too short for {count} files"));
        }

        let mut entries = HashMap::new();
        let mut rest = directory;
        for number in 0..count {
            let cut_off = || format!("record {number} of the list of files is damaged");
            let record = Record(rest.get(..ENTRY_SIZE).ok_or_else(cut_off)?);
            if record.u32(0) != ENTRY_SIGNATURE {
                return Err(cut_off());
            }
            let name_end = ENTRY_SIZE + usize::from(record.u16(28));
            let next = name_end + usize::from(record.u16(30)) + usize::from(record.u16(32));
            let name = rest.get(ENTRY_SIZE..name_end).ok_or_else(cut_off)?;
            rest = rest.get(next..).ok_or_else(cut_off)?;

            let path = match GamePath::new(name) {
                Ok(path) => path,
                Err(reason) => {
                    warnings.add("skipped embedded files with unsafe names", || reason);
                    continue;
                }
            };
            if entries.contains_key(path.lowercase()) {
                warnings.add(
                    "repeated names of embedded files, only the first is used",
                    || path.to_string(),
                );
                continue;
            }
            match read_entry(data, record, *left) {
                Ok(entry) => {
                    *left -= entry.size as u64;
                    entries.insert(path.lowercase().to_owned(), entry);
                }
                Err(reason) => warnings.add("skipped embedded files", || {
                    format!("{}: {reason}", printable(name))
                }),
            }
        }
        Ok(Self {
            data: data.to_owned(),
            entries,
        })
    }

    /// `None` if there is no such file, an error if it is damaged.
    pub fn get(&self, name: &GamePath) -> Option<Result<Vec<u8>, String>> {
        let entry = self.entries.get(name.lowercase())?;
        Some(self.unpack(entry))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn unpack(&self, entry: &Entry) -> Result<Vec<u8>, String> {
        let packed = &self.data[entry.data.clone()];
        let content = if entry.method == STORED {
            packed.to_owned()
        } else {
            // Two bytes of version, two bytes with the length of the properties.
            let short = "LZMA data is cut off";
            let (head, rest) = packed.split_at_checked(4).ok_or(short)?;
            let (properties, stream) = rest
                .split_at_checked(Record(head).u16(2).into())
                .ok_or(short)?;
            lzma::unpack(properties, stream, entry.size)?
        };
        if crc32(&content) != entry.crc32 {
            return Err("wrong checksum".to_owned());
        }
        Ok(content)
    }
}

/// Looks for the end record from the back. Its comment must fit into the rest of the data.
fn find_end(data: &[u8]) -> Option<Record<'_>> {
    let last = data.len().checked_sub(END_SIZE)?;
    let first = last.saturating_sub(MAX_COMMENT);
    (first..=last).rev().find_map(|start| {
        let record = Record(&data[start..]);
        let is_end = record.u32(0) == END_SIGNATURE
            && END_SIZE + usize::from(record.u16(20)) <= record.0.len();
        is_end.then_some(record)
    })
}

fn read_entry(data: &[u8], record: Record, left: u64) -> Result<Entry, String> {
    if record.u16(8) & 1 != 0 {
        return Err("it is encrypted".to_owned());
    }
    let method = record.u16(10);
    if ![STORED, LZMA].contains(&method) {
        return Err(format!("packing method {method} is not supported"));
    }
    let (packed_size, size) = (record.u32(20), record.u32(24));
    if method == STORED && packed_size != size {
        return Err("its two sizes differ".to_owned());
    }
    if u64::from(size) > MAX_FILE.min(left) {
        return Err(format!("{size} bytes are too many"));
    }
    let outside = "its data lies outside the archive";
    let start = u64::from(record.u32(42));
    let local = Record(slice(data, start, LOCAL_SIZE as u64).ok_or(outside)?);
    if local.u32(0) != LOCAL_SIGNATURE {
        return Err("its header is damaged".to_owned());
    }
    let start = start + LOCAL_SIZE as u64 + u64::from(local.u16(26)) + u64::from(local.u16(28));
    slice(data, start, packed_size.into()).ok_or(outside)?;
    let start = start as usize;
    Ok(Entry {
        data: start..start + packed_size as usize,
        method,
        size: size as usize,
        crc32: record.u32(16),
    })
}

fn slice(data: &[u8], start: u64, length: u64) -> Option<&[u8]> {
    let start = usize::try_from(start).ok()?;
    let length = usize::try_from(length).ok()?;
    data.get(start..)?.get(..length)
}
