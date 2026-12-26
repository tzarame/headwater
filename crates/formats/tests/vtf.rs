use headwater_formats::vtf::{Error, Format, Image, Vtf};
use headwater_test_game::{Encoding, TextureFile};

// Reference blocks, worked out by hand from the tables in `docs/formats/textures.md`, section 5.
//
// 0xa145 is red 20/31, green 10/63, blue 5/31: 164.5, 40.5, 41.1 of 255.
// 0x265e is red 4/31, green 50/63, blue 30/31: 32.9, 202.4, 246.8 of 255.

const HIGH: [u8; 3] = [165, 40, 41];
const LOW: [u8; 3] = [33, 202, 247];
/// (2 * HIGH + LOW) / 3 before rounding: 44/93, 70/189, 40/93.
const NEAR_HIGH: [u8; 3] = [121, 94, 110];
/// (HIGH + 2 * LOW) / 3 before rounding: 28/93, 110/189, 65/93.
const NEAR_LOW: [u8; 3] = [77, 148, 178];
/// (HIGH + LOW) / 2 before rounding: 24/62, 60/126, 35/62.
const MIDDLE: [u8; 3] = [99, 121, 144];
const BLACK: [u8; 3] = [0; 3];

/// Codes of the pixels: 0 1 2 3 / 3 2 1 0 / 0 0 0 0 / 2 2 2 2.
const CODES: [u8; 4] = [0xe4, 0x1b, 0x00, 0xaa];
const HIGH_FIRST: [u8; 4] = [0x45, 0xa1, 0x5e, 0x26];
const LOW_FIRST: [u8; 4] = [0x5e, 0x26, 0x45, 0xa1];

fn unpack(format: Format, width: u32, height: u32, data: &[u8]) -> Vec<[u8; 4]> {
    let image = Image {
        width,
        height,
        format,
        data,
    };
    image.to_rgba().unwrap().as_chunks().0.to_vec()
}

/// The pixels for `CODES` with these colors for the codes 0 to 3.
fn by_codes(palette: [[u8; 3]; 4]) -> Vec<[u8; 3]> {
    let codes = [0, 1, 2, 3, 3, 2, 1, 0, 0, 0, 0, 0, 2, 2, 2, 2];
    codes.map(|code: usize| palette[code]).to_vec()
}

fn colors(pixels: &[[u8; 4]]) -> Vec<[u8; 3]> {
    pixels.iter().map(|[r, g, b, _]| [*r, *g, *b]).collect()
}

fn alphas(pixels: &[[u8; 4]]) -> Vec<u8> {
    pixels.iter().map(|pixel| pixel[3]).collect()
}

#[test]
fn dxt1_matches_the_reference() {
    let four = [HIGH_FIRST, CODES].concat();
    let three = [LOW_FIRST, CODES].concat();
    for format in [Format::Dxt1, Format::Dxt1OneBitAlpha] {
        let pixels = unpack(format, 4, 4, &four);
        assert_eq!(colors(&pixels), by_codes([HIGH, LOW, NEAR_HIGH, NEAR_LOW]));
        assert_eq!(alphas(&pixels), [255; 16]);

        let pixels = unpack(format, 4, 4, &three);
        assert_eq!(colors(&pixels), by_codes([LOW, HIGH, MIDDLE, BLACK]));
        // Only the pixels with code 3 are holes, and only if the format says so.
        let mut expected = [255; 16];
        if format == Format::Dxt1OneBitAlpha {
            (expected[3], expected[4]) = (0, 0);
        }
        assert_eq!(alphas(&pixels), expected);
    }
    // Equal colors count as "not greater".
    let equal = [0x45, 0xa1, 0x45, 0xa1, 0xff, 0xff, 0xff, 0xff];
    assert_eq!(unpack(Format::Dxt1, 4, 4, &equal), [[0, 0, 0, 255]; 16]);
}

