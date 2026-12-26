//! What the models of the map weigh: the texts in the lump PHYSCOLLIDE.
//! `docs/behaviour/map-physics.md`, section 2.2. The shapes in it are not needed: they are the same
//! brushes that the rest of the map has.

use std::collections::BTreeMap;

use crate::record::Record;
use crate::substance::{self, Substance};
use crate::warnings::Warnings;

const RECORD: usize = 16;
const MAX_BODIES: i32 = 1024;

/// By number of the model. The world, model 0, never moves and is left out. What cannot be read is
/// missing: nothing in the map depends on it but weight.
pub fn read(lump: &[u8], models: usize, warnings: &mut Warnings) -> BTreeMap<usize, Substance> {
    let mut found = BTreeMap::new();
    let mut rest = lump;
    while let Some((record, after)) = rest.split_at_checked(RECORD) {
        let record = Record(record);
        let [number, bodies, text, count] = [0, 4, 8, 12].map(|at| record.i32(at));
        if number == -1 {
            return found;
        }
        let sizes = usize::try_from(bodies).ok().zip(usize::try_from(text).ok());
        let parts = sizes.and_then(|(bodies, text)| {
            let (_, after) = after.split_at_checked(bodies)?;
            after.split_at_checked(text)
        });
        let number = usize::try_from(number).ok().filter(|n| *n < models);
        let (Some(number), Some((text, after)), 0..=MAX_BODIES) = (number, parts, count) else {
            break;
        };
        rest = after;
        if number == 0 {
            continue;
        }
        let (solids, problem) = substance::solids(text);
        match solids.into_iter().next() {
            Some((.., substance)) if !found.contains_key(&number) => {
                found.insert(number, substance);
            }
            Some(_) => warnings.add("models with a second weight", || number.to_string()),
            None => warnings.add("models without a weight", || {
                let reason = problem.unwrap_or_else(|| "it has no block `solid`".to_owned());
                format!("{number}: {reason}")
            }),
        }
    }
    if !lump.is_empty() {
        let left = rest.len();
        warnings.add("the weights of models are cut", || {
            format!("{left} bytes from the end")
        });
    }
    found
}
