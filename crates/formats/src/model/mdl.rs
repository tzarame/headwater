//! What a model consists of. `docs/formats/models.md`, 3.1.

use super::face::{Shift, shifts};
use super::{MAX_LEVELS, MAX_RECORDS, count, header, placed, point, records, text};
use crate::keyvalues::{self, find_block, find_text};
use crate::record::Record;

const HEADER: usize = 240;
const END_OF_NOTES: usize = 320;
const MAX_COUNT: usize = 1024;
/// Marks models that never move. The vertices of others are not in their places until they follow
/// the bones.
const STATIC: u32 = 0x10;
/// Kind of a mesh.
const EYE: i32 = 1;
const MAX_EYES: usize = 16;

#[derive(Debug)]
pub struct Mdl {
    pub checksum: u32,
    /// The vertices are in their places already. Otherwise see [`Rig`](super::Rig).
    pub is_still: bool,
    /// The lowest and the highest corner of a box around the model, with some room to spare. Not
    /// exact, and unlike the vertices, if it is not still.
    pub bounds: [[f32; 3]; 2],
    /// Often the middle of the vertices. What the game uses it for is unknown.
    pub middle: [f32; 3],
    /// Names without folders and ending, as raw bytes.
    pub materials: Vec<Vec<u8>>,
    /// Where materials are looked up, in this order, below `materials/`.
    pub folders: Vec<Vec<u8>>,
    /// For each skin the number of the material in each place. The numbers are not checked:
    /// a wrong one costs only its material.
    pub skins: Vec<Vec<u16>>,
    pub parts: Vec<Part>,
    /// Kind of the surface, for the sound of steps. Empty if the file does not name one.
    pub surface: Vec<u8>,
    /// A KeyValues text, often empty. Doors name their sounds in it (`docs/formats/sound.md`, section 9).
    pub notes: Vec<u8>,
    /// How much it takes to break a thing that looks like this, if the file tells it.
    pub strength: Option<Strength>,
    pub warnings: Vec<String>,
}

/// `docs/behaviour/map-physics.md`, section 2.5.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strength {
    /// Name of a kind in `scripts/propdata.txt`, in lower case.
    pub kind: String,
    /// In place of that of the kind.
    pub health: Option<f64>,
    /// Damage and radius of the explosion when it breaks. 0 without one.
    pub blast: [f64; 2],
    pub fuel: Fuel,
    pub handling: Handling,
}

/// What happens to a thing in the hands of the player and when it is thrown, `physgun_interactions`:
/// `docs/behaviour/weapons.md`, section 4.6.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Handling {
    /// Thrown, it breaks as soon as it meets something.
    pub is_brittle: bool,
    /// Thrown, it leaves a splash of paint on what it meets first.
    pub splashes: bool,
    /// Thrown, it turns fast around its own z.
    pub spins: bool,
    /// Fast enough, it stays in the wall that it meets.
    pub sticks: bool,
    /// Those near by burn when it breaks.
    pub ignites: bool,
    /// How it is turned in the hands, against the look: pitch, yaw, roll in degrees.
    pub carried: Option<[f32; 3]>,
}

/// How a thing burns: `docs/behaviour/weapons.md`, section 6.8.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fuel {
    pub burns: bool,
    /// Explosions set it on fire in place of breaking it.
    pub resists_blasts: bool,
    /// It burns as soon as half of its health is gone.
    pub ignites_at_half: bool,
}

/// One of the variants is shown.
#[derive(Debug)]
pub struct Part {
    /// A single number chooses the variants of all parts, see [`Part::variant`].
    step: usize,
    pub variants: Vec<Variant>,
}

impl Part {
    /// Number of the variant that belongs to the number of a body. 0 if there are no variants.
    pub fn variant(&self, body: usize) -> usize {
        body / self.step % self.variants.len().max(1)
    }
}

#[derive(Debug)]
pub struct Variant {
    /// Number of the first vertex among those of the whole model.
    pub first_vertex: usize,
    pub meshes: Vec<Mesh>,
}

/// Where the picture of an iris lies on an eye. In the space of a bone, which the vertices of the
/// eye follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    /// Not checked.
    pub bone: usize,
    pub middle: [f32; 3],
    pub up: [f32; 3],
    /// The eye looks the other way.
    pub back: [f32; 3],
    /// How many times the picture fits into one unit.
    pub scale: f32,
}

#[derive(Debug)]
pub struct Mesh {
    /// Place in a skin. Not checked.
    pub slot: usize,
    /// Counted from the first vertex of the variant.
    pub first_vertex: usize,
    /// How many of its vertices each level of detail uses.
    pub vertices: [usize; MAX_LEVELS],
    /// `None` if the mesh is no eye, or if its data are damaged.
    pub eye: Option<Eye>,
    /// For the parts of a face. Empty if they are damaged.
    pub shifts: Vec<Shift>,
}

