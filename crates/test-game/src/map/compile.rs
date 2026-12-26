//! Turns bodies into the lumps of a map: planes, polygons, the tree, light and so on.

use super::shape::{Plane, Point, bounds, clip, corners, cuboid, dot, middle, polygon};
use super::{Body, SURF_WARP};

const SOLID: u32 = 0x1;
const WATER: u32 = 0x20;
const SURF_NODRAW: u32 = 0x80;
const SURF_NOLIGHT: u32 = 0x400;
const SURF_BUMPLIGHT: u32 = 0x800;

/// Light for models in every open leaf: what falls on surfaces that look to +x, -x, +y, -y, +z and
/// -z, where 255 leaves a texture almost as it is.
pub const AMBIENT: [[u8; 3]; 6] = [
    [200, 90, 90],
    [90, 200, 90],
    [90, 90, 200],
    [180, 180, 60],
    [230, 230, 230],
    [40, 40, 40],
];

/// How bright the four maps of a face with directed light are against [`light`].
pub const DIRECTED_LIGHT: [f64; 4] = [1.0, 0.4, 0.8, 1.8];

/// Size of a luxel in units.
const LUXEL: f64 = 16.0;
/// Lights the first room.
const LAMP: Point = [336.0, 144.0, 200.0];
/// Direction to the sun, which lights the others.
const SUN: Point = [-0.48, 0.36, 0.8];
/// The second room starts behind this x, and the room of the 3D sky behind the other.
/// Among the flags of a leaf, above the nine bits of its area.
const SEES_SKY: i16 = 0x1 << 9;
const SECOND_ROOM: f64 = 564.0;
const SKY_ROOM: f64 = 752.0;
const DISPLACEMENT_POWER: u32 = 2;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Material {
    pub name: &'static str,
    pub flags: u32,
}

/// Opposite corners of a flat square that carries a displacement, and its material.
type Ground = ((Point, Point), Material);

#[derive(Clone, Copy, PartialEq)]
struct Projection {
    material: Material,
    /// Directions of s and t.
    axes: [Point; 2],
}

struct Leaf {
    contents: u32,
    middle: Point,
    bounds: [Point; 2],
    brushes: Vec<usize>,
    faces: Vec<usize>,
    /// Whether it is a place in the world where something can be.
    is_open: bool,
}

struct Node {
    plane: Plane,
    children: [i32; 2],
    bounds: [Point; 2],
}

struct Face {
    points: Vec<Point>,
    plane: Plane,
    projection: Projection,
    node: usize,
    is_ground: bool,
}

struct Model {
    root: usize,
    bounds: [Point; 2],
    faces: std::ops::Range<usize>,
}

/// A side of a brush: plane, number of the texture projection.
type Side = (Plane, Option<usize>);

#[derive(Default)]
pub struct Compiler {
    planes: Vec<Plane>,
    projections: Vec<Projection>,
    brushes: Vec<(u32, Vec<Side>)>,
    nodes: Vec<Node>,
    leaves: Vec<Leaf>,
    faces: Vec<Face>,
    models: Vec<Model>,
}

