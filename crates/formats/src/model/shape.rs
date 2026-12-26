//! Triangles of a model, put together from all three files. `docs/formats/models.md`, 3.3 and 3.4.

use std::collections::HashMap;
use std::ops::Range;

use super::face::{Shift, Shifted};
use super::mdl::{Eye, Mdl, Mesh};
use super::vvd::{Vertex, Vvd};
use super::{MAX_LEVELS, MAX_RECORDS, count, header, placed, records};
use crate::record::Record;
use crate::warnings::Warnings;

const HEADER: usize = 36;
/// The only kind of strip that is known: every three indices are a triangle.
const LIST: u8 = 1;
/// How much memory one model may take.
const MAX_BYTES: usize = 256 << 20;

/// A model at its most detailed level.
#[derive(Debug, Default)]
pub struct Shape {
    /// Number of the level: 0, or the first one that is not empty.
    pub level: usize,
    /// In the order of the VTX file, which the light of the vertices follows. No normal is zero.
    pub vertices: Vec<Vertex>,
    /// Seen from their visible side triangles go clockwise.
    pub indices: Vec<u32>,
    pub meshes: Vec<ShapeMesh>,
    /// How the face moves some vertices.
    pub shifts: Vec<Shift>,
    pub warnings: Vec<String>,
}

/// The part of a model with one material.
#[derive(Debug, PartialEq)]
pub struct ShapeMesh {
    /// Place in a skin. Not checked.
    pub slot: usize,
    /// Place in [`Shape::vertices`].
    pub vertices: Range<usize>,
    /// Place in [`Shape::indices`], three for each triangle.
    pub indices: Range<usize>,
    pub eye: Option<Eye>,
}

/// The checksum in a VTX file, to find the one that fits before it is used.
pub fn checksum(vtx: &[u8]) -> Result<u32, String> {
    // The version comes first, there is no signature.
    Ok(header(vtx, HEADER, b"", 7..=7)?.u32(16))
}

impl Shape {
    /// The variants that belong to the number of a body, 0 for the first of each part. Damaged
    /// meshes are left out.
    pub fn read(mdl: &Mdl, vvd: &Vvd, vtx: &[u8], body: usize) -> Result<Self, String> {
        checksum(vtx)?;
        let file = Record(vtx);
        let levels = count(file.i32(20), MAX_LEVELS, "levels of detail")?;
        if file.i32(28) as usize != mdl.parts.len() {
            return Err("its parts are not those of the .mdl".to_owned());
        }
        let mut reader = Reader {
            vtx,
            vvd,
            records_left: MAX_RECORDS,
            indices_left: vtx.len() / 2,
        };
        for level in 0..levels {
            let shape = reader.level(mdl, level, body)?;
            // A level without anything is lawful, one that only consists of damage is not.
            if !shape.indices.is_empty() {
                return Ok(shape);
            } else if let Some(warning) = shape.warnings.first() {
                return Err(warning.clone());
            }
        }
        Err("it has no triangles".to_owned())
    }

    /// See [`tangents`].
    pub fn tangents(&self) -> Vec<[f32; 4]> {
        tangents(&self.vertices, &self.indices)
    }

    /// Gives vertices without a normal the one of their triangles.
    fn fill_normals(&mut self) {
        let is_bare = |vertex: &Vertex| unit(vertex.normal).is_none();
        if !self.vertices.iter().any(is_bare) {
            return;
        }
        let mut sums = vec![[0.0; 3]; self.vertices.len()];
        for triangle in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|n| self.vertices[n as usize].position);
            let normal = cross(minus(c, a), minus(b, a));
            for number in triangle {
                let sum = &mut sums[*number as usize];
                *sum = plus(*sum, normal);
            }
        }
        for (vertex, sum) in self.vertices.iter_mut().zip(sums) {
            if is_bare(vertex) {
                vertex.normal = unit(sum).unwrap_or([0.0, 0.0, 1.0]);
            }
        }
    }
}

struct Reader<'a> {
    vtx: &'a [u8],
    vvd: &'a Vvd,
    records_left: usize,
    /// Groups may share their indices, so a small file could ask for any number of them. Those of the game
    /// share none.
    indices_left: usize,
}

