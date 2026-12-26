//! Rays that find out what a shiny surface shows: the triangles of the map, its models and people in
//! a form in which the card can search them. Needs more than every device has, see
//! [`Gpu::why_no_rays`].
//!
//! The map and each model that keeps its shape are prepared once. What stands where is told anew for
//! each frame, and people are prepared again for each frame after their bones have moved them.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;

use ash::{khr, vk};
use glam::{Mat4, Vec3};
use headwater_world::air::{Haze, Paint};
use headwater_world::decisions::GLARE_COLOR;
use headwater_world::figures::{Beam, Glare};
use headwater_world::placement::rotation;

use crate::camera;
use crate::color;
use crate::compute::Compute;
use crate::gpu::{Gpu, Tracing, explain};
use crate::look::{Look, Mixing};
use crate::memory::{Commands, SharedBuffer, Storage, Tables};
use crate::moving;
use crate::scene::bytes_of;
use crate::shades::{MOST_LAMPS, Shades};
use crate::walls::Walls;

/// Things that are so near to the eyes may be seen in a reflection although they are not in the
/// picture itself, in units. A choice: about the length of a large hall.
pub const REACH: f32 = 2000.0;

const BEND: &[u8] = include_bytes!("../shaders/bend.rays.comp.spv");
const BOUNCE: &[u8] = include_bytes!("../shaders/bounce.rays.comp.spv");
/// `local_size_x` there.
const BENT_AT_ONCE: u32 = 64;

// Bits of `Record::kind`. Must match `rays.glsl`. The lowest hold `Mixing::number`.
const IS_MODEL: u32 = 0x8;
const IS_MOVING: u32 = 0x10;
const IS_WINDOW: u32 = 0x20;
const IS_FLAT_WINDOW: u32 = 0x40;
const IS_THIN: u32 = 0x80;

/// How much rays show. Each one shows also what those before it do. Must match `level` in `tree.glsl`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum RayLevel {
    #[default]
    Off,
    Reflections,
    /// Also the shadows of lamps, of the sun, of shots and of the flashlight.
    Shadows,
    /// Also the light of shots, flames and the flashlight that comes back from walls.
    All,
}

/// Where something is seen. The numbers are bits that rays ask for, see `rays.glsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Space {
    Map = 0x1,
    Room = 0x2,
    FlatSky = 0x4,
}
/// The same bits so much higher are for stickers, which lie right on something else.
const STICKERS: u32 = 3;
/// In place of [`Space::Map`] for models that can move, and for all that casts no shadow.
const MOVES: u8 = 0x40;
const CLEAR: u8 = 0x80;
/// The same for doors and all else of brushes that is an entity: it kept no light off when that was baked, see
/// `tools/light-study/entity_shadows.py`. The bit is that of stickers in the flat sky, which has none.
const DOORS: u8 = 0x20;

/// Structures in memory start at multiples of this, and their size does not say so.
const TREE_ALIGNMENT: u64 = 256;
/// For each corner after the bones have moved it: its place and its normal in four numbers.
const CORNER: u64 = 16;

// Numbers of the buffers that the shaders read. Must match `rays.glsl`.
const MAP_VERTICES: usize = 0;
const MODEL_VERTICES: usize = 1;
const MOVING_VERTICES: usize = 2;
const FACES: usize = 3;
const STRIPS: usize = 4;
const INDICES: usize = 5;
const STILL_PLACES: usize = 6;
const PLACES: usize = 7;
const MOVED: usize = 8;
const LUXELS: usize = 9;
const BOUNCES: usize = 12;
const BUFFERS: usize = 13;
/// Must match `rays.glsl`.
const NO_INDICES: u32 = u32::MAX;
/// For [`Still::places`] and [`Now::places`]: the number counts among those of the frame.
pub const OF_FRAME: u32 = 1 << 31;

type Usage = vk::BufferUsageFlags;
type Rows = [[f32; 4]; 3];
const STILL: Rows = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// Where the corners of triangles come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corners {
    /// Vertices of the map by their indices.
    Map,
    /// The same of a model.
    Model,
    /// The same of a model with bones: whether they are those of a face in this frame, and the
    /// address of its matrices.
    Moving(bool, u64),
    /// Vertices of this frame that follow each other.
    Strip,
}

/// Triangles with one material.
#[derive(Clone, Debug)]
pub struct Mesh {
    pub corners: Corners,
    /// For a strip these are its vertices.
    pub indices: Range<u32>,
    pub first_vertex: i32,
    pub look: Look,
    pub mixing: Mixing,
    /// Number of the first of its two textures among those that [`Rays::new`] gets.
    pub picture: u32,
    pub is_two_sided: bool,
    /// Shows what is behind it: a sticker, glass, a flame.
    pub is_thin: bool,
    pub is_sticker: bool,
    /// For a window to the sky: whether it shows only the flat one.
    pub window: Option<bool>,
}

/// Where the origin of something is that vanishes far away, and [`Instance::fade`] of it.
///
/// [`Instance::fade`]: headwater_world::props::Instance::fade
type Fade = Option<(Vec3, [f32; 2])>;

/// What stands somewhere for the whole map.
pub struct Still {
    pub meshes: Vec<Mesh>,
    pub space: Space,
    /// The brushes of this entity stand where each frame has them.
    pub entity: Option<usize>,
    /// For a model.
    pub places: Vec<StillPlace>,
}

