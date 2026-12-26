//! The vertices of a model. `docs/formats/models.md`, 3.2.

use super::{MAX_LEVELS, MAX_RECORDS, count, header, point, records};
use crate::record::Record;

const HEADER: usize = 64;
const VERTEX: usize = 48;
const TANGENT: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    /// Length 1, but a few in the files are zero, see [`Shape`](super::Shape).
    pub normal: [f32; 3],
    /// v goes down the picture.
    pub uv: [f32; 2],
    pub binding: Binding,
}

/// The bones that a vertex follows. Means nothing for models that never move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Binding {
    /// How much each counts, together 1.
    pub shares: [f32; 3],
    /// Not checked. 0 where the share is 0.
    pub bones: [u8; 3],
}

impl Binding {
    pub const ROOT: Self = Self {
        shares: [1.0, 0.0, 0.0],
        bones: [0; 3],
    };

    /// `docs/formats/animation.md`, 3.2. Damaged ones follow the first bone.
    fn read(vertex: Record) -> Self {
        let used = usize::from(vertex.u8(15));
        let mut binding = Self {
            shares: vertex.vec3(0),
            bones: vertex.bytes(12),
        };
        // The sum limits them from above. A single one can be a rounding error more than 1.
        let is_share = |share: &f32| *share >= 0.0;
        if !(1..=3).contains(&used) || !binding.shares[..used].iter().all(is_share) {
            return Self::ROOT;
        }
        binding.shares[used..].fill(0.0);
        binding.bones[used..].fill(0);
        let sum: f32 = binding.shares.iter().sum();
        if (sum - 1.0).abs() > 0.01 {
            return Self::ROOT;
        }
        binding
    }
}

#[derive(Debug)]
pub struct Vvd {
    pub checksum: u32,
    /// In the order that MDL and VTX count in.
    pub vertices: Vec<Vertex>,
}

impl Vvd {
    /// The tangents in the file are useless (3.2) and stay there.
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let file = header(data, HEADER, b"IDSV", 4..=4)?;
        let levels = count(file.i32(12), MAX_LEVELS, "levels of detail")?;
        let counts: [i32; MAX_LEVELS] = std::array::from_fn(|level| file.i32(16 + 4 * level));
        if levels == 0 || counts[..levels].windows(2).any(|pair| pair[0] < pair[1]) {
            return Err(format!(
                "its {levels} levels of detail have {counts:?} vertices"
            ));
        }
        let total = counts[0];
        records(data, file.i32(60).into(), total, TANGENT)?;
        let vertices = records(data, file.i32(56).into(), total, VERTEX)?
            .into_iter()
            .map(|record| {
                let vertex = Vertex {
                    position: point(record.vec3(16))?,
                    normal: point(record.vec3(28))?,
                    uv: [record.f32(40), record.f32(44)],
                    binding: Binding::read(record),
                };
                let [u, v] = vertex.uv;
                point([u, v, 0.0]).map(|_| vertex)
            })
            .collect::<Result<Vec<_>, _>>()?;

        count(file.i32(48), MAX_RECORDS, "rows in the table of order")?;
        let rows = records(data, file.i32(52).into(), file.i32(48), 12)?;
        Ok(Self {
            checksum: file.u32(8),
            vertices: if rows.is_empty() {
                vertices
            } else {
                let rows = rows.iter().map(|row| [row.i32(4), row.i32(8)]);
                in_order(&vertices, rows).ok_or("its table of order is wrong")?
            },
        })
    }
}

/// Puts ranges, given as first vertex and count, one after another. `None` unless each vertex
/// comes exactly once.
fn in_order(vertices: &[Vertex], rows: impl Iterator<Item = [i32; 2]>) -> Option<Vec<Vertex>> {
    let mut is_taken = vec![false; vertices.len()];
    let mut ordered = Vec::with_capacity(vertices.len());
    for row in rows {
        let [first, count] = row.map(usize::try_from);
        let range = first.ok()?..first.ok()?.checked_add(count.ok()?)?;
        let taken = is_taken.get_mut(range.clone())?;
        if taken.contains(&true) {
            return None;
        }
        taken.fill(true);
        ordered.extend(&vertices[range]);
    }
    (ordered.len() == vertices.len()).then_some(ordered)
}
