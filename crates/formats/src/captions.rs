//! The texts of what people say: `resource/closecaption_<language>.dat`. Layout:
//! `docs/behaviour/acting.md`, 6.2.

use crate::crc32;
use crate::record::Record;

const HEADER: usize = 24;
const ENTRY: usize = 12;
const BLOCK: usize = 8192;

/// The captions of one language.
pub struct Captions {
    data: Vec<u8>,
    entries: usize,
    /// Where the blocks with the texts start.
    texts: usize,
}

impl Captions {
    pub fn read(data: Vec<u8>) -> Result<Self, String> {
        let header = data.get(..HEADER).map(Record).ok_or("it is cut off")?;
        if header.bytes(0) != *b"VCCD" {
            return Err("it holds no captions, the signature is wrong".to_owned());
        }
        let version = header.u32(4);
        if version != 1 {
            return Err(format!("unsupported version {version}"));
        }
        let [blocks, block, entries, texts] = [8, 12, 16, 20].map(|at| header.u32(at) as usize);
        if block != BLOCK {
            return Err(format!("its blocks have {block} bytes"));
        }
        let end = |start: usize, count: usize, size: usize| {
            count
                .checked_mul(size)
                .and_then(|all| all.checked_add(start))
        };
        let fits = |end: Option<usize>| end.is_some_and(|end| end <= data.len());
        if !fits(end(HEADER, entries, ENTRY)) || !fits(end(texts, blocks, BLOCK)) {
            return Err("its tables are cut off".to_owned());
        }
        Ok(Self {
            data,
            entries,
            texts,
        })
    }

    pub fn len(&self) -> usize {
        self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries == 0
    }

    /// The text for a sound, without everything that is only about its look. `None` if there is none,
    /// or if it lies outside of its block.
    pub fn get(&self, name: &str) -> Option<String> {
        Some(plain(&self.raw(name)?)).filter(|text| !text.is_empty())
    }

    /// For how many seconds the text for a sound is not shown again. Most have no such mark.
    pub fn pause(&self, name: &str) -> Option<f64> {
        let raw = self.raw(name)?;
        let (_, after) = raw.split_once("<norepeat:")?;
        let seconds = after.split_once('>')?.0.trim().parse::<f64>().ok()?;
        (0.0..=3600.0).contains(&seconds).then_some(seconds)
    }

    fn raw(&self, name: &str) -> Option<String> {
        let name = crc32(name.to_ascii_lowercase().as_bytes());
        let (entries, _) = self.data[HEADER..].as_chunks::<ENTRY>();
        let mut entries = entries[..self.entries].iter().map(|entry| Record(entry));
        let entry = entries.find(|entry| entry.u32(0) == name)?;
        let [start, length] = [8, 10].map(|at| usize::from(entry.u16(at)));
        let block = usize::try_from(entry.i32(4)).ok()?;
        if start + length > BLOCK {
            return None;
        }
        let place = self.texts.checked_add(block.checked_mul(BLOCK)?)?;
        let text = self.data.get(place + start..)?.get(..length)?;
        let (units, _) = text.as_chunks::<2>();
        let units = units.iter().map(|unit| u16::from_le_bytes(*unit));
        let units = units.take_while(|unit| *unit != 0);
        let letters = char::decode_utf16(units);
        Some(
            letters
                .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect(),
        )
    }
}

/// Without marks like `<clr:255,255,255>`. Of them only that for a new line is followed.
fn plain(text: &str) -> String {
    let mut plain = String::new();
    let mut left = text;
    while let Some((before, after)) = left.split_once('<') {
        plain += before;
        let Some((mark, rest)) = after.split_once('>') else {
            // It never ends.
            left = "";
            break;
        };
        if mark.eq_ignore_ascii_case("cr") {
            plain.push('\n');
        }
        left = rest;
    }
    plain += left;
    plain.trim().to_owned()
}