#[test]
fn dxt3_matches_the_reference() {
    // 4 bits per pixel, the low half first; 1/15 is 17 of 255.
    let alpha = [0x50, 0xfa, 0x21, 0x43, 0xff, 0xff, 0x00, 0x00];
    // The low color comes first, and still all four colors are mixed: there is no black.
    let block = [&alpha[..], &LOW_FIRST, &CODES].concat();
    let pixels = unpack(Format::Dxt3, 4, 4, &block);
    assert_eq!(colors(&pixels), by_codes([LOW, HIGH, NEAR_LOW, NEAR_HIGH]));
    #[rustfmt::skip]
    let expected = [
        0, 85, 170, 255,
        17, 34, 51, 68,
        255, 255, 255, 255,
        0, 0, 0, 0,
    ];
    assert_eq!(alphas(&pixels), expected);
}

#[test]
fn dxt5_matches_the_reference() {
    // 3 bits per pixel, the lowest first: codes 0 to 7, then 7 to 0.
    let codes = [0x88, 0xc6, 0xfa, 0x77, 0x39, 0x05];
    for (ends, expected) in [
        // Seven steps of 20 from 200 to 60.
        ([200, 60], [200, 60, 180, 160, 140, 120, 100, 80]),
        // Five steps of 28 from 60 to 200, then the two fixed values.
        ([60, 200], [60, 200, 88, 116, 144, 172, 0, 255]),
    ] {
        let block = [&ends[..], &codes, &LOW_FIRST, &CODES].concat();
        let pixels = unpack(Format::Dxt5, 4, 4, &block);
        assert_eq!(colors(&pixels), by_codes([LOW, HIGH, NEAR_LOW, NEAR_HIGH]));
        let alphas = alphas(&pixels);
        assert_eq!(alphas[..8], expected);
        let backwards: Vec<_> = expected.into_iter().rev().collect();
        assert_eq!(alphas[8..], backwards);
    }
}

#[test]
fn blocks_go_in_rows_and_are_cut_at_the_edge() {
    // Four blocks of one color each: red, green, blue, white.
    let block = |low: u8, high: u8| [low, high, low, high, 0, 0, 0, 0];
    let data = [
        block(0x00, 0xf8),
        block(0xe0, 0x07),
        block(0x1f, 0x00),
        block(0xff, 0xff),
    ]
    .concat();
    let pixels = unpack(Format::Dxt1, 6, 5, &data);
    assert_eq!(pixels.len(), 30);
    for (n, pixel) in pixels.into_iter().enumerate() {
        let expected = match (n % 6 < 4, n / 6 < 4) {
            (true, true) => [255, 0, 0, 255],
            (false, true) => [0, 255, 0, 255],
            (true, false) => [0, 0, 255, 255],
            (false, false) => [255; 4],
        };
        assert_eq!(pixel, expected, "pixel {n}");
    }
}

#[test]
fn channels_of_plain_formats_follow_their_names() {
    for (format, data, expected) in [
        (Format::Rgba8888, &[1, 2, 3, 4][..], [1, 2, 3, 4]),
        (Format::Bgra8888, &[1, 2, 3, 4], [3, 2, 1, 4]),
        (Format::Bgrx8888, &[1, 2, 3, 4], [3, 2, 1, 255]),
        (Format::Rgb888, &[1, 2, 3], [1, 2, 3, 255]),
        (Format::Rgb888Bluescreen, &[1, 2, 3], [1, 2, 3, 255]),
        (Format::Bgr888, &[1, 2, 3], [3, 2, 1, 255]),
        (Format::Bgr888Bluescreen, &[1, 2, 3], [3, 2, 1, 255]),
        (Format::I8, &[7], [7, 7, 7, 255]),
        (Format::Ia88, &[7, 8], [7, 7, 7, 8]),
        (Format::A8, &[9], [255, 255, 255, 9]),
    ] {
        assert!(format.is_readable());
        assert_eq!(unpack(format, 1, 1, data), [expected], "{format:?}");
    }
    // The description does not clear the rest for use.
    for (number, size) in [
        (1, 4),
        (4, 2),
        (11, 4),
        (17, 2),
        (18, 2),
        (19, 2),
        (21, 2),
        (22, 2),
        (23, 4),
        (24, 8),
        (25, 8),
        (26, 4),
    ] {
        let format = Format::from_number(number).unwrap();
        assert_eq!(format.size(1, 1), Some(size), "{format:?}");
        assert!(!format.is_readable());
        let image = Image {
            width: 1,
            height: 1,
            format,
            data: &vec![0; size as usize],
        };
        assert!(image.to_rgba().unwrap_err().contains("not confirmed"));
    }
    for number in [-1, 7, 27, 34, i32::MIN, i32::MAX] {
        assert_eq!(Format::from_number(number), None);
    }
}

