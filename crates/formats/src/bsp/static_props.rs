//! Models that never move. `docs/formats/bsp-v20.md`, section 13.

use std::borrow::Cow;
use std::ops::Range;

use super::lumps::{self, Lumps};
use super::{finite, point};
use crate::GamePath;
use crate::record::Record;
use crate::warnings::Warnings;

const DIRECTORY_ENTRY: usize = 16;
const PACKED: u16 = 1;
/// Flag of a prop: the map says where its light is taken from.
const OWN_LIGHTING_ORIGIN: u8 = 0x2;
/// `sprp` with the first letter in the highest byte.
const STATIC_PROPS: i32 = 1_936_749_168;

const NAME: usize = 128;
/// Every version starts with the same fields.
const COMMON: usize = 56;

#[derive(Debug, Default)]
pub struct StaticProps {
    /// Files of the models. `None` for an unusable name, which no prop uses.
    pub models: Vec<Option<GamePath>>,
    /// Numbers of leaves. Each prop has a range here.
    pub leaves: Vec<u16>,
    /// Damaged props are left out.
    pub props: Vec<StaticProp>,
    /// How many were left out.
    pub skipped: usize,
}

#[derive(Debug)]
pub struct StaticProp {
    /// Its place among all props of the map, damaged ones included. Files with its light are named
    /// after it.
    pub number: usize,
    /// Number in `StaticProps::models`, whose name is usable.
    pub model: usize,
    pub origin: [f32; 3],
    /// Raw, in degrees: which axis is which is not confirmed yet.
    pub angles: [f32; 3],
    pub leaves: Range<usize>,
    /// Raw: the meaning of the numbers is unknown.
    pub solid: u8,
    /// `None` where this version of the format keeps them in an unknown place.
    pub flags: Option<u8>,
    pub skin: i32,
    /// Raw distances: the meaning of zero and negative ones is unknown.
    pub fade: [f32; 2],
    /// `None` if the map does not set it. Without its flag there is only garbage in the file.
    pub lighting_origin: Option<[f32; 3]>,
    /// Since version 5.
    pub fade_scale: Option<f32>,
    /// Since version 6: the lowest and the highest DirectX level.
    pub directx_levels: Option<[u16; 2]>,
}

impl StaticProps {
    /// Bad data costs the props, never the map.
    pub(super) fn read(
        file: &[u8],
        lumps: &mut Lumps,
        leaves: usize,
        warnings: &mut Warnings,
    ) -> Self {
        find(file, lumps, warnings)
            .and_then(|part| match part {
                Some((data, version)) => read_part(&data, version, leaves, warnings),
                None => Ok(Self::default()),
            })
            .unwrap_or_else(|reason| {
                warnings.add("static props are not used", || reason);
                Self::default()
            })
    }
}

/// Unpacked static props and the version of their format.
type Part<'a> = (Cow<'a, [u8]>, u16);

/// Finds the part with static props in GAME_LUMP and unpacks it.
fn find<'a>(
    file: &'a [u8],
    lumps: &mut Lumps,
    warnings: &mut Warnings,
) -> Result<Option<Part<'a>>, String> {
    let lump = lumps.range(lumps::GAME_LUMP);
    if lump.is_empty() {
        return Ok(None);
    }
    let mut rest = &file[lump.clone()];
    let count = read_count(&mut rest)?;
    let directory = take(&mut rest, count, DIRECTORY_ENTRY)?;
    let entry = |number: usize| {
        let at = number * DIRECTORY_ENTRY;
        directory.get(at..at + DIRECTORY_ENTRY).map(Record)
    };
    let mut found = (0..count).filter(|&n| entry(n).is_some_and(|e| e.i32(0) == STATIC_PROPS));
    let Some(number) = found.next() else {
        return Ok(None);
    };
    if found.next().is_some() {
        warnings.add("repeated parts with static props", || {
            "only the first is used".to_owned()
        });
    }
    let record = Record(&directory[number * DIRECTORY_ENTRY..]);

    let is_packed = record.u16(4) & PACKED != 0;
    let start = i64::from(record.i32(8));
    let end = if is_packed {
        // The stated length is the one after unpacking; the next entry tells where the part ends.
        let next = entry(number + 1).ok_or("nothing follows the packed part")?;
        i64::from(next.i32(8))
    } else {
        start + i64::from(record.i32(12))
    };
    let range = match (usize::try_from(start), usize::try_from(end)) {
        (Ok(start), Ok(end)) if start <= end && end <= file.len() => start..end,
        _ => return Err(format!("their place {start}..{end} is outside the file")),
    };
    if range.start < lump.start || range.end > lump.end {
        warnings.add("static props lie outside their lump", || {
            format!("{range:?}")
        });
    }
    let version = record.u16(6);
    let data = &file[range];
    if !is_packed {
        return Ok(Some((Cow::Borrowed(data), version)));
    }
    let (data, size) = lumps::unpack(data, &mut lumps.left)?;
    if i64::from(size) != i64::from(record.i32(12)) {
        warnings.add("static props have two different sizes", || size.to_string());
    }
    Ok(Some((Cow::Owned(data), version)))
}

