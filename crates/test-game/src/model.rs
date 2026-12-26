//! Writes models: MDL, VVD, VTX, PHY and VHV. Layout: `docs/formats/models.md`. Bones and what
//! moves them are in `rig`.
//!
//! Bytes whose meaning the description does not know are 0xEE, so that nobody relies on them.

use std::path::Path;

use std::ops::Range;

use crate::actor::{ACTOR, ACTRESS, actor};
use crate::rig::{self, PUPPET, PUPPET_MOVES, RigFile};
use crate::{GAME, write_file};

pub type Point = [f64; 3];

/// A model of the test game: a box with a picture on each side and two skins.
pub const CRATE: &str = "models/lantern/crate.mdl";
/// Another one: a gate that one can walk through, with a pane of glass in its upper part.
pub const GATE: &str = "models/lantern/gate.mdl";

/// The lowest and the highest corner of the crate.
pub const CRATE_SIZE: [Point; 2] = [[-16.0, -16.0, 0.0], [16.0, 16.0, 32.0]];

/// Units in a metre.
const METRE: f64 = 39.370_078_74;

/// A model before it is put into files. Tests may change any part of it.
#[derive(Clone)]
pub struct ModelFile {
    pub checksum: u32,
    /// Stands for the point that lights the model.
    pub middle: Point,
    /// Names without folders.
    pub materials: Vec<String>,
    pub folders: Vec<String>,
    pub skins: Vec<Vec<u16>>,
    pub meshes: Vec<MeshFile>,
    /// For each part its variants, for each of these its meshes. All together they are in order.
    pub parts: Vec<Vec<Range<usize>>>,
    /// Boxes that stop the player. Empty: there is no PHY file.
    pub bodies: Vec<[Point; 2]>,
    /// Kilograms, and what the block `prop_data` says. `docs/behaviour/map-physics.md`, 2.1 and 2.5.
    pub matter: Option<(f64, String)>,
    /// `None` for a model that never moves.
    pub rig: Option<RigFile>,
}

/// Boxes with one material.
#[derive(Clone)]
pub struct MeshFile {
    pub slot: i32,
    /// The lowest and the highest corner of each.
    pub boxes: Vec<[Point; 2]>,
    /// How many of them are left at the second level of detail.
    pub far: usize,
    /// Set if the mesh is an eye.
    pub eye: Option<EyeFile>,
}

/// Where an iris lies on an eye, in the space of a bone.
#[derive(Clone, Copy)]
pub struct EyeFile {
    pub bone: i32,
    pub middle: Point,
    pub up: Point,
    pub back: Point,
    pub radius: f64,
    /// Of the picture of the iris.
    pub width: f64,
}

pub fn crate_model() -> ModelFile {
    ModelFile {
        checksum: 0x1234_5678,
        middle: [0.0, 0.0, 16.0],
        materials: vec!["crate".into(), "crate_painted".into()],
        folders: vec!["models\\Lantern/".into()],
        skins: vec![vec![0], vec![1]],
        meshes: vec![MeshFile {
            slot: 0,
            boxes: vec![CRATE_SIZE],
            far: 1,
            eye: None,
        }],
        parts: vec![vec![0..1]],
        bodies: vec![CRATE_SIZE],
        matter: None,
        rig: None,
    }
}

/// Seen along x it has two posts, a beam above them at 96 and glass below the beam down to 80.
pub fn gate_model() -> ModelFile {
    let post = |y: f64| [[-4.0, y - 4.0, 0.0], [4.0, y + 4.0, 96.0]];
    let beam = [[-4.0, -36.0, 96.0], [4.0, 36.0, 104.0]];
    let glass = [[-1.0, -28.0, 80.0], [1.0, 28.0, 96.0]];
    ModelFile {
        checksum: 0x9abc_def0,
        middle: [0.0, 0.0, 50.0],
        // Both are in the second folder only.
        materials: vec!["pane".into(), "unused".into(), "iron".into()],
        folders: vec!["models/lantern/old/".into(), "models/lantern/".into()],
        skins: vec![vec![0, 2]],
        meshes: vec![
            MeshFile {
                slot: 1,
                boxes: vec![post(-32.0), beam, post(32.0)],
                far: 1,
                eye: None,
            },
            MeshFile {
                slot: 0,
                boxes: vec![glass],
                far: 0,
                eye: None,
            },
        ],
        parts: vec![vec![0..2]],
        bodies: vec![post(-32.0), beam, post(32.0), glass],
        matter: None,
        rig: None,
    }
}

