//! Header, table of lumps and their unpacking. `docs/formats/bsp-v20.md`, sections 1 and 2.

use std::borrow::Cow;
use std::fmt;
use std::ops::Range;

use crate::lzma;
use crate::record::Record;
use crate::warnings::Warnings;

const VERSIONS: [i32; 2] = [19, 20];
const HEADER_SIZE: usize = 1036;
const LUMPS: usize = 64;

/// One lump after unpacking.
const MAX_LUMP: u64 = 256 << 20;
/// Everything unpacked from one map. Protects memory from a small file that promises a lot.
const MAX_UNPACKED: u64 = 1 << 30;

const PACKED_HEADER: usize = 17;

/// A kind of data in the map and the size of its element. Size 1 means that the reader of the lump
/// checks the length itself, because a wrong one is no reason to refuse the map.
#[derive(Clone, Copy, PartialEq)]
pub struct Lump {
    number: usize,
    name: &'static str,
    size: usize,
}

impl fmt::Display for Lump {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{} (lump {})", self.name, self.number)
    }
}

macro_rules! lumps {
    ($($name:ident = $number:literal, $size:literal;)*) => {
        $(pub const $name: Lump = Lump { number: $number, name: stringify!($name), size: $size };)*
        const KNOWN: &[Lump] = &[$($name),*];
    };
}

lumps! {
    ENTITIES = 0, 1;
    PLANES = 1, 20;
    TEXDATA = 2, 32;
    VERTEXES = 3, 12;
    VISIBILITY = 4, 1;
    NODES = 5, 32;
    TEXINFO = 6, 72;
    FACES = 7, 56;
    LIGHTING = 8, 1;
    LEAFS = 10, 1;
    EDGES = 12, 4;
    SURFEDGES = 13, 4;
    MODELS = 14, 48;
    WORLDLIGHTS = 15, 1;
    LEAFFACES = 16, 2;
    LEAFBRUSHES = 17, 2;
    BRUSHES = 18, 12;
    BRUSHSIDES = 19, 8;
    DISPINFO = 26, 176;
    ORIGINALFACES = 27, 1;
    PHYSCOLLIDE = 29, 1;
    DISP_VERTS = 33, 20;
    GAME_LUMP = 35, 1;
    LEAFWATERDATA = 36, 1;
    PRIMITIVES = 37, 10;
    PRIMINDICES = 39, 2;
    PAKFILE = 40, 1;
    CUBEMAPS = 42, 16;
    TEXDATA_STRING_DATA = 43, 1;
    TEXDATA_STRING_TABLE = 44, 4;
    OVERLAYS = 45, 352;
    DISP_TRIS = 48, 2;
    LEAF_AMBIENT_INDEX_HDR = 51, 1;
    LEAF_AMBIENT_INDEX = 52, 1;
    LIGHTING_HDR = 53, 1;
    WORLDLIGHTS_HDR = 54, 1;
    LEAF_AMBIENT_LIGHTING_HDR = 55, 1;
    LEAF_AMBIENT_LIGHTING = 56, 1;
    FACES_HDR = 58, 56;
}

/// What [`Lumps::leaves`] chooses from. The layout of version 19 has light for models in each leaf.
const LEAFS_19: Lump = Lump { size: 56, ..LEAFS };
const LEAFS_20: Lump = Lump { size: 32, ..LEAFS };

const REQUIRED: &[Lump] = &[
    PLANES,
    VERTEXES,
    EDGES,
    SURFEDGES,
    TEXINFO,
    TEXDATA,
    TEXDATA_STRING_DATA,
    TEXDATA_STRING_TABLE,
    NODES,
    LEAFS,
    MODELS,
    ENTITIES,
];

/// These are never packed as a whole, only their parts are.
const NEVER_PACKED: &[Lump] = &[GAME_LUMP, PAKFILE];

#[derive(Clone, Default)]
struct Place {
    range: Range<usize>,
    /// Length after unpacking.
    length: usize,
    packed: bool,
    /// Version of the data inside. Games changed data without changing it, so only the one of
    /// LEAFS is looked at.
    version: i32,
}

