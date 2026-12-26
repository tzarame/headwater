//! Turns the models that the map places into triangles that can be drawn: each model once, and a
//! list of the places where it stands. Rules: `docs/formats/models.md`, sections 4, 5 and 7.
//!
//! Of props and people that can move there is only the look here: where they are changes, see
//! `figures`. Those that show a movement are kept apart: they follow matrices, one for each bone.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;

use glam::{Mat3, Vec2, Vec3};
use headwater_formats::bsp::Map;
use headwater_formats::model::{Binding, Shape, ShapeMesh, tangents};

use crate::geometry::transform;
use crate::lighting::{Lamp, Light, Lighting};
use crate::materials::{Kind, Material, Materials, Second};
use crate::models::{Models, place};
use crate::pose::used;
use crate::sky::Room;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// For [`Material::second`].
    pub second_uv: [f32; 2],
    /// As `Shape::tangents` gives it. Zeros if no material of the model has normals. For an eye the
    /// fourth number tells how far in front of its middle the vertex lies instead.
    pub tangent: [f32; 4],
    /// Red, green and blue of its own baked light, as they are stored. Takes the place of
    /// [`Instance::light`].
    pub light: Option<[u8; 3]>,
}

/// A vertex that follows bones. Its place here means nothing without them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovingVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// As in [`PropVertex`].
    pub second_uv: [f32; 2],
    /// As in [`PropVertex`].
    pub tangent: [f32; 4],
    /// Which matrices of the model it follows and how much, together 1.
    pub binding: Binding,
    /// The matrix that tells how far the eyes turn, for a vertex with an iris, or 0. It holds no place:
    /// see [`Motion::matrices`](crate::Motion::matrices).
    pub eyes: u8,
}

/// One place where a model stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub turn: Mat3,
    pub origin: Vec3,
    pub light: Light,
    /// Where this comes from. `None` if all vertices have light of their own.
    pub lit_at: Option<Vec3>,
    /// Of the box around it.
    pub center: Vec3,
    /// How far the eyes can be from its origin until it begins to shine through, and until it is gone.
    /// `None` if it never is.
    pub fade: Option<[f32; 2]>,
    /// Whether the map wants none of its shadow, often because a lamp is inside of it.
    pub is_clear: bool,
}

/// Triangles with one material that stand in several places.
#[derive(Clone, Debug)]
pub struct PropSurface {
    /// Number in [`Materials::materials`].
    pub material: usize,
    /// Never [`Kind::NotDrawn`] or [`Kind::Sky`].
    pub kind: Kind,
    /// Place in [`Props::indices`].
    pub indices: Range<usize>,
    /// The indices count from this one, among [`Props::moving_vertices`] if it moves.
    pub first_vertex: usize,
    /// Place in [`Props::instances`]. Empty if only things that can move look like this.
    pub instances: Range<usize>,
    /// Whether it follows bones.
    pub is_moving: bool,
    /// Whether its vertices are among those of [`Props::faces`].
    pub is_face: bool,
    /// Whether it stands in the small room of the 3D sky.
    pub is_distant: bool,
    /// Number of the cubemap that all these places reflect if the material does not name one.
    pub cube: Option<usize>,
}

/// Numbers in [`Models::models`] and of the skin.
pub type LookNumber = (usize, usize);

#[derive(Default)]
pub struct Props {
    /// In the space of their models.
    pub vertices: Vec<PropVertex>,
    pub moving_vertices: Vec<MovingVertex>,
    pub indices: Vec<u32>,
    pub instances: Vec<Instance>,
    pub surfaces: Vec<PropSurface>,
    /// Surfaces of everything that something which can move may look like.
    pub looks: BTreeMap<LookNumber, Range<usize>>,
    /// Of those that have one: number of the first vertex around the face in the model, and place of
    /// all of them in `moving_vertices`.
    pub faces: BTreeMap<LookNumber, (usize, Range<usize>)>,
    /// Entities that stand in the small room of the 3D sky.
    pub distant: HashSet<usize>,
    /// What the numbers in [`Light::lamps`] mean, as they shine when the map starts.
    pub lamps: Vec<Lamp>,
}

/// A thing that is not sorted by its model yet.
struct Stand {
    turn: Mat3,
    origin: Vec3,
    /// Where its light is taken from.
    light: Vec3,
    fade: Option<[f32; 2]>,
    is_clear: bool,
}

/// Of the flags of a model that stands still. `docs/formats/bsp-v20.md`, 13.2.
const NO_SHADOW: u8 = 0x10;