/// Writes the models of the test game below the folder of the installed game.
pub fn write(root: &Path) {
    crate_model().write(root, CRATE);
    gate_model().write(root, GATE);
    rig::puppet().write(root, PUPPET);
    rig::puppet_moves().write(root, PUPPET_MOVES);
    actor().write(root, ACTOR);
    actor().write(root, ACTRESS);
}

const LEVELS: usize = 2;
const CORNERS: usize = 24;

struct Corner {
    position: Point,
    normal: Point,
    uv: [f64; 2],
}

/// Four corners for each side, clockwise from the upper left one of its picture.
fn corners([mins, maxs]: [Point; 2]) -> Vec<Corner> {
    let mut corners = Vec::new();
    for axis in 0..3 {
        for direction in [-1.0, 1.0] {
            let mut normal = [0.0; 3];
            normal[axis] = direction;
            let up = if axis == 2 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 0.0, 1.0]
            };
            let right = cross(up, normal);
            for [u, v] in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
                let position = [0, 1, 2].map(|n| {
                    let to = normal[n] + right[n] * (2.0 * u - 1.0) + up[n] * (1.0 - 2.0 * v);
                    (mins[n] + maxs[n]) / 2.0 + to * (maxs[n] - mins[n]) / 2.0
                });
                corners.push(Corner {
                    position,
                    normal,
                    uv: [u, v],
                });
            }
        }
    }
    corners
}

fn cross(a: Point, b: Point) -> Point {
    [0, 1, 2].map(|n| a[(n + 1) % 3] * b[(n + 2) % 3] - a[(n + 2) % 3] * b[(n + 1) % 3])
}

/// A file whose parts refer to each other.
pub struct Blob(pub Vec<u8>);

impl Blob {
    /// Adds bytes without a meaning and returns their place.
    pub fn reserve(&mut self, size: usize) -> usize {
        let place = self.0.len();
        self.0.resize(place + size, 0xee);
        place
    }

    pub fn put(&mut self, at: usize, bytes: &[u8]) {
        self.0[at..at + bytes.len()].copy_from_slice(bytes);
    }

    pub fn int(&mut self, at: usize, value: usize) {
        self.put(at, &(value as u32).to_le_bytes());
    }

    pub fn floats(&mut self, at: usize, values: &[f64]) {
        for (n, value) in values.iter().enumerate() {
            self.put(at + 4 * n, &(*value as f32).to_le_bytes());
        }
    }

    /// Reserves `count` records and writes their number and place into a record at `from`, whose
    /// start the place is counted from.
    pub fn table(&mut self, from: usize, field: usize, count: usize, size: usize) -> usize {
        let place = self.reserve(count * size);
        self.int(from + field, count);
        self.int(from + field + 4, place - from);
        place
    }

    pub fn text(&mut self, text: &str) -> usize {
        let place = self.0.len();
        self.0.extend(text.as_bytes());
        self.0.push(0);
        place
    }
}

impl ModelFile {
    /// Writes all files next to each other. `name` is the one that maps use.
    pub fn write(&self, root: &Path, name: &str) {
        let stem = root.join(GAME).join(name.strip_suffix(".mdl").unwrap());
        write_file(&stem.with_extension("mdl"), self.mdl());
        if !self.meshes.is_empty() {
            write_file(&stem.with_extension("vvd"), self.vvd());
            write_file(&stem.with_extension("dx90.vtx"), self.vtx());
        }
        let solids = self.rig.as_ref().map_or(0, |rig| rig.solids.len());
        if self.bodies.len() + solids > 0 {
            write_file(&stem.with_extension("phy"), self.phy());
        }
        if let Some(ani) = self.rig.as_ref().and_then(RigFile::ani) {
            write_file(&stem.with_extension("ani"), ani);
        }
    }