impl<'a> Reader<'a> {
    /// Records that lie where a field of another record at `place` says.
    fn below(
        &mut self,
        place: i64,
        [count, offset]: [i32; 2],
        size: usize,
    ) -> Result<impl Iterator<Item = (i64, Record<'a>)> + use<'a>, String> {
        let left = usize::try_from(count)
            .ok()
            .and_then(|count| self.records_left.checked_sub(count));
        self.records_left = left.ok_or_else(|| format!("{count} records are too many"))?;
        placed(self.vtx, place + i64::from(offset), count, size)
    }

    fn level(&mut self, mdl: &Mdl, level: usize, body: usize) -> Result<Shape, String> {
        let mut shape = Shape {
            level,
            ..Shape::default()
        };
        let mut warnings = Warnings::default();
        let unlike = || "its variants or meshes are not those of the .mdl".to_owned();
        let file = Record(self.vtx);
        let parts = self.below(0, [file.i32(28), file.i32(32)], 8)?;
        for (part, (place, record)) in mdl.parts.iter().zip(parts) {
            let mut variants = self.below(place, [record.i32(0), record.i32(4)], 8)?;
            if record.i32(0) as usize != part.variants.len() {
                return Err(unlike());
            }
            let number = part.variant(body);
            let variant = part.variants.get(number).zip(variants.nth(number));
            let Some((variant, (place, record))) = variant else {
                continue;
            };
            let mut levels = self.below(place, [record.i32(0), record.i32(4)], 12)?;
            let (place, record) = levels.nth(level).ok_or("it lacks a level of detail")?;
            if record.i32(0) as usize != variant.meshes.len() {
                return Err(unlike());
            }
            let meshes = self.below(place, [record.i32(0), record.i32(4)], 9)?;
            for (number, (mesh, (place, record))) in variant.meshes.iter().zip(meshes).enumerate() {
                let first = variant.first_vertex + mesh.first_vertex;
                let groups = [record.i32(0), record.i32(4)];
                let (vertices, indices) = (shape.vertices.len(), shape.indices.len());
                match self.mesh(&mut shape, mesh, first, place, groups) {
                    Ok(numbers) => {
                        shape
                            .shifts
                            .extend(renumbered(&mesh.shifts, vertices, &numbers));
                        shape.meshes.push(ShapeMesh {
                            slot: mesh.slot,
                            vertices: vertices..shape.vertices.len(),
                            indices: indices..shape.indices.len(),
                            eye: mesh.eye,
                        });
                    }
                    Err(reason) => {
                        shape.vertices.truncate(vertices);
                        shape.indices.truncate(indices);
                        warnings.add("skipped meshes", || format!("{number}: {reason}"));
                    }
                }
            }
        }
        // On this level some meshes may be gone.
        shape.meshes.retain(|mesh| !mesh.indices.is_empty());
        shape.warnings = warnings.into_lines();
        shape.fill_normals();
        Ok(shape)
    }

    /// Adds the triangles of one mesh, whose vertices start at `first`. Returns the number that each
    /// added vertex has in the mesh.
    fn mesh(
        &mut self,
        shape: &mut Shape,
        mesh: &Mesh,
        first: usize,
        place: i64,
        groups: [i32; 2],
    ) -> Result<Vec<usize>, String> {
        let mut numbers = Vec::new();
        for (place, group) in self.below(place, groups, 25)? {
            let at = |field: usize| place + i64::from(group.i32(field));
            let vertices = records(self.vtx, at(4), group.i32(0), 9)?;
            let left = usize::try_from(group.i32(8)).ok();
            let left = left.and_then(|count| self.indices_left.checked_sub(count));
            self.indices_left = left.ok_or("its indices take more than the whole file")?;
            let indices = records(self.vtx, at(12), group.i32(8), 2)?;
            let strips = self.below(place, [group.i32(16), group.i32(20)], 27)?;

            let start = shape.vertices.len();
            reserve(shape, vertices.len(), 0)?;
            for vertex in &vertices {
                let number = usize::from(vertex.u16(4));
                let vertex = self.vvd.vertices.get(first + number);
                let vertex = vertex.filter(|_| number < mesh.vertices[shape.level]);
                shape
                    .vertices
                    .push(*vertex.ok_or_else(|| format!("it has no vertex {number}"))?);
                numbers.push(number);
            }
            for (_, strip) in strips {
                if strip.u8(18) != LIST {
                    return Err(format!("strips of kind {} are unknown", strip.u8(18)));
                }
                let range = usize::try_from(strip.i32(4))
                    .ok()
                    .zip(usize::try_from(strip.i32(0)).ok())
                    .and_then(|(first, count)| indices.get(first..first.checked_add(count)?));
                let range = range.ok_or("a strip has indices that do not exist")?;
                if range.len() % 3 != 0 {
                    return Err(format!("{} indices do not make triangles", range.len()));
                }
                reserve(shape, 0, range.len())?;
                for index in range {
                    let index = usize::from(index.u16(0));
                    if index >= vertices.len() {
                        return Err(format!("a triangle refers to vertex {index}"));
                    }
                    shape.indices.push((start + index) as u32);
                }
            }
        }
        Ok(numbers)
    }
}

/// The shifts of a mesh for the vertices of a shape. Those of the mesh start there at `first`, and
/// `numbers` tells which ones they are: some come several times, others never.
fn renumbered(shifts: &[Shift], first: usize, numbers: &[usize]) -> Vec<Shift> {
    if shifts.is_empty() {
        return Vec::new();
    }
    let mut places: HashMap<usize, Vec<u32>> = HashMap::new();
    for (place, number) in (first as u32..).zip(numbers) {
        places.entry(*number).or_default().push(place);
    }
    let vertices = |shift: &Shift| {
        let vertices = shift.vertices.iter().flat_map(|vertex| {
            let places = places.get(&(vertex.vertex as usize)).into_iter().flatten();
            places.map(|place| Shifted {
                vertex: *place,
                ..*vertex
            })
        });
        vertices.collect()
    };
    let shift = |shift: &Shift| Shift {
        shapes: shift.shapes,
        edges: shift.edges,
        vertices: vertices(shift),
    };
    shifts.iter().map(shift).collect()
}

fn reserve(shape: &Shape, vertices: usize, indices: usize) -> Result<(), String> {
    let vertices = (shape.vertices.len() + vertices) * size_of::<Vertex>();
    let indices = (shape.indices.len() + indices) * size_of::<u32>();
    if vertices + indices > MAX_BYTES {
        return Err(format!("it takes more than {MAX_BYTES} bytes"));
    }
    Ok(())
}

fn plus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|n| a[n] + b[n])
}