fn read_part(
    data: &[u8],
    version: u16,
    map_leaves: usize,
    warnings: &mut Warnings,
) -> Result<StaticProps, String> {
    let mut rest = data;
    let count = read_count(&mut rest)?;
    let names = take(&mut rest, count, NAME)?.as_chunks::<NAME>().0;
    let models: Vec<_> = names
        .iter()
        .map(|name| {
            let length = name.iter().position(|&byte| byte == 0).unwrap_or(NAME);
            GamePath::new(&name[..length])
                .map_err(|reason| warnings.add("static props with unusable names", || reason))
                .ok()
        })
        .collect();
    let count = read_count(&mut rest)?;
    let leaves: Vec<_> = take(&mut rest, count, 2)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|leaf| Record(leaf).u16(0))
        .collect();
    let count = read_count(&mut rest)?;

    let mut result = StaticProps {
        models,
        leaves,
        ..StaticProps::default()
    };
    if count == 0 {
        return Ok(result);
    }
    let size = record_size(rest.len(), count, version, warnings)?;
    let layout = Layout::new(version, size, warnings);
    for (number, record) in rest.chunks_exact(size).take(count).enumerate() {
        match read_prop(
            number,
            Record(record),
            layout,
            &result,
            map_leaves,
            warnings,
        ) {
            Ok(prop) => result.props.push(prop),
            Err(reason) => {
                result.skipped += 1;
                warnings.add("skipped static props", || format!("{number}: {reason}"));
            }
        }
    }
    Ok(result)
}

/// The version alone is not enough: different games used the same numbers for different records.
fn record_size(
    length: usize,
    count: usize,
    version: u16,
    warnings: &mut Warnings,
) -> Result<usize, String> {
    let size = if length.is_multiple_of(count) {
        length / count
    } else {
        // Versions 7 and 10 have records of two sizes, so there is no telling which is meant.
        let size = match version {
            4 => 56,
            5 => 60,
            6 => 64,
            8 => 68,
            9 => 72,
            11 => 80,
            _ => 0,
        };
        if size == 0 || count > length / size {
            return Err(format!(
                "{length} bytes do not hold {count} records of version {version}"
            ));
        }
        warnings.add("unused data after static props", || {
            format!("{} bytes", length - count * size)
        });
        size
    };
    if size < COMMON {
        return Err(format!("records of {size} bytes are not supported"));
    }
    Ok(size)
}

/// Which fields after the common ones are known.
#[derive(Clone, Copy)]
struct Layout {
    has_flags: bool,
    has_fade_scale: bool,
    has_directx_levels: bool,
}

impl Layout {
    fn new(version: u16, size: usize, warnings: &mut Warnings) -> Self {
        let (has_flags, has_fade_scale, has_directx_levels) = match (version, size) {
            (4, 56) => (true, false, false),
            (5, 60) => (true, true, false),
            (6, 64) => (true, true, true),
            // Source 2013 moved the flags.
            (7 | 10, 72) => (false, true, false),
            _ => {
                warnings.add("static props of an unknown kind, read in part", || {
                    format!("version {version}, {size} bytes")
                });
                (true, false, false)
            }
        };
        Self {
            has_flags,
            has_fade_scale,
            has_directx_levels,
        }
    }
}

fn read_prop(
    number: usize,
    record: Record,
    layout: Layout,
    known: &StaticProps,
    map_leaves: usize,
    warnings: &mut Warnings,
) -> Result<StaticProp, String> {
    let model = usize::from(record.u16(24));
    if !matches!(known.models.get(model), Some(Some(_))) {
        return Err(format!("it has no usable model {model}"));
    }
    let start = usize::from(record.u16(26));
    let leaves = start..start + usize::from(record.u16(28));
    let numbers = known.leaves.get(leaves.clone());
    if !numbers.is_some_and(|n| n.iter().all(|&leaf| usize::from(leaf) < map_leaves)) {
        return Err("it lies in leaves that do not exist".to_owned());
    }
    let angles = record.vec3(12);
    finite(&angles)?;
    let flags = layout.has_flags.then(|| record.u8(31));
    let has_lighting_origin = flags.is_some_and(|flags| flags & OWN_LIGHTING_ORIGIN != 0);
    let lighting_origin = has_lighting_origin.then(|| point(record.vec3(44)));
    let lighting_origin = lighting_origin.and_then(|point| {
        point
            .map_err(|reason| {
                let example = || format!("{number}: {reason}");
                warnings.add("static props lit from an impossible place", example);
            })
            .ok()
    });
    Ok(StaticProp {
        number,
        model,
        origin: point(record.vec3(0))?,
        angles,
        leaves,
        solid: record.u8(30),
        flags,
        skin: record.i32(32),
        fade: [record.f32(36), record.f32(40)],
        lighting_origin,
        fade_scale: layout.has_fade_scale.then(|| record.f32(56)),
        directx_levels: layout
            .has_directx_levels
            .then(|| [record.u16(60), record.u16(62)]),
    })
}

/// Takes a count from the start of `rest`.
fn read_count(rest: &mut &[u8]) -> Result<usize, String> {
    let count = Record(take(rest, 1, 4)?).i32(0);
    usize::try_from(count).map_err(|_| format!("a count is {count}"))
}

fn take<'a>(rest: &mut &'a [u8], count: usize, size: usize) -> Result<&'a [u8], String> {
    let taken = count
        .checked_mul(size)
        .and_then(|length| rest.split_at_checked(length));
    let (taken, after) =
        taken.ok_or_else(|| format!("{count} elements of {size} bytes do not fit"))?;
    *rest = after;
    Ok(taken)
}
