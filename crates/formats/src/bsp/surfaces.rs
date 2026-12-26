//! What is drawn: planes, polygons, materials, displacements. `docs/formats/bsp-v20.md`,
//! sections 3, 4, 5, 9 and 17.

use std::ops::Range;

use super::light::{FaceLight, Source, read_face_light};
use super::lumps::{self, Lumps};
use super::{coordinate, finite, index, optional_index, point, range};
use crate::GamePath;
use crate::record::Record;
use crate::warnings::Warnings;

/// Coordinates of Source maps normally stay within this distance on each axis.
const USUAL_COORDINATE: f32 = 16384.0;

/// The longest name of a material, twice over what the game allows.
const MAX_NAME: usize = 256;

/// All points with `normal · p = distance`. The normal has length 1, give or take a reported error.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub normal: [f32; 3],
    pub distance: f32,
}

#[derive(Debug)]
pub struct Face {
    /// Its normal looks to the visible side.
    pub plane: usize,
    pub is_on_node: bool,
    /// Place in `Map::polygons`: a convex polygon, clockwise when seen from its visible side.
    /// Empty if the polygon is damaged, at least 3 vertices otherwise.
    pub polygon: Range<usize>,
    /// Place in `Map::triangles`, a whole number of triangles. `None`: any triangles will do.
    pub triangles: Option<Range<usize>>,
    /// `None`: must not be drawn.
    pub texture_info: Option<usize>,
    pub displacement: Option<usize>,
    /// Related to fog in water, exact meaning unknown.
    pub fog_volume: i16,
    pub light: Option<FaceLight>,
    pub area: f32,
    pub smoothing_groups: u32,
}

#[derive(Debug)]
pub struct TextureInfo {
    /// For s and t: x, y, z, shift. The result is in texels.
    pub texture: [[f32; 4]; 2],
    /// The same for the lightmap. The result is in luxels.
    pub lightmap: [[f32; 4]; 2],
    /// `SURF_` bits.
    pub flags: u32,
    pub data: usize,
}

impl TextureInfo {
    /// SURF_BUMPLIGHT: the face has separate light for three directions.
    pub fn has_directed_light(&self) -> bool {
        self.flags & 0x800 != 0
    }
}

#[derive(Debug)]
pub struct TextureData {
    pub reflectivity: [f32; 3],
    /// Place of the name in the text with names.
    pub(super) name: Range<usize>,
    /// Width and height. `None`: damaged, the texture itself knows them.
    pub size: Option<[u32; 2]>,
    /// Raw `view_width` and `view_height`.
    pub view_size: [i32; 2],
}

#[derive(Debug)]
pub struct Displacement {
    /// The corner of the face where the grid starts.
    pub start: [f32; 3],
    /// 2, 3 or 4. The grid has `2^power + 1` vertices on each side.
    pub power: u32,
    /// Always has 4 vertices.
    pub face: usize,
    /// Place in `Map::displacement_vertices`, row by row. A row goes from the starting corner to the
    /// one before it in the polygon, the next rows follow towards the one after it.
    pub vertices: Range<usize>,
    /// Place in `Map::displacement_triangles`.
    pub triangles: Range<usize>,
    pub contents: u32,
    pub smoothing_angle: f32,
    /// Raw, meaning unknown.
    pub min_tessellation: i32,
    /// Raw data about 4 sides and 4 corners, layout unknown.
    pub neighbours: [u8; 88],
    /// Raw, use unknown.
    pub allowed_vertices: [u32; 10],
}

#[derive(Debug, Clone, Copy)]
pub struct DisplacementVertex {
    /// The vertex is moved from the flat face by `direction * distance`. Not always of length 1:
    /// some maps keep the whole way here.
    pub direction: [f32; 3],
    pub distance: f32,
    /// Share of the second texture, from 0 to 255.
    pub alpha: f32,
}

#[derive(Debug)]
pub struct Cubemap {
    pub origin: [i32; 3],
    /// Side in pixels.
    pub side: u32,
}

/// A sticker on walls.
#[derive(Debug)]
pub struct Overlay {
    pub id: i32,
    pub texture_info: Option<usize>,
    pub faces: Vec<usize>,
    pub render_order: u8,
    pub u: [f32; 2],
    pub v: [f32; 2],
    /// Four corners in the plane of the overlay. The z of the first three is the U axis, that of
    /// the last is 1 if the V axis is turned around.
    pub corners: [[f32; 3]; 4],
    pub origin: [f32; 3],
    pub normal: [f32; 3],
}

