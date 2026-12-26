//! The convex bodies that make a model solid. `docs/formats/models.md`, section 6, and
//! `docs/formats/animation.md`, section 8.

use super::{MAX_RECORDS, count, point, records};
use crate::keyvalues::{Pair, Value, find_text};
use crate::record::Record;
use crate::substance::{self, Substance};
use crate::warnings::Warnings;

const HEADER: usize = 16;
const MAX_SOLIDS: usize = 1024;
const NODE: usize = 28;
const BODY: usize = 16;
const TRIANGLE: usize = 16;
const POINT: usize = 16;
/// Bodies may share their triangles, so a small file could ask for any number of corners.
const MAX_CORNERS: usize = 1 << 20;

/// The file holds metres.
const UNITS: f32 = 39.370_08;

#[derive(Debug)]
pub struct Phy {
    pub checksum: u32,
    /// In the order of the file. Never empty, and at least one of them has bodies.
    pub solids: Vec<Solid>,
    /// How its solids hang together when it falls. They never form a circle.
    pub ties: Vec<Tie>,
    /// Those of them that stop each other then. `None`: all that no tie joins.
    pub pairs: Option<Vec<[usize; 2]>>,
    pub warnings: Vec<String>,
}

/// A piece that a thing breaks into. `docs/behaviour/map-physics.md`, 2.8.
#[derive(Clone, Debug, PartialEq)]
pub struct Break {
    /// Its file, from `models/` on and without an ending. Raw.
    pub model: String,
    /// From the place of the whole, along its axes.
    pub offset: [f64; 3],
    /// After so many seconds it is gone, 0: never.
    pub fades: f64,
    /// 0: nothing breaks it further.
    pub health: f64,
    /// How fast it flies away from the middle, in units a second.
    pub burst: f64,
    /// The player goes through it.
    pub is_debris: bool,
}

/// What a thing with this file of solids breaks into. The solids themselves are only passed over.
pub fn breaks(data: &[u8]) -> Result<Vec<Break>, String> {
    let header = Record(data.get(..HEADER).ok_or("it is too short")?);
    let mut rest = &data[HEADER..];
    for _ in 0..header.i32(8).max(0) {
        let (size, after) = rest.split_first_chunk().ok_or("its solids are cut")?;
        let size = usize::try_from(i32::from_le_bytes(*size)).ok();
        rest = size
            .and_then(|size| after.get(size..))
            .ok_or("a solid is cut")?;
    }
    let blocks = substance::blocks(rest, "break").0;
    let read = |block: &Vec<Pair>| {
        let numbers = |key: &str| {
            let text = find_text(block, key).unwrap_or_default();
            let numbers = text.split_whitespace().map(|n| n.parse::<f64>().ok());
            let numbers: Option<Vec<_>> = numbers.collect();
            numbers.filter(|all| all.iter().all(|n| n.is_finite()))
        };
        let number = |key| numbers(key)?.first().copied();
        let above_zero = |key| number(key).unwrap_or_default().max(0.0);
        let model = find_text(block, "model").or_else(|| find_text(block, "ragdoll"));
        Some(Break {
            model: model
                .map(str::trim)
                .filter(|name| !name.is_empty())?
                .to_owned(),
            offset: numbers("offset")
                .and_then(|all| all.try_into().ok())
                .unwrap_or_default(),
            fades: above_zero("fadetime"),
            health: above_zero("health"),
            burst: above_zero("burst"),
            is_debris: number("debris") != Some(0.0),
        })
    };
    Ok(blocks.iter().filter_map(read).collect())
}

/// A joint between two solids. `docs/behaviour/map-physics.md`, 3.8.
#[derive(Clone, Debug, PartialEq)]
pub struct Tie {
    /// Numbers of two solids that are there.
    pub parent: usize,
    pub child: usize,
    /// How far the child can turn around each of its axes from where it is at rest, in degrees.
    pub limits: [[f64; 2]; 3],
}

/// Something that moves as one piece.
#[derive(Debug)]
pub struct Solid {
    /// Often that of a bone. Raw, in lower case, empty if the file does not tell.
    pub name: Vec<u8>,
    /// Corners of convex bodies in the space of the model, or of the bone. A body can be flat.
    /// Empty if they are damaged.
    pub bodies: Vec<Vec<[f32; 3]>>,
    /// `None` if the file does not tell.
    pub substance: Option<Substance>,
}

impl Phy {
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let file = Record(data.get(..HEADER).ok_or("it is too short")?);
        let count = count(file.i32(8), MAX_SOLIDS, "solids")?;
        let mut warnings = Warnings::default();
        let mut solids = Vec::new();
        let mut corners_left = MAX_CORNERS;
        let mut rest = &data[HEADER..];
        for number in 0..count {
            let (size, after) = rest.split_first_chunk().ok_or("its solids are cut")?;
            let size = i32::from_le_bytes(*size);
            let solid = usize::try_from(size).ok();
            let solid = solid.and_then(|size| after.split_at_checked(size));
            let (solid, after) = solid.ok_or_else(|| format!("its body of {size} bytes is cut"))?;
            rest = after;
            let bodies = read_solid(solid, &mut corners_left, &mut warnings);
            solids.push(Solid {
                name: Vec::new(),
                bodies: bodies.unwrap_or_else(|reason| {
                    warnings.add("skipped solids", || format!("{number}: {reason}"));
                    Vec::new()
                }),
                substance: None,
            });
        }
        if solids.iter().all(|solid| solid.bodies.is_empty()) {
            let reasons = warnings.into_lines().join("; ");
            return Err(format!("it has no usable body. {reasons}"));
        }
        let (texts, problem) = substance::solids(rest);
        for (index, name, substance) in texts {
            if let Some(solid) = index.and_then(|index| solids.get_mut(index)) {
                solid.name = name.into_bytes();
                solid.substance = Some(substance);
            }
        }
        if let Some(reason) = problem {
            warnings.add("damaged texts about solids", || reason);
        }
        let ties = ties(rest, solids.len(), &mut warnings);
        Ok(Self {
            checksum: file.u32(12),
            ties,
            pairs: pairs(rest),
            solids,
            warnings: warnings.into_lines(),
        })
    }
}