/// Where a model stands for the whole map.
pub struct StillPlace {
    pub rows: Rows,
    /// The number of that place.
    pub placed: u32,
    /// From where it is seen.
    pub fade: Fade,
    /// Whether it casts no shadow.
    pub is_clear: bool,
}

/// Something that is there only in this frame.
pub struct Now {
    pub meshes: Vec<Mesh>,
    pub space: Space,
    pub places: Vec<(Rows, u32)>,
}

/// The rest of what a frame tells.
pub struct Around<'a> {
    pub eyes: Vec3,
    pub brushes: &'a HashMap<usize, Vec<(Mat4, Paint)>>,
    /// The camera in the room of the 3D sky, how many times smaller the room is, and its fog.
    pub room: Option<(Vec3, f32, Option<Haze>)>,
    /// What lies in place of the sky.
    pub cover: Option<[f32; 3]>,
    pub pixel: f32,
    /// Vertices of faces and of strips, and places of models, all of this frame.
    pub faces: vk::Buffer,
    pub strips: vk::Buffer,
    pub places: vk::Buffer,
    pub level: RayLevel,
    pub beam: Option<&'a Beam>,
    pub shades: &'a Shades,
    /// The nearest first.
    pub shining: &'a [Glare],
}

/// Buffers that live as long as the map.
#[derive(Clone, Copy)]
pub struct Buffers {
    /// With the number of vertices.
    pub map: (vk::Buffer, u32),
    pub models: (vk::Buffer, u32),
    pub moving: vk::Buffer,
    pub indices: vk::Buffer,
    pub places: vk::Buffer,
}

/// Must match `rays.glsl`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Record {
    color: [f32; 4],
    glow: [f32; 3],
    threshold: f32,
    first_index: u32,
    first_vertex: i32,
    vertices: u32,
    moved: u32,
    flags: u32,
    picture: u32,
    kind: u32,
    rest: u32,
}
const _: () = assert!(size_of::<Record>() == 64);

/// Must match `rays.glsl`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Thing {
    placed: u32,
    first_record: u32,
    opacity: f32,
    rest: u32,
}

/// What is before the things in their buffer. Must match `rays.glsl`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Head {
    room: [f32; 4],
    room_fog: [f32; 4],
    room_fog_range: [f32; 4],
    cover: [f32; 4],
    pixel: f32,
    last_texture: u32,
    shining_count: u32,
    has_walls: u32,
    /// See [`Shades`], whose cells come right after this.
    corner: [f32; 3],
    level: u32,
    shining: [Shining; MOST_SHINING],
    lamps: [u32; MOST_LAMPS + 1],
}
const _: () = assert!(size_of::<Head>() == 96 + 32 * MOST_SHINING + 256);
const _: () = assert!(size_of::<Thing>() == 16);

/// Must match `rays.glsl`.
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Shining {
    place: [f32; 3],
    radius: f32,
    color: [f32; 3],
    rest: f32,
}

/// Must match `rays.glsl`. The nearest are taken if there are more.
const MOST_SHINING: usize = 4;
/// Three times four numbers for each of 16 places of each source, the beam among them. Must match
/// `NUMBERS_OF_BOUNCE` in `tree.glsl`.
const SIZE_OF_BOUNCES: u64 = 48 * 16 * (MOST_SHINING as u64 + 1);

/// Must match `bounce.comp`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Bounce {
    place: [f32; 3],
    reach: f32,
    way: [f32; 3],
    wide: f32,
}

/// Must match `bend.comp`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Bend {
    indices: u64,
    vertices: u64,
    bones: u64,
    corners: u64,
    count: u32,
    rest: u32,
}

/// A thing in the tree of all things.
#[derive(Clone, Copy)]
struct Stand {
    rows: Rows,
    tree: u64,
    space: Space,
    is_sticker: bool,
    /// [`MOVES`], [`CLEAR`] or [`DOORS`], if it is one of these.
    instead: Option<u8>,
    is_two_sided: bool,
    thing: Thing,
    fade: Fade,
}

