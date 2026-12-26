//! Map files, VBSP versions 19 and 20. Rules: `docs/formats/bsp-v20.md`.
//!
//! Every reference between the parts of a [`Map`] is checked while it is read, so later code can
//! index without checks. Where the description calls something unknown, the raw data is kept.

mod entities;
mod light;
mod lumps;
mod static_props;
mod substances;
mod surfaces;
mod tree;
mod visibility;

use std::collections::BTreeMap;
use std::ops::Range;

pub use entities::Entity;
pub use light::{AmbientSample, FaceLight, Lamp, LampKind, Sample};
pub use static_props::{StaticProp, StaticProps};
pub use surfaces::{
    Cubemap, Displacement, DisplacementVertex, Face, Overlay, Plane, TextureData, TextureInfo,
};
pub use tree::{Bounds, Brush, BrushSide, Child, Leaf, Model, Node};
pub use visibility::{ClusterSet, Visibility};

use crate::GamePath;
use crate::pakfile::Pakfile;
use crate::substance::Substance;
use crate::warnings::Warnings;
pub(crate) use lumps::unpack;
use lumps::{Lump, Lumps};

#[derive(Debug)]
pub struct Map {
    /// Of its file, in lower case, without folder and extension. Whoever knows the file sets it.
    pub name: String,
    /// How many times the map was saved in the editor.
    pub revision: i32,

    pub planes: Vec<Plane>,
    pub vertices: Vec<[f32; 3]>,
    /// Numbers of vertices. Each face has a range here.
    pub polygons: Vec<u16>,
    /// Corners of ready triangles, counted inside the polygon of their face.
    pub triangles: Vec<u16>,
    pub faces: Vec<Face>,
    pub texture_infos: Vec<TextureInfo>,
    pub texture_data: Vec<TextureData>,
    texture_names: Vec<u8>,

    /// `None` for a damaged one. Its face must not be drawn either.
    pub displacements: Vec<Option<Displacement>>,
    pub displacement_vertices: Vec<DisplacementVertex>,
    /// Bits: 0x1 surface, 0x2 can be walked on, 0x4 can be built on, 0x8 and 0x10 surface property.
    pub displacement_triangles: Vec<u16>,

    /// Model 0 is the world and always exists.
    pub models: Vec<Model>,
    /// What models weigh, by their number, as far as the map tells it.
    pub substances: BTreeMap<usize, Substance>,
    pub brushes: Vec<Brush>,
    pub brush_sides: Vec<BrushSide>,
    /// Trees without cycles or shared parts.
    pub nodes: Vec<Node>,
    /// The longest way from the root of a model to a leaf, counted in nodes.
    pub tree_depth: usize,
    pub leaves: Vec<Leaf>,
    /// Numbers of faces. Each leaf has a range here.
    pub leaf_faces: Vec<u16>,
    /// Numbers of brushes. Each leaf has a range here.
    pub leaf_brushes: Vec<u16>,
    /// Without it everything is visible.
    pub visibility: Option<Visibility>,
    /// Raw LEAFWATERDATA: the height of the surface, the bottom, the number of the TEXINFO.
    pub leaf_water: Vec<[u8; 12]>,

    /// Whether the light comes from the HDR lumps.
    pub is_hdr: bool,
    /// Baked light as 4-byte samples. Each lit face has a place here.
    pub light: Vec<u8>,
    pub ambient_samples: Vec<AmbientSample>,
    pub lamps: Vec<Lamp>,

    pub static_props: StaticProps,
    pub cubemaps: Vec<Cubemap>,
    pub overlays: Vec<Overlay>,
    pub entities: Vec<Entity>,
    pub embedded: Pakfile,

    /// What is wrong with the map but did not stop the reading.
    pub warnings: Vec<String>,
}

impl Map {
    pub fn read(file: &[u8]) -> Result<Self, String> {
        let mut warnings = Warnings::default();
        let lumps = Lumps::read(file, &mut warnings)?;
        read_content(file, lumps, warnings)
            .map_err(|reason| format!("the map is damaged: {reason}"))
    }

    /// File of the material, `None` if its name is unusable.
    pub fn material(&self, texture: &TextureData) -> Option<GamePath> {
        surfaces::material(&self.texture_names[texture.name.clone()]).ok()
    }
}

