//! Textures, VTF versions 7.0 to 7.5. Rules: `docs/formats/textures.md`.

use std::fmt;
use std::ops::Range;

use crate::dxt::{self, Kind};
use crate::record::Record;

const HEADER: usize = 64;
/// From version 7.2 on.
const LONG_HEADER: usize = 80;
const MAX_SIDE: u32 = 16384;
const MAX_FRAMES: u32 = 4096;
const MAX_DEPTH: u32 = 2048;
const MAX_RESOURCES: u32 = 32;

/// Limit for the pixels of one texture, both in the file and unpacked.
pub const MAX_SIZE: u64 = 512 << 20;

// Bits of `Vtf::flags`.
pub const CLAMP_S: u32 = 0x4;
pub const CLAMP_T: u32 = 0x8;
/// Only the largest level is used, whatever the file has.
pub const NO_LEVELS: u32 = 0x100;
pub const ONE_BIT_ALPHA: u32 = 0x1000;
pub const CUBE: u32 = 0x4000;
/// The colors are shares of light from three directions, `$ssbump` in a material.
pub const SELF_SHADOWED: u32 = 0x800_0000;
pub const BORDER: u32 = 0x2000_0000;

const IMAGE: [u8; 3] = [0x30, 0, 0];
/// The list of pictures inside of the image.
const PICTURES: [u8; 3] = [0x10, 0, 0];
/// The resource has no data in the file, the offset is its value.
const NO_DATA: u8 = 0x2;

#[derive(Debug, PartialEq)]
pub enum Error {
    Damaged(String),
    /// The file may be fine, but this reader does not know its version or format.
    Unsupported(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Damaged(reason) => write!(formatter, "the texture is damaged: {reason}"),
            Self::Unsupported(reason) => formatter.write_str(reason),
        }
    }
}

fn damaged<T>(reason: impl Into<String>) -> Result<T, Error> {
    Err(Error::Damaged(reason.into()))
}

macro_rules! formats {
    ($($number:literal $name:ident $bits:literal,)*) => {
        /// Names follow the description; letters are channels, digits their bits.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Format { $($name,)* }

        impl Format {
            /// `None` for numbers that no game supports or that differ between games.
            pub fn from_number(number: i32) -> Option<Self> {
                match number {
                    $($number => Some(Self::$name),)*
                    _ => None,
                }
            }

            fn bits_per_pixel(self) -> u64 {
                match self { $(Self::$name => $bits,)* }
            }
        }
    };
}

formats! {
    0 Rgba8888 32,
    1 Abgr8888 32,
    2 Rgb888 24,
    3 Bgr888 24,
    4 Rgb565 16,
    5 I8 8,
    6 Ia88 16,
    8 A8 8,
    9 Rgb888Bluescreen 24,
    10 Bgr888Bluescreen 24,
    11 Argb8888 32,
    12 Bgra8888 32,
    13 Dxt1 4,
    14 Dxt3 8,
    15 Dxt5 8,
    16 Bgrx8888 32,
    17 Bgr565 16,
    18 Bgrx5551 16,
    19 Bgra4444 16,
    20 Dxt1OneBitAlpha 4,
    21 Bgra5551 16,
    22 Uv88 16,
    23 Uvwq8888 32,
    24 Rgba16161616F 64,
    25 Rgba16161616 64,
    26 Uvlx8888 32,
}

impl Format {
    /// Bytes of one image, `None` if the number does not fit.
    pub fn size(self, width: u32, height: u32) -> Option<u64> {
        let (mut width, mut height) = (u64::from(width), u64::from(height));
        if self.dxt().is_some() {
            // Whole blocks of 4 x 4 pixels.
            (width, height) = (width.div_ceil(4) * 4, height.div_ceil(4) * 4);
        }
        let bits = width
            .checked_mul(height)?
            .checked_mul(self.bits_per_pixel())?;
        Some(bits / 8)
    }