impl Compiler {
    pub fn add_model(&mut self, bodies: &[Body], ground: Option<Ground>) {
        let is_world = self.models.is_empty();
        let first_brush = self.brushes.len();
        let first_face = self.faces.len();
        for body in bodies {
            let sides = body.planes.iter().map(|plane| {
                self.plane(*plane);
                let is_top = plane.normal[2] == 1.0;
                let material = if is_top { body.top } else { body.material };
                (*plane, material.map(|m| self.projection(m, *plane)))
            });
            let sides = sides.collect();
            self.brushes.push((body.contents, sides));
        }

        let all: Vec<_> = bodies.iter().flat_map(|b| corners(&b.planes)).collect();
        let [mins, maxs] = bounds(&all);
        // The world is solid up to its edge. Around an entity there has to be some space.
        let margin = if is_world { 0.0 } else { 8.0 };
        let region = cuboid(mins.map(|v| v - margin), maxs.map(|v| v + margin));
        let root = self.nodes.len();
        let brushes = (first_brush..self.brushes.len()).collect::<Vec<_>>();
        self.add_tree(region, &brushes, is_world);

        for brush in first_brush..self.brushes.len() {
            let sides = self.brushes[brush].1.clone();
            let planes: Vec<_> = sides.iter().map(|side| side.0).collect();
            for (number, (plane, projection)) in sides.into_iter().enumerate() {
                let Some(projection) = projection.map(|n| self.projections[n]) else {
                    continue;
                };
                if projection.material.flags & SURF_NODRAW == 0 {
                    self.add_face(root, polygon(&planes, number), plane, projection, false);
                }
            }
        }
        if let Some(((mins, maxs), material)) = ground {
            let mut planes = cuboid(mins, maxs);
            // The top of the flat box.
            let top = planes.iter().position(|plane| plane.normal[2] == 1.0);
            planes.swap(0, top.expect("a box has a top"));
            planes.retain(|plane| plane.normal[2] != -1.0);
            let projection = self.projection(material, planes[0]);
            let projection = self.projections[projection];
            self.add_face(root, polygon(&planes, 0), planes[0], projection, true);
        }

        // The faces of a node lie next to each other.
        let mut order: Vec<_> = (first_face..self.faces.len()).collect();
        order.sort_by_key(|&face| self.faces[face].node);
        for leaf in &mut self.leaves {
            for face in &mut leaf.faces {
                if *face >= first_face {
                    let position = order.iter().position(|old| old == face);
                    *face = first_face + position.expect("every face is in the order");
                }
            }
        }
        self.faces[first_face..].sort_by_key(|face| face.node);
        self.models.push(Model {
            root,
            bounds: [mins, maxs],
            faces: first_face..self.faces.len(),
        });
    }

    /// Adds a plane together with the opposite one, as all maps do.
    fn plane(&mut self, plane: Plane) {
        if !self.planes.contains(&plane) {
            self.planes.extend([plane, plane.flipped()]);
        }
    }