/// Geometry for the card, and how many triangles each part of it has.
type Parts = (Vec<vk::AccelerationStructureGeometryKHR<'static>>, Vec<u32>);

/// A buffer that gets larger when it has to.
struct Room {
    buffer: SharedBuffer,
    size: u64,
    usage: Usage,
    is_on_card: bool,
}

impl Room {
    fn new(gpu: &Rc<Gpu>, size: u64, usage: Usage, is_on_card: bool) -> Result<Self, String> {
        let make = if is_on_card {
            SharedBuffer::on_card
        } else {
            SharedBuffer::new
        };
        Ok(Self {
            buffer: make(gpu, size, usage)?,
            size,
            usage,
            is_on_card,
        })
    }

    /// Returns whether it is another buffer now, with nothing in it.
    fn fit(&mut self, gpu: &Rc<Gpu>, size: u64) -> Result<bool, String> {
        if size <= self.size {
            return Ok(false);
        }
        // Twice as much, or it would be too small again soon.
        *self = Self::new(gpu, 2 * size, self.usage, self.is_on_card)?;
        Ok(true)
    }

    fn write(&mut self, start: usize, data: &[u8]) -> Result<(), String> {
        self.buffer
            .bytes(|bytes| bytes[start..start + data.len()].copy_from_slice(data))
    }
}

/// What belongs to one frame that is prepared or drawn.
struct Round {
    set: vk::DescriptorSet,
    stands: Room,
    things: Room,
    records: Room,
    /// Corners of everything that follows bones.
    corners: Room,
    /// The structures themselves.
    trees: Room,
    scratch: Room,
    /// See [`SIZE_OF_BOUNCES`].
    bounces: Room,
    handles: Vec<vk::AccelerationStructureKHR>,
}

pub struct Rays {
    gpu: Rc<Gpu>,
    storage: Storage,
    buffers: Buffers,
    /// Of what keeps its shape. The first are used by [`Self::stands`], all of models by `known`.
    handles: Vec<vk::AccelerationStructureKHR>,
    /// Addresses of the structures of models by the first index and the first vertex.
    known: HashMap<(u32, i32), u64>,
    /// How much memory they take.
    pub size: u64,
    records: Vec<Record>,
    stands: Vec<Stand>,
    /// By entity.
    brushes: Vec<(usize, Stand)>,
    rounds: Vec<Round>,
    bend: Compute,
    bounce: Compute,
    /// The highest number of a texture.
    last_texture: u32,
    /// While the shadows of lamps on walls are looked for.
    pub walls: Option<Walls>,
}

fn tracing(gpu: &Gpu) -> &Tracing {
    gpu.rays.as_ref().expect("asked before rays are made")
}

/// Which shaders ask for rays.
const SEEN_BY: vk::ShaderStageFlags = vk::ShaderStageFlags::from_raw(
    vk::ShaderStageFlags::FRAGMENT.as_raw() | vk::ShaderStageFlags::COMPUTE.as_raw(),
);

/// The tables of the shaders with this many textures, one for each frame.
pub fn tables(gpu: &Rc<Gpu>, textures: usize, frames: usize) -> Result<Tables, String> {
    let numbers = vk::DescriptorType::STORAGE_BUFFER;
    let bindings = [
        (0, vk::DescriptorType::ACCELERATION_STRUCTURE_KHR, 1),
        (1, numbers, 1),
        (2, numbers, 1),
        (3, numbers, BUFFERS as u32),
        (
            4,
            vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            textures as u32,
        ),
    ];
    let bindings = bindings.map(|(number, kind, count)| (number, kind, count, SEEN_BY));
    Tables::new(gpu, &bindings, frames, "preparing rays")
}

impl Rays {
    pub fn new(
        gpu: &Rc<Gpu>,
        tables: &[Tables; 2],
        pictures: &[vk::DescriptorImageInfo],
        buffers: Buffers,
        still: &[Still],
        shapes: &[Mesh],
    ) -> Result<Self, String> {
        let what = "preparing rays";
        let layouts = tables.each_ref().map(|own| own.layout);
        // If anything below fails, dropping this frees what is there already.
        let mut rays = Self {
            gpu: gpu.clone(),
            storage: Storage::new(gpu),
            buffers,
            handles: Vec::new(),
            known: HashMap::new(),
            size: 0,
            records: Vec::new(),
            stands: Vec::new(),
            brushes: Vec::new(),
            rounds: Vec::new(),
            bend: Compute::new(gpu, BEND, size_of::<Bend>(), None, what)?,
            bounce: Compute::new(gpu, BOUNCE, size_of::<Bounce>(), Some(layouts), what)?,
            last_texture: pictures.len() as u32 - 1,
            walls: None,
        };
        rays.make_rounds(&tables[1].sets, pictures)?;
        rays.build_still(still, shapes)?;
        Ok(rays)
    }

    fn make_rounds(
        &mut self,
        sets: &[vk::DescriptorSet],
        pictures: &[vk::DescriptorImageInfo],
    ) -> Result<(), String> {
        let gpu = self.gpu.clone();
        let input = Usage::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR;
        for &set in sets {
            let write = vk::WriteDescriptorSet::default()
                .dst_set(set)
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(pictures);
            // SAFETY: the card does not use the set now, and the pictures live as long as the scene.
            unsafe { gpu.device.update_descriptor_sets(&[write], &[]) };
            let room = |usage, is_on_card| Room::new(&gpu, 1 << 16, usage, is_on_card);
            self.rounds.push(Round {
                set,
                stands: room(input, false)?,
                things: room(Usage::STORAGE_BUFFER, false)?,
                // Nothing fits, so the first frame gets a new one and fills it.
                records: Room::new(&gpu, 4, Usage::STORAGE_BUFFER, false)?,
                corners: room(input | Usage::STORAGE_BUFFER, true)?,
                trees: room(Usage::ACCELERATION_STRUCTURE_STORAGE_KHR, true)?,
                scratch: room(Usage::STORAGE_BUFFER, true)?,
                bounces: Room::new(&gpu, SIZE_OF_BOUNCES, Usage::STORAGE_BUFFER, true)?,
                handles: Vec::new(),
            });
        }
        Ok(())
    }

    fn build_still(&mut self, still: &[Still], shapes: &[Mesh]) -> Result<(), String> {
        let gpu = self.gpu.clone();
        // The structures that are needed, each once.
        let mut wanted: Vec<Parts> = Vec::new();
        let mut trees = Vec::new();
        let mut numbers: HashMap<(u32, i32), usize> = HashMap::new();
        let mut of_model = |mesh: &Mesh, wanted: &mut Vec<Parts>| {
            *numbers.entry(key(mesh)).or_insert_with(|| {
                wanted.push(self.parts(std::slice::from_ref(mesh), &[], 0));
                wanted.len() - 1
            })
        };
        for still in still {
            trees.push(match &still.meshes[..] {
                [mesh] if mesh.corners == Corners::Model => of_model(mesh, &mut wanted),
                meshes => {
                    wanted.push(self.parts(meshes, &[], 0));
                    wanted.len() - 1
                }
            });
        }
        for mesh in shapes {
            of_model(mesh, &mut wanted);
        }

        let fast = vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE;
        let infos: Vec<_> = wanted.iter().map(|parts| bottom(parts, fast)).collect();
        let sizes: Vec<_> = infos
            .iter()
            .zip(&wanted)
            .map(|(info, (_, counts))| self.sizes(info, counts))
            .collect();
        let alignment = tracing(&gpu).scratch_alignment;
        let most = sizes.iter().map(|size| size.build_scratch_size).max();
        let Some(most) = most else {
            return Ok(());
        };
        let scratch = SharedBuffer::on_card(&gpu, most + alignment, Usage::STORAGE_BUFFER)?;
        let scratch = (gpu.address(scratch.buffer), scratch);
        let commands = Commands::new(&gpu)?;
        let buffer = commands.begin()?;
        let functions = &tracing(&gpu).trees;
        let mut addresses = Vec::new();
        for ((mut info, (_, counts)), size) in infos.into_iter().zip(&wanted).zip(&sizes) {
            let size = size.acceleration_structure_size;
            let memory = Usage::ACCELERATION_STRUCTURE_STORAGE_KHR;
            let memory = self.storage.buffer(size, memory)?;
            let (handle, address) = make_tree(functions, memory, 0, size, info.ty)?;
            self.handles.push(handle);
            self.size += size;
            addresses.push(address);
            info.dst_acceleration_structure = handle;
            info.scratch_data.device_address = scratch.0.next_multiple_of(alignment);
            let ranges = ranges(counts);
            // SAFETY: the vertices arrived when the map was loaded; one is built after the other.
            unsafe {
                functions.cmd_build_acceleration_structures(buffer, &[info], &[&ranges]);
                after_trees(&gpu, buffer);
            }
        }
        commands.submit(&[], &[])?;
        commands.wait()?;

        for (key, number) in numbers {
            self.known.insert(key, addresses[number]);
        }
        for (still, tree) in still.iter().zip(trees) {
            let is_of_map = still.space == Space::Map;
            let is_thin = still.meshes[0].is_thin;
            let mut stand = Stand {
                rows: STILL,
                tree: addresses[tree],
                space: still.space,
                is_sticker: still.meshes[0].is_sticker,
                instead: (is_of_map && is_thin).then_some(CLEAR),
                is_two_sided: still.meshes[0].is_two_sided,
                thing: Thing {
                    placed: 0,
                    first_record: self.records.len() as u32,
                    opacity: 1.0,
                    rest: 0,
                },
                fade: None,
            };
            let records = still.meshes.iter().map(|mesh| Self::record(mesh, 0));
            let records: Vec<_> = records.collect();
            self.records.extend(records);
            if let Some(entity) = still.entity {
                if is_of_map && !is_thin {
                    stand.instead = Some(DOORS);
                }
                self.brushes.push((entity, stand));
                continue;
            }
            if still.places.is_empty() {
                self.stands.push(stand);
            }
            for place in &still.places {
                (stand.rows, stand.thing.placed) = (place.rows, place.placed);
                stand.fade = place.fade;
                stand.instead = (is_of_map && (is_thin || place.is_clear)).then_some(CLEAR);
                self.stands.push(stand);
            }
        }
        Ok(())
    }

    /// `moved` are the addresses of the corners of those meshes that follow bones, `strips` is that
    /// of all strips.
    fn parts(&self, meshes: &[Mesh], moved: &[u64], strips: u64) -> Parts {
        type Triangles<'a> = vk::AccelerationStructureGeometryTrianglesDataKHR<'a>;
        let gpu = &self.gpu;
        let indices = gpu.address(self.buffers.indices);
        let part = |(number, mesh): (usize, &Mesh)| {
            let Range { start, end } = mesh.indices;
            let indexed = |(vertices, count): (vk::Buffer, u32), stride: u64| {
                let first = mesh.first_vertex as u32;
                Triangles::default()
                    .vertex_data(address(gpu.address(vertices) + u64::from(first) * stride))
                    .vertex_stride(stride)
                    .max_vertex(count - first - 1)
                    .index_type(vk::IndexType::UINT32)
                    .index_data(address(indices + 4 * u64::from(start)))
            };
            let plain = |corners: u64, stride: u64| {
                Triangles::default()
                    .vertex_data(address(corners))
                    .vertex_stride(stride)
                    .max_vertex(end - start - 1)
                    .index_type(vk::IndexType::NONE_KHR)
            };
            let triangles = match mesh.corners {
                Corners::Map => indexed(self.buffers.map, stride(mesh.corners)),
                Corners::Model => indexed(self.buffers.models, stride(mesh.corners)),
                Corners::Moving(..) => plain(moved[number], CORNER),
                Corners::Strip => {
                    let stride = stride(mesh.corners);
                    plain(strips + stride * u64::from(start), stride)
                }
            };
            vk::AccelerationStructureGeometryKHR::default()
                .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
                // Rays stop at everything, and the shader decides whether they go on.
                .flags(vk::GeometryFlagsKHR::OPAQUE)
                .geometry(vk::AccelerationStructureGeometryDataKHR {
                    triangles: triangles.vertex_format(vk::Format::R32G32B32_SFLOAT),
                })
        };
        let counts = meshes.iter().map(|mesh| mesh.indices.len() as u32 / 3);
        let parts = meshes.iter().enumerate().map(part);
        (parts.collect(), counts.collect())
    }

    fn sizes(
        &self,
        info: &vk::AccelerationStructureBuildGeometryInfoKHR,
        counts: &[u32],
    ) -> vk::AccelerationStructureBuildSizesInfoKHR<'static> {
        let mut sizes = vk::AccelerationStructureBuildSizesInfoKHR::default();
        let kind = vk::AccelerationStructureBuildTypeKHR::DEVICE;
        // SAFETY: there is one count for each geometry.
        unsafe {
            let functions = &tracing(&self.gpu).trees;
            functions.get_acceleration_structure_build_sizes(kind, info, counts, &mut sizes);
        }
        sizes
    }

    /// `moved` counts the corners before those of this mesh that follow bones.
    fn record(mesh: &Mesh, moved: u64) -> Record {
        let (vertices, kind) = match mesh.corners {
            Corners::Map => (MAP_VERTICES, 0),
            Corners::Model => (MODEL_VERTICES, IS_MODEL),
            Corners::Moving(false, _) => (MOVING_VERTICES, IS_MODEL | IS_MOVING),
            Corners::Moving(true, _) => (FACES, IS_MODEL | IS_MOVING),
            Corners::Strip => (STRIPS, 0),
        };
        let (first_index, first_vertex) = match mesh.corners {
            Corners::Strip => (NO_INDICES, mesh.indices.start as i32),
            _ => (mesh.indices.start, mesh.first_vertex),
        };
        let mut flags = 0;
        for (flag, is_set) in [
            (IS_THIN, mesh.is_thin),
            (IS_WINDOW, mesh.window.is_some()),
            (IS_FLAT_WINDOW, mesh.window == Some(true)),
        ] {
            flags |= if is_set { flag } else { 0 };
        }
        let look = &mesh.look;
        let [r, g, b, _] = look.glow;
        Record {
            color: look.color,
            glow: [r, g, b],
            threshold: look.threshold,
            first_index,
            first_vertex,
            vertices: vertices as u32,
            moved: (moved * CORNER / 4) as u32,
            flags: look.flags,
            picture: mesh.picture,
            kind: kind | mesh.mixing.number() | flags,
            rest: 0,
        }
    }

    /// Adds the commands that prepare a frame. They go before any picture is begun, and the card must
    /// not be drawing this frame now.
    pub fn build(
        &mut self,
        commands: vk::CommandBuffer,
        frame: usize,
        now: &[Now],
        around: &Around,
    ) -> Result<(), String> {
        let gpu = self.gpu.clone();
        let device = &gpu.device;
        let functions = &tracing(&gpu).trees;
        let alignment = tracing(&gpu).scratch_alignment;
        {
            let round = &mut self.rounds[frame];
            for handle in round.handles.drain(..) {
                // SAFETY: the card has finished the frame that used it.
                unsafe { functions.destroy_acceleration_structure(handle, None) };
            }
            let is_bent = |mesh: &&Mesh| matches!(mesh.corners, Corners::Moving(..));
            let bent = now.iter().flat_map(|now| &now.meshes).filter(is_bent);
            let bent: u64 = bent.map(|mesh| mesh.indices.len() as u64).sum();
            round.corners.fit(&gpu, bent * CORNER)?;
        }

        // People take their pose, and everything of this frame gets its records.
        let mut records = Vec::new();
        let mut wanted: Vec<Parts> = Vec::new();
        let mut stands = Vec::new();
        let corners = gpu.address(self.rounds[frame].corners.buffer.buffer);
        let strips = gpu.address(around.strips);
        let mut count = 0;
        for now in now {
            let first_record = (self.records.len() + records.len()) as u32;
            let mut moved = Vec::new();
            for mesh in &now.meshes {
                records.push(Self::record(mesh, count));
                moved.push(corners + count * CORNER);
                if let Corners::Moving(is_face, bones) = mesh.corners {
                    let vertices = if is_face {
                        around.faces
                    } else {
                        self.buffers.moving
                    };
                    self.bend_mesh(commands, mesh, vertices, bones, corners + count * CORNER);
                    count += mesh.indices.len() as u64;
                }
            }
            // A model that keeps its shape has a structure already.
            let tree = match &now.meshes[..] {
                [mesh] if mesh.corners == Corners::Model => Ok(self.known[&key(mesh)]),
                meshes => {
                    wanted.push(self.parts(meshes, &moved, strips));
                    Err(wanted.len() - 1)
                }
            };
            for (rows, placed) in &now.places {
                let stand = Stand {
                    rows: *rows,
                    tree: tree.unwrap_or_default(),
                    space: now.space,
                    is_sticker: now.meshes[0].is_sticker,
                    instead: match now.meshes[0] {
                        _ if now.space != Space::Map => None,
                        Mesh { is_thin: true, .. } => Some(CLEAR),
                        Mesh {
                            corners: Corners::Strip,
                            ..
                        } => None,
                        _ => Some(MOVES),
                    },
                    is_two_sided: now.meshes[0].is_two_sided,
                    thing: Thing {
                        placed: *placed,
                        first_record,
                        opacity: 1.0,
                        rest: 0,
                    },
                    fade: None,
                };
                stands.push((stand, tree.err()));
            }
        }

        let fast = vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_BUILD;
        let infos: Vec<_> = wanted.iter().map(|parts| bottom(parts, fast)).collect();
        let mut memory = 0;
        let mut scratch = 0;
        let mut places = Vec::new();
        for (info, (_, counts)) in infos.iter().zip(&wanted) {
            let sizes = self.sizes(info, counts);
            places.push((memory, sizes.acceleration_structure_size, scratch));
            memory = (memory + sizes.acceleration_structure_size).next_multiple_of(TREE_ALIGNMENT);
            scratch = (scratch + sizes.build_scratch_size).next_multiple_of(alignment);
        }

        let is_measuring = self.walls.as_ref().is_some_and(|walls| !walls.is_measured);
        let all = self.gather(around, stands.len(), is_measuring);
        let count = all.len() + stands.len();
        let round = &mut self.rounds[frame];
        round.stands.fit(&gpu, (count * 64) as u64)?;
        let top = [vk::AccelerationStructureGeometryKHR::default()
            .geometry_type(vk::GeometryTypeKHR::INSTANCES)
            .geometry(vk::AccelerationStructureGeometryDataKHR {
                instances: vk::AccelerationStructureGeometryInstancesDataKHR::default()
                    .data(address(gpu.address(round.stands.buffer.buffer))),
            })];
        let top = vk::AccelerationStructureBuildGeometryInfoKHR::default()
            .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL)
            .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE)
            .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
            .geometries(&top);
        let sizes = self.sizes(&top, &[count as u32]);
        let round = &mut self.rounds[frame];
        let whole = memory + sizes.acceleration_structure_size;
        round.trees.fit(&gpu, whole)?;
        let most = scratch.max(sizes.build_scratch_size);
        round.scratch.fit(&gpu, most + alignment)?;
        let scratch = gpu.address(round.scratch.buffer.buffer);
        let scratch = scratch.next_multiple_of(alignment);

        let mut addresses = Vec::new();
        let mut builds = Vec::new();
        let mut counts = Vec::new();
        for ((mut info, (_, own)), (start, size, work)) in
            infos.into_iter().zip(&wanted).zip(places)
        {
            let memory = round.trees.buffer.buffer;
            let (handle, address) = make_tree(functions, memory, start, size, info.ty)?;
            round.handles.push(handle);
            addresses.push(address);
            info.dst_acceleration_structure = handle;
            info.scratch_data.device_address = scratch + work;
            builds.push(info);
            counts.push(ranges(own));
        }
        let own = stands.into_iter().map(|(stand, number)| Stand {
            tree: number.map_or(stand.tree, |number| addresses[number]),
            ..stand
        });
        let all: Vec<_> = all.into_iter().chain(own).collect();
        let instances: Vec<_> = all.iter().map(instance).collect();
        // SAFETY: these are plain numbers without gaps, as the card reads them.
        let bytes = unsafe {
            let size = size_of_val(&instances[..]);
            std::slice::from_raw_parts(instances.as_ptr().cast::<u8>(), size)
        };
        round.stands.write(0, bytes)?;

        let mut head = head(around, self.last_texture);
        head.has_walls = self.walls.is_some().into();
        let things: Vec<_> = all.iter().map(|stand| stand.thing).collect();
        let cells = bytes_of(&around.shades.cells);
        let before = size_of::<Head>() + cells.len();
        let size = before + size_of_val(&things[..]);
        round.things.fit(&gpu, size as u64)?;
        round.things.write(0, bytes_of(&[head]))?;
        round.things.write(size_of::<Head>(), cells)?;
        round.things.write(before, bytes_of(&things))?;
        let still = size_of_val(&self.records[..]);
        let size = still + size_of_val(&records[..]);
        if round.records.fit(&gpu, size as u64)? {
            round.records.write(0, bytes_of(&self.records))?;
        }
        round.records.write(still, bytes_of(&records))?;

        let memory = round.trees.buffer.buffer;
        let start = whole - sizes.acceleration_structure_size;
        let size = sizes.acceleration_structure_size;
        let (tree, _) = make_tree(functions, memory, start, size, top.ty)?;
        round.handles.push(tree);
        let mut top = top;
        top.dst_acceleration_structure = tree;
        top.scratch_data.device_address = scratch;

        let trees = [tree];
        let mut shown = vk::WriteDescriptorSetAccelerationStructureKHR::default()
            .acceleration_structures(&trees);
        let whole = |buffer: vk::Buffer| {
            // A map without models has no buffers for them, and nothing reads these then.
            let is_there = buffer != vk::Buffer::null();
            vk::DescriptorBufferInfo::default()
                .buffer(if is_there {
                    buffer
                } else {
                    self.buffers.indices
                })
                .range(vk::WHOLE_SIZE)
        };
        let buffers = [&round.records, &round.things].map(|room| whole(room.buffer.buffer));
        let mut numbers = [vk::Buffer::null(); BUFFERS];
        numbers[MAP_VERTICES] = self.buffers.map.0;
        numbers[MODEL_VERTICES] = self.buffers.models.0;
        numbers[MOVING_VERTICES] = self.buffers.moving;
        numbers[FACES] = around.faces;
        numbers[STRIPS] = around.strips;
        numbers[INDICES] = self.buffers.indices;
        numbers[STILL_PLACES] = self.buffers.places;
        numbers[PLACES] = around.places;
        numbers[MOVED] = round.corners.buffer.buffer;
        if let Some(walls) = &self.walls {
            numbers[LUXELS..BOUNCES].copy_from_slice(&walls.buffers);
        }
        numbers[BOUNCES] = round.bounces.buffer.buffer;
        let numbers = numbers.map(whole);
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(round.set)
                .descriptor_type(vk::DescriptorType::ACCELERATION_STRUCTURE_KHR)
                .descriptor_count(1)
                .push_next(&mut shown),
            vk::WriteDescriptorSet::default()
                .dst_set(round.set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&buffers),
            vk::WriteDescriptorSet::default()
                .dst_set(round.set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&numbers),
        ];
        type Stage = vk::PipelineStageFlags;
        let bent = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        let counts: Vec<_> = counts.iter().map(Vec::as_slice).collect();
        // SAFETY: the card does not use the set and the buffers of this frame now, and each structure
        // has memory of its own.
        unsafe {
            device.update_descriptor_sets(&writes, &[]);
            if !builds.is_empty() {
                device.cmd_pipeline_barrier(
                    commands,
                    Stage::COMPUTE_SHADER,
                    Stage::ACCELERATION_STRUCTURE_BUILD_KHR | Stage::FRAGMENT_SHADER,
                    vk::DependencyFlags::empty(),
                    &[bent],
                    &[],
                    &[],
                );
                functions.cmd_build_acceleration_structures(commands, &builds, &counts);
                after_trees(&gpu, commands);
            }
            let ranges = ranges(&[count as u32]);
            functions.cmd_build_acceleration_structures(commands, &[top], &[&ranges]);
            after_trees(&gpu, commands);
            if let Some(walls) = self.walls.as_mut().filter(|_| is_measuring) {
                walls.measure(commands, round.set);
            }
            let has_sources = around.beam.is_some() || !around.shining.is_empty();
            if around.level == RayLevel::All && has_sources {
                let beam = around.beam.map_or(
                    Bounce {
                        place: [0.0; 3],
                        reach: 0.0,
                        way: [1.0, 0.0, 0.0],
                        wide: 0.0,
                    },
                    |beam| Bounce {
                        place: beam.from.position.into(),
                        reach: beam.reach,
                        way: rotation(beam.from.angles).x_axis.into(),
                        wide: (beam.field.to_radians() / 2.0).tan(),
                    },
                );
                let groups = around.shining.len().min(MOST_SHINING) as u32 + 1;
                self.bounce.run(commands, Some(round.set), &beam, groups);
                device.cmd_pipeline_barrier(
                    commands,
                    Stage::COMPUTE_SHADER,
                    Stage::FRAGMENT_SHADER,
                    vk::DependencyFlags::empty(),
                    &[bent],
                    &[],
                    &[],
                );
            }
        }
        Ok(())
    }

    /// Writes the corners of a mesh to where the bones hold them.
    fn bend_mesh(
        &self,
        commands: vk::CommandBuffer,
        mesh: &Mesh,
        vertices: vk::Buffer,
        bones: u64,
        corners: u64,
    ) {
        let gpu = &self.gpu;
        // Before the first vertex in a face, whose indices count from the whole model.
        let first = i64::from(mesh.first_vertex) * stride(mesh.corners) as i64;
        let count = mesh.indices.len() as u32;
        let bend = Bend {
            indices: gpu.address(self.buffers.indices) + 4 * u64::from(mesh.indices.start),
            vertices: gpu.address(vertices).wrapping_add_signed(first),
            bones,
            corners,
            count,
            rest: 0,
        };
        let groups = count.div_ceil(BENT_AT_ONCE);
        // SAFETY: the commands are being recorded, and the buffer has room for all corners.
        unsafe { self.bend.run(commands, None, &bend, groups) };
    }

    /// What was loaded with the map, as this frame has it.
    fn gather(&self, around: &Around, more: usize, is_measuring: bool) -> Vec<Stand> {
        let mut all = Vec::with_capacity(self.stands.len() + more);
        all.extend(self.stands.iter().filter_map(|stand| {
            let mut stand = *stand;
            // The baked light knows also what nobody sees from here.
            if let Some((origin, [near, far])) = stand.fade.filter(|_| !is_measuring) {
                let left = far - origin.distance(around.eyes) * camera::closeness();
                stand.thing.opacity = (left / (far - near).max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
            }
            (stand.thing.opacity > 0.0).then_some(stand)
        }));
        for (entity, stand) in &self.brushes {
            for (way, paint) in around.brushes.get(entity).into_iter().flatten() {
                if paint.opacity <= 0.0 {
                    continue;
                }
                let mut stand = *stand;
                stand.rows = [0, 1, 2].map(|n| way.row(n).into());
                stand.thing.opacity = paint.opacity;
                all.push(stand);
            }
        }
        all
    }

    pub fn set(&self, frame: usize) -> vk::DescriptorSet {
        self.rounds[frame].set
    }
}

