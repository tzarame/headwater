//! Writes texture files. Layout: `docs/formats/textures.md`, sections 1 to 5.

/// How the pixels of a texture are stored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Encoding {
    Bgr888,
    Bgra8888,
    Dxt1,
    Dxt3,
    Dxt5,
}

impl Encoding {
    fn number(self) -> i32 {
        match self {
            Self::Bgr888 => 3,
            Self::Bgra8888 => 12,
            Self::Dxt1 => 13,
            Self::Dxt3 => 14,
            Self::Dxt5 => 15,
        }
    }
}

/// A texture before it is put into a file. Tests may change any part of it.
#[derive(Clone, Debug)]
pub struct TextureFile {
    /// 2 for version 7.2.
    pub minor_version: u32,
    pub width: u16,
    pub height: u16,
    pub flags: u32,
    pub frames: u16,
    pub levels: u8,
    /// Written from version 7.2 on.
    pub depth: u16,
    /// Number of the image format.
    pub format: i32,
    /// Bits of each sequence and the places of its pictures. Written from version 7.3 on.
    pub sequences: Vec<(u32, Vec<[f32; 4]>)>,
    /// All images in the order of the file: small levels first.
    pub image: Vec<u8>,
}

impl TextureFile {
    /// A flat texture of version 7.2 with all levels. `color` gives red, green, blue and alpha for
    /// a point from 0 to 1. DXT blocks get one color, that of their middle; only alpha can change
    /// inside a block, and not in DXT5.
    pub fn paint(side: u16, encoding: Encoding, color: impl Fn(f64, f64) -> [u8; 4]) -> Self {
        let levels = side.ilog2() as u8 + 1;
        let mut image = Vec::new();
        for level in (0..levels).rev() {
            let side = usize::from(side >> level);
            let at = |x: usize, y: usize| {
                let place = |n: usize| (n as f64 + 0.5) / side as f64;
                color(place(x), place(y))
            };
            if matches!(encoding, Encoding::Bgr888 | Encoding::Bgra8888) {
                for n in 0..side * side {
                    let [r, g, b, a] = at(n % side, n / side);
                    image.extend([b, g, r]);
                    if encoding == Encoding::Bgra8888 {
                        image.push(a);
                    }
                }
                continue;
            }
            let blocks = side.div_ceil(4);
            for n in 0..blocks * blocks {
                let pixels =
                    std::array::from_fn(|k| at(n % blocks * 4 + k % 4, n / blocks * 4 + k / 4));
                image.extend(block(encoding, pixels));
            }
        }
        Self {
            minor_version: 2,
            width: side,
            height: side,
            flags: 0,
            frames: 1,
            levels,
            depth: 1,
            format: encoding.number(),
            sequences: Vec::new(),
            image,
        }
    }

    /// Size of the first level that fits into 16 x 16.
    fn thumbnail(&self) -> [u8; 2] {
        let mut sides = [self.width, self.height];
        while sides.iter().any(|side| *side > 16) {
            sides = sides.map(|side| (side / 2).max(1));
        }
        sides.map(|side| side as u8)
    }

    pub fn encode(&self) -> Vec<u8> {
        const HAS_NO_DATA: u8 = 2;
        let header_size: u32 = match self.minor_version {
            0 | 1 => 64,
            2 => 80,
            _ => 80 + 8 * (3 + u32::from(!self.sequences.is_empty())),
        };
        let thumbnail = self.thumbnail();
        // Black DXT1 blocks: nothing reads them, but their place has to be skipped.
        let blocks: usize = thumbnail
            .map(|side| usize::from(side).div_ceil(4))
            .iter()
            .product();
        let mut file = b"VTF\0".to_vec();
        for number in [7, self.minor_version, header_size] {
            file.extend(number.to_le_bytes());
        }
        file.extend(self.width.to_le_bytes());
        file.extend(self.height.to_le_bytes());
        file.extend(self.flags.to_le_bytes());
        file.extend(self.frames.to_le_bytes());
        file.extend([0; 2 + 4]);
        for value in [0.25_f32, 0.5, 0.75] {
            file.extend(value.to_le_bytes());
        }
        file.extend([0; 4]);
        file.extend(1_f32.to_le_bytes());
        file.extend(self.format.to_le_bytes());
        file.push(self.levels);
        file.extend(13_i32.to_le_bytes());
        file.extend(thumbnail);
        if self.minor_version >= 2 {
            file.extend(self.depth.to_le_bytes());
        }
        if self.minor_version >= 3 {
            file.extend([0; 3]);
            file.extend((3 + u32::from(!self.sequences.is_empty())).to_le_bytes());
            file.resize(80, 0);
            // The image is named before the thumbnail although it lies behind it.
            let image = header_size + 8 * blocks as u32;
            for (tag, flags, value) in [
                ([0x30, 0, 0], 0, image),
                ([1, 0, 0], 0, header_size),
                (*b"CRC", HAS_NO_DATA, 0x1234_5678),
            ] {
                file.extend(tag);
                file.push(flags);
                file.extend(value.to_le_bytes());
            }
            if !self.sequences.is_empty() {
                // Behind the image, which is all that follows the thumbnail.
                file.extend([0x10, 0, 0, 0]);
                file.extend((image + self.image.len() as u32).to_le_bytes());
            }
        }
        file.resize(header_size as usize, 0);
        file.resize(file.len() + 8 * blocks, 0);
        file.extend(&self.image);
        if self.minor_version >= 3 && !self.sequences.is_empty() {
            file.extend(self.list_of_pictures());
        }
        file
    }

    /// `docs/formats/particles.md`, section 3.
    fn list_of_pictures(&self) -> Vec<u8> {
        let mut list = Vec::new();
        for number in [1, self.sequences.len() as u32] {
            list.extend(number.to_le_bytes());
        }
        for (number, (bits, pictures)) in (0_u32..).zip(&self.sequences) {
            for value in [number, *bits, pictures.len() as u32] {
                list.extend(value.to_le_bytes());
            }
            list.extend((pictures.len() as f32).to_le_bytes());
            for place in pictures {
                list.extend(1_f32.to_le_bytes());
                for value in [place; 4].into_iter().flatten() {
                    list.extend(value.to_le_bytes());
                }
            }
        }
        [&(list.len() as u32).to_le_bytes()[..], &list].concat()
    }
}

fn block(encoding: Encoding, pixels: [[u8; 4]; 16]) -> Vec<u8> {
    let alphas = pixels.map(|pixel| pixel[3]);
    let mut block = Vec::new();
    match encoding {
        Encoding::Dxt3 => {
            for pair in alphas.chunks(2) {
                block.push((pair[0] >> 4) | (pair[1] >> 4 << 4));
            }
        }
        Encoding::Dxt5 => {
            // All codes are 0: the first alpha.
            block.extend([alphas[0], alphas[0]]);
            block.extend([0; 6]);
        }
        _ => {}
    }
    let [r, g, b, _] = pixels[10].map(u16::from);
    let color = (r >> 3 << 11) | (g >> 2 << 5) | (b >> 3);
    // Two equal colors: in DXT1 code 3 then means black or a hole, code 0 is the color.
    block.extend(color.to_le_bytes());
    block.extend(color.to_le_bytes());
    let mut codes = 0_u32;
    if encoding == Encoding::Dxt1 {
        for (k, alpha) in alphas.into_iter().enumerate() {
            if alpha < 128 {
                codes |= 3 << (2 * k);
            }
        }
    }
    block.extend(codes.to_le_bytes());
    block
}