    fn projection(&mut self, material: Material, plane: Plane) -> usize {
        let size = plane.normal.map(f64::abs);
        let axes = if size[2] >= size[0] && size[2] >= size[1] {
            [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]]
        } else if size[0] >= size[1] {
            [[0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]
        } else {
            [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]]
        };
        number_of(&mut self.projections, Projection { material, axes })
    }

    /// Cuts the region until each piece lies inside or outside of every brush.
    /// Returns the number of the node or leaf the way the file refers to it.
    fn add_tree(&mut self, region: Vec<Plane>, brushes: &[usize], is_world: bool) -> i32 {
        let corners_here = corners(&region);
        let region_bounds = bounds(&corners_here);
        // Drop planes that no longer touch the region, or their number grows with each cut.
        let region: Vec<_> = (0..region.len())
            .filter(|&number| !polygon(&region, number).is_empty())
            .map(|number| region[number])
            .collect();
        let brushes: Vec<_> = brushes
            .iter()
            .copied()
            .filter(|&brush| {
                let sides = self.brushes[brush].1.iter().map(|side| side.0);
                let both: Vec<_> = region.iter().copied().chain(sides).collect();
                !corners(&both).is_empty()
            })
            .collect();
        let cut = brushes
            .iter()
            .flat_map(|&brush| self.brushes[brush].1.iter().map(|side| side.0))
            .find(|plane| plane.sides(&corners_here) == (true, true));

        let Some(cut) = cut else {
            let contents = brushes.iter().fold(0, |c, &b| c | self.brushes[b].0);
            self.leaves.push(Leaf {
                contents,
                middle: middle(&corners_here),
                bounds: region_bounds,
                brushes,
                faces: Vec::new(),
                is_open: is_world && contents & SOLID == 0,
            });
            return -(self.leaves.len() as i32);
        };
        let (plane, _) = cut.canonical();
        self.plane(plane);
        let node = self.nodes.len();
        self.nodes.push(Node {
            plane,
            children: [0; 2],
            bounds: region_bounds,
        });
        for (side, inside) in [plane.flipped(), plane].into_iter().enumerate() {
            let part = region.iter().copied().chain([inside]).collect();
            self.nodes[node].children[side] = self.add_tree(part, &brushes, is_world);
        }
        node as i32
    }

    /// Adds the whole polygon if any part of it borders on a place that is not solid.
    fn add_face(
        &mut self,
        root: usize,
        points: Vec<Point>,
        plane: Plane,
        projection: Projection,
        is_ground: bool,
    ) {
        let mut found = Vec::new();
        let mut node = None;
        self.find_leaves(root as i32, &points, plane.normal, &mut found, &mut node);
        found.retain(|&leaf| self.leaves[leaf].contents & SOLID == 0);
        found.sort();
        found.dedup();
        if found.is_empty() {
            return;
        }
        for leaf in found {
            self.leaves[leaf].faces.push(self.faces.len());
        }
        self.faces.push(Face {
            points,
            plane,
            projection,
            node: node.expect("a visible face lies on a cut"),
            is_ground,
        });
    }

    /// Finds the leaves in front of a polygon and the first node whose plane it lies on.
    fn find_leaves(
        &self,
        child: i32,
        points: &[Point],
        normal: Point,
        found: &mut Vec<usize>,
        on_node: &mut Option<usize>,
    ) {
        if points.is_empty() {
            return;
        }
        if child < 0 {
            found.push((-1 - child) as usize);
            return;
        }
        let number = child as usize;
        let Node {
            plane, children, ..
        } = self.nodes[number];
        if plane.sides(points) == (false, false) {
            on_node.get_or_insert(number);
            let side = usize::from(dot(plane.normal, normal) < 0.0);
            self.find_leaves(children[side], points, normal, found, on_node);
            return;
        }
        let parts = [clip(points, plane.flipped()), clip(points, plane)];
        for (child, part) in children.into_iter().zip(parts) {
            // Clipping keeps polygons that only touch the plane.
            let (front, back) = plane.sides(&part);
            if front || back {
                self.find_leaves(child, &part, normal, found, on_node);
            }
        }
    }

    fn leaf_at(&self, point: Point) -> usize {
        let mut child = self.models[0].root as i32;
        while child >= 0 {
            let node = &self.nodes[child as usize];
            let is_behind = dot(node.plane.normal, point) <= node.plane.distance;
            child = node.children[usize::from(is_behind)];
        }
        (-1 - child) as usize
    }

    pub fn lumps(&self) -> Vec<Vec<u8>> {
        let mut lumps = vec![Vec::new(); 64];
        lumps[1] = self.planes_lump();
        [lumps[2], lumps[6], lumps[43], lumps[44]] = self.texture_lumps();
        let vertex_lumps = self.vertex_lumps();
        [lumps[3], lumps[12], lumps[13]] = vertex_lumps;
        lumps[4] = self.visibility_lump();
        lumps[5] = self.nodes_lump();
        [lumps[7], lumps[8], lumps[27]] = self.face_lumps();
        [lumps[10], lumps[16], lumps[17], lumps[52], lumps[56]] = self.leaf_lumps();
        lumps[14] = self.models_lump();
        [lumps[18], lumps[19]] = self.brush_lumps();
        [lumps[26], lumps[33], lumps[48]] = self.displacement_lumps();
        // The height of the only pool, its bottom and its material.
        let is_water = |side: &Projection| side.material.flags & SURF_WARP != 0;
        if let Some(water) = self.projections.iter().position(is_water) {
            let pool = self.leaves.iter().find(|leaf| leaf.contents & WATER != 0);
            let [low, high] = pool.map_or([[0.0; 3]; 2], |leaf| leaf.bounds);
            // The number of the material has only two bytes, and two more follow it.
            let numbers = [float(high[2]), float(low[2]), (water as u32).to_le_bytes()];
            lumps[36] = numbers.concat();
        }
        lumps[42] = numbers(&[256, 192, 128, 6]);
        lumps
    }

    fn planes_lump(&self) -> Vec<u8> {
        let mut lump = Vec::new();
        for plane in &self.planes {
            lump.extend(vector(plane.normal));
            lump.extend(float(plane.distance));
            let axis = plane.normal.iter().position(|v| v.abs() == 1.0);
            lump.extend(numbers(&[axis.unwrap_or(3) as i32]));
        }
        lump
    }

    /// TEXDATA, TEXINFO, the text with names and the table of names.
    fn texture_lumps(&self) -> [Vec<u8>; 4] {
        const TEXELS_PER_UNIT: f64 = 4.0;
        const SIDE: i32 = 64;
        let [mut data, mut info, mut text, mut table] = [const { Vec::new() }; 4];
        let mut materials = Vec::new();
        for projection in &self.projections {
            let count = materials.len();
            let material = number_of(&mut materials, projection.material);
            if material == count {
                let name = projection.material.name;
                table.extend(numbers(&[text.len() as i32]));
                text.extend(name.as_bytes());
                text.push(0);
                data.extend(vector([0.5; 3]));
                data.extend(numbers(&[count as i32, SIDE, SIDE, SIDE, SIDE]));
            }
            for scale in [TEXELS_PER_UNIT, 1.0 / LUXEL] {
                for axis in projection.axes {
                    info.extend(vector(axis.map(|value| value * scale)));
                    info.extend(float(0.0));
                }
            }
            info.extend(numbers(&[
                projection.material.flags as i32,
                material as i32,
            ]));
        }
        [data, info, text, table]
    }

    fn vertex_lumps(&self) -> [Vec<u8>; 3] {
        let mut vertices: Vec<[f32; 3]> = Vec::new();
        // Edge 0 cannot be used backwards, because there is no -0. So it is not used at all.
        let mut edges: Vec<[usize; 2]> = vec![[0, 0]];
        let mut directed = Vec::new();
        for face in &self.faces {
            let numbers: Vec<_> = face
                .points
                .iter()
                .map(|point| number_of(&mut vertices, point.map(|v| v as f32)))
                .collect();
            for (index, &a) in numbers.iter().enumerate() {
                let b = numbers[(index + 1) % numbers.len()];
                let backwards = edges.iter().position(|edge| *edge == [b, a]);
                directed.push(match backwards {
                    Some(edge) => -(edge as i32),
                    None => number_of(&mut edges, [a, b]) as i32,
                });
            }
        }
        let vertices = vertices.iter().flatten().flat_map(|v| v.to_le_bytes());
        let edges = edges.iter().flatten().flat_map(|&v| short(v));
        [vertices.collect(), edges.collect(), numbers(&directed)]
    }

    /// FACES, their light and ORIGINALFACES. Nothing is cut here, so the originals are the same.
    fn face_lumps(&self) -> [Vec<u8>; 3] {
        let [mut faces, mut light, mut originals] = [const { Vec::new() }; 3];
        let mut first_edge = 0;
        for (number, face) in self.faces.iter().enumerate() {
            let material = face.projection.material;
            let (_, is_against_node) = face.plane.canonical();
            let [mins, size] = face.lightmap();
            let is_lit = material.flags & SURF_NOLIGHT == 0;
            // The ceiling of the first room and the tops of its steps have a second lamp.
            let is_step = material.flags & SURF_BUMPLIGHT != 0 && !face.is_ground;
            let is_level = face.plane.normal[2] < -0.9 || is_step && face.plane.normal[2] > 0.9;
            let has_second = is_level && face.points[0][0] < SECOND_ROOM;
            let styles: &[u8] = match (is_lit, has_second) {
                (false, _) => &[],
                (true, false) => &[0],
                (true, true) => &[0, 1],
            };
            let mut offset = -1;
            if is_lit {
                // The first map has no direction. The others are different, but as bright together.
                let maps = if material.flags & SURF_BUMPLIGHT != 0 {
                    &DIRECTED_LIGHT[..]
                } else {
                    &DIRECTED_LIGHT[..1]
                };
                offset = (light.len() + styles.len() * 4) as i32;
                let samples = |style| {
                    let rows = (0..=size[1]).flat_map(|t| (0..=size[0]).map(move |s| [s, t]));
                    rows.map(move |sample| face.light(style, sample))
                };
                for &style in styles.iter().rev() {
                    let count = f64::from((size[0] + 1) * (size[1] + 1));
                    let add = |sum: Point, color: Point| [0, 1, 2].map(|n| sum[n] + color[n]);
                    let sum = samples(style).fold([0.0; 3], add);
                    light.extend(encode(sum.map(|value| value / count)));
                }
                for &style in styles {
                    for factor in maps {
                        let colors = samples(style).map(|c| c.map(|value| value * factor));
                        light.extend(colors.flat_map(encode));
                    }
                }
            }

            for (lump, offset) in [(&mut faces, offset), (&mut originals, -1)] {
                lump.extend(short(self.number(face.plane)));
                lump.extend([u8::from(is_against_node), 1]);
                lump.extend(numbers(&[first_edge]));
                lump.extend(short(face.points.len()));
                let projection = self.projections.iter().position(|p| *p == face.projection);
                lump.extend(short(projection.expect("projections are collected first")));
                lump.extend(if face.is_ground { 0_i16 } else { -1 }.to_le_bytes());
                lump.extend((-1_i16).to_le_bytes());
                lump.extend((0..4).map(|n| styles.get(n).copied().unwrap_or(255)));
                lump.extend(numbers(&[offset]));
                lump.extend(float(face.area()));
                lump.extend(numbers(&mins));
                lump.extend(numbers(&size));
                lump.extend(numbers(&[number as i32]));
                lump.extend([0; 4]);
                lump.extend(numbers(&[1]));
            }
            first_edge += face.points.len() as i32;
        }
        [faces, light, originals]
    }

    fn number(&self, plane: Plane) -> usize {
        let number = self.planes.iter().position(|known| *known == plane);
        number.expect("planes are collected before the lumps are written")
    }

    fn nodes_lump(&self) -> Vec<u8> {
        let mut lump = Vec::new();
        for (number, node) in self.nodes.iter().enumerate() {
            lump.extend(numbers(&[self.number(node.plane) as i32]));
            lump.extend(numbers(&node.children));
            lump.extend(node.bounds.iter().flat_map(|corner| whole(*corner)));
            let first = self.faces.iter().position(|face| face.node == number);
            let count = self.faces.iter().filter(|face| face.node == number).count();
            lump.extend(short(first.unwrap_or(0)));
            lump.extend(short(count));
            lump.extend(self.common_area(number as i32).unwrap_or(-1).to_le_bytes());
            lump.extend([0; 2]);
        }
        lump
    }

    fn area(leaf: &Leaf) -> i16 {
        match leaf.is_open {
            false => 0,
            true if leaf.middle[0] < SECOND_ROOM => 1,
            true if leaf.middle[0] < SKY_ROOM => 2,
            true => 3,
        }
    }

    fn common_area(&self, child: i32) -> Option<i16> {
        if child < 0 {
            return Some(Self::area(&self.leaves[(-1 - child) as usize]));
        }
        let [front, back] = self.nodes[child as usize].children;
        self.common_area(front)
            .filter(|area| Some(*area) == self.common_area(back))
    }

    /// LEAFS, LEAFFACES, LEAFBRUSHES and both lumps with light for models.
    fn leaf_lumps(&self) -> [Vec<u8>; 5] {
        let [mut lump, mut index, mut samples] = [const { Vec::new() }; 3];
        let (mut faces, mut brushes) = (Vec::<usize>::new(), Vec::<usize>::new());
        let mut clusters = 0_i16;
        for leaf in &self.leaves {
            let cluster = if leaf.is_open {
                clusters += 1;
                clusters - 1
            } else {
                -1
            };
            let water = if leaf.contents & WATER != 0 {
                0_i16
            } else {
                -1
            };
            lump.extend(leaf.contents.to_le_bytes());
            lump.extend(cluster.to_le_bytes());
            // The sky is seen from everywhere.
            lump.extend((Self::area(leaf) | SEES_SKY).to_le_bytes());
            lump.extend(leaf.bounds.iter().flat_map(|corner| whole(*corner)));
            for (all, own) in [(&mut faces, &leaf.faces), (&mut brushes, &leaf.brushes)] {
                lump.extend(short(all.len()));
                lump.extend(short(own.len()));
                all.extend(own);
            }
            lump.extend(water.to_le_bytes());
            lump.extend([0; 2]);

            index.extend(short(usize::from(leaf.is_open)));
            index.extend(short(samples.len() / 28));
            if leaf.is_open {
                // The numbers are 1/256 of those in the light of faces.
                samples.extend(
                    AMBIENT
                        .iter()
                        .flat_map(|[r, g, b]| [*r, *g, *b, -8_i8 as u8]),
                );
                samples.extend([128, 128, 128, 0]);
            }
        }
        let shorts = |all: Vec<usize>| all.into_iter().flat_map(short).collect();
        [lump, shorts(faces), shorts(brushes), index, samples]
    }

    /// The rooms do not see each other.
    fn visibility_lump(&self) -> Vec<u8> {
        let areas: Vec<_> = self
            .leaves
            .iter()
            .filter(|leaf| leaf.is_open)
            .map(Self::area)
            .collect();
        let mut table = numbers(&[areas.len() as i32]);
        let table_end = 4 + areas.len() * 8;
        let mut sets = Vec::new();
        for area in &areas {
            // What can be seen and what can be heard is the same here.
            let start = (table_end + sets.len()) as i32;
            table.extend(numbers(&[start, start]));
            let bytes = areas.chunks(8).map(|chunk| {
                let bits = chunk.iter().enumerate();
                bits.fold(0, |byte, (bit, a)| byte | u8::from(a == area) << bit)
            });
            let bytes: Vec<u8> = bytes.collect();
            // A zero is followed by the number of zeros, which must fit into one byte.
            for run in bytes.chunk_by(|a, b| (*a == 0) == (*b == 0)) {
                if run[0] == 0 {
                    for part in run.chunks(255) {
                        sets.extend([0, part.len() as u8]);
                    }
                } else {
                    sets.extend(run);
                }
            }
        }
        [table, sets].concat()
    }

    fn models_lump(&self) -> Vec<u8> {
        let mut lump = Vec::new();
        for model in &self.models {
            lump.extend(model.bounds.iter().flat_map(|corner| vector(*corner)));
            lump.extend(vector([0.0; 3]));
            let faces = &model.faces;
            lump.extend(numbers(&[
                model.root as i32,
                faces.start as i32,
                faces.len() as i32,
            ]));
        }
        lump
    }

    fn brush_lumps(&self) -> [Vec<u8>; 2] {
        let [mut brushes, mut lump] = [const { Vec::new() }; 2];
        for (contents, sides) in &self.brushes {
            let first = lump.len() / 8;
            brushes.extend(numbers(&[
                first as i32,
                sides.len() as i32,
                *contents as i32,
            ]));
            for (plane, projection) in sides {
                lump.extend(short(self.number(*plane)));
                lump.extend(projection.map_or(-1, |n| n as i16).to_le_bytes());
                // The number of a displacement, which is always 0 and means nothing, and `bevel`.
                lump.extend([0; 4]);
            }
        }
        [brushes, lump]
    }

    /// One low hill: DISPINFO, DISP_VERTS and DISP_TRIS.
    fn displacement_lumps(&self) -> [Vec<u8>; 3] {
        let [mut info, mut vertices, mut triangles] = [const { Vec::new() }; 3];
        let side = 1_i32 << DISPLACEMENT_POWER;
        for (number, face) in self.faces.iter().enumerate() {
            if !face.is_ground {
                continue;
            }
            info.extend(vector(face.points[0]));
            info.extend(numbers(&[0, 0, DISPLACEMENT_POWER as i32, 0]));
            info.extend(float(45.0));
            info.extend(numbers(&[SOLID as i32]));
            info.extend(short(number));
            info.extend([0; 2 + 4 + 4 + 88]);
            info.extend([0xff; 40]);
            for row in 0..=side {
                for column in 0..=side {
                    // The same after turning or mirroring.
                    let half = side / 2;
                    let ring = (row - half).abs().max((column - half).abs());
                    let height = f64::from(half - ring) / f64::from(half);
                    vertices.extend(vector([0.0, 0.0, 1.0]));
                    vertices.extend(float(16.0 * height));
                    vertices.extend(float(255.0 * height));
                }
            }
            triangles.extend((0..2 * side * side).flat_map(|_| short(3)));
        }
        [info, vertices, triangles]
    }

    /// Gives the material of a sticker a TEXINFO.
    pub fn add_sticker_material(&mut self, material: Material) {
        self.projection(material, Plane::new([0.0, 0.0, 1.0], [0.0; 3]));
    }

    /// OVERLAYS. Each lies on all faces of the world that it touches in its plane.
    pub fn stickers(&self, stickers: &[Sticker]) -> Vec<u8> {
        let mut lump = Vec::new();
        for (id, sticker) in (5..).zip(stickers) {
            let Sticker { origin, normal, .. } = *sticker;
            let plane = Plane::new(normal, origin);
            let [mins, maxs] = bounds(&sticker.points());
            let is_below = |face: &Face| {
                let [from, to] = bounds(&face.points);
                let touches = |axis: usize| {
                    normal[axis].abs() > 0.5 || (mins[axis] < to[axis] && maxs[axis] > from[axis])
                };
                face.plane == plane && (0..3).all(touches)
            };
            let world = self.models[0].faces.clone();
            let found = world.filter(|&number| is_below(&self.faces[number]));
            let mut faces: Vec<_> = found.map(|number| number as i32).collect();
            let info = |projection: &Projection| projection.material.name == sticker.material;
            let info = self.projections.iter().position(info);

            lump.extend(numbers(&[id]));
            lump.extend(short(info.expect("the material is known")));
            lump.extend(short(faces.len() | sticker.order << 14));
            // Garbage behind the last one.
            faces.resize(64, -1);
            lump.extend(numbers(&faces));
            lump.extend(sticker.u.iter().chain(&sticker.v).flat_map(|v| float(*v)));
            let [x, y, z] = sticker.right;
            let turned = f64::from(u8::from(sticker.is_turned));
            for ([along, across], hidden) in sticker.corners.into_iter().zip([x, y, z, turned]) {
                lump.extend(vector([along, across, hidden]));
            }
            lump.extend(vector(origin));
            lump.extend(vector(normal));
        }
        lump
    }

    /// Models in the layout of version 6. Each lies in the leaf a little above its origin.
    pub fn static_props(&self, props: &[Prop]) -> Vec<u8> {
        let mut models = Vec::new();
        let mut records = Vec::new();
        for (number, prop) in props.iter().enumerate() {
            let model = number_of(&mut models, prop.model);
            records.extend(vector(prop.origin));
            records.extend(vector(prop.angles));
            records.extend([model, number].into_iter().flat_map(short));
            records.extend(short(1));
            let flags = [prop.fade[1] > 0.0, prop.lighting_origin.is_some()].map(u8::from);
            records.extend([prop.solid, flags[0] | flags[1] << 1]);
            records.extend(prop.skin.to_le_bytes());
            records.extend(prop.fade.into_iter().flat_map(float));
            // Garbage where it means nothing, as in the game.
            records.extend(vector(prop.lighting_origin.unwrap_or([f64::NAN; 3])));
            records.extend(float(1.0));
            records.extend([0; 4]);
        }
        let mut data = numbers(&[models.len() as i32]);
        for model in models {
            let mut name = model.as_bytes().to_vec();
            name.resize(128, 0);
            data.extend(name);
        }
        data.extend(numbers(&[props.len() as i32]));
        for prop in props {
            let [x, y, z] = prop.origin;
            data.extend(short(self.leaf_at([x, y, z + 8.0])));
        }
        data.extend(numbers(&[props.len() as i32]));
        data.extend(records);
        data
    }
}