#[test]
fn sizes_match_the_examples_and_do_not_overflow() {
    let file = TextureFile {
        minor_version: 2,
        width: 256,
        height: 64,
        flags: 0,
        frames: 1,
        levels: 9,
        depth: 1,
        format: 13,
        sequences: Vec::new(),
        image: vec![0; 10952],
    };
    let data = file.encode();
    assert_eq!(data.len(), 11064);
    let texture = Vtf::read(data).unwrap();
    assert_eq!(texture.warnings, [""; 0]);
    let sizes: Vec<_> = texture
        .levels
        .clone()
        .map(|level| texture.image(level, 0, 0, 0).unwrap().data.len())
        .collect();
    assert_eq!(sizes, [8192, 2048, 512, 128, 32, 16, 8, 8, 8]);

    let sum: u64 = (0..6)
        .map(|n| Format::Dxt5.size(32 >> n, 32 >> n).unwrap())
        .sum();
    assert_eq!(sum, 1392);
    assert_eq!(Format::Rgba16161616.size(u32::MAX, u32::MAX), None);
    let image = Image {
        width: u32::MAX,
        height: u32::MAX,
        format: Format::Dxt1,
        data: &[],
    };
    assert!(image.to_rgba().is_err());
}

/// Written out from the table of the description, independent of the writer.
#[rustfmt::skip]
const BY_HAND: &[u8] = &[
    b'V', b'T', b'F', 0,  7, 0, 0, 0,  3, 0, 0, 0,  96, 0, 0, 0,
    2, 0,  1, 0,  0x04, 0x20, 0, 0,  1, 0,  0xff, 0xff,  0, 0, 0, 0,
    0, 0, 0x80, 0x3f,  0, 0, 0, 0,  0, 0, 0, 0x3f,  0, 0, 0, 0,
    0, 0, 0x80, 0x3f,  12, 0, 0, 0,  2,  0xff, 0xff, 0xff, 0xff,  0, 0,
    1, 0,  0, 0, 0,  2, 0, 0, 0,  0, 0, 0, 0, 0, 0, 0, 0,
    b'L', b'O', b'D', 2,  5, 0, 0, 0,
    0x30, 0, 0, 0,  98, 0, 0, 0,
    // Two bytes that belong to nothing.
    0xee, 0xee,
    // Level 1, one pixel, then level 0, two pixels.
    1, 2, 3, 4,
    5, 6, 7, 8,  9, 10, 11, 12,
];