pub struct Lumps<'a> {
    file: &'a [u8],
    places: Vec<Place>,
    pub version: i32,
    pub revision: i32,
    /// How many more bytes may be unpacked from this map.
    pub left: u64,
}

impl<'a> Lumps<'a> {
    pub fn read(file: &'a [u8], warnings: &mut Warnings) -> Result<Self, String> {
        if file.is_empty() {
            return Err("the file is empty".to_owned());
        }
        let Some(header) = file.get(..HEADER_SIZE).map(Record) else {
            let length = file.len();
            return Err(format!(
                "the map is damaged: truncated inside the header, the file has {length} bytes"
            ));
        };
        if header.bytes(0) != *b"VBSP" {
            return Err("not a map of a Source game: wrong signature".to_owned());
        }
        let version = header.i32(4);
        if !VERSIONS.contains(&version) {
            let [old, new] = VERSIONS;
            return Err(format!(
                "map version {version} is not supported, supported versions: {old}, {new}"
            ));
        }

        let mut lumps = Self {
            file,
            places: Vec::with_capacity(LUMPS),
            version,
            revision: header.i32(1032),
            left: MAX_UNPACKED,
        };
        for number in 0..LUMPS {
            let place = read_place(file, header, number, warnings)
                .map_err(|reason| format!("the map is damaged: {reason}"))?;
            lumps.places.push(place);
        }
        lumps
            .check(warnings)
            .map_err(|reason| format!("the map is damaged: {reason}"))?;
        Ok(lumps)
    }

    fn check(&self, warnings: &mut Warnings) -> Result<(), String> {
        let mut ranges: Vec<_> = self.places.iter().map(|place| &place.range).collect();
        ranges.retain(|range| !range.is_empty());
        ranges.sort_by_key(|range| range.start);
        for pair in ranges.windows(2) {
            if pair[0].end > pair[1].start {
                warnings.add("lumps overlap", || format!("at byte {}", pair[1].start));
            }
        }
        for lump in KNOWN {
            let length = self.length(*lump);
            if !length.is_multiple_of(lump.size) {
                return Err(format!(
                    "length {length} of {lump} is not a multiple of {}",
                    lump.size
                ));
            }
        }
        if let Some(lump) = REQUIRED.iter().find(|lump| self.length(**lump) == 0) {
            return Err(format!("{lump} is empty"));
        }
        if self.length(FACES) == 0 && self.length(FACES_HDR) == 0 {
            return Err(format!("{FACES} and {FACES_HDR} are both empty"));
        }
        Ok(())
    }

    /// LEAFS with the layout of this map. Both the version of the map and the one of the lump tell
    /// it, and they must agree.
    pub fn leaves(&self) -> Result<Lump, String> {
        let version = self.places[LEAFS.number].version;
        let lump = match (self.version, version) {
            (19, 0) => LEAFS_19,
            (20, 1) => LEAFS_20,
            (map, _) => {
                return Err(format!(
                    "{LEAFS} has version {version}, which does not go with map version {map}"
                ));
            }
        };
        let length = self.length(lump);
        if !length.is_multiple_of(lump.size) {
            let size = lump.size;
            return Err(format!(
                "length {length} of {lump} is not a multiple of {size}"
            ));
        }
        Ok(lump)
    }

    /// Length in bytes after unpacking.
    pub fn length(&self, lump: Lump) -> usize {
        self.places[lump.number].length
    }

    pub fn count(&self, lump: Lump) -> usize {
        self.length(lump) / lump.size
    }

    pub fn range(&self, lump: Lump) -> Range<usize> {
        self.places[lump.number].range.clone()
    }