/// A model that stands in the map.
#[derive(Clone, Copy)]
pub struct Prop {
    pub model: &'static str,
    pub origin: Point,
    pub angles: Point,
    pub solid: u8,
    pub skin: i32,
    /// `None`: the map does not say where the light comes from.
    pub lighting_origin: Option<Point>,
    /// How far away it begins to vanish, and where it is gone. Two zeros: never.
    pub fade: [f64; 2],
}

/// A picture on the surfaces of the world.
#[derive(Clone, Copy)]
pub struct Sticker {
    /// `lantern/poster` or `lantern/stain`.
    pub material: &'static str,
    pub origin: Point,
    pub normal: Point,
    /// The first axis. The second is the cross product of the normal and this, or its opposite.
    pub right: Point,
    pub is_turned: bool,
    /// Along both axes. The coordinates of the texture there are (u0, v0), (u0, v1), (u1, v1) and
    /// (u1, v0).
    pub corners: [[f64; 2]; 4],
    pub u: [f64; 2],
    pub v: [f64; 2],
    /// From 0 to 3.
    pub order: usize,
}

impl Sticker {
    /// Shows the whole texture the right way up for someone who looks at it.
    /// `right` is the right side for them. It is 48 units wide and 24 high.
    pub fn new(material: &'static str, origin: Point, normal: Point, right: Point) -> Self {
        Self {
            material,
            origin,
            normal,
            right,
            // The second axis goes down like the rows of a picture.
            is_turned: true,
            corners: [[-24.0, -12.0], [-24.0, 12.0], [24.0, 12.0], [24.0, -12.0]],
            u: [0.0, 1.0],
            v: [0.0, 1.0],
            order: 0,
        }
    }

