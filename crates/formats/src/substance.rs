//! What a body is made of, as the text after the bodies of a model tells it.
//! `docs/behaviour/map-physics.md`, sections 2.1, 2.2, 2.4 and 6.3.

use crate::keyvalues::{self, Pair, find_block, find_text};

/// More weighs nothing in the game.
const HEAVIEST: f64 = 1e6;

#[derive(Clone, Debug, PartialEq)]
pub struct Substance {
    /// In kilograms, above 0.
    pub mass: f64,
    /// Name of the kind of surface in lower case, empty if there is none.
    pub surface: String,
    /// How many times harder it is to turn than its shape and mass tell, above 0.
    pub inertia: f64,
    /// Share of the speed that is lost, see section 2.4. Not negative.
    pub damping: f64,
    pub spin_damping: f64,
}

impl Default for Substance {
    fn default() -> Self {
        Self {
            mass: 1.0,
            surface: String::new(),
            inertia: 1.0,
            damping: 0.0,
            spin_damping: 0.0,
        }
    }
}

impl Substance {
    /// Reads a block `solid`. What is impossible in it counts as missing.
    fn read(block: &[Pair]) -> Self {
        let number = |key: &str| {
            let number: Option<f64> = find_text(block, key)?.trim().parse().ok();
            number.filter(|number| number.is_finite() && *number >= 0.0)
        };
        let above_zero = |key: &str| number(key).filter(|number| *number > 0.0).unwrap_or(1.0);
        Self {
            mass: limited(above_zero("mass")),
            surface: find_text(block, "surfaceprop")
                .unwrap_or_default()
                .to_ascii_lowercase(),
            inertia: above_zero("inertia"),
            damping: number("damping").unwrap_or_default(),
            spin_damping: number("rotdamping").unwrap_or_default(),
        }
    }

    /// Changes numbers as `overridescript` asks for: `mass,30,rotdamping, 1`. Pairs that make no
    /// sense are skipped.
    pub fn change(&mut self, text: &str) {
        let fields: Vec<_> = text.split(',').map(str::trim).collect();
        for [key, value] in fields.as_chunks::<2>().0 {
            let Some(value) = value.parse::<f64>().ok().filter(|v| v.is_finite()) else {
                continue;
            };
            match key.to_ascii_lowercase().as_str() {
                "mass" if value > 0.0 => self.mass = limited(value),
                "inertia" if value > 0.0 => self.inertia = value,
                "damping" if value >= 0.0 => self.damping = value,
                "rotdamping" if value >= 0.0 => self.spin_damping = value,
                _ => {}
            }
        }
    }
}

fn limited(mass: f64) -> f64 {
    mass.min(HEAVIEST)
}

/// A block `solid`: its keys `index` and `name`, and what the rest of it tells.
pub(crate) type Block = (Option<usize>, String, Substance);

/// Every block `solid`, and what is wrong with the text.
pub(crate) fn solids(text: &[u8]) -> (Vec<Block>, Option<String>) {
    let (blocks, problem) = blocks(text, "solid");
    let solids = blocks.iter().map(|block| {
        let index = find_text(block, "index").and_then(|index| index.trim().parse().ok());
        let name = find_text(block, "name").unwrap_or_default();
        (index, name.to_ascii_lowercase(), Substance::read(block))
    });
    (solids.collect(), problem)
}

/// Every block with this name up to the first zero byte, and what is wrong with the text. Each block is
/// read on its own: files of the game have mistakes in others, for example `break break {`.
pub(crate) fn blocks(text: &[u8], wanted: &str) -> (Vec<Vec<Pair>>, Option<String>) {
    let text = text.split(|&byte| byte == 0).next().unwrap_or_default();
    let (mut found, mut problem) = (Vec::new(), None);
    // No block has others inside.
    for block in text.split_inclusive(|&byte| byte == b'}') {
        let start = block.trim_ascii_start();
        if !block.ends_with(b"}") {
            if !start.is_empty() {
                problem = Some("the text after its bodies is cut".to_owned());
            }
            break;
        }
        let name = start.get(..wanted.len());
        if !name.is_some_and(|name| name.eq_ignore_ascii_case(wanted.as_bytes())) {
            continue;
        }
        let document = match keyvalues::parse(block) {
            Ok(document) => document,
            Err(reason) => {
                problem = Some(reason);
                continue;
            }
        };
        found.extend(find_block(&document.pairs, wanted).map(<[Pair]>::to_vec));
    }
    (found, problem)
}
