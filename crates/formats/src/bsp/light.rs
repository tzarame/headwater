//! Baked light, kept as it lies in the file. `docs/formats/bsp-v20.md`, sections 11 and 12.

use super::lumps::{self, Lump, Lumps};
use super::tree::Leaf;
use super::{finite, point, range};
use crate::record::Record;
use crate::warnings::Warnings;

/// Red, green, blue and the exponent, which is an `i8`.
/// Each color is multiplied by `2^exponent`. The result is linear and has no upper limit.
pub type Sample = [u8; 4];

const SAMPLE: usize = size_of::<Sample>();
const NO_STYLE: u8 = 255;
const MAX_SIDE: i32 = 256;
const MAX_DISPLACEMENT_SIDE: i32 = 1024;

/// Light of one face: `styles × maps × width × height` samples in `Map::light`. Those of one style
/// lie together, inside it those of one map, inside it those of one t.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceLight {
    /// Position of the first sample, in bytes.
    pub offset: usize,
    /// Kinds of lamps: 0 is constant light. 255 follows the last one in use.
    pub styles: [u8; 4],
    pub style_count: usize,
    /// 4 if there is separate light for three directions, after the light without any; 1 otherwise.
    pub maps: usize,
    /// Whether one average sample per style lies before `offset`, in reverse order of `styles`.
    pub has_averages: bool,
    /// Start of the lightmap on the face along s and t, in luxels.
    pub start: [i32; 2],
    /// Width and height in luxels.
    pub size: [usize; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct AmbientSample {
    /// One color per side of a cube. Which side is which is not confirmed yet.
    pub cube: [Sample; 6],
    /// From 0 at `mins` of the leaf to 255 at `maxs`, along each axis.
    pub position: [u8; 3],
}

/// What a lamp of the map is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LampKind {
    /// A piece of a surface that shines.
    Surface {
        /// Too weak to matter alone: [`AmbientSample`]s hold its light already.
        is_weak: bool,
    },
    Point,
    Spot,
    /// Shines from everywhere where the sky is seen against its direction.
    Sun,
    /// The light of the sky itself. [`AmbientSample`]s hold it already.
    Sky,
}

/// A lamp that the light of the map was made with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub kind: LampKind,
    pub place: [f32; 3],
    /// Red, green and blue, linear, where 1 leaves a texture as it is painted.
    pub power: [f32; 3],
    /// Where it shines, one unit long. Means nothing for [`LampKind::Point`] and [`LampKind::Sky`].
    pub direction: [f32; 3],
    /// 0 is constant light, see [`FaceLight::styles`].
    pub style: i32,
    /// A spot is as bright as it gets inside the angle with the first cosine and dark outside of
    /// the second one. Between them it fades with this exponent.
    pub inner: f32,
    pub outer: f32,
    pub exponent: f32,
    /// The light is divided by the sum of the first, the second times the distance and the third
    /// times its square. Zeros for all kinds but points and spots.
    pub falloff: [f32; 3],
}

/// The lumps to take faces and light from. They always belong together.
pub struct Source {
    pub is_hdr: bool,
    pub faces: Lump,
    pub light: Option<Lump>,
}

/// Ordinary light if there is any, HDR otherwise.
pub fn choose(lumps: &Lumps, warnings: &mut Warnings) -> Source {
    let has = |lump| lumps.length(lump) > 0;
    // Leaves and models use the same face numbers for both.
    let is_hdr_usable = !has(lumps::FACES) || !has(lumps::FACES_HDR) || {
        lumps.length(lumps::FACES) == lumps.length(lumps::FACES_HDR)
    };
    if has(lumps::FACES) && has(lumps::LIGHTING) {
        return Source {
            is_hdr: false,
            faces: lumps::FACES,
            light: Some(lumps::LIGHTING),
        };
    }
    let is_hdr = has(lumps::LIGHTING_HDR) && is_hdr_usable;
    let faces = if has(lumps::FACES_HDR) && (is_hdr || !has(lumps::FACES)) {
        lumps::FACES_HDR
    } else {
        lumps::FACES
    };
    if is_hdr {
        warnings.add("no ordinary light, HDR light is used", || faces.to_string());
    } else {
        warnings.add("no usable baked light", || faces.to_string());
    }
    Source {
        is_hdr,
        faces,
        light: is_hdr.then_some(lumps::LIGHTING_HDR),
    }
}

/// An error means that only this face has to be shown without light.
pub fn read_face_light(
    record: Record,
    is_directed: bool,
    is_displacement: bool,
    light: usize,
    warnings: &mut Warnings,
) -> Result<Option<FaceLight>, String> {
    let offset = record.i32(20);
    if offset == -1 || light == 0 {
        return Ok(None);
    }
    let offset = usize::try_from(offset).map_err(|_| format!("its place is {offset}"))?;

    let styles: [u8; 4] = record.bytes(16);
    let style_count = styles
        .iter()
        .position(|&style| style == NO_STYLE)
        .unwrap_or(styles.len());
    if styles[style_count..].iter().any(|&style| style != NO_STYLE) {
        warnings.add("faces with light styles after the last one", || {
            format!("{styles:?}")
        });
    }
    if style_count == 0 {
        return Ok(None);
    }

    let max = if is_displacement {
        MAX_DISPLACEMENT_SIDE
    } else {
        MAX_SIDE
    };
    let last = [record.i32(36), record.i32(40)];
    if last.iter().any(|last| !(0..max).contains(last)) {
        return Err(format!("the last luxel of its lightmap is {last:?}"));
    }
    let size = last.map(|last| last as usize + 1);

    let maps = if is_directed { 4 } else { 1 };
    // At most 4 × 4 × 1024 × 1024 samples.
    let length = SAMPLE * style_count * maps * size[0] * size[1];
    if offset as u64 + length as u64 > light as u64 {
        return Err(format!("{length} bytes from {offset} are not there"));
    }
    if offset % SAMPLE != 0 {
        warnings.add("faces with misaligned light", || offset.to_string());
    }
    let has_averages = offset >= SAMPLE * style_count;
    if !has_averages {
        warnings.add("faces without average light", || offset.to_string());
    }
    Ok(Some(FaceLight {
        offset,
        styles,
        style_count,
        maps,
        has_averages,
        start: [record.i32(28), record.i32(32)],
        size,
    }))
}