    fn dxt(self) -> Option<Kind> {
        let dxt1 = |is_black_transparent| Kind::Dxt1 {
            is_black_transparent,
        };
        match self {
            Self::Dxt1 => Some(dxt1(false)),
            Self::Dxt1OneBitAlpha => Some(dxt1(true)),
            Self::Dxt3 => Some(Kind::Dxt3),
            Self::Dxt5 => Some(Kind::Dxt5),
            _ => None,
        }
    }

    /// For red, green, blue and alpha the byte of the pixel that holds it; `None` stands for 255.
    ///
    /// Bytes follow the letters of the name. That is settled for the formats of Half-Life 2, which
    /// are `Bgr888`, `Bgra8888` and `Bgrx8888`, and a HYPOTHESIS for the others. The color of `A8`
    /// is unknown, white is a guess. Formats that the description does not clear for use are
    /// missing here.
    fn channels(self) -> Option<[Option<usize>; 4]> {
        let [first, second, third, last] = [0, 1, 2, 3].map(Some);
        Some(match self {
            Self::Rgba8888 => [first, second, third, last],
            Self::Bgra8888 => [third, second, first, last],
            Self::Bgrx8888 | Self::Bgr888 | Self::Bgr888Bluescreen => [third, second, first, None],
            Self::Rgb888 | Self::Rgb888Bluescreen => [first, second, third, None],
            Self::I8 => [first, first, first, None],
            Self::Ia88 => [first, first, first, second],
            Self::A8 => [None, None, None, first],
            _ => return None,
        })
    }

    /// Whether [`Image::to_rgba`] knows this format.
    pub fn is_readable(self) -> bool {
        self.dxt().is_some() || self.channels().is_some()
    }
}

/// One image inside a texture, in the format of the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Image<'a> {
    pub width: u32,
    pub height: u32,
    pub format: Format,
    pub data: &'a [u8],
}

impl Image<'_> {
    /// Four bytes per pixel: red, green, blue, alpha. Rows go from the top as in the file.
    /// Colors stay in the space they are stored in.
    pub fn to_rgba(&self) -> Result<Vec<u8>, String> {
        let format = self.format;
        if format.size(self.width, self.height) != Some(self.data.len() as u64) {
            return Err("the image has a wrong size".to_owned());
        }
        let size = Format::Rgba8888.size(self.width, self.height);
        if size.is_none_or(|size| size > MAX_SIZE) {
            return Err("the unpacked image is too large".to_owned());
        }
        if let Some(kind) = format.dxt() {
            let (width, height) = (self.width as usize, self.height as usize);
            return Ok(dxt::unpack(kind, width, height, self.data));
        }
        let channels = format
            .channels()
            .ok_or_else(|| format!("the order of channels in {format:?} is not confirmed"))?;
        let pixels = self.data.chunks_exact(format.bits_per_pixel() as usize / 8);
        let unpack = |pixel: &[u8]| channels.map(|at| at.map_or(255, |at| pixel[at]));
        Ok(pixels.flat_map(unpack).collect())
    }
}

/// Pictures inside of one image that follow each other: `docs/formats/particles.md`, section 3.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sequence {
    /// By this one materials ask for it.
    pub number: u32,
    /// It stays at the last picture. Otherwise it begins again.
    pub stops: bool,
    /// Left, top, right and bottom of each, from 0 to 1. Never none.
    pub pictures: Vec<[f32; 4]>,
}

/// An entry of the table that versions from 7.3 on have, as it is in the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resource {
    pub tag: [u8; 3],
    pub flags: u8,
    pub offset: u32,
}

#[derive(Debug)]
pub struct Vtf {
    /// 0 for version 7.0 and so on.
    pub minor_version: u32,
    /// Size of level 0.
    pub width: u32,
    pub height: u32,
    /// 1 for flat textures.
    pub depth: u32,
    pub frames: u32,
    /// 6 for cubes in the order right, left, back, front, up, down; otherwise 1.
    pub faces: u32,
    /// Levels that are whole in the file. Level 0 is the largest; the range starts later only if
    /// the file is cut off.
    pub levels: Range<u32>,
    pub format: Format,
    pub flags: u32,
    /// Average color, can be anything in damaged files.
    pub reflectivity: [f32; 3],
    pub resources: Vec<Resource>,
    pub warnings: Vec<String>,