impl Props {
    pub(crate) fn new(
        map: &Map,
        models: &Models,
        materials: &Materials,
        room: Option<&Room>,
    ) -> Self {
        // What is alike comes together. Props with their own light are never alike.
        let mut groups: BTreeMap<_, Vec<Stand>> = BTreeMap::new();
        for (number, prop) in map.static_props.props.iter().enumerate() {
            let leaves = &map.static_props.leaves[prop.leaves.clone()];
            let is_distant = room.is_some_and(|room| room.has_leaves(leaves));
            let own_light = models.colors[number].is_some().then_some(number);
            let model = models.of(prop);
            let (skin, _) = model.skin(prop.skin);
            let (turn, origin) = place(prop);
            let light = prop.lighting_origin.map(Vec3::from);
            let light = light.unwrap_or_else(|| model.light_place(turn, origin));
            let numbers = materials.of_model(models.number(prop), skin);
            let is_shiny = |number: &usize| {
                let reflection = materials.materials[*number].reflection;
                reflection.is_some_and(|reflection| reflection.cube.is_none())
            };
            // Only what is not shiny can stand with others that are far away.
            let cube = numbers.iter().any(is_shiny);
            let cube = cube.then(|| materials.nearest_cube(light)).flatten();
            let key = (models.number(prop), skin, is_distant, own_light, cube);
            groups.entry(key).or_default().push(Stand {
                turn,
                origin,
                light,
                fade: Some(prop.fade).filter(|[_, far]| *far > 0.0),
                is_clear: prop.flags.is_some_and(|flags| flags & NO_SHADOW != 0),
            });
        }
        let mut looks = BTreeSet::new();
        for object in &models.objects {
            let movements = object.movements.iter().map(|(_, number)| *number);
            for number in movements.chain([object.model]) {
                let model = models.models[number].as_ref();
                let model = model.expect("models of all objects are loaded");
                for skin in object.skins.iter().chain([&object.skin]) {
                    let key = (number, model.skin(*skin).0, false, None, None);
                    groups.entry(key).or_default();
                    looks.insert(key);
                }
            }
            for (_, held) in &object.held {
                let key = (held.model, 0, false, None, None);
                groups.entry(key).or_default();
                looks.insert(key);
            }
        }

        for number in models.arsenal.views() {
            let key = (number, 0, false, None, None);
            groups.entry(key).or_default();
            looks.insert(key);
        }

        let mut result = Self::default();
        let lighting = Lighting::new(map);
        // The indices of each model lie there once.
        let mut first_index = BTreeMap::new();
        for ((number, skin, is_distant, own_light, cube), mut stands) in groups {
            // The others can be drawn with one command.
            stands.sort_by_key(|stand| stand.fade.is_some());
            let model = models.models[number].as_ref();
            let model = model.expect("what stands somewhere is loaded");
            let shape = &model.shape;
            let first_index = *first_index.entry(number).or_insert_with(|| {
                result.indices.extend(&shape.indices);
                result.indices.len() - shape.indices.len()
            });
            let numbers = materials.of_model(number, skin);
            // The game does not use the light of the vertices together with a normal map.
            let has_bumps = |look: &Material| {
                let source = look.source.as_ref();
                source.is_some_and(|vmt| vmt.text("$bumpmap").is_some())
            };
            let needs_light = own_light.is_none()
                || numbers
                    .iter()
                    .any(|&number| has_bumps(&materials.materials[number]));
            let first_instance = result.instances.len();
            let first_surface = result.surfaces.len();
            for Stand {
                turn,
                origin,
                light,
                fade,
                is_clear,
            } in stands
            {
                let [min, max] = model.bounds;
                let lit_at = needs_light.then_some(light);
                result.instances.push(Instance {
                    turn,
                    origin,
                    light: lit_at.map_or(Light::default(), |point| lighting.at(point)),
                    lit_at,
                    center: origin + turn * min.midpoint(max),
                    fade,
                    is_clear,
                });
            }

            let has_normals = |number: &usize| materials.materials[*number].normals.is_some();
            let has_normals = numbers.iter().any(has_normals);
            if let Some(motion) = &model.motion {
                let first_vertex = result.moving_vertices.len();
                let vertices = motion.vertices.iter().map(|vertex| MovingVertex {
                    position: vertex.position,
                    normal: vertex.normal,
                    uv: vertex.uv,
                    second_uv: vertex.uv,
                    tangent: [0.0; 4],
                    binding: checked(vertex.binding, motion.bones()),
                    eyes: 0,
                });
                result.moving_vertices.extend(vertices);
                if has_normals {
                    let vertices = &mut result.moving_vertices[first_vertex..];
                    let tangents = tangents(&motion.vertices, &shape.indices);
                    for (vertex, tangent) in vertices.iter_mut().zip(tangents) {
                        vertex.tangent = tangent;
                    }
                }
                let face = around_face(shape);
                if let Some(Range { start, end }) = face.clone() {
                    let place = first_vertex + start..first_vertex + end;
                    result.faces.insert((number, skin), (start, place));
                }
                let face = face.unwrap_or_default();
                for (mesh, &material) in shape.meshes.iter().zip(numbers) {
                    let look = &materials.materials[material];
                    if matches!(look.kind, Kind::NotDrawn | Kind::Sky { .. }) {
                        continue;
                    }
                    let vertices = &mut result.moving_vertices[first_vertex..];
                    let vertices = &mut vertices[mesh.vertices.clone()];
                    for (number, vertex) in mesh.vertices.clone().zip(vertices) {
                        let iris = model.irises.get(&number);
                        let MovingVertex {
                            uv,
                            second_uv,
                            tangent,
                            eyes,
                            ..
                        } = vertex;
                        lay_textures(look, iris, uv, second_uv, tangent);
                        if iris.is_some() {
                            *eyes = u8::try_from(motion.bones()).unwrap_or(0);
                        }
                    }
                    let Range { start, end } = mesh.indices;
                    result.surfaces.push(PropSurface {
                        material,
                        kind: look.kind,
                        indices: first_index + start..first_index + end,
                        first_vertex,
                        instances: 0..0,
                        is_moving: true,
                        is_face: face.contains(&mesh.vertices.start),
                        is_distant,
                        cube,
                    });
                }
                let surfaces = first_surface..result.surfaces.len();
                result.looks.insert((number, skin), surfaces);
                continue;
            }

            let first_vertex = result.vertices.len();
            let vertices = shape.vertices.iter().map(|vertex| PropVertex {
                position: vertex.position,
                normal: vertex.normal,
                uv: vertex.uv,
                second_uv: vertex.uv,
                tangent: [0.0; 4],
                light: None,
            });
            result.vertices.extend(vertices);
            if has_normals {
                let vertices = &mut result.vertices[first_vertex..];
                for (vertex, tangent) in vertices
                    .iter_mut()
                    .zip(tangents(&shape.vertices, &shape.indices))
                {
                    vertex.tangent = tangent;
                }
            }
            let colors = own_light.and_then(|number| models.colors[number].as_ref());
            for (mesh, &material) in shape.meshes.iter().zip(numbers) {
                let look = &materials.materials[material];
                if matches!(look.kind, Kind::NotDrawn | Kind::Sky { .. }) {
                    continue;
                }
                let vertices = &mut result.vertices[first_vertex..][mesh.vertices.clone()];
                for (number, vertex) in mesh.vertices.clone().zip(&mut *vertices) {
                    let iris = model.irises.get(&number);
                    let PropVertex {
                        uv,
                        second_uv,
                        tangent,
                        ..
                    } = vertex;
                    lay_textures(look, iris, uv, second_uv, tangent);
                }
                if let Some(colors) = colors.filter(|_| !has_bumps(look)) {
                    for (vertex, color) in vertices.iter_mut().zip(&colors[mesh.vertices.clone()]) {
                        vertex.light = Some(*color);
                    }
                }
                let Range { start, end } = mesh.indices;
                result.surfaces.push(PropSurface {
                    material,
                    kind: look.kind,
                    indices: first_index + start..first_index + end,
                    first_vertex,
                    instances: first_instance..result.instances.len(),
                    is_moving: false,
                    is_face: false,
                    is_distant,
                    cube,
                });
            }
            if looks.contains(&(number, skin, is_distant, own_light, cube)) {
                let surfaces = first_surface..result.surfaces.len();
                result.looks.insert((number, skin), surfaces);
            }
        }
        if let Some(room) = room {
            let objects = models.objects.iter();
            let distant = objects.filter(|object| room.has(map, None, object.origin));
            result.distant = distant.map(|object| object.entity).collect();
        }
        result.lamps = lighting.lamps;
        result
    }
}

