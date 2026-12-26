use headwater_formats::vtf::{self, Format, Image, Vtf};

use super::look::Request;

/// A flat texture for colors: one frame with its levels, or all that follow each other, in the format
/// of the file.
/// Colors are in sRGB and alpha is linear, unless `is_compressed_hdr` is set.
#[derive(Debug)]
pub struct Texture {
    /// File name, for messages.
    pub name: String,
    /// `Dxt1OneBitAlpha` if black in DXT1 blocks can be a hole, `Dxt1` if it is just black.
    pub format: Format,
    /// `headwater_formats::vtf` names the known bits.
    pub flags: u32,
    /// The color is `RGB * A * 16 / 262144` with bytes from 0 to 255, and linear.
    pub is_compressed_hdr: bool,
    /// Pictures inside of this one that follow each other, for particles.
    pub sequences: Vec<vtf::Sequence>,
    /// Of each frame.
    levels: Vec<Vec<Level>>,
}

#[derive(Debug)]
struct Level {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

fn levels(images: Vec<Image>) -> Vec<Level> {
    images.into_iter().map(Level::from).collect()
}

impl Texture {
    /// Copies the needed part, so that other frames do not stay in memory.
    /// Also returns warnings.
    pub(super) fn new(
        name: String,
        vtf: &Vtf,
        request: &Request,
    ) -> Result<(Self, Vec<String>), String> {
        if !vtf.format.is_readable() {
            return Err(format!("textures in {:?} cannot be shown yet", vtf.format));
        }
        if request.is_compressed_hdr && !matches!(vtf.format, Format::Bgra8888 | Format::Rgba8888) {
            return Err(format!("compressed HDR in {:?} is unknown", vtf.format));
        }
        let mut warnings = Vec::new();
        let mut frame = request.frame;
        if frame >= vtf.frames {
            let count = vtf.frames;
            warnings.push(format!("there is no frame {frame} of {count}, 0 is used"));
            frame = 0;
        }
        if vtf.depth > 1 {
            warnings.push("only the first slice of a volume texture is shown".to_owned());
        }
        if vtf.faces > 1 {
            warnings.push("only the first face of a cube is shown on a surface".to_owned());
        }
        if vtf.flags & vtf::BORDER != 0 {
            warnings.push("a colored border is not supported, the edge is continued".to_owned());
        }

        let frames = if request.has_all_frames {
            0..vtf.frames
        } else {
            frame..frame + 1
        };
        let images = frames.map(|frame| {
            let levels = vtf.used_levels();
            let images = levels.map(|level| vtf.image(level, frame, 0, 0));
            images.collect::<Option<Vec<_>>>()
        });
        let images: Option<Vec<_>> = images.collect();
        let images = images.ok_or("the texture has no such image")?;
        let sequences = vtf.sequences().unwrap_or_else(|reason| {
            warnings.push(reason);
            Vec::new()
        });
        let texture = Self {
            name,
            sequences,
            format: images[0][0].format,
            flags: vtf.flags,
            is_compressed_hdr: request.is_compressed_hdr,
            levels: images.into_iter().map(levels).collect(),
        };
        Ok((texture, warnings))
    }

    /// The six sides of a cube.
    pub(super) fn sides(name: &str, vtf: &Vtf) -> Result<[Self; 6], String> {
        if vtf.faces != 6 {
            return Err("it is no cube, so nothing can be reflected in it".to_owned());
        }
        if !vtf.format.is_readable() {
            return Err(format!("textures in {:?} cannot be shown yet", vtf.format));
        }
        let side = |face: u32| {
            let images = vtf.used_levels().map(|level| vtf.image(level, 0, face, 0));
            let images: Option<Vec<_>> = images.collect();
            let images = images.filter(|images| !images.is_empty())?;
            Some(Self {
                name: name.to_owned(),
                sequences: Vec::new(),
                format: images[0].format,
                flags: vtf.flags,
                is_compressed_hdr: false,
                levels: vec![levels(images)],
            })
        };
        let sides: Option<Vec<_>> = (0..6).map(side).collect();
        let sides = sides.and_then(|sides| sides.try_into().ok());
        sides.ok_or_else(|| "a side of the cube is missing".to_owned())
    }

    pub(super) fn checkerboard() -> Self {
        const SIDE: u32 = 64;
        const CELL: u32 = 8;
        let pixels = (0..SIDE * SIDE).flat_map(|n| {
            let is_black = (n % SIDE / CELL + n / SIDE / CELL) % 2 == 1;
            if is_black {
                [0, 0, 0, 255]
            } else {
                [255, 0, 255, 255]
            }
        });
        Self {
            name: "(missing)".to_owned(),
            sequences: Vec::new(),
            format: Format::Rgba8888,
            flags: vtf::NO_LEVELS,
            is_compressed_hdr: false,
            levels: vec![vec![Level {
                width: SIDE,
                height: SIDE,
                data: pixels.collect(),
            }]],
        }
    }

    /// At least 1. Fewer than the size allows is normal.
    pub fn level_count(&self) -> usize {
        self.levels[0].len()
    }

    /// More than 1 only if all frames were asked for.
    pub fn frame_count(&self) -> usize {
        self.levels.len()
    }

    /// Level 0 is the largest.
    pub fn level(&self, number: usize) -> Image<'_> {
        self.level_of(0, number)
    }

    pub fn level_of(&self, frame: usize, number: usize) -> Image<'_> {
        let level = &self.levels[frame][number];
        Image {
            width: level.width,
            height: level.height,
            format: self.format,
            data: &level.data,
        }
    }

    /// Whether the texture repeats along u and v. Textures of the sky never do, whatever this says.
    pub fn repeats(&self) -> [bool; 2] {
        [vtf::CLAMP_S, vtf::CLAMP_T].map(|flag| self.flags & (flag | vtf::BORDER) == 0)
    }

    /// Bytes in the format of the file.
    pub fn size(&self) -> u64 {
        self.levels
            .iter()
            .flatten()
            .map(|level| level.data.len() as u64)
            .sum()
    }

    /// Bytes after unpacking, for devices that cannot use the format of the file.
    pub fn unpacked_size(&self) -> u64 {
        let size = |level: &Level| u64::from(level.width) * u64::from(level.height) * 4;
        self.levels.iter().flatten().map(size).sum()
    }
}

impl From<Image<'_>> for Level {
    fn from(image: Image) -> Self {
        Self {
            width: image.width,
            height: image.height,
            data: image.data.to_owned(),
        }
    }
}