    /// Cubes can have a seventh face, which nothing uses.
    stored_faces: u32,
    data: Vec<u8>,
    image: usize,
}

impl Vtf {
    pub fn read(data: Vec<u8>) -> Result<Self, Error> {
        let mut warnings = Vec::new();
        if data.len() < HEADER {
            return damaged("truncated: the header is cut off");
        }
        let header = Record(&data);
        if header.bytes(0) != *b"VTF\0" {
            return damaged("wrong signature");
        }
        let minor_version = match (header.u32(4), header.u32(8)) {
            (7, minor @ 0..=5) => minor,
            (major, minor) => {
                return Err(Error::Unsupported(format!(
                    "texture version {major}.{minor} is not supported, supported versions: 7.0 to 7.5"
                )));
            }
        };
        let is_long = minor_version >= 2;
        let least_header = if is_long { LONG_HEADER } else { HEADER };
        if data.len() < least_header {
            return damaged("truncated: the header is cut off");
        }

        let [width, height] = [16, 18].map(|at| u32::from(header.u16(at)));
        for side in [width, height] {
            if !(1..=MAX_SIDE).contains(&side) {
                return damaged(format!("impossible size {width} x {height}"));
            }
            if !side.is_power_of_two() {
                warnings.push(format!("unusual size {width} x {height}"));
            }
        }
        let mut at_least_one = |name: &str, value: u32, max: u32| match value {
            0 => {
                warnings.push(format!("the number of {name} is 0, 1 is used"));
                Ok(1)
            }
            value if value <= max => Ok(value),
            value => damaged(format!("{value} {name} are too many")),
        };
        let frames = at_least_one("frames", header.u16(24).into(), MAX_FRAMES)?;
        let depth = if is_long { header.u16(63).into() } else { 1 };
        let depth = at_least_one("slices", depth, MAX_DEPTH)?;
        let most_levels = width.max(height).max(depth).ilog2() + 1;
        let level_count = at_least_one("levels", header.u8(56).into(), most_levels)?;
        let flags = header.u32(20);
        let is_cube = flags & CUBE != 0;
        if is_cube && (width != height || depth != 1) {
            return damaged(format!("a cube of {width} x {height} x {depth}"));
        }
        let format = known_format(header.i32(52))?;
        if matches!(format, Format::Rgb888Bluescreen | Format::Bgr888Bluescreen) {
            warnings.push(format!("format {format:?} is read as an ordinary one"));
        }

        let header_size = header.u32(12) as usize;
        if header_size < least_header || header_size > data.len() {
            return damaged(format!("impossible size of the header: {header_size}"));
        }
        let (image, resources) = if minor_version >= 3 {
            let resources = read_resources(header, header_size)?;
            (
                find_image(&resources, header_size, &mut warnings)?,
                resources,
            )
        } else {
            let start = header_size as u64 + thumbnail_size(header, &mut warnings)?;
            (start, Vec::new())
        };

        let end = data.len() as u64;
        let mut texture = Self {
            minor_version,
            width,
            height,
            depth,
            frames,
            faces: if is_cube { 6 } else { 1 },
            levels: 0..level_count,
            format,
            flags,
            reflectivity: header.vec3(32),
            resources,
            warnings,
            stored_faces: 1,
            data,
            image: usize::try_from(image).unwrap_or(usize::MAX),
        };
        // The image ends where the next resource starts, or with the file.
        let next = |resource: &Resource| {
            let offset = u64::from(resource.offset);
            (resource.flags & NO_DATA == 0 && offset > image).then_some(offset)
        };
        let next = texture.resources.iter().filter_map(next).min();
        let available = next.unwrap_or(end).min(end).saturating_sub(image);
        if is_cube {
            texture.stored_faces = texture.count_stored_faces(available)?;
        }
        texture.find_whole_levels(available, end.saturating_sub(image))?;
        Ok(texture)
    }