/// Reads the lamps that belong to the light of the faces. Damaged ones are left out.
pub fn read_lamps(
    lumps: &mut Lumps,
    source: &Source,
    warnings: &mut Warnings,
) -> Result<Vec<Lamp>, String> {
    const ELEMENT: usize = 88;
    let lump = if source.is_hdr {
        lumps::WORLDLIGHTS_HDR
    } else {
        lumps::WORLDLIGHTS
    };
    let data = lumps.get(lump)?;
    let (elements, rest) = data.as_chunks::<ELEMENT>();
    if !rest.is_empty() {
        warnings.add("lamps are not used", || {
            format!("the length {} of {lump} is wrong", data.len())
        });
        return Ok(Vec::new());
    }
    let mut lamps = Vec::with_capacity(elements.len());
    for (number, element) in elements.iter().enumerate() {
        match read_lamp(Record(element)) {
            Ok(lamp) => lamps.push(lamp),
            Err(reason) => warnings.add("skipped lamps", || format!("{number}: {reason}")),
        }
    }
    Ok(lamps)
}

fn read_lamp(record: Record) -> Result<Lamp, String> {
    const WEAK: i32 = 0x1;
    let kind = match record.i32(40) {
        0 => LampKind::Surface {
            is_weak: record.i32(76) & WEAK != 0,
        },
        1 => LampKind::Point,
        2 => LampKind::Spot,
        3 => LampKind::Sun,
        5 => LampKind::Sky,
        other => return Err(format!("its kind {other} is unknown")),
    };
    let lamp = Lamp {
        kind,
        place: point(record.vec3(0))?,
        power: record.vec3(12),
        direction: record.vec3(24),
        style: record.i32(44),
        inner: record.f32(48),
        outer: record.f32(52),
        exponent: record.f32(56),
        falloff: record.vec3(64),
    };
    finite(&lamp.power)?;
    finite(&lamp.direction)?;
    finite(&[lamp.inner, lamp.outer, lamp.exponent])?;
    finite(&lamp.falloff)?;
    let length: f32 = lamp.direction.iter().map(|value| value * value).sum();
    if !matches!(kind, LampKind::Point | LampKind::Sky) && (length - 1.0).abs() > 0.01 {
        return Err(format!("its direction is {:?}", lamp.direction));
    }
    Ok(lamp)
}

/// Reads light for models and gives each leaf its samples.
pub fn read_ambient(
    lumps: &mut Lumps,
    source: &Source,
    leaves: &mut [Leaf],
    warnings: &mut Warnings,
) -> Result<Vec<AmbientSample>, String> {
    const INDEX: usize = 4;
    const ELEMENT: usize = 28;
    if lumps.version == 19 {
        // One cube inside each leaf, which stands for its middle.
        let samples = lumps.array(lumps.leaves()?, |_, record| {
            Ok(AmbientSample {
                cube: std::array::from_fn(|side| record.bytes(30 + side * SAMPLE)),
                position: [128; 3],
            })
        })?;
        for (number, leaf) in leaves.iter_mut().enumerate() {
            leaf.ambient_samples = number..number + 1;
        }
        return Ok(samples);
    }
    let (index_lump, sample_lump) = if source.is_hdr {
        (
            lumps::LEAF_AMBIENT_INDEX_HDR,
            lumps::LEAF_AMBIENT_LIGHTING_HDR,
        )
    } else {
        (lumps::LEAF_AMBIENT_INDEX, lumps::LEAF_AMBIENT_LIGHTING)
    };
    let (index_length, length) = (lumps.length(index_lump), lumps.length(sample_lump));
    if length == 0 || length % ELEMENT != 0 || index_length != INDEX * leaves.len() {
        warnings.add("no usable light for models", || {
            format!(
                "{sample_lump} has {length} bytes, {index_lump} has {index_length} for {} leaves",
                leaves.len()
            )
        });
        return Ok(Vec::new());
    }

    let samples: Vec<_> = lumps
        .get(sample_lump)?
        .as_chunks::<ELEMENT>()
        .0
        .iter()
        .map(|element| {
            let record = Record(element);
            AmbientSample {
                cube: std::array::from_fn(|side| record.bytes(side * SAMPLE)),
                position: record.bytes(24),
            }
        })
        .collect();
    let index = lumps.get(index_lump)?;
    for (number, (leaf, entry)) in leaves
        .iter_mut()
        .zip(index.as_chunks::<INDEX>().0)
        .enumerate()
    {
        let entry = Record(entry);
        match range(entry.u16(2), entry.u16(0), sample_lump, samples.len()) {
            Ok(samples) => leaf.ambient_samples = samples,
            Err(reason) => warnings.add("leaves without their light for models", || {
                format!("{number}: {reason}")
            }),
        }
    }
    Ok(samples)
}