impl Mdl {
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let file = header(data, HEADER, b"IDST", 44..=48)?;
        let mut warnings = Vec::new();
        let (stated, length) = (i64::from(file.i32(76)), data.len() as i64);
        if stated > length {
            return Err(format!("{length} bytes are left of {stated}"));
        } else if stated < length {
            warnings.push(format!("it has {length} bytes instead of {stated}"));
        }
        let bounds = [point(file.vec3(104))?, point(file.vec3(116))?];
        if (0..3).any(|axis| bounds[0][axis] > bounds[1][axis]) {
            return Err(format!("its size is impossible: {bounds:?}"));
        }

        let table = |at: usize, what: &str| -> Result<(i32, i64), String> {
            count(file.i32(at), MAX_COUNT, what)?;
            Ok((file.i32(at), file.i32(at + 4).into()))
        };
        let (number, start) = table(204, "materials")?;
        let materials = placed(data, start, number, 64)?
            .map(|(place, record)| text(data, place + i64::from(record.i32(0))))
            .collect::<Result<_, _>>()?;
        let (number, start) = table(212, "folders of materials")?;
        let folders = records(data, start, number, 4)?
            .into_iter()
            .map(|record| text(data, record.i32(0).into()))
            .collect::<Result<_, _>>()?;
        let slots = count(file.i32(220), MAX_COUNT, "places for materials")?;
        let (number, start) = table(224, "skins")?;
        let skins = if slots == 0 {
            vec![Vec::new(); number as usize]
        } else {
            let row = |row: Record| (0..slots).map(|n| row.u16(2 * n)).collect();
            let rows = records(data, start, number, 2 * slots)?;
            rows.into_iter().map(row).collect()
        };

        let mut reader = Reader {
            data,
            records_left: MAX_RECORDS,
            vertices: 0,
            shifts_left: data.len(),
            stiff: None,
        };
        let (number, start) = table(232, "parts")?;
        let parts = placed(data, start, number, 16)?
            .map(|(place, part)| {
                Ok::<_, String>(Part {
                    step: usize::try_from(part.i32(8)).unwrap_or_default().max(1),
                    variants: reader.variants(part.i32(4), place + i64::from(part.i32(12)))?,
                })
            })
            .collect::<Result<_, _>>()?;
        if let Some(reason) = reader.stiff {
            warnings.push(format!("a part of its face does not move: {reason}"));
        }
        // Neither is needed to show it, so mistakes here cost only its sounds.
        let (surface, notes) = if data.len() >= END_OF_NOTES {
            let whole = crate::record::Record(data);
            let [start, length] = [312, 316].map(|at| usize::try_from(whole.i32(at)).unwrap_or(0));
            let notes = data.get(start..start.saturating_add(length));
            let notes = notes.unwrap_or_default().split(|byte| *byte == 0).next();
            let surface = text(data, whole.i32(308).into()).unwrap_or_default();
            (surface, notes.unwrap_or_default().to_vec())
        } else {
            Default::default()
        };
        Ok(Self {
            checksum: file.u32(8),
            is_still: file.u32(152) & STATIC != 0,
            bounds,
            middle: point(file.vec3(92))?,
            materials,
            folders,
            skins,
            parts,
            surface,
            notes,
            strength: read_strength(data).unwrap_or_else(|reason| {
                warnings.push(format!("nobody can break it: {reason}"));
                None
            }),
            warnings,
        })
    }
}

