//! Boxes in which blows meet a model. `docs/formats/animation.md`, section 7.

use super::{count, header, placed, point};

const HEADER: usize = 360;
const MAX_SETS: usize = 64;
const MAX_BOXES: usize = 1024;

/// A box around a part of a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitBox {
    /// Number of its bone. Not checked.
    pub bone: usize,
    /// What part of a body it is: 1 the head, 2 the chest, 3 the belly, 4 and 5 arms, 6 and 7 legs,
    /// 0 anything else.
    pub group: u32,
    /// The lowest and the highest corner in the space of the bone.
    pub corners: [[f32; 3]; 2],
}

/// The boxes of the first set. A model without any has none.
pub fn boxes(data: &[u8]) -> Result<Vec<HitBox>, String> {
    let file = header(data, HEADER, b"IDST", 44..=48)?;
    count(file.i32(172), MAX_SETS, "sets of boxes")?;
    let mut sets = placed(data, file.i32(176).into(), file.i32(172), 12)?;
    let Some((place, set)) = sets.next() else {
        return Ok(Vec::new());
    };
    count(set.i32(4), MAX_BOXES, "boxes")?;
    let boxes = placed(data, place + i64::from(set.i32(8)), set.i32(4), 68)?;
    boxes
        .map(|(_, record)| {
            let corner = |at: usize| point([0, 4, 8].map(|axis| record.f32(at + axis)));
            Ok(HitBox {
                bone: usize::try_from(record.i32(0)).unwrap_or(usize::MAX),
                group: record.i32(4) as u32,
                corners: [corner(8)?, corner(20)?],
            })
        })
        .collect()
}