#[test]
fn reads_the_described_layout() {
    let texture = Vtf::read(BY_HAND.to_vec()).unwrap();
    assert_eq!(texture.warnings, [""; 0]);
    assert_eq!((texture.minor_version, texture.levels.clone()), (3, 0..2));
    assert_eq!((texture.width, texture.height, texture.depth), (2, 1, 1));
    assert_eq!((texture.frames, texture.faces), (1, 1));
    assert_eq!((texture.format, texture.flags), (Format::Bgra8888, 0x2004));
    assert_eq!(texture.reflectivity, [1.0, 0.0, 0.5]);
    let first = texture.resources[0];
    assert_eq!((first.tag, first.flags, first.offset), (*b"LOD", 2, 5));
    let large = texture.image(0, 0, 0, 0).unwrap();
    assert_eq!((large.width, large.height), (2, 1));
    assert_eq!(large.to_rgba().unwrap(), [7, 6, 5, 8, 11, 10, 9, 12]);
    assert_eq!(texture.image(1, 0, 0, 0).unwrap().data, [1, 2, 3, 4]);
    for (level, frame, face, slice) in [(2, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1)] {
        assert_eq!(texture.image(level, frame, face, slice), None);
    }
}

/// A texture of 4 x 4 with three levels where every image is filled with its number in the file.
fn numbered(minor_version: u32, flags: u32, frames: u16, faces: u16, depth: u16) -> TextureFile {
    let mut image = Vec::new();
    let mut number = 0;
    for side in [1_usize, 2, 4] {
        for _ in 0..frames * faces * (depth * side as u16 / 4).max(1) {
            image.extend(vec![number; side * side]);
            number += 1;
        }
    }
    TextureFile {
        minor_version,
        width: 4,
        height: 4,
        flags,
        frames,
        levels: 3,
        depth,
        format: 5,
        sequences: Vec::new(),
        image,
    }
}

fn number_at(texture: &Vtf, level: u32, frame: u32, face: u32, slice: u32) -> u8 {
    let image = texture.image(level, frame, face, slice).unwrap();
    let side = 4 >> level;
    assert_eq!((image.width, image.height), (side, side));
    assert!(image.data.iter().all(|byte| *byte == image.data[0]));
    image.data[0]
}

#[test]
fn every_image_is_found_in_every_version() {
    for minor in 0..=5 {
        let texture = Vtf::read(numbered(minor, 0, 3, 1, 1).encode()).unwrap();
        assert_eq!(texture.warnings, [""; 0]);
        assert_eq!(texture.minor_version, minor);
        // Three frames of the smallest level, three of the next, three of the largest.
        assert_eq!(number_at(&texture, 2, 0, 0, 0), 0);
        assert_eq!(number_at(&texture, 1, 1, 0, 0), 4);
        assert_eq!(number_at(&texture, 0, 2, 0, 0), 8);
    }

    // Slices: 1 in level 2, 2 in level 1, 4 in level 0; twice that for two frames.
    let texture = Vtf::read(numbered(2, 0, 2, 1, 4).encode()).unwrap();
    assert_eq!((texture.depth, texture.warnings.len()), (4, 0));
    assert_eq!(number_at(&texture, 2, 1, 0, 0), 1);
    assert_eq!(number_at(&texture, 1, 1, 0, 1), 2 + 3);
    assert_eq!(number_at(&texture, 0, 1, 0, 2), 2 + 4 + 6);
    assert_eq!(texture.image(1, 0, 0, 2), None);
}

const CUBE: u32 = 0x4000;

#[test]
fn the_seventh_face_of_a_cube_is_found_by_size() {
    for minor in 0..=5 {
        for faces in [6, 7] {
            let texture = Vtf::read(numbered(minor, CUBE, 2, faces, 1).encode()).unwrap();
            assert_eq!(texture.warnings, [""; 0]);
            assert_eq!(texture.faces, 6);
            let per_level = 2 * faces as u8;
            let last = number_at(&texture, 0, 1, 5, 0);
            assert_eq!(last, 2 * per_level + faces as u8 + 5);
            assert_eq!(texture.image(0, 0, 6, 0), None);
        }
        // More bytes than either: a guess by version, with a warning.
        let mut file = numbered(minor, CUBE, 1, 7, 1);
        file.image.push(0);
        let texture = Vtf::read(file.encode()).unwrap();
        assert!(texture.warnings[0].contains("neither 6 nor 7"));
        let faces = if (1..=4).contains(&minor) { 7 } else { 6 };
        // Level 1 starts after the assumed number of faces of level 2, one byte each.
        assert_eq!(texture.image(1, 0, 0, 0).unwrap().data[0], faces);
    }
}