/// Every block `ragdollconstraint` that makes sense.
fn ties(text: &[u8], solids: usize, warnings: &mut Warnings) -> Vec<Tie> {
    let mut ties = Vec::new();
    // For each solid one of those that hang together with it: the same for all of them.
    let mut groups: Vec<_> = (0..solids).collect();
    let blocks = substance::blocks(text, "ragdollconstraint").0;
    for (number, block) in blocks.iter().enumerate() {
        let tie = read_tie(block).filter(|tie| tie.parent.max(tie.child) < solids);
        let Some(tie) = tie else {
            warnings.add("skipped joints", || format!("{number} makes no sense"));
            continue;
        };
        let [parent, child] = [tie.parent, tie.child].map(|own| groups[own]);
        if parent == child {
            warnings.add("skipped joints", || format!("{number} closes a circle"));
            continue;
        }
        let others = groups.iter_mut().filter(|own| **own == child);
        others.for_each(|own| *own = parent);
        ties.push(tie);
    }
    ties
}

fn read_tie(block: &[Pair]) -> Option<Tie> {
    let text = |key: &str| find_text(block, key).map(str::trim);
    let end = |key| text(key)?.parse().ok();
    let limits = |keys: [&str; 2]| {
        let [min, max] = keys.map(|key| text(key)?.parse::<f64>().ok());
        let (min, max) = (min?, max?);
        (min <= max && (max - min).is_finite()).then_some([min, max])
    };
    Some(Tie {
        parent: end("parent")?,
        child: end("child")?,
        limits: [
            limits(["xmin", "xmax"])?,
            limits(["ymin", "ymax"])?,
            limits(["zmin", "zmax"])?,
        ],
    })
}

fn pairs(text: &[u8]) -> Option<Vec<[usize; 2]>> {
    let rules = substance::blocks(text, "collisionrules")
        .0
        .into_iter()
        .next()?;
    let pairs = rules.iter().filter_map(|pair| match &pair.value {
        Value::Text(text) if pair.key.eq_ignore_ascii_case("collisionpair") => {
            let (one, other) = text.split_once(',')?;
            Some([one.trim().parse().ok()?, other.trim().parse().ok()?])
        }
        _ => None,
    });
    Some(pairs.collect())
}

fn read_solid(
    solid: &[u8],
    corners_left: &mut usize,
    warnings: &mut Warnings,
) -> Result<Vec<Vec<[f32; 3]>>, String> {
    let form = if solid.starts_with(b"VPHY") {
        solid.get(28..).ok_or("its body is too short")?
    } else {
        solid
    };
    let start = Record(form.get(..48).ok_or("its body is too short")?);
    if start.bytes(44) != *b"IVPS" {
        return Err("its body is of an unknown kind".to_owned());
    }
    if (start.u32(28) >> 8) as usize != form.len() {
        return Err("its body has two different sizes".to_owned());
    }
    let mut bodies = Vec::new();
    for place in leaves(form, start.i32(32).into())? {
        match read_body(form, place, corners_left) {
            Ok(body) => bodies.push(body),
            Err(reason) => warnings.add("skipped bodies", || format!("at {place}: {reason}")),
        }
    }
    Ok(bodies)
}

/// Places of the bodies at the ends of the tree. Those above only wrap up what is below them, and
/// would close every doorway.
fn leaves(form: &[u8], root: i64) -> Result<Vec<i64>, String> {
    let mut is_seen = vec![false; form.len() / NODE + 1];
    let mut waiting = vec![root];
    let mut found = Vec::new();
    while let Some(place) = waiting.pop() {
        let node = records(form, place, 1, NODE)?[0];
        let number = usize::try_from(place - root).ok();
        let number = number.filter(|distance| distance % NODE == 0);
        let number = number.ok_or("a node of its tree is out of line")? / NODE;
        if std::mem::replace(&mut is_seen[number], true) {
            return Err("its tree has a circle".to_owned());
        }
        let (second, body) = (i64::from(node.i32(0)), i64::from(node.i32(4)));
        if second != 0 {
            waiting.extend([place + second, place + NODE as i64]);
        } else if body != 0 {
            found.push(place + body);
        }
        if found.len() > MAX_RECORDS {
            return Err("it has too many bodies".to_owned());
        }
    }
    Ok(found)
}

fn read_body(form: &[u8], place: i64, corners_left: &mut usize) -> Result<Vec<[f32; 3]>, String> {
    let body = records(form, place, 1, BODY)?[0];
    let points = place + i64::from(body.i32(0));
    let triangles = records(form, place + BODY as i64, body.i32(12), TRIANGLE)?;
    let left = corners_left.checked_sub(3 * triangles.len());
    *corners_left = left.ok_or("the file has too many triangles")?;
    let mut numbers: Vec<_> = triangles
        .iter()
        // The upper half tells about the neighbour.
        .flat_map(|triangle| [4, 8, 12].map(|at| triangle.u16(at)))
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    if numbers.len() < 3 {
        return Err("it has no corners".to_owned());
    }
    let corner = |number: u16| {
        let place = points + i64::from(number) * POINT as i64;
        let [x, y, z] = records(form, place, 1, POINT)?[0].vec3(0);
        // Another order of axes.
        point([x, z, -y].map(|value| value * UNITS))
    };
    numbers.into_iter().map(corner).collect()
}