fn minus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|n| a[n] - b[n])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The same direction with length 1, `None` if there is no direction.
fn unit(a: [f32; 3]) -> Option<[f32; 3]> {
    let length = dot(a, a).sqrt();
    (length > 1e-6 && length.is_finite()).then(|| a.map(|value| value / length))
}

/// For normal maps: the direction in which u grows along the surface at each vertex. v grows
/// along `normal × tangent`, times the fourth number, 1 or -1.
/// The tangents in the files are useless (3.2).
pub fn tangents(vertices: &[Vertex], indices: &[u32]) -> Vec<[f32; 4]> {
    let mut sums = vec![[[0.0; 3]; 2]; vertices.len()];
    for triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(|n| vertices[n as usize]);
        let (ab, ac) = (minus(b.position, a.position), minus(c.position, a.position));
        let [u1, v1] = [b.uv[0] - a.uv[0], b.uv[1] - a.uv[1]];
        let [u2, v2] = [c.uv[0] - a.uv[0], c.uv[1] - a.uv[1]];
        // Triangles without any area in the picture say nothing. Larger ones count more.
        let side = (u1 * v2 - u2 * v1).signum() * f32::from(u1 * v2 != u2 * v1);
        let along_u = [0, 1, 2].map(|n| (ab[n] * v2 - ac[n] * v1) * side);
        let along_v = [0, 1, 2].map(|n| (ac[n] * u1 - ab[n] * u2) * side);
        for number in triangle {
            let [u, v] = &mut sums[*number as usize];
            (*u, *v) = (plus(*u, along_u), plus(*v, along_v));
        }
    }
    let tangent = |(vertex, [u, v]): (&Vertex, &[[f32; 3]; 2])| {
        let normal = vertex.normal;
        let along = dot(normal, *u);
        let flat = [0, 1, 2].map(|n| u[n] - normal[n] * along);
        // Of a direction along the normal only rounding errors are left.
        let flat = unit(flat).filter(|_| dot(flat, flat) > 1e-4 * dot(*u, *u));
        // Any direction on the surface will do if the picture gives none.
        let [x, y, z] = normal;
        let other = if x.abs() > 0.9 {
            [y, -x, 0.0]
        } else {
            [0.0, z, -y]
        };
        let [x, y, z] = flat.or(unit(other)).unwrap_or([1.0, 0.0, 0.0]);
        let is_mirrored = dot(cross(normal, [x, y, z]), *v) < 0.0;
        [x, y, z, if is_mirrored { -1.0 } else { 1.0 }]
    };
    vertices.iter().zip(&sums).map(tangent).collect()
}
