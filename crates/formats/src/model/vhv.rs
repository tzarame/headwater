//! Baked light of the vertices of one placed model. `docs/formats/models.md`, section 7.

use std::ops::Range;

use super::{MAX_LEVELS, MAX_RECORDS, count, header, records};

const HEADER: usize = 40;

#[derive(Debug)]
pub struct Vhv {
    pub checksum: u32,
    /// Level of detail and colors of each mesh that has vertices there.
    meshes: Vec<(usize, Vec<[u8; 3]>)>,
}

impl Vhv {
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let file = header(data, HEADER, b"", 2..=2)?;
        count(file.i32(20), MAX_RECORDS, "meshes")?;
        // Records may share their colors, so a small file could ask for any amount of memory.
        let mut left = data.len();
        let mesh = |record: crate::record::Record| {
            let level = count(record.i32(0), MAX_LEVELS, "as a level of detail")?;
            let colors = records(data, record.i32(8).into(), record.i32(4), 4)?;
            left = left
                .checked_sub(4 * colors.len())
                .ok_or("its colors overlap")?;
            // Blue comes first.
            let color = |color: crate::record::Record| [color.u8(2), color.u8(1), color.u8(0)];
            Ok((level, colors.into_iter().map(color).collect()))
        };
        let meshes = records(data, HEADER as i64, file.i32(20), 28)?;
        Ok(Self {
            checksum: file.u32(4),
            meshes: meshes
                .into_iter()
                .map(mesh)
                .collect::<Result<_, String>>()?,
        })
    }

    /// Red, green and blue for each vertex of a [`Shape`](super::Shape), whose meshes have these
    /// vertices. `None` if the light was made for something else. How bright the numbers are is
    /// not certain.
    pub fn colors(
        &self,
        level: usize,
        meshes: impl Iterator<Item = Range<usize>>,
    ) -> Option<Vec<[u8; 3]>> {
        let own = self.meshes.iter().filter(|mesh| mesh.0 == level);
        let sizes = own.clone().map(|mesh| mesh.1.len());
        sizes
            .eq(meshes.map(|vertices| vertices.len()))
            .then(|| own.flat_map(|mesh| &mesh.1).copied().collect())
    }
}