    /// Empty if the image is one picture. An error costs only this list.
    pub fn sequences(&self) -> Result<Vec<Sequence>, String> {
        let own = self.resources.iter().find(|own| own.tag == PICTURES);
        let Some(own) = own.filter(|own| own.flags & NO_DATA == 0) else {
            return Ok(Vec::new());
        };
        let fail = || "its list of pictures is cut off".to_owned();
        let mut left = self.data.get(own.offset as usize..).ok_or_else(fail)?;
        let mut take = |count: usize| {
            let (now, later) = left.split_at_checked(count)?;
            left = later;
            Some(Record(now))
        };
        let head = take(12).ok_or_else(fail)?;
        // How often the place of each picture is told. All of them are alike.
        let places = match head.u32(4) {
            0 => 1,
            1 => 4,
            kind => {
                return Err(format!(
                    "its list of pictures is of the unknown kind {kind}"
                ));
            }
        };
        let mut sequences = Vec::new();
        for _ in 0..head.u32(8) {
            let head = take(16).ok_or_else(fail)?;
            let mut pictures = Vec::new();
            for _ in 0..head.u32(8) {
                let place = take(4 + 16 * places).ok_or_else(fail)?;
                let place = [4, 8, 12, 16].map(|at| place.f32(at));
                if !place.iter().all(|side| (0.0..=1.0).contains(side)) {
                    return Err(format!("a picture in it lies at {place:?}"));
                }
                pictures.push(place);
            }
            if !pictures.is_empty() {
                sequences.push(Sequence {
                    number: head.u32(0),
                    stops: head.u32(4) & 1 != 0,
                    pictures,
                });
            }
        }
        Ok(sequences)
    }

    /// `None` if there is no such image, or if the file is cut off before its end.
    pub fn image(&self, level: u32, frame: u32, face: u32, slice: u32) -> Option<Image<'_>> {
        if !self.levels.contains(&level) || frame >= self.frames || face >= self.faces {
            return None;
        }
        let [width, height, depth] = self.level_size(level);
        if slice >= depth {
            return None;
        }
        let format = match self.format {
            // The flag alone decides whether black in such blocks is a hole.
            Format::Dxt1 if self.flags & ONE_BIT_ALPHA != 0 => Format::Dxt1OneBitAlpha,
            format => format,
        };
        let size = usize::try_from(format.size(width, height)?).ok()?;
        // Fits: the size of all levels together was checked, and this lies inside.
        let smaller: u64 = (level + 1..self.levels.end)
            .map(|level| self.stored_size(level, self.stored_faces))
            .sum::<Option<u64>>()?;
        let before = (frame * self.stored_faces + face) as usize * depth as usize + slice as usize;
        let start = self.image + usize::try_from(smaller).ok()? + before * size;
        Some(Image {
            width,
            height,
            format,
            data: self.data.get(start..)?.get(..size)?,
        })
    }

    /// The levels to draw a slice with. A deep texture can have more, in which only the depth shrinks.
    pub fn used_levels(&self) -> Range<u32> {
        let Range { start, end } = self.levels;
        if self.flags & NO_LEVELS != 0 {
            return start..start + 1;
        }
        let [width, height, _] = self.level_size(start);
        start..end.min(start + width.max(height).ilog2() + 1)
    }

    fn level_size(&self, level: u32) -> [u32; 3] {
        [self.width, self.height, self.depth].map(|side| (side >> level).max(1))
    }

    /// Bytes of one level with all frames, faces and slices.
    fn stored_size(&self, level: u32, faces: u32) -> Option<u64> {
        let [width, height, depth] = self.level_size(level);
        [self.frames, faces, depth]
            .into_iter()
            .try_fold(self.format.size(width, height)?, |size, count| {
                size.checked_mul(count.into())
            })
    }

    fn total_size(&self, faces: u32) -> Result<u64, Error> {
        self.levels
            .clone()
            .try_fold(0_u64, |sum, level| {
                sum.checked_add(self.stored_size(level, faces)?)
            })
            .filter(|&size| size <= MAX_SIZE)
            .ok_or_else(|| Error::Damaged("the image is too large".to_owned()))
    }

    /// Nothing in the file tells whether a cube has the seventh face, only its size does.
    fn count_stored_faces(&mut self, available: u64) -> Result<u32, Error> {
        let sizes = [(6, self.total_size(6)?), (7, self.total_size(7)?)];
        if let Some((faces, _)) = sizes.iter().find(|(_, size)| *size == available) {
            return Ok(*faces);
        }
        let faces = match self.minor_version {
            1..=4 if available > sizes[1].1 || available < sizes[0].1 => 7,
            _ => 6,
        };
        self.warnings.push(format!(
            "the size fits neither 6 nor 7 faces of a cube, {faces} are assumed"
        ));
        Ok(faces)
    }

    /// Small levels come first, so a file that is cut off can still be of use.
    fn find_whole_levels(&mut self, available: u64, until_end: u64) -> Result<(), Error> {
        let total = self.total_size(self.stored_faces)?;
        if total > until_end {
            let mut size = 0;
            let mut first = self.levels.end;
            for level in self.levels.clone().rev() {
                size += self.stored_size(level, self.stored_faces).unwrap_or(total);
                if size > until_end {
                    break;
                }
                first = level;
            }
            if first == self.levels.end {
                return damaged("truncated: no level is whole");
            }
            self.levels.start = first;
            self.warnings
                .push(format!("truncated: the {first} largest levels are missing"));
        } else if total > available {
            self.warnings
                .push("another resource starts inside the image".to_owned());
        } else if total < available {
            let extra = available - total;
            self.warnings
                .push(format!("{extra} unknown bytes after the image"));
        }
        Ok(())
    }
}

