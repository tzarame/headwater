//! Materials: a KeyValues text, VMT. Rules: `docs/formats/materials.md`, sections 1 to 4.
//!
//! Everything in the file is kept. What the parameters mean for drawing is decided elsewhere.

use std::collections::HashSet;

use crate::GamePath;
use crate::keyvalues::{self, Pair, Value, find_text};

/// Far more than any real material has. It bounds the work of joining patches.
const MAX_PAIRS: usize = 1024;

#[derive(Clone, Debug)]
pub struct Vmt {
    /// Name of the first block, as written.
    pub shader: String,
    /// Parameters and nested blocks in the order of the file. Of repeated ones the first counts;
    /// which one the game uses is unknown.
    pub pairs: Vec<Pair>,
    pub warnings: Vec<String>,
}

impl Vmt {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        let document = keyvalues::parse_material(data)?;
        let mut warnings = document.warnings;
        let mut root = document.pairs;
        let Some(Pair {
            key: shader,
            value: Value::Block(pairs),
            ..
        }) = root.pop()
        else {
            return Err("there is no block".to_owned());
        };
        if !root.is_empty() {
            warnings.push("text before the first block is ignored".to_owned());
        }
        check_size(&pairs)?;
        let mut seen = HashSet::new();
        for Pair { key, value, line } in &pairs {
            if matches!(value, Value::Text(_)) && !seen.insert(key.to_ascii_lowercase()) {
                warnings.push(format!(
                    "line {line}: {key} is repeated, the first value is used"
                ));
            }
        }
        Ok(Self {
            shader,
            pairs,
            warnings,
        })
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        find_text(&self.pairs, name)
    }

    /// The text of a parameter turned into a value, `None` if it is not set.
    pub fn value<T>(&self, name: &str, read: fn(&str) -> Option<T>) -> Result<Option<T>, String> {
        let Some(text) = self.text(name) else {
            return Ok(None);
        };
        match read(text) {
            Some(value) => Ok(Some(value)),
            None => Err(format!("{name} has the unreadable value `{text}`")),
        }
    }

    /// The material this one changes, `None` if it is not a patch. The name is used as written:
    /// unlike other names it has the folder and the extension.
    pub fn include(&self) -> Option<Result<GamePath, String>> {
        self.shader.eq_ignore_ascii_case("patch").then(|| {
            let name = self.text("include").ok_or("a patch without `include`")?;
            GamePath::new(name)
        })
    }

    /// Applies the changes of a patch: first everything to insert, then everything to replace.
    pub fn apply(&mut self, patch: Vmt) -> Result<(), String> {
        let mut blocks = patch.pairs;
        // A stable sort: `insert` comes before `replace`, otherwise the order stays.
        blocks.sort_by_key(|pair| pair.key.eq_ignore_ascii_case("replace"));
        for Pair { key, value, .. } in blocks {
            let is_replace = key.eq_ignore_ascii_case("replace");
            if !is_replace && !key.eq_ignore_ascii_case("insert") {
                continue;
            }
            if let Value::Block(changes) = value {
                merge(&mut self.pairs, changes, is_replace, &mut self.warnings);
            }
        }
        check_size(&self.pairs)
    }

    /// Puts the blocks for graphics cards like ours over the parameters and drops those for others.
    /// Patches change parameters inside such blocks, so they have to be applied before.
    pub fn apply_conditions(&mut self) {
        let shader = self.shader.clone();
        let is_condition = |pair: &Pair| {
            matches!(pair.value, Value::Block(_)) && applies(&pair.key, &shader).is_some()
        };
        let pairs = std::mem::take(&mut self.pairs).into_iter();
        let (blocks, rest) = pairs.partition(is_condition);
        self.pairs = rest;
        for Pair { key, value, .. } in blocks as Vec<Pair> {
            if let (Some(true), Value::Block(changes)) = (applies(&key, &shader), value) {
                merge(&mut self.pairs, changes, false, &mut self.warnings);
            }
        }
    }
}

/// Whether a block counts for this engine: DirectX 9 with shaders 2.0b and without HDR. `None` if
/// its name is no known condition.
fn applies(block: &str, shader: &str) -> Option<bool> {
    let block = block.to_ascii_lowercase();
    match block.as_str() {
        ">=dx90" | ">=dx90_20b" => return Some(true),
        "<dx90" | "<dx90_20b" => return Some(false),
        _ => {}
    }
    let shader = shader.to_ascii_lowercase();
    // The one for other cards that we want: the same eye in the way that we can draw (10.8).
    if (shader.as_str(), block.as_str()) == ("eyerefract", "eyes_dx8") {
        return Some(true);
    }
    match block.strip_prefix(&shader)? {
        "_dx9" | "_dx90" => Some(true),
        "_hdr_dx9" | "_dx8" | "_dx80" | "_dx81" | "_dx7" | "_dx6" | "_dx60" | "_nobump_dx8" => {
            Some(false)
        }
        _ => None,
    }
}