fn key(mesh: &Mesh) -> (u32, i32) {
    (mesh.indices.start, mesh.first_vertex)
}

/// The size of a vertex.
fn stride(corners: Corners) -> u64 {
    let size = match corners {
        Corners::Map | Corners::Strip => size_of::<headwater_world::geometry::Vertex>(),
        Corners::Model => crate::scene::MODEL_VERTEX,
        Corners::Moving(..) => size_of::<moving::Vertex>(),
    };
    size as u64
}

fn address(device_address: u64) -> vk::DeviceOrHostAddressConstKHR {
    vk::DeviceOrHostAddressConstKHR { device_address }
}

fn head(around: &Around, last_texture: u32) -> Head {
    let [r, g, b] = around.cover.unwrap_or(color::BACKGROUND);
    let mut head = Head {
        room: [0.0; 4],
        room_fog: [0.0; 4],
        room_fog_range: [0.0; 4],
        cover: [r, g, b, f32::from(around.cover.is_some())],
        pixel: around.pixel,
        last_texture,
        shining_count: around.shining.len().min(MOST_SHINING) as u32,
        has_walls: 0,
        corner: around.shades.corner.into(),
        level: around.level as u32,
        shining: [Shining::default(); MOST_SHINING],
        lamps: [0; MOST_LAMPS + 1],
    };
    head.lamps[..around.shades.lamps.len()].copy_from_slice(&around.shades.lamps);
    for (place, glare) in head.shining.iter_mut().zip(around.shining) {
        *place = Shining {
            place: glare.place.into(),
            radius: glare.radius,
            color: color::factor(GLARE_COLOR).map(|value| value * glare.strength),
            rest: 0.0,
        };
    }
    if let Some((camera, scale, fog)) = around.room {
        head.room = camera.extend(scale).into();
        if let Some(fog) = fog {
            (head.room_fog, head.room_fog_range) = crate::around::fog_of(fog);
        }
    }
    head
}