pub fn read_planes(lumps: &mut Lumps, warnings: &mut Warnings) -> Result<Vec<Plane>, String> {
    lumps.array(lumps::PLANES, |number, record| {
        let normal = record.vec3(0);
        finite(&normal)?;
        let length = normal.iter().map(|n| n * n).sum::<f32>().sqrt();
        if length == 0.0 {
            return Err("its normal is zero".to_owned());
        }
        if (length - 1.0).abs() > 0.01 {
            warnings.add("planes with a normal of wrong length", || {
                format!("{number}, length {length}")
            });
        }
        let distance = coordinate(record.f32(12))?;
        Ok(Plane { normal, distance })
    })
}

pub fn read_vertices(lumps: &mut Lumps, warnings: &mut Warnings) -> Result<Vec<[f32; 3]>, String> {
    lumps.array(lumps::VERTEXES, |number, record| {
        let vertex = point(record.vec3(0))?;
        if vertex.iter().any(|value| value.abs() > USUAL_COORDINATE) {
            warnings.add("vertices outside the usual size of a map", || {
                format!("{number} at {vertex:?}")
            });
        }
        Ok(vertex)
    })
}

/// SURFEDGES with the direction applied: numbers of the first and the second vertex.
pub fn read_directed_edges(lumps: &mut Lumps, vertices: usize) -> Result<Vec<[u16; 2]>, String> {
    let edges = lumps.array(lumps::EDGES, |_, record| {
        let edge = [record.u16(0), record.u16(2)];
        for vertex in edge {
            index(vertex, lumps::VERTEXES, vertices)?;
        }
        Ok(edge)
    })?;
    lumps.array(lumps::SURFEDGES, |_, record| {
        let value = record.i32(0);
        let [a, b] = edges[index(value.unsigned_abs(), lumps::EDGES, edges.len())?];
        Ok(if value < 0 { [b, a] } else { [a, b] })
    })
}

/// Returns the textures and the text with their names.
pub fn read_texture_data(
    lumps: &mut Lumps,
    warnings: &mut Warnings,
) -> Result<(Vec<TextureData>, Vec<u8>), String> {
    let text = lumps.get(lumps::TEXDATA_STRING_DATA)?.into_owned();
    let names = lumps.array(lumps::TEXDATA_STRING_TABLE, |_, record| {
        let start = index(record.i32(0), lumps::TEXDATA_STRING_DATA, text.len())?;
        let length = text[start..]
            .iter()
            .take(MAX_NAME)
            .position(|&byte| byte == 0)
            .ok_or("the name of a material is cut off or too long")?;
        Ok(start..start + length)
    })?;
    let textures = lumps.array(lumps::TEXDATA, |number, record| {
        let name = index(record.i32(12), lumps::TEXDATA_STRING_TABLE, names.len())?;
        let name = names[name].clone();
        if let Err(reason) = material(&text[name.clone()]) {
            warnings.add("materials with unusable names", || reason);
        }
        let size = [16, 20].map(|at| u32::try_from(record.i32(at)).unwrap_or(0));
        let is_valid = !size.contains(&0);
        if !is_valid {
            warnings.add("textures without a size", || number.to_string());
        }
        Ok(TextureData {
            reflectivity: record.vec3(0),
            name,
            size: is_valid.then_some(size),
            view_size: [record.i32(24), record.i32(28)],
        })
    })?;
    Ok((textures, text))
}

pub fn material(name: &[u8]) -> Result<GamePath, String> {
    // Checked alone first: in front of an absolute name the folder would hide the problem.
    GamePath::new(name)?;
    GamePath::new([b"materials/", name, b".vmt"].concat())
}

pub fn read_texture_infos(
    lumps: &mut Lumps,
    texture_data: usize,
) -> Result<Vec<TextureInfo>, String> {
    lumps.array(lumps::TEXINFO, |_, record| {
        let vectors =
            |at: usize| [at, at + 16].map(|at| [0, 4, 8, 12].map(|offset| record.f32(at + offset)));
        let (texture, lightmap) = (vectors(0), vectors(32));
        finite(texture.as_flattened())?;
        finite(lightmap.as_flattened())?;
        Ok(TextureInfo {
            texture,
            lightmap,
            flags: record.u32(64),
            data: index(record.i32(68), lumps::TEXDATA, texture_data)?,
        })
    })
}