fn check_size(pairs: &[Pair]) -> Result<(), String> {
    fn count(pairs: &[Pair]) -> usize {
        let inside = pairs.iter().map(|pair| match &pair.value {
            Value::Text(_) => 0,
            Value::Block(block) => count(block),
        });
        pairs.len() + inside.sum::<usize>()
    }
    match count(pairs) {
        0..=MAX_PAIRS => Ok(()),
        count => Err(format!(
            "{count} entries are too many, at most {MAX_PAIRS} are read"
        )),
    }
}

fn merge(target: &mut Vec<Pair>, changes: Vec<Pair>, is_replace: bool, warnings: &mut Vec<String>) {
    for change in changes {
        let known = target.iter_mut().find(|pair| {
            let is_same_kind =
                matches!(pair.value, Value::Block(_)) == matches!(change.value, Value::Block(_));
            is_same_kind && pair.key.eq_ignore_ascii_case(&change.key)
        });
        match (known.map(|pair| &mut pair.value), change.value) {
            (Some(Value::Block(block)), Value::Block(changes)) => {
                merge(block, changes, is_replace, warnings);
            }
            (Some(known), value) => *known = value,
            (None, value) => {
                if is_replace {
                    warnings.push(format!(
                        "a patch replaces {}, which the original does not have",
                        change.key
                    ));
                }
                target.push(Pair { value, ..change });
            }
        }
    }
}

/// File of a texture named in a parameter.
pub fn texture_file(name: &str) -> Result<GamePath, String> {
    // Checked alone first: in front of an absolute name the folder would hide the problem.
    GamePath::new(name)?;
    let lowercase = name.to_ascii_lowercase();
    let has_extension = lowercase.ends_with(".vtf") || lowercase.ends_with(".vmt");
    let extension = if has_extension { "" } else { ".vtf" };
    GamePath::new(format!("materials/{name}{extension}"))
}

pub fn number(text: &str) -> Option<f32> {
    text.trim().parse().ok().filter(|n: &f32| n.is_finite())
}

/// `0` is off, any other number is on.
pub fn flag(text: &str) -> Option<bool> {
    number(text).map(|number| number != 0.0)
}

/// A color or vector: `[1 0.5 0]` as it is, `{255 128 0}` in shares of 255. A single number stands
/// for all components.
pub fn vector<const N: usize>(text: &str) -> Option<[f32; N]> {
    let text = text.trim();
    let within = |open, close| text.strip_prefix(open)?.strip_suffix(close);
    let (inside, divisor) = match (within('[', ']'), within('{', '}')) {
        (Some(inside), _) => (inside, 1.0),
        (_, Some(inside)) => (inside, 255.0),
        _ => return number(text).map(|value| [value; N]),
    };
    let numbers: Vec<f32> = numbers(inside)?;
    let values = match numbers[..] {
        [value] => [value; N],
        _ => numbers.try_into().ok()?,
    };
    Some(values.map(|value| value / divisor))
}

fn numbers(text: &str) -> Option<Vec<f32>> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|word| !word.is_empty())
        .map(number)
        .collect()
}

/// How a texture is moved over the surface. The values stay as written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transform {
    Parts {
        center: [f32; 2],
        scale: [f32; 2],
        /// In degrees.
        rotate: f32,
        translate: [f32; 2],
    },
    Matrix([f32; 16]),
}

pub fn transform(text: &str) -> Option<Transform> {
    if text.trim_start().starts_with('[') {
        // Not `vector`: a single number is no matrix.
        let inside = text.trim().strip_prefix('[')?.strip_suffix(']')?;
        return Some(Transform::Matrix(numbers(inside)?.try_into().ok()?));
    }
    let words: Vec<_> = text.split_whitespace().collect();
    if words.len() != 11 {
        return None;
    }
    let part = |name: &str| {
        let at = words.iter().position(|w| w.eq_ignore_ascii_case(name))?;
        number(words.get(at + 1)?).map(|first| (first, words.get(at + 2)))
    };
    let pair = |name| {
        let (first, second) = part(name)?;
        Some([first, number(second?)?])
    };
    Some(Transform::Parts {
        center: pair("center")?,
        scale: pair("scale")?,
        rotate: part("rotate")?.0,
        translate: pair("translate")?,
    })
}