fn instance(stand: &Stand) -> vk::AccelerationStructureInstanceKHR {
    let mut mask = stand.space as u8;
    if stand.is_sticker {
        mask <<= STICKERS;
    } else if let Some(instead) = stand.instead {
        mask = instead;
    }
    let mut flags = vk::GeometryInstanceFlagsKHR::empty();
    if stand.is_two_sided {
        flags |= vk::GeometryInstanceFlagsKHR::TRIANGLE_FACING_CULL_DISABLE;
    }
    let mut matrix = [0.0; 12];
    matrix.copy_from_slice(stand.rows.as_flattened());
    vk::AccelerationStructureInstanceKHR {
        transform: vk::TransformMatrixKHR { matrix },
        instance_custom_index_and_mask: vk::Packed24_8::new(0, mask),
        instance_shader_binding_table_record_offset_and_flags: vk::Packed24_8::new(
            0,
            flags.as_raw() as u8,
        ),
        acceleration_structure_reference: vk::AccelerationStructureReferenceKHR {
            device_handle: stand.tree,
        },
    }
}

fn bottom<'a>(
    (parts, _): &'a Parts,
    flags: vk::BuildAccelerationStructureFlagsKHR,
) -> vk::AccelerationStructureBuildGeometryInfoKHR<'a> {
    vk::AccelerationStructureBuildGeometryInfoKHR::default()
        .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL)
        .flags(flags)
        .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
        .geometries(parts)
}