/// The vertices of all meshes from the first one that a face moves to the last one. Every mesh lies
/// inside or outside of them as a whole.
fn around_face(shape: &Shape) -> Option<Range<usize>> {
    let moved = shape.shifts.iter().flat_map(|shift| &shift.vertices);
    let moved: BTreeSet<_> = moved.map(|vertex| vertex.vertex as usize).collect();
    let is_moved = |mesh: &&ShapeMesh| moved.range(mesh.vertices.clone()).next().is_some();
    let meshes = || shape.meshes.iter().filter(is_moved);
    let start = meshes().map(|mesh| mesh.vertices.start).min()?;
    Some(start..meshes().map(|mesh| mesh.vertices.end).max()?)
}

/// Tells a vertex of a model where the textures of its material lie. `iris` comes from
/// [`Model::irises`](crate::models::Model): an eye without it shows none.
fn lay_textures(
    look: &Material,
    iris: Option<&[f32; 4]>,
    uv: &mut [f32; 2],
    second_uv: &mut [f32; 2],
    tangent: &mut [f32; 4],
) {
    if let Some(change) = look.transform {
        *uv = transform(change, Vec2::from(*uv)).into();
    }
    *second_uv = *uv;
    if look.second_does == Second::Iris {
        *tangent = [0.0; 4];
        if let Some([u, v, in_front, scale]) = iris {
            *second_uv = [*u, *v];
            // It has no bumps that would need the direction.
            *tangent = [*scale, 0.0, 0.0, *in_front];
        }
    }
}

/// The same binding without bones that do not exist.
fn checked(binding: Binding, bones: usize) -> Binding {
    let mut result = Binding {
        shares: [0.0; 3],
        bones: [0; 3],
    };
    for (place, (bone, share)) in used(&binding, bones).enumerate() {
        result.shares[place] = share;
        result.bones[place] = bone as u8;
    }
    result
}