    /// The corners in the map.
    fn points(&self) -> Vec<Point> {
        let [n, r] = [self.normal, self.right];
        let side = if self.is_turned { -1.0 } else { 1.0 };
        let down = [0, 1, 2]
            .map(|i| side * (n[(i + 1) % 3] * r[(i + 2) % 3] - n[(i + 2) % 3] * r[(i + 1) % 3]));
        let corners = self.corners.iter();
        corners
            .map(|[x, y]| [0, 1, 2].map(|i| self.origin[i] + x * r[i] + y * down[i]))
            .collect()
    }
}

impl Prop {
    /// Solid like most models of the game.
    pub fn new(model: &'static str, origin: Point) -> Self {
        Self {
            model,
            origin,
            angles: [0.0; 3],
            solid: 6,
            skin: 0,
            lighting_origin: None,
            fade: [0.0; 2],
        }
    }
}

impl Face {
    /// Start and size minus 1 of the lightmap, in luxels.
    fn lightmap(&self) -> [[i32; 2]; 2] {
        let along = |axis: Point| {
            let values: Vec<_> = self.points.iter().map(|p| dot(*p, axis) / LUXEL).collect();
            let min = values.iter().copied().fold(f64::MAX, f64::min).floor();
            let max = values.iter().copied().fold(f64::MIN, f64::max).ceil();
            [min as i32, (max - min) as i32]
        };
        let [s, t] = self.projection.axes.map(along);
        [[s[0], t[0]], [s[1], t[1]]]
    }