#[test]
fn flags_choose_levels_and_holes() {
    let mut file = numbered(2, 0x100, 1, 1, 1);
    let texture = Vtf::read(file.encode()).unwrap();
    assert_eq!(
        (texture.levels.clone(), texture.used_levels()),
        (0..3, 0..1)
    );
    file.flags = 0;
    let texture = Vtf::read(file.encode()).unwrap();
    assert_eq!(texture.used_levels(), 0..3);
    // 1 x 1 x 4: a flat picture of 1 x 1 has a single level.
    let deep = TextureFile {
        width: 1,
        height: 1,
        depth: 4,
        image: vec![0; 1 + 2 + 4],
        ..file
    };
    let texture = Vtf::read(deep.encode()).unwrap();
    assert_eq!(
        (texture.levels.clone(), texture.used_levels()),
        (0..3, 0..1)
    );

    let mut file = TextureFile::paint(4, Encoding::Dxt1, |x, _| {
        [255, 0, 0, if x < 0.5 { 255 } else { 0 }]
    });
    for (flags, alpha) in [(0, 255), (0x1000, 0)] {
        file.flags = flags;
        let texture = Vtf::read(file.encode()).unwrap();
        assert_eq!(texture.format, Format::Dxt1);
        let pixels = texture.image(0, 0, 0, 0).unwrap().to_rgba().unwrap();
        assert_eq!(pixels[..4], [255, 0, 0, 255]);
        assert_eq!(pixels[12..16], [0, 0, 0, alpha]);
    }
}

#[test]
fn damaged_fields_are_named() {
    let read = |minor: u32, at: usize, bytes: &[u8]| {
        let mut data = numbered(minor, 0, 1, 1, 1).encode();
        data[at..at + bytes.len()].copy_from_slice(bytes);
        Vtf::read(data)
    };
    for (minor, at, bytes, reason) in [
        (2, 0, &b"X"[..], "signature"),
        (2, 12, &[79], "size of the header"),
        (0, 12, &[63], "size of the header"),
        (2, 12, &[0xff; 4], "size of the header"),
        (4, 12, &[95], "resources is cut off"),
        (2, 16, &[0, 0], "impossible size"),
        (2, 18, &[1, 0x40], "impossible size"),
        (2, 24, &[1, 0x10], "4097 frames"),
        (2, 63, &[1, 8], "2049 slices"),
        (2, 56, &[4], "4 levels"),
        (4, 68, &[33], "33 resources"),
        (4, 68, &[0xff; 4], "too many"),
        (4, 80, &[0x31], "no image"),
        (4, 83, &[2], "has no data"),
        (4, 84, &[103, 0, 0, 0], "inside the header"),
        (4, 84, &[0xff; 4], "no level is whole"),
    ] {
        let result = read(minor, at, bytes);
        let Err(Error::Damaged(error)) = result else {
            panic!("byte {at}: {result:?}");
        };
        assert!(error.contains(reason), "byte {at}: {error}");
    }
    for (at, bytes, reason) in [
        (4, &[8][..], "version 8.2"),
        (8, &[6], "version 7.6"),
        (52, &[7], "format 7"),
        (52, &[27], "format 27"),
        (57, &[99], "format 99"),
    ] {
        let result = read(2, at, bytes);
        let Err(Error::Unsupported(error)) = result else {
            panic!("byte {at}: {result:?}");
        };
        assert!(error.contains(reason), "byte {at}: {error}");
    }
    for (at, bytes, warning) in [
        (24, &[0][..], "frames is 0"),
        (56, &[0], "levels is 0"),
        (63, &[0], "slices is 0"),
        (57, &[0, 0, 0, 0, 1, 2], "thumbnail"),
        (52, &[10], "ordinary"),
    ] {
        let texture = read(2, at, bytes).unwrap();
        assert!(texture.warnings[0].contains(warning), "{texture:?}");
    }
    // A cube has to be square and flat.
    let mut file = numbered(2, CUBE, 1, 6, 1);
    file.depth = 2;
    assert!(Vtf::read(file.encode()).is_err());
    (file.depth, file.height) = (1, 2);
    assert!(Vtf::read(file.encode()).is_err());
}