fn read_content(file: &[u8], mut lumps: Lumps, mut warnings: Warnings) -> Result<Map, String> {
    let (lumps, warnings) = (&mut lumps, &mut warnings);

    let planes = surfaces::read_planes(lumps, warnings)?;
    let vertices = surfaces::read_vertices(lumps, warnings)?;
    let edges = surfaces::read_directed_edges(lumps, vertices.len())?;
    let (texture_data, texture_names) = surfaces::read_texture_data(lumps, warnings)?;
    let texture_infos = surfaces::read_texture_infos(lumps, texture_data.len())?;

    let source = light::choose(lumps, warnings);
    let light = match source.light {
        Some(lump) => lumps.get(lump)?.into_owned(),
        None => Vec::new(),
    };
    let (faces, triangles) =
        surfaces::read_faces(lumps, &source, &planes, &edges, &texture_infos, warnings)?;
    let polygons: Vec<_> = edges.iter().map(|edge| edge[0]).collect();

    let displacement_vertices = surfaces::read_displacement_vertices(lumps)?;
    let displacement_triangles = lumps.array(lumps::DISP_TRIS, |_, record| Ok(record.u16(0)))?;
    let displacements = surfaces::read_displacements(
        lumps,
        &faces,
        |face: &Face| {
            let polygon = &polygons[face.polygon.clone()];
            polygon.iter().map(|&n| vertices[usize::from(n)]).collect()
        },
        &displacement_vertices,
        displacement_triangles.len(),
        warnings,
    )?;

    let brush_sides = tree::read_brush_sides(lumps, planes.len(), texture_infos.len(), warnings)?;
    let brushes = tree::read_brushes(lumps, brush_sides.len(), warnings)?;
    let leaf_faces = tree::read_numbers(lumps, lumps::LEAFFACES, source.faces, faces.len())?;
    let leaf_brushes =
        tree::read_numbers(lumps, lumps::LEAFBRUSHES, lumps::BRUSHES, brushes.len())?;
    let leaf_water = tree::read_leaf_water(lumps, warnings)?;
    let visibility = Visibility::read(lumps.get(lumps::VISIBILITY)?.into_owned(), warnings);
    let mut leaves = tree::read_leaves(
        lumps,
        leaf_faces.len(),
        leaf_brushes.len(),
        leaf_water.len(),
        visibility.as_ref().map(Visibility::clusters),
        warnings,
    )?;
    let ambient_samples = light::read_ambient(lumps, &source, &mut leaves, warnings)?;
    let lamps = light::read_lamps(lumps, &source, warnings)?;
    let nodes = tree::read_nodes(lumps, planes.len(), leaves.len(), faces.len(), warnings)?;
    let models = tree::read_models(lumps, nodes.len(), leaves.len(), faces.len(), warnings)?;
    let tree_depth = tree::check(&models, &nodes)?;
    // A lump that cannot be unpacked is as good as none.
    let substances = lumps.get(lumps::PHYSCOLLIDE).unwrap_or_else(|reason| {
        warnings.add("the weights of models are not read", || reason);
        Default::default()
    });
    let substances = substances::read(&substances, models.len(), warnings);

    let static_props = StaticProps::read(file, lumps, leaves.len(), warnings);
    let cubemaps = surfaces::read_cubemaps(lumps, warnings)?;
    let overlays = surfaces::read_overlays(lumps, texture_infos.len(), faces.len(), warnings)?;
    let entities = entities::read(&lumps.get(lumps::ENTITIES)?, models.len(), warnings)?;
    let embedded = Pakfile::read(&lumps.get(lumps::PAKFILE)?, &mut lumps.left, warnings)
        .unwrap_or_else(|reason| {
            warnings.add("embedded files are not used", || reason);
            Pakfile::default()
        });

    Ok(Map {
        name: String::new(),
        revision: lumps.revision,
        planes,
        vertices,
        polygons,
        triangles,
        faces,
        texture_infos,
        texture_data,
        texture_names,
        displacements,
        displacement_vertices,
        displacement_triangles,
        models,
        substances,
        brushes,
        brush_sides,
        nodes,
        tree_depth,
        leaves,
        leaf_faces,
        leaf_brushes,
        visibility,
        leaf_water,
        is_hdr: source.is_hdr,
        light,
        ambient_samples,
        lamps,
        static_props,
        cubemaps,
        overlays,
        entities,
        embedded,
        warnings: std::mem::take(warnings).into_lines(),
    })
}

/// Checks a number of an element in a lump that has `count` of them.
fn index(value: impl Into<i64>, lump: Lump, count: usize) -> Result<usize, String> {
    let value = value.into();
    match usize::try_from(value) {
        Ok(index) if index < count => Ok(index),
        _ => Err(format!("refers to {value} of {lump}, which has {count}")),
    }
}

/// The same where -1 stands for "none".
fn optional_index(
    value: impl Into<i64>,
    lump: Lump,
    count: usize,
) -> Result<Option<usize>, String> {
    match value.into() {
        -1 => Ok(None),
        value => index(value, lump, count).map(Some),
    }
}

/// Checks a range of elements in a lump that has `count` of them.
fn range(
    first: impl Into<i64>,
    length: impl Into<i64>,
    lump: Lump,
    count: usize,
) -> Result<Range<usize>, String> {
    let (first, length) = (first.into(), length.into());
    // Both come from fields of at most 32 bits, so the sum cannot overflow.
    match (usize::try_from(first), usize::try_from(length)) {
        (Ok(start), Ok(length)) if start + length <= count => Ok(start..start + length),
        _ => Err(format!(
            "refers to {length} from {first} of {lump}, which has {count}"
        )),
    }
}

/// Checks a value that places something in the map.
fn coordinate(value: f32) -> Result<f32, String> {
    const MAX: f32 = 1e6;
    if value.is_finite() && value.abs() <= MAX {
        Ok(value)
    } else {
        Err(format!("impossible coordinate {value}"))
    }
}

fn point(values: [f32; 3]) -> Result<[f32; 3], String> {
    for value in values {
        coordinate(value)?;
    }
    Ok(values)
}

fn finite(values: &[f32]) -> Result<(), String> {
    match values.iter().find(|value| !value.is_finite()) {
        Some(value) => Err(format!("impossible number {value}")),
        None => Ok(()),
    }
}
