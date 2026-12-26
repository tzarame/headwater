//! How a mouth moves with what it says. `docs/behaviour/acting.md`, 6.3.

use std::collections::HashMap;

/// A sound of speech.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phoneme {
    /// See [`Visemes`].
    pub code: u32,
    /// Seconds after the start of the file.
    pub start: f32,
    pub end: f32,
    /// How strongly it is said, usually 1.
    pub strength: f32,
}

/// More are not read. The longest speech of the game has about 1000.
const MOST: usize = 16_384;

/// Those in the text of a chunk `VDAT`. A line with something else costs only itself.
pub(super) fn phonemes(text: &[u8]) -> Vec<Phoneme> {
    let text = String::from_utf8_lossy(text);
    let phoneme = |line: &str| {
        let mut parts = line.split_whitespace();
        let code = parts.next()?.parse().ok()?;
        let _name = parts.next()?;
        let mut number = || parts.next()?.parse().ok().filter(|v: &f32| v.is_finite());
        let phoneme = Phoneme {
            code,
            start: number()?,
            end: number()?,
            strength: number()?,
        };
        (phoneme.start <= phoneme.end).then_some(phoneme)
    };
    text.lines().filter_map(phoneme).take(MOST).collect()
}

/// `expressions/phonemes.txt`: how a face looks while it says each sound.
#[derive(Debug, Default, PartialEq)]
pub struct Visemes {
    /// Controls of a face with their values, by the number of the sound.
    pub faces: HashMap<u32, Vec<(String, f32)>>,
    /// The number of the sound `aa`, with which a mouth is open.
    pub open: Option<u32>,
}

impl Visemes {
    pub fn read(text: &[u8]) -> Result<Self, String> {
        let text = String::from_utf8_lossy(text);
        let mut keys = Vec::new();
        let mut faces = HashMap::new();
        let mut open = None;
        for line in text.lines() {
            let line = line.trim();
            if let Some(names) = line.strip_prefix("$keys") {
                keys = names.split_whitespace().map(str::to_lowercase).collect();
            }
            // Name, sign, numbers, description.
            let mut parts = line.split('"');
            let (Some(""), Some(name), Some(_), Some(sign), Some(numbers)) = (
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
            ) else {
                continue;
            };
            let code = match sign.strip_prefix("0x") {
                Some(digits) => u32::from_str_radix(digits, 16).ok(),
                None => sign.chars().next().map(u32::from),
            };
            let numbers = numbers.split_whitespace().map(str::parse);
            let numbers: Option<Vec<f32>> = numbers.map(Result::ok).collect();
            let numbers = numbers.filter(|numbers| numbers.iter().all(|v| v.is_finite()));
            let (Some(code), Some(numbers)) = (code, numbers) else {
                return Err(format!("the line of `{sign}` is damaged"));
            };
            if name == "aa" {
                open = Some(code);
            }
            let (pairs, _) = numbers.as_chunks::<2>();
            let values = pairs.iter().map(|[value, weight]| value * weight);
            let face = keys.iter().cloned().zip(values);
            faces.insert(code, face.filter(|(_, value)| *value != 0.0).collect());
        }
        if faces.is_empty() {
            return Err("it has no faces".to_owned());
        }
        Ok(Self { faces, open })
    }
}