    /// The light of one style in a sample, which may lie outside the face.
    fn light(&self, style: u8, sample: [i32; 2]) -> Point {
        if style != 0 {
            // A red lamp that is switched off at the start.
            return [200.0, 30.0, 20.0];
        }
        let [mins, size] = self.lightmap();
        if self.is_ground {
            // Spread over the grid: s from the first corner to the fourth, t to the second.
            let [s, t] = [0, 1].map(|axis| f64::from(sample[axis]) / f64::from(size[axis]));
            let shares = [(1.0 - s) * (1.0 - t), (1.0 - s) * t, s * t, s * (1.0 - t)];
            let corners = self.points.iter().zip(shares);
            let point = corners.fold([0.0; 3], |sum: Point, (corner, share)| {
                [0, 1, 2].map(|axis| sum[axis] + corner[axis] * share)
            });
            return light(point, self.plane.normal);
        }
        let place = [mins[0] + sample[0], mins[1] + sample[1]];
        let mut point = [0.0; 3];
        // The axes 0, 1 and 2 without the two that s and t follow.
        let mut third = 3;
        for (axis, place) in self.projection.axes.iter().zip(place) {
            let along = axis.iter().position(|value| *value != 0.0);
            let along = along.expect("a direction is not zero");
            point[along] = f64::from(place) * LUXEL * axis[along];
            third -= along;
        }
        let Plane { normal, distance } = self.plane;
        point[third] = (distance - dot(normal, point)) / normal[third];
        light(point, normal)
    }

