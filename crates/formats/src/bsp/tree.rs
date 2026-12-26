//! What is solid and what is where: models, brushes, nodes, leaves. `docs/formats/bsp-v20.md`,
//! sections 6, 7 and 10.

use std::ops::Range;

use super::lumps::{self, Lump, Lumps};
use super::{index, optional_index, point, range};
use crate::record::Record;
use crate::warnings::Warnings;

#[derive(Debug)]
pub struct Model {
    pub mins: [f32; 3],
    pub maxs: [f32; 3],
    /// Zero in every map of Half-Life 2, so nobody has to add it to the origin of the entity.
    pub origin: [f32; 3],
    pub root: Child,
    pub faces: Range<usize>,
}

/// A convex body: the points with `normal · p ≤ distance` for every side.
#[derive(Debug)]
pub struct Brush {
    /// Empty if the brush is damaged and must be ignored, at least 4 otherwise.
    pub sides: Range<usize>,
    /// `CONTENTS_` bits.
    pub contents: u32,
}

#[derive(Debug)]
pub struct BrushSide {
    /// Looks outwards.
    pub plane: usize,
    pub texture_info: Option<usize>,
    /// Added by the compiler for collisions, does not change the shape.
    pub is_bevel: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Child {
    Node(usize),
    Leaf(usize),
}

pub type Bounds = [[i16; 3]; 2];

#[derive(Debug)]
pub struct Node {
    pub plane: usize,
    /// First the side in front of the plane, then the one behind it.
    pub children: [Child; 2],
    /// `None`: damaged, the node must not be culled.
    pub bounds: Option<Bounds>,
    pub faces: Range<usize>,
    /// The common area of all leaves below, or -1.
    pub area: i16,
}

#[derive(Debug)]
pub struct Leaf {
    /// `CONTENTS_` bits.
    pub contents: u32,
    /// `None`: solid or unreachable, or the number is damaged. Always counts as visible.
    pub cluster: Option<usize>,
    pub area: u16,
    pub flags: u8,
    /// `None`: damaged, the leaf must not be culled.
    pub bounds: Option<Bounds>,
    /// Place in `Map::leaf_faces`.
    pub faces: Range<usize>,
    /// Place in `Map::leaf_brushes`.
    pub brushes: Range<usize>,
    /// Number in `Map::leaf_water`.
    pub water: Option<usize>,
    /// Place in `Map::ambient_samples`.
    pub ambient_samples: Range<usize>,
}

pub fn read_models(
    lumps: &mut Lumps,
    nodes: usize,
    leaves: usize,
    faces: usize,
    warnings: &mut Warnings,
) -> Result<Vec<Model>, String> {
    lumps.array(lumps::MODELS, |number, record| {
        let (mins, maxs) = (point(record.vec3(0))?, point(record.vec3(12))?);
        if (0..3).any(|axis| mins[axis] > maxs[axis]) {
            warnings.add("models with swapped bounds", || number.to_string());
        }
        let root = child(record.i32(36), nodes, leaves)?;
        if let Child::Leaf(leaf) = root {
            warnings.add("models without a tree, a leaf is used instead", || {
                format!("{number}, leaf {leaf}")
            });
        }
        Ok(Model {
            mins,
            maxs,
            origin: point(record.vec3(24))?,
            root,
            faces: range(record.i32(40), record.i32(44), lumps::FACES, faces)?,
        })
    })
}

pub fn read_brushes(
    lumps: &mut Lumps,
    sides: usize,
    warnings: &mut Warnings,
) -> Result<Vec<Brush>, String> {
    lumps.array(lumps::BRUSHES, |number, record| {
        let count = record.i32(4);
        let sides = if count < 4 {
            warnings.add("skipped brushes with less than 4 sides", || {
                number.to_string()
            });
            0..0
        } else {
            range(record.i32(0), count, lumps::BRUSHSIDES, sides)?
        };
        Ok(Brush {
            sides,
            contents: record.u32(8),
        })
    })
}

pub fn read_brush_sides(
    lumps: &mut Lumps,
    planes: usize,
    texture_infos: usize,
    warnings: &mut Warnings,
) -> Result<Vec<BrushSide>, String> {
    lumps.array(lumps::BRUSHSIDES, |number, record| {
        let bevel = record.u16(6);
        if bevel > 1 {
            warnings.add("brush sides with unknown bits in `bevel`", || {
                format!("{number}: {bevel:#x}")
            });
        }
        Ok(BrushSide {
            plane: index(record.u16(0), lumps::PLANES, planes)?,
            texture_info: optional_index(record.i16(2), lumps::TEXINFO, texture_infos)?,
            is_bevel: bevel & 0xff != 0,
        })
    })
}

/// LEAFFACES or LEAFBRUSHES: numbers of elements in `target`.
pub fn read_numbers(
    lumps: &mut Lumps,
    lump: Lump,
    target: Lump,
    count: usize,
) -> Result<Vec<u16>, String> {
    lumps.array(lump, |_, record| {
        index(record.u16(0), target, count)?;
        Ok(record.u16(0))
    })
}

pub fn read_leaf_water(
    lumps: &mut Lumps,
    warnings: &mut Warnings,
) -> Result<Vec<[u8; 12]>, String> {
    let data = lumps.get(lumps::LEAFWATERDATA)?;
    let (elements, rest) = data.as_chunks();
    if !rest.is_empty() {
        warnings.add("data about water is not used", || {
            format!("its length {} is wrong", data.len())
        });
        return Ok(Vec::new());
    }
    Ok(elements.to_owned())
}

pub fn read_leaves(
    lumps: &mut Lumps,
    leaf_faces: usize,
    leaf_brushes: usize,
    water: usize,
    clusters: Option<usize>,
    warnings: &mut Warnings,
) -> Result<Vec<Leaf>, String> {
    // Both layouts are the same up to byte 30.
    lumps.array(lumps.leaves()?, |number, record| {
        let cluster = usize::try_from(record.i16(4)).ok();
        // Without VISIBILITY there is nothing to compare with, and nobody uses the number.
        let is_known = |cluster: &usize| clusters.is_none_or(|count| *cluster < count);
        if cluster.is_some_and(|cluster| !is_known(&cluster)) {
            warnings.add("leaves with an unknown cluster", || number.to_string());
        }
        let area = record.u16(6);
        let water = optional_index(record.i16(28), lumps::LEAFWATERDATA, water);
        if water.is_err() {
            warnings.add("leaves without their data about water", || {
                number.to_string()
            });
        }
        Ok(Leaf {
            contents: record.u32(0),
            cluster: cluster.filter(is_known),
            area: area & 0x1ff,
            flags: (area >> 9) as u8,
            bounds: read_bounds(record, 8, || {
                warnings.add("leaves with swapped bounds", || number.to_string());
            }),
            faces: range(record.u16(20), record.u16(22), lumps::LEAFFACES, leaf_faces)?,
            brushes: range(
                record.u16(24),
                record.u16(26),
                lumps::LEAFBRUSHES,
                leaf_brushes,
            )?,
            water: water.unwrap_or(None),
            ambient_samples: 0..0,
        })
    })
}

pub fn read_nodes(
    lumps: &mut Lumps,
    planes: usize,
    leaves: usize,
    faces: usize,
    warnings: &mut Warnings,
) -> Result<Vec<Node>, String> {
    let nodes = lumps.count(lumps::NODES);
    lumps.array(lumps::NODES, |number, record| {
        Ok(Node {
            plane: index(record.i32(0), lumps::PLANES, planes)?,
            children: [
                child(record.i32(4), nodes, leaves)?,
                child(record.i32(8), nodes, leaves)?,
            ],
            bounds: read_bounds(record, 12, || {
                warnings.add("nodes with swapped bounds", || number.to_string());
            }),
            faces: range(record.u16(24), record.u16(26), lumps::FACES, faces)?,
            area: record.i16(28),
        })
    })
}

fn child(value: i32, nodes: usize, leaves: usize) -> Result<Child, String> {
    if value >= 0 {
        index(value, lumps::NODES, nodes).map(Child::Node)
    } else {
        index(-1 - value, lumps::LEAFS, leaves).map(Child::Leaf)
    }
}

fn read_bounds(record: Record, at: usize, report: impl FnOnce()) -> Option<Bounds> {
    let [mins, maxs] = [record.i16x3(at), record.i16x3(at + 6)];
    if (0..3).any(|axis| mins[axis] > maxs[axis]) {
        report();
        return None;
    }
    Some([mins, maxs])
}

/// Makes sure that every walk down from a model ends, and returns the length of the longest.
///
/// Each node is visited once, even if a damaged map has many models with the same tree.
pub fn check(models: &[Model], nodes: &[Node]) -> Result<usize, String> {
    // Number of nodes on the longest way down from each visited node, 0 for the others.
    let mut depths = vec![0_usize; nodes.len()];
    let mut has_parent = vec![false; nodes.len()];
    let mut deepest = 0;
    let mut visited = Vec::new();
    for model in models {
        let Child::Node(root) = model.root else {
            continue;
        };
        if depths[root] == 0 {
            visited.clear();
            visited.push(root);
            let mut next = 0;
            while let Some(&number) = visited.get(next) {
                next += 1;
                for child in nodes[number].children {
                    let Child::Node(child) = child else {
                        continue;
                    };
                    // A way back to the root is noticed when its children are met again.
                    if std::mem::replace(&mut has_parent[child], true) {
                        return Err(format!(
                            "the tree of {} meets node {child} twice",
                            lumps::NODES
                        ));
                    }
                    // Already visited: the root of an earlier model.
                    if depths[child] == 0 {
                        visited.push(child);
                    }
                }
            }
            // Children come after their parents, so backwards their depths are ready.
            for &number in visited.iter().rev() {
                let below = nodes[number].children.map(|child| match child {
                    Child::Node(child) => depths[child],
                    Child::Leaf(_) => 0,
                });
                depths[number] = 1 + below[0].max(below[1]);
            }
        }
        deepest = deepest.max(depths[root]);
    }
    Ok(deepest)
}