fn ranges(counts: &[u32]) -> Vec<vk::AccelerationStructureBuildRangeInfoKHR> {
    let range =
        |count: &u32| vk::AccelerationStructureBuildRangeInfoKHR::default().primitive_count(*count);
    counts.iter().map(range).collect()
}

/// A structure without content, and its address.
fn make_tree(
    functions: &khr::acceleration_structure::Device,
    memory: vk::Buffer,
    start: u64,
    size: u64,
    kind: vk::AccelerationStructureTypeKHR,
) -> Result<(vk::AccelerationStructureKHR, u64), String> {
    let info = vk::AccelerationStructureCreateInfoKHR::default()
        .buffer(memory)
        .offset(start)
        .size(size)
        .ty(kind);
    // SAFETY: the memory is made for structures and large enough.
    unsafe {
        let handle = functions
            .create_acceleration_structure(&info, None)
            .map_err(explain("preparing rays"))?;
        let info =
            vk::AccelerationStructureDeviceAddressInfoKHR::default().acceleration_structure(handle);
        let address = functions.get_acceleration_structure_device_address(&info);
        Ok((handle, address))
    }
}

/// What was built can be used by what comes next, and the memory for the work again.
///
/// # Safety
/// Commands must be recorded, outside of any picture.
unsafe fn after_trees(gpu: &Gpu, commands: vk::CommandBuffer) {
    type Stage = vk::PipelineStageFlags;
    type Access = vk::AccessFlags;
    let written = Access::ACCELERATION_STRUCTURE_WRITE_KHR;
    let barrier = vk::MemoryBarrier::default()
        .src_access_mask(written)
        .dst_access_mask(written | Access::ACCELERATION_STRUCTURE_READ_KHR);
    // SAFETY: see above.
    unsafe {
        gpu.device.cmd_pipeline_barrier(
            commands,
            Stage::ACCELERATION_STRUCTURE_BUILD_KHR,
            Stage::ACCELERATION_STRUCTURE_BUILD_KHR
                | Stage::FRAGMENT_SHADER
                | Stage::COMPUTE_SHADER,
            vk::DependencyFlags::empty(),
            &[barrier],
            &[],
            &[],
        );
    }
}

impl Drop for Rays {
    fn drop(&mut self) {
        self.gpu.wait();
        let functions = &tracing(&self.gpu).trees;
        let of_rounds = self.rounds.iter().flat_map(|round| &round.handles);
        // SAFETY: the card is idle; null handles are ignored.
        unsafe {
            for handle in self.handles.iter().chain(of_rounds) {
                functions.destroy_acceleration_structure(*handle, None);
            }
        }
    }
}

/// Meshes that can be prepared together: rays ask for all of them or for none, also of their backs.
/// What is thin casts no shadow, and a cone of light can have so many layers that asking takes long.
pub fn alike(meshes: Vec<Mesh>) -> impl Iterator<Item = Vec<Mesh>> {
    let mut groups: BTreeMap<[bool; 3], Vec<Mesh>> = BTreeMap::new();
    for mesh in meshes {
        let key = [mesh.is_sticker, mesh.is_two_sided, mesh.is_thin];
        groups.entry(key).or_default().push(mesh);
    }
    groups.into_values()
}