    pub fn mdl(&self) -> Vec<u8> {
        let mut file = Blob(Vec::new());
        file.reserve(408);
        file.put(0, b"IDST");
        file.int(4, 44);
        file.int(8, self.checksum as usize);
        file.put(12, &[0; 64]);
        file.put(12, b"lantern");
        file.floats(92, &self.middle);
        let boxes = self.meshes.iter().flat_map(|mesh| &mesh.boxes);
        let extreme = |corner: usize, pick: fn(f64, f64) -> f64| {
            let all = boxes.clone().map(|size| size[corner]);
            let extreme = all.reduce(|a, b| [0, 1, 2].map(|n| pick(a[n], b[n])));
            // A model with nothing but movements has none.
            extreme.unwrap_or_default()
        };
        // With some room to spare, like in the game.
        file.floats(104, &extreme(0, f64::min).map(|v| v - 0.25));
        file.floats(116, &extreme(1, f64::max).map(|v| v + 0.25));
        file.int(152, if self.rig.is_some() { 0 } else { 0x10 });

        let table = file.table(0, 204, self.materials.len(), 64);
        for (n, name) in self.materials.iter().enumerate() {
            let place = file.text(name);
            file.int(table + 64 * n, place - table - 64 * n);
        }
        let table = file.table(0, 212, self.folders.len(), 4);
        for (n, name) in self.folders.iter().enumerate() {
            let place = file.text(name);
            file.int(table + 4 * n, place);
        }
        file.int(220, self.skins[0].len());
        let table = file.table(0, 224, self.skins.len(), 2 * self.skins[0].len());
        for (n, number) in self.skins.iter().flatten().enumerate() {
            file.put(table + 2 * n, &number.to_le_bytes());
        }

        let parts = file.table(0, 232, self.parts.len(), 16);
        let mut first_of_variant = 0;
        let mut step = 1;
        for (n, variants) in self.parts.iter().enumerate() {
            let part = parts + 16 * n;
            let name = file.text("body");
            file.int(part, name - part);
            file.int(part + 8, step);
            step *= variants.len();
            let table = file.reserve(148 * variants.len());
            file.int(part + 4, variants.len());
            file.int(part + 12, table - part);
            for (n, meshes) in variants.iter().enumerate() {
                let variant = table + 148 * n;
                let meshes = &self.meshes[meshes.clone()];
                let vertices = meshes.iter().map(MeshFile::vertices).sum();
                file.put(variant, &[0; 64]);
                file.int(variant + 80, vertices);
                file.int(variant + 84, 48 * first_of_variant);
                file.int(variant + 88, 16 * first_of_variant);
                first_of_variant += vertices;
                add_meshes(&mut file, variant, meshes);
            }
        }
        if let Some(rig) = &self.rig {
            rig.add_to(&mut file);
        }
        let surface = file.text("wood");
        file.int(308, surface);
        let strength = self.matter.iter().map(|(_, strength)| strength.as_str());
        let keys = format!(
            "mdlkeyvalue\n{{\n{}}}\n",
            strength
                .map(|own| format!("prop_data {{\n{own}\n}}\n"))
                .collect::<String>()
        );
        let place = file.text(&keys);
        file.int(312, place);
        file.int(316, keys.len() + 1);
        file.int(76, file.0.len());
        file.0
    }

