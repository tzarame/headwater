//! Turns the faces of a map into triangles that can be drawn.
//! Rules: `docs/formats/bsp-v20.md`, sections 4, 5, 6, 9, 11, 16 and 17.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use glam::{Mat3, Vec2, Vec3};
use headwater_formats::Warnings;
use headwater_formats::bsp::{Displacement, Entity, Face, FaceLight, Map, TextureInfo};
use headwater_formats::vmt::Transform;

use crate::air::{Fog, Haze};
use crate::arms::{
    BALL_GLOWS, BALL_TRAIL, CLOUDS, CORE, FLASHES, FLASHES_OF_COMBINE, FLASHES_OF_SOLDIERS, LASER,
    PULL, SNIPER_BEAM,
};
use crate::effects::Effects;
use crate::films::Pane;
use crate::light::{Atlas, SAMPLE_CENTER, Styles, Wanted};
use crate::materials::{Kind, Materials};
use crate::models::Models;
use crate::overlays;
use crate::panes;
use crate::particles::Systems;
use crate::placement;
use crate::props::Props;
use crate::sky::{Room, SKY, SkyCamera, SkySide};
use crate::stars;
use crate::vehicles::{TRACE, WAKES};

/// The compiler has made no light for the surface.
const SURF_NOLIGHT: u32 = 0x400;

/// The alpha of a displacement that shows only the second texture.
const FULL_ALPHA: f32 = 255.0;

/// How far outside its samples the light of a face may be asked for, in luxels. More than any
/// rounding error.
const LIGHT_TOLERANCE: f32 = 0.1;

/// In place of [`Vertex::light`] where the map has no light, or the material does not need it.
pub const NO_LIGHT: [f32; 2] = [-1.0; 2];

/// Half of the side of the box that carries the flat sky. Any size looks the same if nothing cuts
/// the box off near the eyes.
pub(crate) const SKY_DISTANCE: f32 = 1024.0;

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// The same for the textures with normals.
    pub normal_uv: [f32; 2],
    /// Place in [`Geometry::light`], from 0 to 1, or [`NO_LIGHT`].
    pub light: [f32; 2],
    /// How far to the right of it the light from the first of three directions lies, and the next
    /// ones from there. 0 if there is none or the material has no normals.
    pub light_step: f32,
    /// Share of the second texture, from 0 to 1.
    pub blend: f32,
}

/// Triangles with one material. Seen from their visible side they go clockwise.
#[derive(Clone, Debug)]
pub struct Surface {
    /// Number of the face in the map.
    pub face: usize,
    /// Number of the entity that can carry it somewhere else, `None` for the world.
    pub entity: Option<usize>,
    /// Number in [`Materials::materials`].
    pub material: usize,
    /// Never [`Kind::NotDrawn`], and [`Kind::Sky`] only for [`Geometry::windows`].
    pub kind: Kind,
    /// Place in [`Geometry::indices`].
    pub indices: Range<usize>,
    pub center: Vec3,
    /// 0 for the map itself. Stickers have higher numbers and cover everything with a lower one.
    pub layer: usize,
    /// Whether it is a sticker on something that can be seen through.
    pub is_on_glass: bool,
}