/// Returns the faces and the corners of their triangles.
pub fn read_faces(
    lumps: &mut Lumps,
    source: &Source,
    planes: &[Plane],
    edges: &[[u16; 2]],
    texture_infos: &[TextureInfo],
    warnings: &mut Warnings,
) -> Result<(Vec<Face>, Vec<u16>), String> {
    // The kind, the first corner and their number. The rest is about PRIMVERTS, which are not used.
    let primitives = lumps.array(lumps::PRIMITIVES, |_, record| {
        Ok([0, 2, 4].map(|at| record.u16(at)))
    })?;
    let triangles = lumps.array(lumps::PRIMINDICES, |_, record| Ok(record.u16(0)))?;
    let light = source.light.map_or(0, |lump| lumps.length(lump));
    let displacements = lumps.count(lumps::DISPINFO);
    // Nothing reads this lump: its other numbers belong to longer tables that no map has.
    let original_faces = lumps.length(lumps::ORIGINALFACES) / 56;
    let faces = lumps.array(source.faces, |number, record| {
        let sides = record.i16(8);
        if sides < 3 {
            return Err(format!("it has {sides} edges"));
        }
        let mut polygon = range(record.i32(4), sides, lumps::SURFEDGES, edges.len())?;
        let loop_edges = &edges[polygon.clone()];
        let next = loop_edges.iter().cycle().skip(1);
        if loop_edges.iter().zip(next).any(|(a, b)| a[1] != b[0]) {
            warnings.add("skipped faces whose edges do not join", || {
                format!("{number} of {}", source.faces)
            });
            polygon = 0..0;
        }
        let own_triangles =
            read_triangles(record, sides, &primitives, &triangles).unwrap_or_else(|reason| {
                warnings.add("faces without their own triangles", || {
                    format!("{number}: {reason}")
                });
                None
            });

        let texture_info = optional_index(record.i16(10), lumps::TEXINFO, texture_infos.len())?;
        let displacement = optional_index(record.i16(12), lumps::DISPINFO, displacements)?;
        let is_directed = texture_info.is_some_and(|n| texture_infos[n].has_directed_light());
        let face_light =
            read_face_light(record, is_directed, displacement.is_some(), light, warnings)
                .unwrap_or_else(|reason| {
                    warnings.add("faces without their baked light", || {
                        format!("{number}: {reason}")
                    });
                    None
                });
        if optional_index(record.i32(44), lumps::ORIGINALFACES, original_faces).is_err() {
            warnings.add("faces with a wrong original face", || number.to_string());
        }
        Ok(Face {
            plane: index(record.u16(0), lumps::PLANES, planes.len())?,
            is_on_node: record.u8(3) != 0,
            polygon,
            triangles: own_triangles,
            texture_info,
            displacement,
            fog_volume: record.i16(14),
            light: face_light,
            area: record.f32(24),
            smoothing_groups: record.u32(52),
        })
    })?;
    Ok((faces, triangles))
}

/// The triangles that the compiler has made for a face. It does so where a corner lies on a
/// straight edge, which other triangles could leave out.
fn read_triangles(
    face: Record,
    sides: i16,
    primitives: &[[u16; 3]],
    triangles: &[u16],
) -> Result<Option<Range<usize>>, String> {
    let first = match face.u16(48) {
        0 => return Ok(None),
        1 => index(face.u16(50), lumps::PRIMITIVES, primitives.len())?,
        count => return Err(format!("it has {count} of {}", lumps::PRIMITIVES)),
    };
    let [kind, first, count] = primitives[first];
    if kind != 0 {
        return Err(format!("kind {kind} is unknown"));
    }
    if count == 0 || count % 3 != 0 {
        return Err(format!("{count} corners make no triangles"));
    }
    let range = range(first, count, lumps::PRIMINDICES, triangles.len())?;
    let is_wrong = |corner: &&u16| i32::from(**corner) >= i32::from(sides);
    if let Some(corner) = triangles[range.clone()].iter().find(is_wrong) {
        return Err(format!("corner {corner} of {sides}"));
    }
    Ok(Some(range))
}

pub fn read_displacement_vertices(lumps: &mut Lumps) -> Result<Vec<DisplacementVertex>, String> {
    lumps.array(lumps::DISP_VERTS, |_, record| {
        Ok(DisplacementVertex {
            direction: record.vec3(0),
            distance: record.f32(12),
            alpha: record.f32(16).clamp(0.0, 255.0),
        })
    })
}