fn known_format(number: i32) -> Result<Format, Error> {
    Format::from_number(number)
        .ok_or_else(|| Error::Unsupported(format!("image format {number} is not supported")))
}

/// Before version 7.3 the image comes after the thumbnail, so its size matters.
fn thumbnail_size(header: Record, warnings: &mut Vec<String>) -> Result<u64, Error> {
    let number = header.i32(57);
    let [width, height] = [61, 62].map(|at| u32::from(header.u8(at)));
    if number == -1 || width == 0 || height == 0 {
        return Ok(0);
    }
    let format = known_format(number)?;
    if format != Format::Dxt1 {
        warnings.push(format!("unusual format of the thumbnail: {format:?}"));
    }
    let size = format.size(width, height);
    size.ok_or_else(|| Error::Damaged("the thumbnail is too large".to_owned()))
}

fn read_resources(header: Record, header_size: usize) -> Result<Vec<Resource>, Error> {
    let count = header.u32(68);
    if count > MAX_RESOURCES {
        return damaged(format!("{count} resources are too many"));
    }
    let end = LONG_HEADER + count as usize * 8;
    if end > header_size {
        return damaged("the list of resources is cut off");
    }
    // The header was checked to lie inside the file.
    let (records, _) = header.0[LONG_HEADER..end].as_chunks::<8>();
    let read = |record: &[u8; 8]| Resource {
        tag: Record(record).bytes(0),
        flags: record[3],
        offset: Record(record).u32(4),
    };
    Ok(records.iter().map(read).collect())
}

fn find_image(
    resources: &[Resource],
    header_size: usize,
    warnings: &mut Vec<String>,
) -> Result<u64, Error> {
    let mut images = resources.iter().filter(|resource| resource.tag == IMAGE);
    let Some(image) = images.next() else {
        return damaged("there is no image");
    };
    if images.next().is_some() {
        warnings.push("there are several images, the first is used".to_owned());
    }
    if image.flags & NO_DATA != 0 {
        return damaged("the image has no data");
    }
    if (image.offset as usize) < header_size {
        return damaged("the image starts inside the header");
    }
    Ok(image.offset.into())
}