/// The world and the models of entities in their starting places, and the sky.
#[derive(Default)]
pub struct Geometry {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub surfaces: Vec<Surface>,
    /// Surfaces that show the sky. They have no look of their own.
    pub windows: Vec<Surface>,
    /// The six sides of a box with the eyes in its middle: number of the material and place in
    /// `indices`. Empty if the map names no sky.
    pub flat_sky: Vec<(usize, Range<usize>)>,
    /// `None` if there is no 3D sky.
    pub sky_camera: Option<SkyCamera>,
    /// What stands in the small room around `sky_camera`, in its small size.
    pub distant: Vec<Surface>,
    /// The fog of the room around it.
    pub sky_fog: Option<Fog>,
    /// Models that the map places.
    pub props: Props,
    pub effects: Effects,
    pub particles: Systems,
    /// Numbers of the materials that show a shot.
    pub flashes: [Vec<usize>; 4],
    /// The light in the gravity gun and its beam.
    pub pull: [Option<usize>; 2],
    /// The light around the ball of the AR2, and what it draws behind itself.
    pub ball: [Option<usize>; 2],
    /// The same for the beam of a sniper.
    pub beam: Option<usize>,
    pub laser: Option<usize>,
    /// The same for the water behind a boat.
    pub wakes: Vec<usize>,
    /// The same for the bullets of its gun.
    pub trace: Option<usize>,
    /// See [`stars`].
    pub star: Option<usize>,
    /// See [`Materials::cubemaps`].
    pub cubemaps: Vec<(Vec3, usize)>,
    /// The surfaces of each entity that show what a camera sees.
    pub screens: HashMap<usize, Vec<Pane>>,
    /// How far one sees in water, by its TEXINFO.
    pub waters: HashMap<usize, Haze>,
    /// Baked light of everything that needs it.
    pub light: Atlas,
    /// Damaged light, sky and stickers.
    pub warnings: Vec<String>,
}

impl Geometry {
    /// `materials` must be loaded for the same `models`.
    pub fn new(map: &Map, models: &Models, materials: &Materials) -> Self {
        let mut warnings = Vec::new();
        let mut builder = Builder {
            map,
            materials,
            room: Room::find(map, &mut warnings),
            result: Self {
                warnings,
                ..Self::default()
            },
            ground: Vec::new(),
            lit: Vec::new(),
            warnings: Warnings::default(),
        };
        builder.add_model(0, Mat3::IDENTITY, Vec3::ZERO, None);
        let covers = covers(map);
        for (number, entity) in map.entities.iter().enumerate() {
            if let Some(model) = entity.model
                && is_shown(entity)
                && !covers.contains(
                    &entity
                        .get("targetname")
                        .unwrap_or_default()
                        .to_ascii_lowercase(),
                )
            {
                let (turn, origin) = placement::of_entity(entity);
                builder.add_model(model, turn, origin, Some(number));
            }
        }
        builder.smooth_ground();
        builder.place_light();
        overlays::add(&mut builder.result, map, materials, &mut builder.warnings);
        builder.add_flat_sky();
        let mut result = builder.result;
        result.props = Props::new(map, models, materials, builder.room.as_ref());
        result.effects = Effects::new(map, materials, builder.room.as_ref());
        // Shots and marks only appear later.
        let later = models.arsenal.materials().into_iter();
        let later = later.filter_map(|name| materials.named(name.as_bytes()));
        result.effects.materials.extend(later);
        if !models.arsenal.weapons.is_empty() {
            let kinds = [
                &FLASHES[..],
                &FLASHES_OF_COMBINE,
                &FLASHES_OF_SOLDIERS,
                &CLOUDS,
            ];
            result.flashes = kinds.map(|names| {
                let all = names.iter();
                all.filter_map(|name| materials.named(name.as_bytes()))
                    .collect()
            });
        }
        result.pull = [CORE, PULL].map(|name| materials.named(name.as_bytes()));
        result.ball = [BALL_GLOWS, BALL_TRAIL].map(|name| materials.named(name.as_bytes()));
        result.beam = materials.named(SNIPER_BEAM.as_bytes());
        result.effects.materials.extend(result.beam);
        result.laser = materials.named(LASER.as_bytes());
        // Only a map with a boat has read them.
        result.wakes = WAKES
            .iter()
            .filter_map(|name| materials.named(name.as_bytes()))
            .collect();
        result.effects.materials.extend(&result.wakes);
        let (particles, numbers) = models.particles.painted(materials);
        let unseen = particles.unseen().into_iter();
        result.warnings.extend(
            unseen.map(|name| format!("the particles {name} have no pictures; they are not seen")),
        );
        result.particles = particles;
        result.effects.materials.extend(numbers);
        result.trace = materials.named(TRACE.as_bytes());
        result.star = materials.named(stars::PICTURE.as_bytes());
        result.effects.materials.extend(result.trace);
        result.effects.materials.extend(result.star);
        let is_pane = |entity: usize| {
            let class = map.entities[entity].class();
            class.eq_ignore_ascii_case(panes::CLASS.as_bytes())
        };
        let panes = result.surfaces.iter();
        let panes = panes.filter(|own| own.entity.is_some_and(is_pane));
        result
            .effects
            .materials
            .extend(panes.map(|own| own.material));
        result.cubemaps.clone_from(&materials.cubemaps);
        for surface in &result.surfaces {
            let material = &materials.materials[surface.material];
            if let Some(entity) = surface.entity.filter(|_| material.screen.is_some()) {
                let corners = result.indices[surface.indices.clone()].iter();
                let corners = corners.map(|number| result.vertices[*number as usize]);
                let pane = Pane::new(surface.center, corners, material.is_two_sided);
                result.screens.entry(entity).or_default().push(pane);
            }
        }
        for (number, info) in map.texture_infos.iter().enumerate() {
            let material = &materials.materials[materials.number(info)];
            if let Some([start, end]) = material.murk {
                let haze = Haze {
                    color: material.color,
                    start,
                    end,
                    most: 1.0,
                    is_radial: true,
                    covers_sky: true,
                };
                result.waters.insert(number, haze);
            }
        }
        result.sky_fog = builder.room.as_ref().map(|room| room.fog);
        result.sky_camera = builder.room.map(|room| room.camera);
        result.warnings.extend(builder.warnings.into_lines());
        result
    }

