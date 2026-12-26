//! Models: MDL, VVD, VTX, PHY, ANI and the light in VHV. Rules: `docs/formats/models.md` and
//! `docs/formats/animation.md`.
//!
//! Every number that points somewhere is checked while a file is read, so later code can index
//! without checks. Files that belong together have the same checksum; comparing it is left to the
//! caller, who knows the names of the files.

mod boxes;
mod events;
mod face;
mod mdl;
mod motion;
mod phy;
mod rig;
mod shape;
mod vhv;
mod vvd;

pub use boxes::{HitBox, boxes};
pub use events::{Attachment, Event};
pub use face::{Control, Face, Shift, Shifted};
pub use mdl::{Eye, Fuel, Handling, Mdl, Mesh, Part, Strength, Variant};
pub use phy::{Break, Phy, Solid, Tie, breaks};
pub use rig::{AimGrid, Bone, Helper, Joint, Layer, MAX_BONES, Rig, Sample, Sequence, Stretch};
pub use shape::{Shape, ShapeMesh, checksum as vtx_checksum, tangents};
pub use vhv::Vhv;
pub use vvd::{Binding, Vertex, Vvd};

use crate::record::Record;

/// Larger files are not worth reading.
pub const MAX_VVD: u64 = 256 << 20;
/// The same for all other files of a model.
pub const MAX_FILE: u64 = 64 << 20;

const MAX_LEVELS: usize = 8;
/// How many records of one file are followed: a small file could make them endless.
const MAX_RECORDS: usize = 65_536;

/// `count` records of `size` bytes that lie `start` bytes after the start of the file.
/// Checked before anything is reserved for them.
fn records(data: &[u8], start: i64, count: i32, size: usize) -> Result<Vec<Record<'_>>, String> {
    let fail = || format!("{count} records of {size} bytes at {start} are not there");
    let start = usize::try_from(start).map_err(|_| fail())?;
    let length = usize::try_from(count)
        .ok()
        .and_then(|count| count.checked_mul(size))
        .ok_or_else(fail)?;
    let end = start.checked_add(length).ok_or_else(fail)?;
    let part = data.get(start..end).ok_or_else(fail)?;
    Ok(part.chunks_exact(size).map(Record).collect())
}

/// The same for the place of each record too: offsets inside a record count from its start.
fn placed(
    data: &[u8],
    start: i64,
    count: i32,
    size: usize,
) -> Result<impl Iterator<Item = (i64, Record<'_>)>, String> {
    let places = (0..).map(move |number: i64| start + number * size as i64);
    Ok(places.zip(records(data, start, count, size)?))
}

/// The start of a file, long enough for its fields, with the right signature and version.
fn header<'a>(
    data: &'a [u8],
    size: usize,
    signature: &[u8],
    versions: std::ops::RangeInclusive<i32>,
) -> Result<Record<'a>, String> {
    let header = data.get(..size).ok_or("it is too short")?;
    if !header.starts_with(signature) {
        return Err("it is not such a file, the signature is wrong".to_owned());
    }
    let version = Record(header).i32(signature.len());
    if !versions.contains(&version) {
        let (first, last) = versions.into_inner();
        return Err(format!(
            "version {version} is not supported, only {first} to {last}"
        ));
    }
    Ok(Record(header))
}

/// Text up to a zero byte.
fn text(data: &[u8], start: i64) -> Result<Vec<u8>, String> {
    const MAX: usize = 1024;
    let rest = usize::try_from(start).ok().and_then(|at| data.get(at..));
    let rest = rest.ok_or_else(|| format!("a name at {start} is outside the file"))?;
    let end = rest.iter().take(MAX + 1).position(|&byte| byte == 0);
    let end = end.ok_or_else(|| format!("the name at {start} has no end"))?;
    Ok(rest[..end].to_vec())
}

fn count(value: i32, limit: usize, what: &str) -> Result<usize, String> {
    match usize::try_from(value) {
        Ok(count) if count <= limit => Ok(count),
        _ => Err(format!("it has {value} {what}")),
    }
}

/// A place in the space of the model.
fn point(values: [f32; 3]) -> Result<[f32; 3], String> {
    const MAX: f32 = 1e6;
    let is_fine = |value: &f32| value.is_finite() && value.abs() <= MAX;
    if values.iter().all(is_fine) {
        Ok(values)
    } else {
        Err(format!("a place is impossible: {values:?}"))
    }
}
