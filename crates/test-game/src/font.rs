//! Writes a TrueType font whose letters are plain boxes, so that they can be found in a picture.

/// Units of the font in the height of a letter.
const EM: u16 = 1000;
const ASCENT: i16 = 800;

/// A letter: corners of its box from the lower left to the upper right one, and the way to the next.
#[derive(Clone, Copy, Debug)]
pub struct LetterFile {
    pub letter: char,
    pub corners: [[i16; 2]; 2],
    pub step: u16,
}

impl LetterFile {
    /// Nearly as high as the ascent, half as wide as the font is high.
    pub fn plain(letter: char) -> Self {
        Self {
            letter,
            corners: [[50, 0], [450, 700]],
            step: 500,
        }
    }
}

/// `letters` in the order of their numbers.
pub fn font(letters: &[LetterFile]) -> Vec<u8> {
    assert!(letters.is_sorted_by_key(|own| own.letter));
    let glyphs: Vec<_> = letters.iter().map(glyph).collect();
    // The first glyph stands for all letters that are missing. It is empty.
    let mut places = vec![0_u32, 0];
    for glyph in &glyphs {
        places.push(places[places.len() - 1] + glyph.len() as u32);
    }
    let count = letters.len() as u16 + 1;
    let steps = letters
        .iter()
        .flat_map(|own| [own.step, own.corners[0][0] as u16]);
    let metrics: Vec<u16> = [500, 0].into_iter().chain(steps).collect();
    let words =
        |words: &[u16]| -> Vec<u8> { words.iter().flat_map(|word| word.to_be_bytes()).collect() };

    let head = [
        &[0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0][..],
        &0x5f0f_3cf5_u32.to_be_bytes(),
        &0_u16.to_be_bytes(),
        &EM.to_be_bytes(),
        &[0; 16],
        &[0, 0, 0, 0, 0x03, 0xe8, 0x03, 0xe8],
        // The table of places has long numbers.
        &[0, 0, 0, 8, 0, 2, 0, 1, 0, 0],
    ];
    let mut hhea = vec![1_u16, 0, ASCENT as u16, (-200_i16) as u16, 0, 1000];
    hhea.extend([0; 11]);
    hhea.push(count);
    let mut maxp = vec![1_u16, 0, count, 4, 1, 0, 0, 1];
    maxp.extend([0; 8]);
    let tables: [(&[u8; 4], Vec<u8>); 7] = [
        (b"cmap", cmap(letters)),
        (b"glyf", glyphs.concat()),
        (b"head", head.concat()),
        (b"hhea", words(&hhea)),
        (b"hmtx", words(&metrics)),
        (
            b"loca",
            places
                .iter()
                .flat_map(|place| place.to_be_bytes())
                .collect(),
        ),
        (b"maxp", words(&maxp)),
    ];
    let mut file = vec![0, 1, 0, 0];
    file.extend((tables.len() as u16).to_be_bytes());
    file.extend([0, 64, 0, 2, 0, 48]);
    let mut place = 12 + 16 * tables.len();
    let mut data = Vec::new();
    for (name, table) in &tables {
        file.extend(*name);
        let sizes = [0, place as u32, table.len() as u32];
        file.extend(sizes.iter().flat_map(|number| number.to_be_bytes()));
        let mut table = table.clone();
        table.resize(table.len().next_multiple_of(4), 0);
        place += table.len();
        data.extend(table);
    }
    [file, data].concat()
}

fn glyph(own: &LetterFile) -> Vec<u8> {
    let [[left, low], [right, high]] = own.corners;
    let mut words = vec![1, left, low, right, high];
    // The last point of the only contour, and no instructions.
    words.extend([3, 0]);
    let mut data: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
    // Four points on the curve, each with two long steps from the one before.
    data.extend([1; 4]);
    let steps = [left, 0, right - left, 0, low, high - low, 0, low - high];
    data.extend(steps.iter().flat_map(|step| step.to_be_bytes()));
    data.resize(data.len().next_multiple_of(4), 0);
    data
}

/// One segment for each letter.
fn cmap(letters: &[LetterFile]) -> Vec<u8> {
    let count = letters.len() as u16 + 1;
    let codes: Vec<u16> = letters.iter().map(|own| own.letter as u16).collect();
    let all = codes.iter().copied().chain([0xffff]);
    let steps = codes.iter().enumerate();
    let steps = steps
        .map(|(n, code)| (n as u16 + 1).wrapping_sub(*code))
        .chain([1]);
    let mut table = vec![4, 16 + 8 * count, 0, 2 * count, 0, 0, 0];
    table.extend(all.clone());
    table.push(0);
    table.extend(all);
    table.extend(steps);
    table.extend(vec![0; usize::from(count)]);
    // For Windows, letters of Unicode.
    let start = [0_u16, 1, 3, 1, 0, 12];
    let words = start.into_iter().chain(table);
    words.flat_map(|word| word.to_be_bytes()).collect()
}