    /// How many layers the screen has that this entity is one of. 1 for all else.
    ///
    /// shortcut: one that is hidden counts too, and leaves the others a little too dark. Count those that are
    /// shown if a map hides only some of them for long.
    pub fn layers(&self, entity: usize) -> usize {
        let Some(own) = self.screens.get(&entity).and_then(|panes| panes.first()) else {
            return 1;
        };
        let lies_there = |panes: &&Vec<Pane>| panes.iter().any(|pane| pane.is_layer_with(own));
        self.screens.values().filter(lies_there).count()
    }
}

/// Names of brushes that close a window for someone far away. The engine leaves all windows open, and
/// what is behind them is really there. `docs/formats/materials.md`, 10.7.
fn covers(map: &Map) -> HashSet<Vec<u8>> {
    let is_window = |e: &&Entity| (e.class()).eq_ignore_ascii_case(b"func_areaportalwindow");
    let windows = map.entities.iter().filter(is_window);
    let names = windows.filter_map(|window| window.get("target"));
    let names = names.filter(|name| !name.is_empty());
    names.map(<[u8]>::to_ascii_lowercase).collect()
}

/// Triggers are only volumes, whatever material they have, and render mode 10 hides an entity.
fn is_shown(entity: &Entity) -> bool {
    let class = entity.class().to_ascii_lowercase();
    !class.starts_with(b"trigger_") && entity.numbers("rendermode") != Some([10.0])
}

/// The surface of a displacement.
pub(crate) struct Ground {
    pub points: Vec<GroundPoint>,
    /// Numbers of points, clockwise when seen from the visible side.
    pub triangles: Vec<[u32; 3]>,
}

pub(crate) struct GroundPoint {
    pub position: Vec3,
    /// The place on the flat face that the point was moved from.
    pub flat: Vec3,
    /// Share of the way along a row and along a column, from 0 to 1. The light lies the same way.
    pub share: [f32; 2],
}