/// A damaged displacement is left out, the rest of the map stays usable.
pub fn read_displacements(
    lumps: &mut Lumps,
    faces: &[Face],
    corners: impl Fn(&Face) -> Vec<[f32; 3]>,
    vertices: &[DisplacementVertex],
    triangles: usize,
    warnings: &mut Warnings,
) -> Result<Vec<Option<Displacement>>, String> {
    /// From the start to the nearest corner. A map of Half-Life 2 has 1.09.
    const FAR: f32 = 2.0;
    lumps.array(lumps::DISPINFO, |number, record| {
        let read = read_displacement(record, number, faces, vertices, triangles);
        let displacement = match read {
            Ok(displacement) => displacement,
            Err(reason) => {
                warnings.add("skipped displacements", || format!("{number}: {reason}"));
                return Ok(None);
            }
        };
        let start = displacement.start;
        let is_near = |corner: &[f32; 3]| {
            let offset = [0, 1, 2].map(|axis| corner[axis] - start[axis]);
            offset.iter().map(|value| value * value).sum::<f32>() <= FAR * FAR
        };
        if !corners(&faces[displacement.face]).iter().any(is_near) {
            warnings.add("displacements that start at no corner", || {
                number.to_string()
            });
        }
        Ok(Some(displacement))
    })
}

fn read_displacement(
    record: Record,
    number: usize,
    faces: &[Face],
    vertices: &[DisplacementVertex],
    triangles: usize,
) -> Result<Displacement, String> {
    // Checked before it is used as an exponent.
    let power = match record.i32(20) {
        power @ 2..=4 => power as u32,
        power => return Err(format!("impossible power {power}")),
    };
    let side = 1_i64 << power;
    let vertex_range = range(
        record.i32(12),
        (side + 1) * (side + 1),
        lumps::DISP_VERTS,
        vertices.len(),
    )?;
    let triangles = range(record.i32(16), 2 * side * side, lumps::DISP_TRIS, triangles)?;
    let face_number = index(record.u16(36), lumps::FACES, faces.len())?;
    let face = &faces[face_number];
    // This also keeps two displacements from sharing a face.
    if face.displacement != Some(number) {
        return Err(format!("face {face_number} does not refer back to it"));
    }
    if face.polygon.len() != 4 {
        return Err(format!("face {face_number} does not have 4 usable corners"));
    }
    for vertex in &vertices[vertex_range.clone()] {
        point(vertex.direction)?;
        coordinate(vertex.distance)?;
        finite(&[vertex.alpha])?;
    }
    Ok(Displacement {
        start: point(record.vec3(0))?,
        power,
        face: face_number,
        vertices: vertex_range,
        triangles,
        contents: record.u32(32),
        smoothing_angle: record.f32(28),
        min_tessellation: record.i32(24),
        neighbours: record.bytes(48),
        allowed_vertices: std::array::from_fn(|index| record.u32(136 + index * 4)),
    })
}

pub fn read_cubemaps(lumps: &mut Lumps, warnings: &mut Warnings) -> Result<Vec<Cubemap>, String> {
    lumps.array(lumps::CUBEMAPS, |number, record| {
        let side = match record.i32(12) {
            size @ 1..=13 => 1 << (size - 1),
            size => {
                if size != 0 {
                    warnings.add("cubemaps of impossible size", || {
                        format!("{number}: {size}")
                    });
                }
                32
            }
        };
        let origin = [0, 4, 8].map(|at| record.i32(at));
        Ok(Cubemap { origin, side })
    })
}

/// Damaged overlays are left out.
pub fn read_overlays(
    lumps: &mut Lumps,
    texture_infos: usize,
    faces: usize,
    warnings: &mut Warnings,
) -> Result<Vec<Overlay>, String> {
    let overlays = lumps.array(lumps::OVERLAYS, |number, record| {
        let overlay = read_overlay(record, texture_infos, faces);
        if let Err(reason) = &overlay {
            warnings.add("skipped overlays", || format!("{number}: {reason}"));
        }
        Ok(overlay.ok())
    })?;
    Ok(overlays.into_iter().flatten().collect())
}

fn read_overlay(record: Record, texture_infos: usize, faces: usize) -> Result<Overlay, String> {
    const MAX_FACES: usize = 64;
    let packed = record.u16(6);
    let count = usize::from(packed & 0x3fff);
    if count > MAX_FACES {
        return Err(format!("it lies on {count} faces"));
    }
    let numbers = (0..count).map(|n| index(record.i32(8 + n * 4), lumps::FACES, faces));
    let overlay = Overlay {
        id: record.i32(0),
        texture_info: optional_index(record.i16(4), lumps::TEXINFO, texture_infos)?,
        faces: numbers.collect::<Result<_, _>>()?,
        render_order: (packed >> 14) as u8,
        u: [record.f32(264), record.f32(268)],
        v: [record.f32(272), record.f32(276)],
        corners: [280, 292, 304, 316].map(|at| record.vec3(at)),
        origin: point(record.vec3(328))?,
        normal: record.vec3(340),
    };
    finite(&overlay.u)?;
    finite(&overlay.v)?;
    finite(overlay.corners.as_flattened())?;
    finite(&overlay.normal)?;
    Ok(overlay)
}