#[test]
fn impossible_amounts_are_refused_before_any_memory_is_used() {
    let mut file = numbered(2, 0, 1, 1, 1);
    (file.width, file.height, file.levels) = (16384, 16384, 1);
    (file.frames, file.depth, file.format) = (4096, 2048, 24);
    let error = Vtf::read(file.encode()).unwrap_err().to_string();
    assert!(error.contains("too large"), "{error}");
}

#[test]
fn a_cut_file_keeps_its_whole_levels() {
    let whole = numbered(4, 0, 2, 1, 1).encode();
    // Images take 2 * 1, 2 * 4 and 2 * 16 bytes at the end.
    let start = whole.len() - 42;
    for length in 0..whole.len() {
        let result = Vtf::read(whole[..length].to_vec());
        let levels = match length.checked_sub(start) {
            None | Some(0..2) => {
                let error = result.unwrap_err().to_string();
                assert!(!error.is_empty());
                continue;
            }
            Some(2..10) => 2..3,
            Some(_) => 1..3,
        };
        let texture = result.unwrap();
        assert_eq!(texture.levels, levels, "cut to {length} bytes");
        assert_eq!(texture.warnings.len(), 1);
        assert!(texture.warnings[0].contains("truncated"));
        assert_eq!(texture.image(0, 0, 0, 0), None);
        assert_eq!(number_at(&texture, 2, 1, 0, 0), 1);
        assert_eq!(texture.used_levels(), levels);
    }
}

// Random damage. The seed is fixed, so a failure repeats.

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

#[test]
fn random_damage_never_panics_or_unpacks_too_much() {
    let mut random = Random(0x4865_6164_7761_7465);
    let color = |x: f64, y: f64| [(x * 255.0) as u8, (y * 255.0) as u8, 9, 200];
    let mut files = vec![numbered(2, CUBE, 2, 7, 1), numbered(3, 0, 2, 1, 4)];
    for (minor, encoding) in [
        (0, Encoding::Dxt1),
        (3, Encoding::Dxt3),
        (5, Encoding::Dxt5),
        (4, Encoding::Bgra8888),
    ] {
        let mut file = TextureFile::paint(8, encoding, color);
        file.minor_version = minor;
        files.push(file);
    }
    let files: Vec<_> = files.iter().map(TextureFile::encode).collect();
    let (mut read, mut refused) = (0, 0);
    for round in 0..12_000 {
        let mut data = files[round % files.len()].clone();
        for _ in 0..=random.below(3) {
            // Mostly in the header, where it matters.
            let end = if random.below(8) == 0 {
                data.len()
            } else {
                104
            };
            let at = 4 + random.below(end.min(data.len()) - 4);
            data[at] = [0, 1, 0x7f, 0xff, random.below(256) as u8][random.below(5)];
        }
        let size = data.len();
        let Ok(texture) = Vtf::read(data) else {
            refused += 1;
            continue;
        };
        read += 1;
        for level in texture.levels.clone() {
            for (frame, face, slice) in [(0, 0, 0), (texture.frames - 1, texture.faces - 1, 0)] {
                let image = texture.image(level, frame, face, slice).unwrap();
                if let Ok(pixels) = image.to_rgba() {
                    // DXT1 grows most: a block of 8 bytes becomes at most 64.
                    assert!(pixels.len() <= size * 8);
                }
            }
        }
    }
    assert!(read > 1000 && refused > 1000, "{read} {refused}");
}