impl Ground {
    pub fn new(map: &Map, displacement: &Displacement) -> Self {
        let mut ground = Self {
            points: Vec::new(),
            triangles: Vec::new(),
        };
        let mut corners = corners(map, &map.faces[displacement.face]);
        let start = Vec3::from(displacement.start);
        let distance = |corner: &Vec3| corner.distance_squared(start);
        let nearest = (0..corners.len())
            .min_by(|&a, &b| distance(&corners[a]).total_cmp(&distance(&corners[b])));
        corners.rotate_left(nearest.unwrap_or(0));
        let [first, second, third, fourth] = corners[..] else {
            return ground; // Such faces are refused while the map is read.
        };

        // Rows go from the first corner to the fourth and follow each other towards the second.
        let side = 1_u32 << displacement.power;
        let vertices = &map.displacement_vertices[displacement.vertices.clone()];
        for (number, vertex) in (0..).zip(vertices) {
            let row = (number / (side + 1)) as f32 / side as f32;
            let column = (number % (side + 1)) as f32 / side as f32;
            let near = first.lerp(second, row);
            let far = fourth.lerp(third, row);
            let flat = near.lerp(far, column);
            let position = flat + Vec3::from(vertex.direction) * vertex.distance;
            ground.points.push(GroundPoint {
                position,
                flat,
                share: [column, row],
            });
        }
        for row in 0..side {
            for column in 0..side {
                let at = |row: u32, column: u32| row * (side + 1) + column;
                // In the direction of the face: towards its second corner first.
                let [a, d] = [at(row, column), at(row, column + 1)];
                let [b, c] = [at(row + 1, column), at(row + 1, column + 1)];
                // The diagonals take turns, like the colors of a chessboard.
                ground.triangles.extend(if (row + column) % 2 == 0 {
                    [[a, b, c], [a, c, d]]
                } else {
                    [[a, b, d], [b, c, d]]
                });
            }
        }
        ground
    }
}

pub(crate) fn corners(map: &Map, face: &Face) -> Vec<Vec3> {
    let polygon = &map.polygons[face.polygon.clone()];
    let corner = |&number: &u16| map.vertices[usize::from(number)].into();
    polygon.iter().map(corner).collect()
}

struct Builder<'a> {
    map: &'a Map,
    materials: &'a Materials,
    room: Option<Room>,
    result: Geometry,
    /// Vertices of displacements.
    ground: Vec<Range<usize>>,
    /// Number of the face, its light and its vertices. Until [`Self::place_light`] these hold
    /// places among the samples of their own face.
    lit: Vec<(usize, Wanted<'a>, Range<usize>)>,
    warnings: Warnings,
}