    /// What the second level of detail needs comes first, and a table tells the right order.
    pub fn vvd(&self) -> Vec<u8> {
        let mut vertices = Vec::new();
        // The number of the first box of each mesh.
        let first_box = |mesh: usize| -> usize {
            let before = self.meshes[..mesh].iter();
            before.map(|mesh| mesh.boxes.len()).sum()
        };
        // For each mesh its rows: first those for the second level.
        let mut rows = vec![Vec::new(); self.meshes.len()];
        for level in (0..LEVELS).rev() {
            for (number, (mesh, rows)) in self.meshes.iter().zip(&mut rows).enumerate() {
                let boxes = if level == 0 {
                    mesh.far..mesh.boxes.len()
                } else {
                    0..mesh.far
                };
                if !boxes.is_empty() {
                    rows.push([level, vertices.len(), CORNERS * boxes.len()]);
                    for own in boxes {
                        let number = first_box(number) + own;
                        let corners = corners(mesh.boxes[own]).into_iter();
                        vertices.extend(corners.map(|corner| (number, corner)));
                    }
                }
            }
        }
        let mut rows = rows.concat();
        // One group is in the right order already.
        if rows.len() == 1 {
            rows.clear();
        }

        let mut file = Blob(Vec::new());
        file.reserve(64);
        file.put(0, b"IDSV");
        file.int(4, 4);
        file.int(8, self.checksum as usize);
        file.int(12, LEVELS);
        let far: usize = self.meshes.iter().map(|mesh| CORNERS * mesh.far).sum();
        for level in 0..8 {
            file.int(
                16 + 4 * level,
                if level == 0 { vertices.len() } else { far },
            );
        }
        file.int(48, rows.len());
        for row in &rows {
            let at = file.reserve(12);
            row.iter()
                .enumerate()
                .for_each(|(n, value)| file.int(at + 4 * n, *value));
        }
        file.int(52, 64);
        let start = file.reserve(48 * vertices.len());
        file.int(56, start);
        for (n, (number, corner)) in vertices.iter().enumerate() {
            let at = start + 48 * n;
            let (mut position, mut normal) = (corner.position, corner.normal);
            file.floats(at, &[1.0, 0.0, 0.0]);
            file.put(at + 12, &[0, 0, 0, 1]);
            if let Some(rig) = &self.rig {
                let bones = &rig.follows[*number];
                for (n, (bone, share)) in bones.iter().enumerate() {
                    file.floats(at + 4 * n, &[*share]);
                    file.put(at + 12 + n, &[*bone as u8]);
                }
                file.put(at + 15, &[bones.len() as u8]);
                (position, normal) = rig.at_rest(bones[0].0, position, normal);
            }
            file.floats(at + 16, &position);
            file.floats(at + 28, &normal);
            file.floats(at + 40, &corner.uv);
        }
        // Tangents, which are useless in the game too.
        let start = file.reserve(16 * vertices.len());
        file.int(60, start);
        file.0
    }

    /// Vertices of each mesh go backwards, unlike in the other files.
    pub fn vtx(&self) -> Vec<u8> {
        let mut file = Blob(Vec::new());
        file.reserve(36);
        file.int(0, 7);
        file.int(16, self.checksum as usize);
        file.int(20, LEVELS);
        let parts = file.table(0, 28, self.parts.len(), 8);
        for (n, variants) in self.parts.iter().enumerate() {
            let table = file.table(parts + 8 * n, 0, variants.len(), 8);
            for (n, meshes) in variants.iter().enumerate() {
                let levels = file.table(table + 8 * n, 0, LEVELS, 12);
                for level in 0..LEVELS {
                    let at = levels + 12 * level;
                    file.floats(at + 8, &[20.0 * level as f64]);
                    add_triangles(&mut file, at, &self.meshes[meshes.clone()], level);
                }
            }
        }
        let end = file.reserve(8 * LEVELS);
        file.int(24, end);
        file.0
    }

    /// The bodies of a model that never moves are one solid without a name.
    pub fn phy(&self) -> Vec<u8> {
        let mut solids = vec![(String::new(), self.bodies.clone())];
        if let Some(rig) = &self.rig {
            solids = rig.solids.clone();
        }
        let mut file = Blob(Vec::new());
        file.reserve(16);
        file.int(0, 16);
        file.int(4, 0);
        file.int(8, solids.len());
        file.int(12, self.checksum as usize);
        for (_, bodies) in &solids {
            let size = file.reserve(4);
            let start = file.0.len();
            add_solid(&mut file, bodies);
            file.int(size, file.0.len() - start);
        }
        let mass = self
            .matter
            .iter()
            .map(|(mass, _)| format!("\"mass\" \"{mass:.6}\"\n"));
        let mass: String = mass.collect();
        let surface = self.rig.as_ref().map(|rig| &rig.surface[..]);
        let surface = surface.filter(|own| !own.is_empty()).unwrap_or("wood");
        let blocks = solids.iter().enumerate().map(|(n, (name, _))| {
            format!(
                "solid {{\n\"index\" \"{n}\"\n\"name\" \"{name}\"\n{mass}\"surfaceprop\" \"{surface}\"\n}}\n"
            )
        });
        let ties = self.rig.as_ref().map_or("", |rig| &rig.ties);
        file.text(&(blocks.collect::<String>() + ties + "editparams {\n}\n"));
        file.0
    }