    fn area(&self) -> f64 {
        let a = self.points[0];
        let edges: Vec<_> = self.points[1..]
            .iter()
            .map(|p| [0, 1, 2].map(|axis| p[axis] - a[axis]))
            .collect();
        let doubled: f64 = edges
            .windows(2)
            .map(|pair| {
                let [u, v] = [pair[0], pair[1]];
                let square = dot(u, u) * dot(v, v) - dot(u, v).powi(2);
                square.max(0.0).sqrt()
            })
            .sum();
        doubled / 2.0
    }
}

/// The constant light on a surface of the map, where 255 leaves a texture as it is. It gets redder
/// along x, greener along y and bluer along z, so that no two places look the same.
pub fn light(point: Point, normal: Point) -> Point {
    let direct = if point[0] < SECOND_ROOM {
        let offset = [0, 1, 2].map(|axis| LAMP[axis] - point[axis]);
        let distance = dot(offset, offset).sqrt();
        230.0 * dot(offset, normal).max(0.0) / distance / (1.0 + (distance / 250.0).powi(2))
    } else {
        170.0 * dot(SUN, normal).max(0.0)
    };
    let [x, y, z] = point;
    [x / 16.0, y / 12.0, z / 8.0].map(|value| direct + 20.0 + value)
}

/// A sample of light: three bytes and the power of two they are multiplied by.
fn encode(color: Point) -> [u8; 4] {
    let largest = color[0].max(color[1]).max(color[2]);
    let exponent = largest.log2().floor() as i32 - 7;
    let [r, g, b] = color.map(|value| (value / 2_f64.powi(exponent)).round() as u8);
    [r, g, b, exponent as i8 as u8]
}

/// Number of a value in a list. Adds it if it is new.
fn number_of<T: PartialEq>(list: &mut Vec<T>, value: T) -> usize {
    list.iter()
        .position(|known| *known == value)
        .unwrap_or_else(|| {
            list.push(value);
            list.len() - 1
        })
}

fn numbers(values: &[i32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn short(value: usize) -> [u8; 2] {
    u16::try_from(value)
        .expect("the test map is small")
        .to_le_bytes()
}

fn float(value: f64) -> [u8; 4] {
    (value as f32).to_le_bytes()
}

fn vector(value: Point) -> Vec<u8> {
    value.into_iter().flat_map(float).collect()
}

fn whole(value: Point) -> Vec<u8> {
    value
        .iter()
        .flat_map(|v| (v.round() as i16).to_le_bytes())
        .collect()
}