impl<'a> Builder<'a> {
    fn add_model(&mut self, model: usize, turn: Mat3, origin: Vec3, entity: Option<usize>) {
        let map = self.map;
        for number in map.models[model].faces.clone() {
            let face = &map.faces[number];
            let Some(info) = face.texture_info else {
                continue;
            };
            let info = &map.texture_infos[info];
            let (material, kind) = self.materials.of_surface(info);
            if kind == Kind::NotDrawn || face.polygon.is_empty() {
                continue;
            }
            let is_window = matches!(kind, Kind::Sky { .. });
            let ground = face.displacement.filter(|_| !is_window);
            let ground = ground.and_then(|number| map.displacements[number].as_ref());
            let is_distant = self.room.as_ref().is_some_and(|room| {
                if let Some(displacement) = ground {
                    let points = Ground::new(map, displacement).points;
                    let mut places = points.iter().map(|own| turn * own.position + origin);
                    return places.any(|place| room.is_open_at(map, place));
                }
                let corners = corners(self.map, face);
                let center = corners.iter().sum::<Vec3>() / corners.len() as f32;
                let in_front = turn * (center + self.normal(face) * 0.1) + origin;
                room.has(map, (model == 0).then_some(number), in_front)
            });
            if is_window && is_distant {
                // Behind the walls of the small room there is only the flat sky.
                continue;
            }
            let is_lit = material.is_lit && !is_window;
            let light = face.light.as_ref().filter(|_| is_lit);
            let is_wanted = is_lit && info.flags & SURF_NOLIGHT == 0;
            if is_wanted && light.is_none() && !map.light.is_empty() {
                self.warnings
                    .add("surfaces that should have light but have none", || {
                        format!("face {number}")
                    });
            }

            let first_vertex = self.result.vertices.len();
            let first_index = self.result.indices.len();
            match face.displacement.filter(|_| !is_window) {
                None => self.add_polygon(face, info, light),
                Some(displacement) => match &map.displacements[displacement] {
                    Some(displacement) => {
                        self.add_displacement(displacement, face, info, light);
                        let end = self.result.vertices.len();
                        self.ground.push(first_vertex..end);
                    }
                    None => continue,
                },
            }

            if let Some(light) = light {
                let vertices = first_vertex..self.result.vertices.len();
                let wanted = Wanted::new(light, material.normals.is_some());
                self.lit.push((number, wanted, vertices));
            }
            let vertices = &mut self.result.vertices[first_vertex..];
            let mut sum = Vec3::ZERO;
            for vertex in &mut *vertices {
                let position = turn * Vec3::from(vertex.position) + origin;
                vertex.position = position.into();
                vertex.normal = (turn * Vec3::from(vertex.normal)).into();
                sum += position;
            }
            let center = sum / vertices.len() as f32;
            let list = match (is_window, is_distant) {
                (true, _) => &mut self.result.windows,
                (false, true) => &mut self.result.distant,
                (false, false) => &mut self.result.surfaces,
            };
            list.push(Surface {
                face: number,
                entity,
                material: self.materials.number(info),
                kind,
                indices: first_index..self.result.indices.len(),
                center,
                layer: 0,
                is_on_glass: false,
            });
        }
    }

    fn normal(&self, face: &Face) -> Vec3 {
        self.map.planes[face.plane].normal.into()
    }

    fn add_polygon(&mut self, face: &Face, info: &TextureInfo, light: Option<&FaceLight>) {
        let normal = self.normal(face);
        let corners = corners(self.map, face);
        let first = self.result.vertices.len() as u32;
        for corner in &corners {
            let [uv, normal_uv] = self.uvs(info, *corner);
            self.result.vertices.push(Vertex {
                position: (*corner).into(),
                normal: normal.into(),
                uv,
                normal_uv,
                light: luxel(info, light, *corner),
                light_step: 0.0,
                blend: 0.0,
            });
        }
        if let Some(triangles) = &face.triangles {
            let corners = self.map.triangles[triangles.clone()].iter();
            let indices = corners.map(|corner| first + u32::from(*corner));
            self.result.indices.extend(indices);
            return;
        }
        for next in 2..corners.len() as u32 {
            let indices = [first, first + next - 1, first + next];
            self.result.indices.extend(indices);
        }
    }

    fn add_displacement(
        &mut self,
        displacement: &Displacement,
        face: &Face,
        info: &TextureInfo,
        light: Option<&FaceLight>,
    ) {
        let first = self.result.vertices.len() as u32;
        let ground = Ground::new(self.map, displacement);
        let vertices = &self.map.displacement_vertices[displacement.vertices.clone()];
        for (point, vertex) in ground.points.iter().zip(vertices) {
            // The samples are spread evenly over the grid, whatever the TEXINFO says.
            let luxel = |light: &FaceLight| {
                [0, 1].map(|axis| point.share[axis] * (light.size[axis] - 1) as f32)
            };
            let [uv, normal_uv] = self.uvs(info, point.flat);
            self.result.vertices.push(Vertex {
                position: point.position.into(),
                normal: [0.0; 3],
                uv,
                normal_uv,
                light: light.map_or(NO_LIGHT, luxel),
                light_step: 0.0,
                blend: vertex.alpha / FULL_ALPHA,
            });
        }
        let indices = ground.triangles.as_flattened().iter();
        self.result.indices.extend(indices.map(|n| first + n));
        let normal = self.normal(face);
        self.add_normals(first as usize, displacement, normal);
    }