    /// Light for the vertices of one placed model: the color of each at both levels of detail, in
    /// the order of [`Self::vtx`], by number of its mesh and place.
    pub fn vhv(&self, color: impl Fn(usize, Point) -> [u8; 3]) -> Vec<u8> {
        let mut records = Vec::new();
        for level in 0..LEVELS {
            for (n, mesh) in self.meshes.iter().enumerate() {
                let count = if level == 0 {
                    mesh.boxes.len()
                } else {
                    mesh.far
                };
                // Meshes without vertices are left out.
                if count > 0 {
                    let corners = mesh.boxes[..count].iter().copied().flat_map(corners);
                    let corners: Vec<_> = corners.collect();
                    let colors = corners.iter().rev().map(|corner| color(n, corner.position));
                    records.push((level, colors.collect::<Vec<_>>()));
                }
            }
        }
        let mut file = Blob(vec![0; 40]);
        file.int(0, 2);
        file.int(4, self.checksum as usize);
        file.int(8, 4);
        file.int(12, 4);
        file.int(16, records.iter().map(|record| record.1.len()).sum());
        file.int(20, records.len());
        let table = file.reserve(28 * records.len());
        for (n, (level, colors)) in records.iter().enumerate() {
            if n == 0 {
                file.0.resize(file.0.len().next_multiple_of(512), 0);
            }
            let at = table + 28 * n;
            file.int(at, *level);
            file.int(at + 4, colors.len());
            file.int(at + 8, file.0.len());
            file.put(at + 12, &[0; 16]);
            file.0
                .extend(colors.iter().flat_map(|[r, g, b]| [*b, *g, *r, 255]));
        }
        file.0.resize(file.0.len().next_multiple_of(512), 0);
        file.0
    }
}

impl MeshFile {
    fn vertices(&self) -> usize {
        CORNERS * self.boxes.len()
    }
}

/// The meshes of one variant of a MDL file.
fn add_meshes(file: &mut Blob, variant: usize, meshes: &[MeshFile]) {
    let table = file.table(variant, 72, meshes.len(), 116);
    let count = meshes.iter().filter(|mesh| mesh.eye.is_some()).count();
    let eyes = file.table(variant, 100, count, 172);
    let mut first = 0;
    let mut eye = 0;
    for (n, mesh) in meshes.iter().enumerate() {
        let at = table + 116 * n;
        file.int(at + 24, usize::from(mesh.eye.is_some()));
        if let Some(own) = mesh.eye {
            file.int(at + 28, eye);
            let record = eyes + 172 * eye;
            file.put(record + 4, &own.bone.to_le_bytes());
            file.floats(record + 8, &own.middle);
            file.floats(record + 24, &[own.radius]);
            file.floats(record + 28, &own.up);
            file.floats(record + 40, &own.back);
            file.floats(record + 60, &[1.0 / own.width]);
            eye += 1;
        }
        file.put(at, &mesh.slot.to_le_bytes());
        file.put(at + 4, &(variant as i32 - at as i32).to_le_bytes());
        file.int(at + 8, mesh.vertices());
        file.int(at + 12, first);
        for level in 0..8 {
            let count = if level == 0 {
                mesh.vertices()
            } else {
                CORNERS * mesh.far
            };
            file.int(at + 52 + 4 * level, count);
        }
        first += mesh.vertices();
    }
}