/// The text with more facts about the model. Few models have none.
fn read_strength(data: &[u8]) -> Result<Option<Strength>, String> {
    const PLACE: usize = 312;
    const LONGEST: i32 = 64 << 10;
    let Some(fields) = data.get(PLACE..PLACE + 8).map(Record) else {
        return Ok(None);
    };
    let (start, length) = (fields.i32(0), fields.i32(4));
    if start == 0 || length == 0 {
        return Ok(None);
    }
    if !(0..=LONGEST).contains(&length) {
        return Err(format!("its text has {length} bytes"));
    }
    let text = records(data, start.into(), length, 1)?;
    let text: Vec<_> = text.iter().map(|byte| byte.u8(0)).collect();
    let text = text.split(|&byte| byte == 0).next().unwrap_or_default();
    // Files with nothing but movements have something else there.
    if !text.starts_with(b"mdlkeyvalue") {
        return Ok(None);
    }
    let document = keyvalues::parse(text)?;
    let all = find_block(&document.pairs, "mdlkeyvalue");
    let words = all.and_then(|all| find_block(all, "physgun_interactions"));
    let does = |when: &str, what: &str| {
        let own = words.and_then(|words| find_text(words, when));
        own.is_some_and(|own| own.trim().eq_ignore_ascii_case(what))
    };
    let carried = words.and_then(|words| find_text(words, "preferred_carryangles"));
    let carried = carried.and_then(|text| {
        let numbers = text.split_whitespace().map(|n| n.parse::<f32>().ok());
        let numbers: Option<Vec<_>> = numbers.map(|n| n.filter(|n| n.is_finite())).collect();
        <[f32; 3]>::try_from(numbers?).ok()
    });
    let Some(block) = all.and_then(|all| find_block(all, "prop_data")) else {
        return Ok(None);
    };
    let number = |key: &str| {
        let number: Option<f64> = find_text(block, key)?.trim().parse().ok();
        number.filter(|number| number.is_finite())
    };
    let fire = all.and_then(|all| find_block(all, "fire_interactions"));
    let says = |key: &str, value: &str| {
        let text = fire.and_then(|fire| find_text(fire, key));
        text.is_some_and(|text| text.eq_ignore_ascii_case(value))
    };
    Ok(Some(Strength {
        kind: find_text(block, "base")
            .unwrap_or_default()
            .to_ascii_lowercase(),
        health: number("health"),
        blast: ["explosive_damage", "explosive_radius"]
            .map(|key| number(key).unwrap_or(0.0).max(0.0)),
        fuel: Fuel {
            burns: says("flammable", "yes"),
            resists_blasts: says("explosive_resist", "yes"),
            ignites_at_half: says("ignite", "halfhealth"),
        },
        handling: Handling {
            is_brittle: does("onfirstimpact", "break"),
            splashes: does("onfirstimpact", "paintsplat"),
            spins: does("onlaunch", "spin_zaxis"),
            sticks: does("onworldimpact", "stick"),
            ignites: does("onbreak", "explode_fire"),
            carried,
        },
    }))
}

struct Reader<'a> {
    data: &'a [u8],
    records_left: usize,
    /// Of all variants read so far.
    vertices: usize,
    /// Bytes, see [`shifts`].
    shifts_left: usize,
    /// Why a mesh has no shifts.
    stiff: Option<String>,
}

impl Reader<'_> {
    fn count(&mut self, value: i32, what: &str) -> Result<(), String> {
        let count = count(value, MAX_COUNT, what)?;
        let left = self.records_left.checked_sub(count);
        self.records_left = left.ok_or("it has too many parts")?;
        Ok(())
    }

    fn variants(&mut self, number: i32, start: i64) -> Result<Vec<Variant>, String> {
        self.count(number, "variants of one part")?;
        placed(self.data, start, number, 148)?
            .map(|(place, record)| {
                let vertices = count(record.i32(80), usize::MAX, "vertices")?;
                let first_vertex = self.vertices;
                self.vertices += vertices;
                self.count(record.i32(72), "meshes of one variant")?;
                let start = place + i64::from(record.i32(76));
                let meshes = placed(self.data, start, record.i32(72), 116)?;
                let eyes = eyes(self.data, place, record);
                let mesh = |(place, record): (i64, Record)| {
                    let mut counts = [0; MAX_LEVELS];
                    for (level, count_here) in counts.iter_mut().enumerate() {
                        *count_here = count(record.i32(52 + 4 * level), vertices, "vertices")?;
                    }
                    Ok(Mesh {
                        slot: count(record.i32(0), usize::MAX, "as a place of a material")?,
                        first_vertex: count(record.i32(12), vertices, "as the first vertex")?,
                        vertices: counts,
                        eye: usize::try_from(record.i32(28))
                            .ok()
                            .filter(|_| record.i32(24) == EYE)
                            .and_then(|number| *eyes.get(number)?),
                        shifts: shifts(self.data, place, record, &mut self.shifts_left)
                            .unwrap_or_else(|reason| {
                                self.stiff = Some(reason);
                                Vec::new()
                            }),
                    })
                };
                Ok(Variant {
                    first_vertex,
                    meshes: meshes.map(mesh).collect::<Result<_, String>>()?,
                })
            })
            .collect()
    }
}

/// The eyes of a variant, whose record starts at `place`. Damaged ones cost only their iris.
fn eyes(data: &[u8], place: i64, variant: Record) -> Vec<Option<Eye>> {
    let read = |record: Record| {
        let [middle, up, back] = [8, 28, 40].map(|at| point(record.vec3(at)).ok());
        let is_usable = |value: f32| value.is_finite() && value > 0.0;
        let (radius, scale) = (record.f32(24), record.f32(60));
        Some(Eye {
            bone: usize::try_from(record.i32(4)).ok()?,
            middle: middle?,
            up: up?,
            back: back?,
            scale: Some(scale).filter(|scale| is_usable(*scale) && is_usable(radius))?,
        })
    };
    let start = place + i64::from(variant.i32(104));
    let records = count(variant.i32(100), MAX_EYES, "eyes")
        .and_then(|_| records(data, start, variant.i32(100), 172));
    records.unwrap_or_default().into_iter().map(read).collect()
}