    /// Sums up the normals of the triangles around each vertex. Larger triangles count more.
    fn add_normals(&mut self, first_vertex: usize, displacement: &Displacement, flat: Vec3) {
        let count = 6 * (1 << displacement.power) * (1 << displacement.power);
        let Geometry {
            vertices, indices, ..
        } = &mut self.result;
        for triangle in indices[indices.len() - count..].as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|n| Vec3::from(vertices[n as usize].position));
            // Clockwise triangles.
            let normal = (c - a).cross(b - a);
            for number in triangle {
                let vertex = &mut vertices[*number as usize];
                vertex.normal = (Vec3::from(vertex.normal) + normal).into();
            }
        }
        for vertex in &mut vertices[first_vertex..] {
            // Triangles without any area say nothing.
            vertex.normal = Vec3::from(vertex.normal).normalize_or(flat).into();
        }
    }

    /// Displacements that touch get the same normals there, or their border would be visible.
    fn smooth_ground(&mut self) {
        // Neighbours can differ by a rounding error.
        let key = |vertex: &Vertex| vertex.position.map(|value| (value * 8.0).round() as i64);
        let mut sums: HashMap<[i64; 3], Vec3> = HashMap::new();
        for vertex in self.ground.iter().cloned().flatten() {
            let vertex = &self.result.vertices[vertex];
            *sums.entry(key(vertex)).or_default() += Vec3::from(vertex.normal);
        }
        for vertex in self.ground.iter().cloned().flatten() {
            let vertex = &mut self.result.vertices[vertex];
            let own = Vec3::from(vertex.normal);
            vertex.normal = sums[&key(vertex)].normalize_or(own).into();
        }
    }

    /// Puts the light of all faces into one picture and tells the vertices their places there.
    fn place_light(&mut self) {
        let vertices = &mut self.result.vertices;
        let mut lit = std::mem::take(&mut self.lit);
        lit.retain(|(number, wanted, range)| {
            let is_inside = |vertex: &Vertex| {
                let sides = wanted.light.size;
                vertex.light.iter().zip(sides).all(|(luxel, side)| {
                    let last = (side - 1) as f32;
                    (-LIGHT_TOLERANCE..=last + LIGHT_TOLERANCE).contains(luxel)
                })
            };
            let vertices = &mut vertices[range.clone()];
            let fits = vertices.iter().all(is_inside);
            if !fits {
                self.warnings
                    .add("surfaces that do not fit the size of their light", || {
                        format!("face {number}")
                    });
                vertices.iter_mut().for_each(|v| v.light = NO_LIGHT);
            }
            fits
        });

        let faces: Vec<_> = lit.iter().map(|(_, wanted, _)| *wanted).collect();
        let styles = Styles::at_start(self.map);
        let (mut atlas, places) = Atlas::new(&self.map.light, &faces, &styles);
        for ((number, wanted, range), place) in lit.into_iter().zip(places) {
            let light = wanted.light;
            atlas.places.extend(place.map(|place| (number, place)));
            let changing = place.and_then(|place| wanted.changing(number, place));
            atlas.changing.extend(changing);
            if place.is_none() {
                self.warnings.add("surfaces whose light finds no room", || {
                    format!("face {number}")
                });
            }
            for vertex in &mut vertices[range] {
                vertex.light = place.map_or(NO_LIGHT, |place| {
                    [0, 1].map(|axis| {
                        // A rounding error must not reach the light of another face.
                        let luxel = vertex.light[axis].clamp(0.0, (light.size[axis] - 1) as f32);
                        (place[axis] as f32 + luxel + SAMPLE_CENTER) / atlas.size[axis] as f32
                    })
                });
                vertex.light_step = wanted.step() as f32 / atlas.size[0] as f32;
            }
        }
        self.result.light = atlas;
    }

    fn add_flat_sky(&mut self) {
        let sides = self.materials.sky.into_iter().flatten();
        for (material, SkySide { toward, top }) in sides.zip(SKY) {
            let look = &self.materials.materials[material];
            let picture = look.base.map(|base| self.materials.textures[base].level(0));
            // Some materials ask for a change because of their other picture, for HDR, which is wide. A
            // square one fills its side.
            let is_wide = picture.is_none_or(|level| level.width > level.height);
            let change = look.transform.filter(|_| is_wide);
            let right = toward.cross(top);
            let first_vertex = self.result.vertices.len() as u32;
            let first_index = self.result.indices.len();
            // Clockwise for the eyes inside, from the upper left corner of the picture.
            for [u, v] in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
                let position = toward + right * (2.0 * u - 1.0) + top * (1.0 - 2.0 * v);
                let uv = Vec2::new(u, v);
                self.result.vertices.push(Vertex {
                    position: (position * SKY_DISTANCE).into(),
                    normal: (-toward).into(),
                    uv: change.map_or(uv, |change| transform(change, uv)).into(),
                    normal_uv: [0.0; 2],
                    light: NO_LIGHT,
                    light_step: 0.0,
                    blend: 0.0,
                });
            }
            let corners = [0, 1, 2, 0, 2, 3].map(|corner| first_vertex + corner);
            self.result.indices.extend(corners);
            let indices = first_index..self.result.indices.len();
            self.result.flat_sky.push((material, indices));
        }
    }

    /// For the base textures and for those with normals.
    fn uvs(&self, info: &TextureInfo, point: Vec3) -> [[f32; 2]; 2] {
        let material = &self.materials.materials[self.materials.number(info)];
        let size = self.map.texture_data[info.data].size.unwrap_or_else(|| {
            let level = |base: usize| self.materials.textures[base].level(0);
            let size = material.base.map(level).map(|l| [l.width, l.height]);
            size.unwrap_or([1, 1])
        });
        // t grows down the picture, as v does.
        let uv = [0, 1].map(|axis| along(info.texture[axis], point) / size[axis] as f32);
        let uv = Vec2::from(uv);
        [material.transform, material.normal_transform]
            .map(|change| change.map_or(uv, |change| transform(change, uv)).into())
    }
}