/// The triangles of one variant at one level of detail, for a VTX file.
fn add_triangles(file: &mut Blob, at: usize, meshes: &[MeshFile], level: usize) {
    let table = file.table(at, 0, meshes.len(), 9);
    for (n, mesh) in meshes.iter().enumerate() {
        let at = table + 9 * n;
        let boxes = if level == 0 {
            mesh.boxes.len()
        } else {
            mesh.far
        };
        let group = file.table(at, 0, usize::from(boxes > 0), 25);
        if boxes == 0 {
            continue;
        }
        let count = CORNERS * boxes;
        let vertices = file.table(group, 0, count, 9);
        for vertex in 0..count {
            let number = (count - 1 - vertex) as u16;
            file.put(vertices + 9 * vertex + 4, &number.to_le_bytes());
        }
        let indices = file.table(group, 8, 36 * boxes, 2);
        for side in 0..6 * boxes {
            for (corner, own) in [0, 1, 2, 0, 2, 3].into_iter().enumerate() {
                let index = (count - 1 - 4 * side - own) as u16;
                file.put(indices + 2 * (6 * side + corner), &index.to_le_bytes());
            }
        }
        let strip = file.table(group, 16, 1, 27);
        file.int(strip, 36 * boxes);
        file.int(strip + 4, 0);
        file.int(strip + 8, count);
        file.int(strip + 12, 0);
        file.put(strip + 18, &[1]);
        let gap = file.reserve(8);
        file.put(gap, &[0; 8]);
    }
}

/// Boxes that move as one piece, for a PHY file.
fn add_solid(file: &mut Blob, own: &[[Point; 2]]) {
    let start = file.reserve(28);
    file.put(start, b"VPHY");
    let form = file.reserve(48);
    file.put(form + 44, b"IVPS");

    // The last body is the hull of all others, which only the root of the tree has.
    let hull = own.iter().copied().reduce(|a, b| {
        let pick = |corner: usize, pick: fn(f64, f64) -> f64| {
            [0, 1, 2].map(|n| pick(a[corner][n], b[corner][n]))
        };
        [pick(0, f64::min), pick(1, f64::max)]
    });
    let mut boxes = own.to_vec();
    boxes.extend(hull.filter(|_| own.len() > 1));
    let size = 16 + 16 * 12;
    let bodies = file.reserve(size * boxes.len());
    let points = file.reserve(16 * 8 * boxes.len());
    for (n, [mins, maxs]) in boxes.iter().enumerate() {
        let at = bodies + size * n;
        file.int(at, points - at);
        file.int(at + 8, (1 + 12 + 8) << 8);
        file.int(at + 12, 12);
        for (triangle, corners) in TRIANGLES.iter().enumerate() {
            for (m, corner) in corners.iter().enumerate() {
                // The upper half is about neighbours.
                let value = 0x7eee_0000 | (8 * n + corner);
                file.int(at + 16 + 16 * triangle + 4 + 4 * m, value);
            }
        }
        for corner in 0..8 {
            let [x, y, z] = [0, 1, 2].map(|axis| [mins, maxs][corner >> axis & 1][axis]);
            let place = points + 16 * (8 * n + corner);
            file.floats(place, &[x / METRE, -z / METRE, y / METRE, 0.0]);
        }
    }
    let root = file.0.len();
    file.int(form + 32, root - form);
    let place = |n: usize| bodies + size * n;
    add_node(file, 0..own.len(), &place);
    if own.len() > 1 {
        let above = place(own.len()) as i32 - root as i32;
        file.put(root + 4, &above.to_le_bytes());
    }
    file.int(form + 28, (file.0.len() - form) << 8 | 0xee);
}

/// Of a box, whose corner `n` has its x, y and z from the bits 0, 1 and 2 of `n`.
/// Counterclockwise when seen from outside.
const TRIANGLES: [[usize; 3]; 12] = [
    [0, 4, 6],
    [0, 6, 2],
    [1, 3, 7],
    [1, 7, 5],
    [0, 1, 5],
    [0, 5, 4],
    [2, 6, 7],
    [2, 7, 3],
    [0, 2, 3],
    [0, 3, 1],
    [4, 5, 7],
    [4, 7, 6],
];

/// Adds a tree with these bodies at its ends.
fn add_node(file: &mut Blob, bodies: std::ops::Range<usize>, place: &impl Fn(usize) -> usize) {
    let node = file.reserve(28);
    file.put(node, &[0; 8]);
    if bodies.len() == 1 {
        let body = place(bodies.start) as i32 - node as i32;
        file.put(node + 4, &body.to_le_bytes());
        return;
    }
    let middle = bodies.start + bodies.len() / 2;
    add_node(file, bodies.start..middle, place);
    let second = file.0.len() - node;
    file.int(node, second);
    add_node(file, middle..bodies.end, place);
}