    pub fn get(&mut self, lump: Lump) -> Result<Cow<'a, [u8]>, String> {
        let place = &self.places[lump.number];
        let data = &self.file[place.range.clone()];
        if !place.packed {
            return Ok(Cow::Borrowed(data));
        }
        let (data, _) =
            unpack(data, &mut self.left).map_err(|reason| format!("{lump}: {reason}"))?;
        Ok(Cow::Owned(data))
    }

    /// Reads an array. `read` gets each element with its number.
    pub fn array<T>(
        &mut self,
        lump: Lump,
        mut read: impl FnMut(usize, Record) -> Result<T, String>,
    ) -> Result<Vec<T>, String> {
        let data = self.get(lump)?;
        data.chunks_exact(lump.size)
            .enumerate()
            .map(|(number, element)| {
                read(number, Record(element))
                    .map_err(|reason| format!("element {number} of {lump}: {reason}"))
            })
            .collect()
    }
}

fn read_place(
    file: &[u8],
    header: Record,
    number: usize,
    warnings: &mut Warnings,
) -> Result<Place, String> {
    let known = KNOWN.iter().find(|lump| lump.number == number);
    let name = || known.map_or(format!("lump {number}"), Lump::to_string);
    let entry = 8 + number * 16;
    let (offset, length) = (header.i32(entry), header.i32(entry + 4));
    let (Ok(start), Ok(length)) = (usize::try_from(offset), usize::try_from(length)) else {
        return Err(format!("{} has a negative place", name()));
    };
    let end = start as u64 + length as u64;
    if end > file.len() as u64 {
        return Err(format!(
            "truncated: {} ends at {end}, the file at {}",
            name(),
            file.len()
        ));
    }
    if length == 0 {
        return Ok(Place::default());
    }
    if start < HEADER_SIZE {
        return Err(format!("{} lies inside the header", name()));
    }
    if start % 4 != 0 {
        warnings.add("lumps with a misaligned start", name);
    }

    let range = start..start + length;
    let data = &file[range.clone()];
    let version = header.i32(entry + 8);
    let four_cc = header.u32(entry + 12);
    let packed = four_cc != 0 && data.starts_with(b"LZMA");
    let never_packed = known.is_none_or(|lump| NEVER_PACKED.contains(lump));
    if (four_cc != 0) != data.starts_with(b"LZMA") {
        if !never_packed && known != Some(&ENTITIES) {
            return Err(format!("{} is only partly marked as packed", name()));
        }
        warnings.add("lumps partly marked as packed, read as they are", name);
    }
    if packed && !never_packed {
        let size = packed_size(data).map_err(|reason| format!("{}: {reason}", name()))?;
        if size != four_cc {
            return Err(format!("{} has two different unpacked sizes", name()));
        }
        return Ok(Place {
            range,
            length: size as usize,
            packed,
            version,
        });
    }
    Ok(Place {
        range,
        length,
        packed: false,
        version,
    })
}

/// Checks the header of packed data and returns the size after unpacking.
fn packed_size(data: &[u8]) -> Result<u32, String> {
    let Some(header) = data.get(..PACKED_HEADER).map(Record) else {
        return Err("the header of packed data is cut off".to_owned());
    };
    if header.bytes(0) != *b"LZMA" {
        return Err("packed data has a wrong signature".to_owned());
    }
    if PACKED_HEADER as u64 + u64::from(header.u32(8)) > data.len() as u64 {
        return Err("packed data is cut off".to_owned());
    }
    Ok(header.u32(4))
}

/// Unpacks data with the 17-byte header. Also returns the size stated in it.
pub fn unpack(data: &[u8], left: &mut u64) -> Result<(Vec<u8>, u32), String> {
    let size = packed_size(data)?;
    if u64::from(size) > MAX_LUMP.min(*left) {
        return Err(format!("{size} bytes after unpacking are too many"));
    }
    *left -= u64::from(size);
    let stream_end = PACKED_HEADER + Record(data).u32(8) as usize;
    let properties = &data[PACKED_HEADER - lzma::PROPERTIES..PACKED_HEADER];
    let unpacked = lzma::unpack(properties, &data[PACKED_HEADER..stream_end], size as usize)?;
    Ok((unpacked, size))
}