/// Follows a direction of a TEXINFO: how far along it the point lies.
fn along([x, y, z, shift]: [f32; 4], point: Vec3) -> f32 {
    Vec3::new(x, y, z).dot(point) + shift
}

/// Where a point lies among the samples of its face, counted from the first one.
fn luxel(info: &TextureInfo, light: Option<&FaceLight>, point: Vec3) -> [f32; 2] {
    light.map_or(NO_LIGHT, |light| {
        [0, 1].map(|axis| along(info.lightmap[axis], point) - light.start[axis] as f32)
    })
}

/// Moves the coordinates of a texture as `$basetexturetransform` asks.
///
/// The order is a HYPOTHESIS (`docs/formats/materials.md`, section 3): take away the center, scale,
/// turn, put the center back, move. No map of Half-Life 2 both scales and turns. The turn goes from
/// u to v, so that -90 degrees turn the picture clockwise. A matrix is read row by row.
pub(crate) fn transform(transform: Transform, uv: Vec2) -> Vec2 {
    match transform {
        Transform::Parts {
            center,
            scale,
            rotate,
            translate,
        } => {
            let center = Vec2::from(center);
            let scaled = (uv - center) * Vec2::from(scale);
            let turned = Vec2::from_angle(rotate.to_radians()).rotate(scaled);
            turned + center + Vec2::from(translate)
        }
        Transform::Matrix(m) => Vec2::new(
            m[0] * uv.x + m[1] * uv.y + m[3],
            m[4] * uv.x + m[5] * uv.y + m[7],
        ),
    }
}
