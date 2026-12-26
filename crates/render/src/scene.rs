//! A map with its models in the memory of the graphics card, and the commands that draw them.
//! Rules: `docs/formats/materials.md`, sections 6 and 7, and `docs/formats/bsp-v20.md`, 16.2.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::mem::offset_of;
use std::ops::Range;
use std::rc::Rc;

use ash::{util::read_spv, vk};
use glam::{Mat4, Vec3};
use headwater_world::air::{Haze, Paint};
use headwater_world::decisions::LAMP_ON_HANDS;
use headwater_world::direct::Direct;
use headwater_world::effects::{Space, Strip};
use headwater_world::figures::{Beam, Figure, Frame, Glare, Shine};
use headwater_world::films::{Blend, Film};
use headwater_world::geometry::{Geometry, Surface, Vertex};
use headwater_world::lighting::{Lamp, Light, Switched};
use headwater_world::materials::{CHECKERBOARD, Kind, Materials, Second, Texture};
use headwater_world::placement::View;
use headwater_world::props::{Instance, LookNumber, PropSurface, Props};
use headwater_world::sky::SkyCamera;

use crate::around::{Around, BEHIND, MIRROR, PARTS, Part, Shown};
use crate::behind::Behind;
use crate::camera;
use crate::color::{self, UNPACKED};
use crate::gpu::{Gpu, explain};
use crate::look::{Look, Mixing};
use crate::memory::{Binding, ImageInfo, STAGING, SharedBuffer, Storage, Tables, Upload};
use crate::mirror::{Mirror, smaller};
use crate::moving::{self, Moving};
use crate::overlay::Painter;
use crate::rays::{self, Corners, Mesh, Now, RayLevel, Rays, Still};
use crate::screens::Screens;
use crate::shades::{Caster, Shades};
use crate::shadow::{self, Shadow};
use crate::soft::{self, Soft};
use crate::target::{Pass, Target};
use crate::walls::Walls;

/// Whether a window to the sky hides the parts of the map behind it. Unknown, this is a guess: the
/// description only says that such a surface shows the sky.
const DOES_SKY_HIDE_MAP: bool = true;

/// More makes slanted surfaces sharper but costs time.
const MAX_ANISOTROPY: f32 = 8.0;

/// VTF flag: no smoothing between pixels.
const POINT_SAMPLING: u32 = 0x1;

const MAP_SHADER: &[u8] = include_bytes!("../shaders/map.vert.spv");
const MAP_COLORS: &[u8] = include_bytes!("../shaders/map.frag.spv");
const WATER_COLORS: &[u8] = include_bytes!("../shaders/water.frag.spv");
/// The table with pictures for rays has room for a multiple of this many.
const ROOM_FOR_PICTURES: usize = 4096;
/// Of a thing that casts shadows with rays: the least square of its size divided by its distance. OUR CHOICE:
/// what is smaller than 20 pixels in the largest picture has no shadow, for each one costs time everywhere.
const LEAST_CASTER: f32 = 0.02 * 0.02;
const SHADOW_HOLES: &[u8] = include_bytes!("../shaders/shadow.frag.spv");
const MODEL_SHADER: &[u8] = include_bytes!("../shaders/model.vert.spv");
const MODEL_COLORS: &[u8] = include_bytes!("../shaders/model.frag.spv");
/// The same with rays, and which of the shaders they replace.
const COLORS: [usize; 3] = [1, 3, 5];
const TRACED_COLORS: [&[u8]; 3] = [
    include_bytes!("../shaders/map.rays.frag.spv"),
    include_bytes!("../shaders/model.rays.frag.spv"),
    include_bytes!("../shaders/water.rays.frag.spv"),
];

/// Number of the set for rays, after those for the material, the surroundings and the bones.
const RAYS: u32 = 3;
/// How many textures a material has in the shaders. The light of the map is one of them.
const SLOTS: u32 = 7;
/// Number of the one with normals.
const NORMALS: usize = 2;
const FLAT_VIEW: vk::ImageViewType = vk::ImageViewType::TYPE_2D;
const ARRAY_VIEW: vk::ImageViewType = vk::ImageViewType::TYPE_2D_ARRAY;
const CUBE_VIEW: vk::ImageViewType = vk::ImageViewType::CUBE;
/// Number of the binding for the lamps, after the textures.
const LAMPS: u32 = SLOTS;

/// Something solid that shines through hides its own parts, but not what is behind it: first only its
/// depth is drawn and then its colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Turn {
    Whole,
    Depth,
    Colors,
    /// In the picture that a lamp sees.
    Shadow,
    /// Only the depth, before everything else: rays are too dear for points that something hides later.
    Early,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct PipelineKey {
    turn: Turn,
    mixing: Mixing,
    is_two_sided: bool,
    /// Whether it draws models and not the map itself.
    is_model: bool,
    /// Whether it hides what is drawn later behind it.
    writes_depth: bool,
    /// Whether these follow bones.
    is_moving: bool,
    /// Whether it is drawn whatever is nearer.
    is_in_front: bool,
    is_water: bool,
}

impl PipelineKey {
    fn of(mixing: Mixing) -> Self {
        Self {
            turn: Turn::Whole,
            mixing,
            is_two_sided: false,
            is_model: false,
            writes_depth: !mixing.is_see_through(),
            is_moving: false,
            is_in_front: false,
            is_water: false,
        }
    }

    /// The same for something that the map lets shine through.
    fn mixed(self, mixing: Mixing) -> Self {
        Self {
            mixing,
            writes_depth: self.writes_depth && !mixing.is_see_through(),
            ..self
        }
    }

    /// What it takes to draw only its depth, for a shadow or early. `None` if it hides nothing.
    fn bare(self, turn: Turn) -> Option<Self> {
        let is_thing = !self.is_in_front && !self.is_water && self.turn == Turn::Whole;
        let is_solid = matches!(self.mixing, Mixing::Solid | Mixing::Cutout) && self.writes_depth;
        (is_thing && is_solid).then_some(Self { turn, ..self })
    }

    /// What it takes to draw something that is on its way to vanish.
    fn fading(self) -> impl Iterator<Item = Self> {
        let turns: &[Turn] = if self.mixing.is_see_through() {
            &[Turn::Whole]
        } else {
            &[Turn::Depth, Turn::Colors]
        };
        turns.iter().map(move |&turn| Self {
            turn,
            writes_depth: turn == Turn::Depth,
            ..self
        })
    }
}

/// Numbers of the buffers for vertices.
const MAP_VERTICES: u32 = 0;
const MODEL_VERTICES: u32 = 1;
const INSTANCES: u32 = 2;
const MOVING_VERTICES: u32 = 3;

// Numbers of the parts of a picture, see `around`.
const FLAT: usize = 0;
const ROOM: usize = 1;
const NEAR: usize = 2;
/// The same parts as a mirror shows them follow.
const MIRRORED: usize = 3;
const HANDS: usize = 6;
const FROM_LAMP: usize = 7;
/// The first three for a camera of the map.
const FILMED: usize = 8;
const _: () = assert!(MIRRORED + NEAR < HANDS && FROM_LAMP < FILMED && FILMED + NEAR < PARTS);

/// Every device takes a cube of this size.
const LARGEST_CUBE: u32 = 4096;

/// The sides of the picture of a beam without one, in pixels.
const ROUND: usize = 64;

/// Surfaces of water that are nearer to each other than this count as one, in units. Must match
/// `water.frag`.
const SAME_HEIGHT: f32 = 0.5;

/// More of them get another buffer.
const FEW_FIGURES: usize = 256;
/// The same for corners of strips.
const FEW_CORNERS: usize = 6 * 256;

/// A vertex of a model the way the shader takes it.
#[derive(Clone, Copy)]
#[repr(C)]
struct ModelVertex {
    position: [f32; 3],
    normal: [f32; 3],
    /// For the base texture and for the second one.
    uvs: [[f32; 2]; 2],
    tangent: [f32; 4],
    /// Its own light, if the fourth number is 1.
    light: [f32; 4],
}
pub const MODEL_VERTEX: usize = size_of::<ModelVertex>();

/// The same for a place where a model stands.
#[derive(Clone, Copy)]
#[repr(C)]
struct Placed {
    rows: [[f32; 4]; 3],
    light: PlacedLight,
}
// Must match `NUMBERS_OF_PLACE` in `rays.glsl`.
const _: () = assert!(size_of::<Placed>() == 4 * 34);

#[derive(Clone, Copy)]
#[repr(C)]
struct PlacedLight {
    cube: [[f32; 3]; 6],
    /// Their numbers, -1 where there is none.
    lamps: [f32; 4],
}

impl From<&Light> for PlacedLight {
    fn from(light: &Light) -> Self {
        let number = |lamp: Option<usize>| lamp.map_or(-1.0, |number| number as f32);
        let ([a, b], [c, d]) = (light.lamps, light.more);
        Self {
            cube: light.cube,
            lamps: [a, b, c, d].map(number),
        }
    }
}

impl From<&Instance> for Placed {
    fn from(instance: &Instance) -> Self {
        Self {
            rows: [0, 1, 2].map(|n| instance.turn.row(n).extend(instance.origin[n]).into()),
            light: PlacedLight::from(&instance.light),
        }
    }
}

/// Must match the block `Draw` in `draw.glsl`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Constants {
    /// Rows of a matrix.
    way: [[f32; 4]; 3],
    look: Look,
}

/// Which pipelines draw a batch.
#[derive(Clone, Copy)]
enum Set {
    /// Into the colors alone.
    Usual,
    /// Into the pictures of [`Soft`].
    Solid,
    /// Only the depth of the same.
    Early,
}

/// Where a batch takes its vertices from.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    /// What was loaded with the map.
    Map,
    /// The same, but the places where it stands are only those of this frame.
    Figure,
    /// Vertices of this frame, without indices.
    Strip,
}

/// Triangles that go to the card with one command.
#[derive(Clone)]
struct Batch {
    /// See [`Surface::entity`].
    entity: Option<usize>,
    pipeline: PipelineKey,
    material: usize,
    look: Look,
    /// Number of what it reflects.
    cube: Option<usize>,
    /// For a strip these are its vertices.
    indices: Range<u32>,
    /// The indices count from this one.
    first_vertex: i32,
    /// Places where the triangles stand, just one for those of the map.
    instances: Range<u32>,
    source: Source,
    /// Number among the poses of this frame.
    pose: Option<usize>,
    /// Its vertices are around a face. In a list of this frame: that face shows something, and they
    /// are among [`Scene::faces`].
    is_face: bool,
    /// See [`Material::is_in_mouth`](headwater_world::materials::Material::is_in_mouth).
    is_in_mouth: bool,
    center: Vec3,
    /// Its origin and [`Instance::fade`].
    fade: Option<(Vec3, [f32; 2])>,
    /// See `Surface::layer` and `Surface::is_on_glass`.
    layer: usize,
    is_on_glass: bool,
}

impl Batch {
    /// Whether it is drawn in the order of the distance, the farthest first. Stickers have an order
    /// of their own: they come right after everything solid, or after the glass on which they lie.
    /// Ropes come there too: these thin dark lines hide what is behind them.
    fn is_sorted(&self) -> bool {
        let is_glass = self.layer == 0 && self.pipeline.mixing.is_see_through();
        (is_glass || self.is_on_glass) && !self.pipeline.writes_depth
            || self.pipeline.turn != Turn::Whole
    }

    /// The same batch the way the map asks to show it.
    fn painted(mut self, paint: Paint) -> Self {
        let mixing;
        (self.look, mixing) = self.look.painted(self.pipeline.mixing, paint);
        self.pipeline = self.pipeline.mixed(mixing);
        self
    }
}

/// A batch, and how far it has moved.
type Item<'a> = (Cow<'a, Batch>, Mat4);

/// The same as far as these eyes see it (`docs/formats/bsp-v20.md`, 13.2).
fn faded<'a>((batch, way): Item<'a>, eyes: Vec3) -> impl Iterator<Item = Item<'a>> {
    let opacity = batch.fade.map_or(1.0, |(origin, [near, far])| {
        // Nothing vanishes while the player looks at it more closely.
        let left = far - origin.distance(eyes) * camera::closeness();
        // Without anything in between it is gone at once.
        (left / (far - near).max(f32::MIN_POSITIVE)).clamp(0.0, 1.0)
    });
    let fading = (0.0 < opacity && opacity < 1.0).then(|| Batch {
        look: batch.look.faded(opacity),
        ..Batch::clone(&batch)
    });
    let whole = (opacity >= 1.0).then_some((batch, way));
    let fading = fading.into_iter().flat_map(move |batch| {
        let turns = batch.pipeline.fading();
        turns.map(move |pipeline| {
            let batch = batch.clone();
            (Cow::Owned(Batch { pipeline, ..batch }), way)
        })
    });
    whole.into_iter().chain(fading)
}

/// What happens to the finished colors of the map, but not to what lies over them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    /// The numbers of the screen, from 0 to 1, are raised to this power: less than 1 is brighter.
    pub power: f32,
    /// The map is drawn with so many hundredths of the width and height, and enlarged.
    pub percent: u32,
}

impl Default for Finish {
    fn default() -> Self {
        Self {
            power: 1.0,
            percent: 100,
        }
    }
}

pub struct Scene {
    storage: Storage,
    samplers: HashMap<([bool; 2], bool), vk::Sampler>,
    /// Of the materials. `None` until these are loaded.
    tables: Option<Tables>,
    layout: vk::PipelineLayout,
    shaders: Vec<vk::ShaderModule>,
    pipelines: HashMap<PipelineKey, vk::Pipeline>,
    /// By number of the material. Null for materials that no surface has.
    sets: Vec<vk::DescriptorSet>,
    /// By the numbers above, null for what the map does not have.
    vertices: [vk::Buffer; 4],
    /// `None` until the textures are there.
    around: Option<Around>,
    /// `None` if nothing moves.
    moving: Option<Moving>,
    /// Null for a map where nothing is drawn.
    indices: vk::Buffer,
    /// The baked light of the map, and its lamps.
    light: vk::Image,
    lamps: vk::Buffer,
    /// The same lamps for the processor.
    lamp_list: Vec<Lamp>,
    /// First everything solid, then stickers on it, then what can be seen through.
    batches: Vec<Batch>,
    flat_sky: Vec<Batch>,
    /// First the windows that show only the flat sky, then the others.
    windows: [Vec<Batch>; 2],
    /// What stands in the small room of the 3D sky, in the order of `batches`.
    distant: Vec<Batch>,
    sky_camera: Option<SkyCamera>,
    /// For everything that things which can move may look like: its triangles, without a place.
    looks: HashMap<LookNumber, Vec<Batch>>,
    /// Places of such things, for each frame that is prepared or drawn, and how many have room.
    places: Vec<(SharedBuffer, usize)>,
    /// The same for the corners of strips.
    corners: Vec<(SharedBuffer, usize)>,
    /// The same for the vertices of faces that show something.
    faces: Vec<(SharedBuffer, usize)>,
    /// How materials of strips look, how they are drawn if they lie on a wall, and their own cubemaps.
    strips: HashMap<usize, (Look, PipelineKey, Option<usize>)>,
    /// Heights of the water in the map, and balls around its surfaces that look up.
    waters: Vec<f32>,
    pools: Vec<(Vec3, f32)>,
    /// `None` until a picture of a map with water is drawn.
    mirror: Option<Mirror>,
    /// What lies behind the water, as large as `raw`. `None` without water or on a weak card.
    behind: Option<Behind>,
    seconds: f32,
    /// What [`Self::prepare`] was told last: which of these frames it is, where brushes are, and
    /// the models near and in the 3D sky.
    frame: usize,
    brushes: HashMap<usize, Vec<(Mat4, Paint)>>,
    figures: [Vec<Batch>; 2],
    /// What the player holds.
    hands: Vec<Batch>,
    glare: Option<Glare>,
    shines: Vec<Shine>,
    beam: Option<Beam>,
    fog: [Option<Haze>; 2],
    hides_sky: bool,
    /// Strips in the flat sky, those for the player and those for a camera.
    lights: [Vec<Batch>; 2],
    /// The strips near and in the 3D sky that are turned to a camera.
    filmed: [Vec<Batch>; 2],
    painter: Painter,
    /// `None` if they are switched off, or on a device without them.
    rays: Option<Rays>,
    /// While there are rays: those of everything for `soft`, and those of what is traced but lies over it.
    solid: HashMap<PipelineKey, vk::Pipeline>,
    traced: HashMap<PipelineKey, vk::Pipeline>,
    /// As large as `raw`, whose depth it uses. `None` without rays.
    soft: Option<Soft>,
    /// As `shaders`, with some others in between. Empty until rays are switched on.
    traced_shaders: Vec<vk::ShaderModule>,
    /// What rays need, null and empty on a device without them: their set, two textures for each
    /// material that is used, the number of the first one by the number of the material, and where
    /// models stand, those of the map and those of this frame.
    ray_tables: Option<[Tables; 2]>,
    pictures: Vec<vk::DescriptorImageInfo>,
    first_pictures: Vec<u32>,
    stands: [Vec<[[f32; 4]; 3]>; 2],
    /// Whether the first ones cast no shadow.
    are_clear: Vec<bool>,
    has_direct: bool,
    /// `Off` whenever there are no `rays`.
    level: RayLevel,
    /// Things of this frame that may cast shadows, and what shines only now.
    casters: Vec<Caster>,
    shining: Vec<Glare>,
    /// How many vertices the map and its models have.
    counts: [u32; 2],
    shadow: Shadow,
    /// `None` if nothing in the map shows what a camera sees.
    screens: Option<Screens>,
    film: Option<Film>,
    blend: Option<Blend>,
    /// The second picture of `blend`, if it has one.
    second: Option<Mirror>,
    /// The scene before it is finished, if that is more than nothing.
    raw: Option<Mirror>,
    pub finish: Finish,
    /// What cannot be shown as intended on this device.
    pub warnings: Vec<String>,
}

impl Scene {
    /// `frames` is the number of frames that are prepared or drawn at the same time.
    pub fn new(
        gpu: &Rc<Gpu>,
        pass: &Pass,
        geometry: &Geometry,
        materials: &Materials,
        frames: usize,
    ) -> Result<Self, String> {
        // If anything below fails, dropping this frees what is there already.
        let mut scene = Self {
            storage: Storage::new(gpu),
            samplers: HashMap::new(),
            tables: None,
            layout: vk::PipelineLayout::null(),
            shaders: Vec::new(),
            pipelines: HashMap::new(),
            sets: vec![vk::DescriptorSet::null(); materials.materials.len()],
            vertices: [vk::Buffer::null(); 4],
            around: None,
            moving: Moving::new(gpu, &geometry.props, frames)?,
            indices: vk::Buffer::null(),
            light: vk::Image::null(),
            lamps: vk::Buffer::null(),
            lamp_list: Vec::new(),
            batches: Vec::new(),
            flat_sky: Vec::new(),
            windows: [const { Vec::new() }; 2],
            distant: Vec::new(),
            sky_camera: geometry.sky_camera,
            looks: HashMap::new(),
            places: Vec::new(),
            corners: Vec::new(),
            faces: Vec::new(),
            strips: HashMap::new(),
            waters: heights(geometry),
            pools: pools(geometry),
            mirror: None,
            behind: None,
            seconds: 0.0,
            frame: 0,
            brushes: HashMap::new(),
            figures: [const { Vec::new() }; 2],
            hands: Vec::new(),
            glare: None,
            shines: Vec::new(),
            beam: None,
            painter: Painter::new(gpu, pass, frames)?,
            rays: None,
            solid: HashMap::new(),
            traced: HashMap::new(),
            soft: None,
            traced_shaders: Vec::new(),
            ray_tables: None,
            pictures: Vec::new(),
            first_pictures: vec![0; materials.materials.len()],
            stands: [const { Vec::new() }; 2],
            are_clear: Vec::new(),
            has_direct: false,
            level: RayLevel::Off,
            casters: Vec::new(),
            shining: Vec::new(),
            counts: [geometry.vertices.len(), geometry.props.vertices.len()].map(|n| n as u32),
            shadow: Shadow::new(gpu)?,
            screens: None,
            film: None,
            blend: None,
            second: None,
            raw: None,
            finish: Finish::default(),
            fog: [None; 2],
            hides_sky: false,
            lights: [const { Vec::new() }; 2],
            filmed: [const { Vec::new() }; 2],
            warnings: Vec::new(),
        };
        for _ in 0..frames {
            scene.places.push(room_for::<Placed>(gpu, FEW_FIGURES)?);
            scene.corners.push(room_for::<Vertex>(gpu, FEW_CORNERS)?);
            scene.faces.push(room_for::<moving::Vertex>(gpu, 1)?);
        }
        let mut upload = Upload::new(gpu, STAGING)?;
        scene.load_cubes(&mut upload, materials, frames)?;
        scene.load_materials(&mut upload, geometry, materials, pass.format)?;
        scene.make_layout()?;
        scene.load_geometry(&mut upload, geometry, materials)?;
        upload.finish()?;
        scene.make_pipelines(pass)?;
        Ok(scene)
    }

    /// Shows everything in the light of lamps that were switched.
    pub fn switch(&mut self, switched: Switched) -> Result<(), String> {
        if self.lamps == vk::Buffer::null() {
            // Nothing is ever drawn.
            return Ok(());
        }
        let Switched {
            areas,
            lamps,
            instances,
        } = switched;
        let gpu = &self.storage.gpu;
        // Frames that it is still drawing read all of this.
        gpu.wait();
        let areas = areas.iter().map(|area| {
            let samples = area.samples.iter().map(|sample| color::light(*sample));
            let [corner, size] = [area.corner, area.size].map(|a| a.map(|side| side as u32));
            (
                corner,
                size,
                bytes_of(&samples.collect::<Vec<_>>()).to_vec(),
            )
        });
        let areas: Vec<_> = areas.collect();
        let room = areas
            .iter()
            .map(|(.., data)| data.len() + 16)
            .sum::<usize>()
            + size_of_val(&lamps[..])
            + instances.len() * size_of::<Placed>()
            + 64;
        let mut upload = Upload::new(gpu, room as u64)?;
        upload.areas(self.light, areas.into_iter())?;
        upload.buffer(self.lamps, 0, bytes_of(&lamps))?;
        for (number, light) in instances {
            let place = number * size_of::<Placed>() + offset_of!(Placed, light);
            let light = [PlacedLight::from(&light)];
            let target = self.vertices[INSTANCES as usize];
            upload.buffer(target, place as u64, bytes_of(&light))?;
        }
        self.lamp_list = lamps;
        upload.finish()
    }

    /// Takes over what is different in the next frame, which the card must not be drawing now.
    pub fn prepare(&mut self, frame: usize, content: Frame) -> Result<(), String> {
        self.frame = frame;
        self.brushes = content.brushes;
        self.seconds = content.seconds;
        let power = self.finish.power;
        self.painter.prepare(frame, &content.overlay, power)?;
        self.glare = content.glare;
        self.shines = content.shines;
        self.beam = content.beam;
        self.film = content.film;
        self.blend = content.blend;
        let mut figures = content.figures;
        let count = figures.len() as u32;
        figures.extend(content.hands);
        let poses: Vec<_> = figures.iter().filter_map(|f| f.pose.as_deref()).collect();
        if let Some(moving) = &mut self.moving {
            moving.prepare(frame, &poses)?;
        }
        let gpu = &self.storage.gpu;
        let placed: Vec<_> = figures.iter().map(|f| Placed::from(&f.instance)).collect();
        if self.rays.is_some() {
            self.stands[1] = placed.iter().map(|placed| placed.rows).collect();
            let near = figures[..count as usize].iter().filter(|f| {
                !f.is_distant && f.radius > 0.0 && f.paint.opacity >= 1.0 && !f.paint.is_added
            });
            let caster = |f: &Figure| {
                let ([a, b], [c, d]) = (f.instance.light.lamps, f.instance.light.more);
                Caster {
                    center: f.instance.center,
                    radius: f.radius,
                    lamps: [a, b, c, d],
                }
            };
            if self.level < RayLevel::Shadows {
                // As without rays.
                self.casters.clear();
                self.shining = content.glare.into_iter().collect();
            } else {
                self.casters = near.map(caster).collect();
                self.shining = content.shining;
            }
        }
        put(gpu, &mut self.places[frame], &placed)?;
        put(gpu, &mut self.corners[frame], &content.strips.vertices)?;
        let faces = figures.iter().filter_map(|f| f.face.as_ref());
        let faces = faces.flat_map(|face| face.vertices.iter().map(moving::Vertex::from));
        put(gpu, &mut self.faces[frame], &faces.collect::<Vec<_>>())?;
        self.fog = content.fog;
        self.hides_sky = content.hides_sky;

        self.figures.iter_mut().for_each(Vec::clear);
        self.hands.clear();
        let (mut first, mut pose, mut first_of_face) = (0, 0, 0);
        // Those that look alike and stand still go together.
        let is_alike = |a: &Figure, b: &Figure| {
            let key = |f: &Figure| (f.look, f.is_distant, f.cube, f.paint);
            key(a) == key(b) && a.pose.is_none()
        };
        for alike in figures.chunk_by(is_alike) {
            let places = first..first + alike.len() as u32;
            let own_pose = alike[0].pose.as_ref().map(|_| pose);
            // Only one that moves has a face.
            let face = alike[0].face.as_ref();
            // From where its vertices lie in the map to where they lie in this frame.
            let shift = face.map_or(0, |face| first_of_face as i32 - face.first as i32);
            first_of_face += face.map_or(0, |face| face.vertices.len());
            for batch in &self.looks[&alike[0].look] {
                if alike[0].paint.opacity <= 0.0 && batch.pipeline.mixing != Mixing::Added {
                    continue;
                }
                let Paint { color, .. } = alike[0].paint;
                let light = if batch.is_in_mouth {
                    alike[0].mouth
                } else {
                    1.0
                };
                let paint = Paint {
                    color: color.map(|value| value * light),
                    ..alike[0].paint
                };
                let batch = Batch {
                    cube: batch.cube.or(alike[0].cube),
                    is_face: batch.is_face && face.is_some(),
                    first_vertex: batch.first_vertex + if batch.is_face { shift } else { 0 },
                    ..batch.clone().painted(paint)
                };
                let step = if batch.is_sorted() { 1 } else { alike.len() };
                let list = if first >= count {
                    &mut self.hands
                } else {
                    &mut self.figures[usize::from(alike[0].is_distant)]
                };
                list.extend((0..alike.len()).step_by(step).map(|n| Batch {
                    instances: places.start + n as u32..places.start + (n + step) as u32,
                    pose: own_pose,
                    center: alike[n].instance.center,
                    fade: None,
                    ..batch.clone()
                }));
            }
            first = places.end;
            pose += usize::from(own_pose.is_some());
        }
        self.lights.iter_mut().for_each(Vec::clear);
        self.filmed.iter_mut().for_each(Vec::clear);
        for (number, strip) in content.strips.list.iter().enumerate() {
            let batch = self.strip(strip);
            let is_filmed = number < content.strips.filmed;
            let figures = if is_filmed {
                &mut self.filmed
            } else {
                &mut self.figures
            };
            match strip.space {
                Space::Sky => &mut self.lights[usize::from(is_filmed)],
                Space::Room => &mut figures[1],
                Space::Map => &mut figures[0],
                Space::Hands => &mut self.hands,
            }
            .push(batch);
        }
        Ok(())
    }

    fn strip(&self, strip: &Strip) -> Batch {
        let [start, end] = [strip.vertices.start, strip.vertices.end].map(|n| n as u32);
        let (look, on_wall, cube) = self.strips[&strip.material];
        let (pipeline, look) = match strip.sticker {
            Some(_) => (on_wall, look.faded(strip.opacity)),
            None => (
                strip_pipeline(strip.is_added, strip.is_in_front, strip.has_alpha),
                look.of_strip(strip.color, strip.opacity, strip.has_alpha),
            ),
        };
        Batch {
            entity: None,
            pipeline,
            material: strip.material,
            look,
            cube,
            indices: start..end,
            first_vertex: 0,
            instances: 0..1,
            source: Source::Strip,
            pose: None,
            is_face: false,
            is_in_mouth: false,
            center: strip.center,
            fade: None,
            // Above all stickers of the map.
            layer: if strip.sticker.is_some() {
                usize::MAX
            } else {
                0
            },
            is_on_glass: strip.sticker == Some(true),
        }
    }

    fn make_layout(&mut self) -> Result<(), String> {
        let gpu = self.storage.gpu.clone();
        let device = &gpu.device;
        // Every device takes at least 128 bytes.
        const { assert!(size_of::<Constants>() <= 128) };
        let constants = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .size(size_of::<Constants>() as u32)];
        let around = self.around.as_ref().expect("cubes are loaded first");
        let tables = self.tables.as_ref().expect("materials are loaded first");
        let mut set_layouts = vec![tables.layout, around.tables.layout];
        set_layouts.extend(self.moving.as_ref().map(|moving| moving.tables.layout));
        if gpu.rays.is_ok() && !self.pictures.is_empty() {
            // As long for all maps, or the driver would compile the shaders anew for each of them.
            let room = self.pictures.len().next_multiple_of(ROOM_FOR_PICTURES);
            self.pictures.resize(room, self.pictures[0]);
            // The number of the last one is fixed, so an empty one may have to come before it.
            let empty = Tables::new(&gpu, &[], 0, "preparing rays")?;
            let own = rays::tables(&gpu, self.pictures.len(), self.places.len())?;
            set_layouts.resize(RAYS as usize, empty.layout);
            set_layouts.push(own.layout);
            self.ray_tables = Some([empty, own]);
        }
        let info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&set_layouts)
            .push_constant_ranges(&constants);
        // SAFETY: the sets and the constants are those of the shaders.
        self.layout = unsafe { device.create_pipeline_layout(&info, None) }
            .map_err(explain("preparing materials"))?;
        Ok(())
    }

    fn load_materials(
        &mut self,
        upload: &mut Upload,
        geometry: &Geometry,
        materials: &Materials,
        format: vk::Format,
    ) -> Result<(), String> {
        let surfaces = geometry.surfaces.iter().chain(&geometry.distant);
        let mut used: Vec<_> = surfaces.map(|surface| surface.material).collect();
        used.extend(geometry.props.surfaces.iter().map(|s| s.material));
        let sky: Vec<_> = geometry.flat_sky.iter().map(|side| side.0).collect();
        used.extend(&sky);
        used.extend(&geometry.effects.materials);
        used.sort_unstable();
        used.dedup();
        let gpu = self.storage.gpu.clone();
        let bindings: [Binding; LAMPS as usize + 1] = std::array::from_fn(|number| {
            let number = number as u32;
            let kind = match number {
                LAMPS => vk::DescriptorType::STORAGE_BUFFER,
                _ => vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            };
            (number, kind, 1, vk::ShaderStageFlags::FRAGMENT)
        });
        self.screens = Screens::new(&gpu, format, materials, &used)?;
        let more = self.screens.as_ref().map_or(0, Screens::count);
        let tables = Tables::new(&gpu, &bindings, used.len() + more, "preparing materials")?;
        let mut sets = tables.sets.clone();
        // Screens have two.
        let mut second_sets = sets.split_off(used.len()).into_iter();
        self.tables = Some(tables);
        if used.is_empty() {
            return Ok(());
        }

        // For materials that are just a color.
        let white = self.add_image(upload, UNPACKED, [1, 1], [1, 1], FLAT_VIEW, |_| {
            Ok(([1, 1], vec![255; 4].into()))
        })?;
        let (_, white) = white;
        // For water without waves.
        let (_, calm) = self.add_image(upload, UNPACKED, [1, 1], [1, 1], ARRAY_VIEW, |_| {
            Ok(([1, 1], vec![128, 128, 255, 0].into()))
        })?;
        let light = &geometry.light;
        let size = light.size.map(|side| side as u32);
        let format = color::LIGHT_FORMAT;
        let light = self.add_image(upload, format, size, [1, 1], FLAT_VIEW, |_| {
            let samples = light.samples.iter().map(|sample| color::light(*sample));
            Ok((size, bytes_of(&samples.collect::<Vec<_>>()).to_vec().into()))
        })?;
        let light_view;
        (self.light, light_view) = light;
        let light_sampler = self.sampler([false; 2], false)?;
        let image_info = |view, sampler| {
            vk::DescriptorImageInfo::default()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(view)
                .sampler(sampler)
        };
        // The buffer may not be empty.
        let lamps = match &geometry.props.lamps[..] {
            [] => &[0; size_of::<Lamp>()][..],
            lamps => bytes_of(lamps),
        };
        self.lamps = self.fill(upload, lamps, vk::BufferUsageFlags::STORAGE_BUFFER)?;
        self.lamp_list.clone_from(&geometry.props.lamps);
        let lamps = [vk::DescriptorBufferInfo::default()
            .buffer(self.lamps)
            .range(vk::WHOLE_SIZE)];
        // Waves are another kind of image, so a texture can be there twice.
        let mut views: HashMap<(usize, vk::ImageViewType), vk::ImageView> = HashMap::new();
        for (number, set) in used.into_iter().zip(sets) {
            self.sets[number] = set;
            let material = &materials.materials[number];
            let is_sky = sky.contains(&number);
            let mut images = Vec::new();
            let second_normals = material.second_normals.or(material.normals);
            // Otherwise the edges of the sky would show the opposite ones, and an eye several irises.
            let is_iris = material.second_does == Second::Iris;
            for (texture, is_single) in [
                (material.base, is_sky),
                (material.second, is_iris),
                (material.normals, false),
                (second_normals, false),
                (material.detail, false),
                (material.mask, false),
            ] {
                let (view, sampler) = match texture {
                    None => (white, self.sampler([true; 2], false)?),
                    Some(number) => {
                        let texture = &materials.textures[number];
                        let view = match views.get(&(number, FLAT_VIEW)) {
                            Some(view) => *view,
                            None => {
                                let view =
                                    self.add_texture(upload, texture, FLAT_VIEW, materials)?;
                                views.insert((number, FLAT_VIEW), view);
                                view
                            }
                        };
                        let is_point = texture.flags & POINT_SAMPLING != 0;
                        let repeats = if is_single {
                            [false; 2]
                        } else {
                            texture.repeats()
                        };
                        (view, self.sampler(repeats, is_point)?)
                    }
                };
                images.push(image_info(view, sampler));
            }
            images.push(image_info(light_view, light_sampler));
            let filmed = self.screens.as_ref().map(Screens::views);
            let screen = filmed.filter(|_| material.screen.is_some());
            // Maps put the picture anywhere, not only from 0 to 1.
            if let Some([view, _]) = screen {
                images[0] = image_info(view, self.sampler([true; 2], false)?);
            }
            if gpu.rays.is_ok() {
                self.first_pictures[number] = self.pictures.len() as u32;
                self.pictures.extend(&images[..2]);
            }
            if material.kind == Kind::Water {
                // The pictures of its waves are there in place of the normals.
                let view = match material.waves.picture {
                    None => calm,
                    Some(number) => match views.get(&(number, ARRAY_VIEW)) {
                        Some(view) => *view,
                        None => {
                            let texture = &materials.textures[number];
                            let view = self.add_texture(upload, texture, ARRAY_VIEW, materials)?;
                            views.insert((number, ARRAY_VIEW), view);
                            view
                        }
                    },
                };
                images[NORMALS] = image_info(view, self.sampler([true; 2], false)?);
            }
            let fill = |set, images: &[vk::DescriptorImageInfo]| {
                let writes = [
                    vk::WriteDescriptorSet::default()
                        .dst_set(set)
                        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                        .image_info(images),
                    vk::WriteDescriptorSet::default()
                        .dst_set(set)
                        .dst_binding(LAMPS)
                        .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                        .buffer_info(&lamps),
                ];
                // SAFETY: the images go into the bindings from 0 on, which are alike.
                unsafe { gpu.device.update_descriptor_sets(&writes, &[]) };
            };
            fill(set, &images);
            if let Some([_, view]) = screen {
                let second = second_sets.next().expect("they were counted");
                images[0].image_view = view;
                fill(second, &images);
                let screens = self.screens.as_mut().expect("it has this material");
                screens.set_tables(number, [set, second]);
            }
        }
        Ok(())
    }

    fn add_texture(
        &mut self,
        upload: &mut Upload,
        texture: &Texture,
        kind: vk::ImageViewType,
        materials: &Materials,
    ) -> Result<vk::ImageView, String> {
        // Levels too large for the device are left out.
        let max_side = self.storage.gpu.max_side;
        let fits = |level: &usize| {
            let level = texture.level(*level);
            level.width.max(level.height) <= max_side
        };
        let Some(first) = (0..texture.level_count()).find(fits) else {
            let warning = format!("{}: too large for this graphics card", texture.name);
            self.warnings.push(warning);
            return self.add_texture(upload, &materials.textures[CHECKERBOARD], kind, materials);
        };
        if texture.is_compressed_hdr {
            let warning = format!("{}: compressed HDR is shown as it is stored", texture.name);
            self.warnings.push(warning);
        }
        let largest = texture.level(first);
        let compressed =
            color::compressed(largest.format).filter(|_| self.storage.gpu.uses_compressed_textures);
        let levels = (texture.level_count() - first) as u32;
        let size = [largest.width, largest.height];
        let format = compressed.unwrap_or(UNPACKED);
        let frames = if kind == ARRAY_VIEW {
            texture.frame_count()
        } else {
            1
        };
        let layers = [levels, frames as u32];
        let made = self.add_image(upload, format, size, layers, kind, |number| {
            let number = first + number as usize;
            let level = texture.level(number);
            let mut data = pixels(texture, 0, number, compressed.is_some())?;
            for frame in 1..frames {
                let more = pixels(texture, frame, number, compressed.is_some())?;
                data.to_mut().extend_from_slice(&more);
            }
            Ok(([level.width, level.height], data))
        });
        made.map(|(_, view)| view)
    }

    /// What things reflect, and black for those that reflect nothing.
    fn load_cubes(
        &mut self,
        upload: &mut Upload,
        materials: &Materials,
        frames: usize,
    ) -> Result<(), String> {
        let black = |_| Ok(([1, 1], vec![0; 4 * 6].into()));
        let (_, black) = self.add_image(upload, UNPACKED, [1, 1], [1, 6], CUBE_VIEW, black)?;
        let mut views = vec![black];
        let uses_compressed = self.storage.gpu.uses_compressed_textures;
        for sides in &materials.cubes {
            let largest = sides[0].level(0);
            if largest.width > LARGEST_CUBE {
                let name = &sides[0].name;
                let warning = format!("{name}: too large, nothing reflects it");
                self.warnings.push(warning);
                views.push(black);
                continue;
            }
            let compressed = color::compressed(largest.format).filter(|_| uses_compressed);
            let format = compressed.unwrap_or(UNPACKED);
            let size = [largest.width, largest.height];
            let levels = sides[0].level_count() as u32;
            let layers = [levels, 6];
            let (_, view) = self.add_image(upload, format, size, layers, CUBE_VIEW, |number| {
                let level = sides[0].level(number as usize);
                let mut data = Vec::new();
                for side in sides {
                    data.extend_from_slice(&pixels(
                        side,
                        0,
                        number as usize,
                        compressed.is_some(),
                    )?);
                }
                Ok(([level.width, level.height], data.into()))
            })?;
            views.push(view);
        }
        let sampler = self.sampler([false; 2], false)?;
        let (_, white) = self.add_image(upload, UNPACKED, [1, 1], [1, 1], FLAT_VIEW, |_| {
            Ok(([1, 1], vec![255; 4].into()))
        })?;
        let spot = match materials.spot {
            Some(number) => {
                self.add_texture(upload, &materials.textures[number], FLAT_VIEW, materials)?
            }
            None => {
                let round = |_| Ok(([ROUND as u32; 2], round_spot().into()));
                let size = [ROUND as u32; 2];
                self.add_image(upload, UNPACKED, size, [1, 1], FLAT_VIEW, round)?
                    .1
            }
        };
        let spot = Shown(spot, sampler, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
        let shadow = Shown(self.shadow.view, self.shadow.sampler, shadow::LAYOUT);
        let gpu = &self.storage.gpu;
        let shown = [spot, shadow];
        self.around = Some(Around::new(gpu, &views, white, sampler, shown, frames)?);
        Ok(())
    }

    fn add_image<'a>(
        &mut self,
        upload: &mut Upload,
        format: vk::Format,
        size: [u32; 2],
        [levels, sides]: [u32; 2],
        kind: vk::ImageViewType,
        level: impl FnMut(u32) -> Result<([u32; 2], Cow<'a, [u8]>), String>,
    ) -> Result<(vk::Image, vk::ImageView), String> {
        let (image, view) = self.storage.image(&ImageInfo {
            format,
            size,
            levels,
            sides,
            kind,
            usage: vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
            aspect: vk::ImageAspectFlags::COLOR,
        })?;
        upload.image(image, sides, (0..levels).map(level))?;
        Ok((image, view))
    }

    fn sampler(&mut self, repeats: [bool; 2], is_point: bool) -> Result<vk::Sampler, String> {
        if let Some(sampler) = self.samplers.get(&(repeats, is_point)) {
            return Ok(*sampler);
        }
        let [u, v] = repeats.map(|repeats| match repeats {
            true => vk::SamplerAddressMode::REPEAT,
            false => vk::SamplerAddressMode::CLAMP_TO_EDGE,
        });
        let (filter, mip_filter) = if is_point {
            (vk::Filter::NEAREST, vk::SamplerMipmapMode::NEAREST)
        } else {
            (vk::Filter::LINEAR, vk::SamplerMipmapMode::LINEAR)
        };
        let gpu = &self.storage.gpu;
        let anisotropy = gpu.max_anisotropy.filter(|_| !is_point);
        let info = vk::SamplerCreateInfo::default()
            .address_mode_u(u)
            .address_mode_v(v)
            .mag_filter(filter)
            .min_filter(filter)
            .mipmap_mode(mip_filter)
            .max_lod(vk::LOD_CLAMP_NONE)
            .anisotropy_enable(anisotropy.is_some())
            .max_anisotropy(anisotropy.unwrap_or(1.0).min(MAX_ANISOTROPY));
        // SAFETY: anisotropy is only asked for if the device was opened with it.
        let sampler = unsafe { gpu.device.create_sampler(&info, None) }
            .map_err(explain("preparing textures"))?;
        self.samplers.insert((repeats, is_point), sampler);
        Ok(sampler)
    }

    fn load_geometry(
        &mut self,
        upload: &mut Upload,
        geometry: &Geometry,
        materials: &Materials,
    ) -> Result<(), String> {
        let reflects = !self.storage.gpu.is_dull;
        let mut indices: Vec<u32> = Vec::with_capacity(geometry.indices.len());
        let mut batches = |surfaces: &[Surface], is_wanted: fn(Kind) -> bool| {
            let surfaces = surfaces.iter().filter(|surface| is_wanted(surface.kind));
            join(surfaces, geometry, materials, reflects, &mut indices)
        };
        self.batches = batches(&geometry.surfaces, |_| true);
        for batch in &mut self.batches {
            if let Some(entity) = batch.entity
                && batch.look.is_screen()
                && batch.pipeline.mixing == Mixing::Added
            {
                batch.look.color[3] *= color::share_of_layer(geometry.layers(entity));
            }
        }
        self.distant = batches(&geometry.distant, |_| true);
        self.windows = [
            batches(&geometry.windows, |k| k == Kind::Sky { is_flat: true }),
            batches(&geometry.windows, |k| k != Kind::Sky { is_flat: true }),
        ];
        for (material, side) in &geometry.flat_sky {
            let start = indices.len() as u32;
            indices.extend(&geometry.indices[side.clone()]);
            self.flat_sky.push(Batch {
                entity: None,
                pipeline: PipelineKey {
                    writes_depth: false,
                    ..PipelineKey::of(Mixing::Backdrop)
                },
                material: *material,
                look: Look::new(&materials.materials[*material], Kind::Opaque, false, false),
                cube: None,
                indices: start..indices.len() as u32,
                first_vertex: 0,
                instances: 0..1,
                source: Source::Map,
                pose: None,
                is_face: false,
                is_in_mouth: false,
                center: Vec3::ZERO,
                fade: None,
                layer: 0,
                is_on_glass: false,
            });
        }
        for &number in &geometry.effects.materials {
            let material = &materials.materials[number];
            // Walls name theirs, and what is left of a pane goes on to shine.
            let cube = material.reflection.and_then(|reflection| reflection.cube);
            let look = Look::new(material, material.kind, cube.is_some(), reflects);
            // The order alone tells which mark on a wall covers another.
            let on_wall = PipelineKey {
                is_two_sided: material.is_two_sided,
                writes_depth: false,
                ..PipelineKey::of(Mixing::new(material.kind))
            };
            self.strips.insert(number, (look, on_wall, cube));
        }
        let props = &geometry.props;
        let first_index = indices.len() as u32;
        for (number, surfaces) in &props.looks {
            let surfaces = props.surfaces[surfaces.clone()].iter();
            let batches = surfaces.map(|surface| Batch {
                source: Source::Figure,
                ..batch_of(surface, first_index, materials, reflects)
            });
            self.looks.insert(*number, batches.collect());
        }
        for (batches, is_distant) in [(&mut self.batches, false), (&mut self.distant, true)] {
            let placed = place(props, is_distant, first_index, materials, reflects);
            batches.extend(placed);
            // Things that are drawn alike come together.
            batches.sort_by_key(|batch| {
                let kind = (batch.pipeline, batch.material);
                (batch.is_sorted(), batch.layer, kind)
            });
        }
        indices.extend(&props.indices);

        let model_vertices: Vec<_> = props
            .vertices
            .iter()
            .map(|vertex| ModelVertex {
                position: vertex.position,
                normal: vertex.normal,
                uvs: [vertex.uv, vertex.second_uv],
                tangent: vertex.tangent,
                light: vertex.light.map_or([0.0; 4], |light| {
                    let [r, g, b] = color::vertex_light(light);
                    [r, g, b, 1.0]
                }),
            })
            .collect();
        let placed: Vec<_> = props.instances.iter().map(Placed::from).collect();
        if self.storage.gpu.rays.is_ok() {
            self.stands[0] = placed.iter().map(|placed| placed.rows).collect();
            self.are_clear = props.instances.iter().map(|own| own.is_clear).collect();
        }
        let moving = props.moving_vertices.iter().map(moving::Vertex::from);
        let moving: Vec<_> = moving.collect();
        let vertices = [
            bytes_of(&geometry.vertices),
            bytes_of(&model_vertices),
            bytes_of(&placed),
            bytes_of(&moving),
        ];
        for (number, bytes) in vertices.into_iter().enumerate() {
            let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
            self.vertices[number] = self.fill(upload, bytes, usage)?;
        }
        let usage = vk::BufferUsageFlags::INDEX_BUFFER;
        self.indices = self.fill(upload, bytes_of(&indices), usage)?;
        Ok(())
    }

    /// A new buffer with these bytes, null if there are none.
    fn fill(
        &mut self,
        upload: &mut Upload,
        bytes: &[u8],
        usage: vk::BufferUsageFlags,
    ) -> Result<vk::Buffer, String> {
        if bytes.is_empty() {
            return Ok(vk::Buffer::null());
        }
        let usage = usage | vk::BufferUsageFlags::TRANSFER_DST;
        let buffer = self.storage.buffer(bytes.len() as u64, usage)?;
        upload.buffer(buffer, 0, bytes)?;
        Ok(buffer)
    }

    fn make_pipelines(&mut self, pass: &Pass) -> Result<(), String> {
        let gpu = self.storage.gpu.clone();
        let failed = explain("preparing shaders");
        for code in [
            MAP_SHADER,
            MAP_COLORS,
            MODEL_SHADER,
            MODEL_COLORS,
            moving::SHADER,
            WATER_COLORS,
            SHADOW_HOLES,
        ] {
            self.shaders.push(shader(&gpu, code)?);
        }
        let mut keys = self.keys(|_| true);
        if gpu.has_shadows {
            let shadows = keys.iter().filter_map(|key| key.bare(Turn::Shadow));
            let shadows: Vec<_> = shadows.collect();
            keys.extend(shadows);
        }
        keys.sort_unstable();
        keys.dedup();
        for key in keys {
            let pipeline = self.make_pipeline(pass, key, &self.shaders, false);
            self.pipelines.insert(key, pipeline.map_err(&failed)?);
        }
        Ok(())
    }

    /// What is needed to draw these, whatever the map asks for.
    fn keys(&self, is_wanted: impl Fn(&Batch) -> bool) -> Vec<PipelineKey> {
        let sky = self.flat_sky.iter().chain(self.windows.iter().flatten());
        let all = sky.chain(&self.distant).chain(&self.batches);
        let all = all.filter(|batch| is_wanted(batch));
        let looks = self.looks.values().flatten();
        let looks = looks.filter(|batch| is_wanted(batch));
        // The map can ask to let these shine through at any time.
        let painted = all.clone().filter(|batch| batch.entity.is_some());
        let painted = painted.chain(looks.clone());
        let fading = all.clone().filter(|batch| batch.fade.is_some());
        let fading: Vec<_> = fading.flat_map(|batch| batch.pipeline.fading()).collect();
        let painted = painted.flat_map(|batch| {
            [Mixing::Over, Mixing::Added].map(|mixing| batch.pipeline.mixed(mixing))
        });
        let mut keys: Vec<_> = painted.chain(fading).collect();
        keys.extend(all.chain(looks).map(|batch| batch.pipeline));
        if !self.strips.is_empty() {
            keys.extend([
                strip_pipeline(true, false, false),
                strip_pipeline(true, true, false),
                strip_pipeline(false, false, false),
                strip_pipeline(false, false, true),
            ]);
            let stickers = self.strips.values();
            keys.extend(stickers.map(|(_, on_wall, _)| *on_wall));
        }
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    /// Switches rays on or off for all frames from now on.
    pub fn set_rays(
        &mut self,
        pass: &Pass,
        level: RayLevel,
        sign: &mut dyn FnMut(),
    ) -> Result<(), String> {
        let is_on = level != RayLevel::Off;
        let gpu = self.storage.gpu.clone();
        if let (true, Some(reason)) = (is_on, gpu.why_no_rays()) {
            return Err(reason.to_owned());
        }
        // Without pictures or triangles there is nothing to see.
        let is_empty = self.pictures.is_empty() || self.indices == vk::Buffer::null();
        if is_on == self.rays.is_some() || is_empty {
            self.level = level;
            return Ok(());
        }
        gpu.wait();
        self.has_direct = false;
        if !is_on {
            self.level = level;
            self.rays = None;
            self.soft = None;
            for (_, pipeline) in self.traced.drain().chain(self.solid.drain()) {
                // SAFETY: the card is idle.
                unsafe { gpu.device.destroy_pipeline(pipeline, None) };
            }
            return Ok(());
        }
        let failed = explain("preparing shaders");
        if self.traced_shaders.is_empty() {
            let [map, model, water] = TRACED_COLORS;
            let own = [
                shader(&gpu, map)?,
                shader(&gpu, model)?,
                shader(&gpu, water)?,
            ];
            self.traced_shaders = self.shaders.clone();
            for (place, shader) in COLORS.into_iter().zip(own) {
                self.traced_shaders[place] = shader;
            }
        }
        // The hands are always traced, and they follow bones.
        for key in self.keys(|batch| batch.look.is_traced() || batch.pipeline.is_moving) {
            // They are there already if something below failed the last time.
            if self.traced.contains_key(&key) {
                continue;
            }
            sign();
            let pipeline = self.make_pipeline(pass, key, &self.traced_shaders, false);
            self.traced.insert(key, pipeline.map_err(&failed)?);
        }
        let solids = soft::solids(&gpu, pass.format)?;
        let mut keys = self.keys(|_| true);
        let early: Vec<_> = keys
            .iter()
            .filter_map(|key| key.bare(Turn::Early))
            .collect();
        keys.extend(early);
        for key in keys {
            if !self.solid.contains_key(&key) {
                sign();
                let pipeline = self.make_pipeline(&solids, key, &self.traced_shaders, true);
                self.solid.insert(key, pipeline.map_err(&failed)?);
            }
        }
        let (still, shapes) = self.still();
        let buffers = rays::Buffers {
            map: (self.vertices[MAP_VERTICES as usize], self.counts[0]),
            models: (self.vertices[MODEL_VERTICES as usize], self.counts[1]),
            moving: self.vertices[MOVING_VERTICES as usize],
            indices: self.indices,
            places: self.vertices[INSTANCES as usize],
        };
        let tables = self.ray_tables.as_ref().expect("made with the pictures");
        let pictures = &self.pictures;
        let rays = Rays::new(&gpu, tables, pictures, buffers, &still, &shapes)?;
        self.rays = Some(rays);
        self.level = level;
        Ok(())
    }

    /// Whether [`Self::set_direct`] has got something.
    pub fn has_direct(&self) -> bool {
        self.has_direct
    }

    /// While there are rays: lets them find the shadows of these lamps on walls. `size` is that of the
    /// picture with the baked light.
    pub fn set_direct(&mut self, direct: Option<(&Direct, [usize; 2])>) -> Result<(), String> {
        let Some(rays) = &mut self.rays else {
            return Ok(());
        };
        let gpu = &self.storage.gpu;
        gpu.wait();
        rays.walls = None;
        self.has_direct = direct.is_some();
        if let Some((direct, size)) = direct {
            let tables = self.ray_tables.as_ref().expect("made with the pictures");
            let layouts = tables.each_ref().map(|own| own.layout);
            rays.walls = Walls::new(gpu, direct, &self.lamp_list, size, layouts)?;
        }
        Ok(())
    }

    /// How much memory of the card the structures of the map for rays take, in bytes.
    pub fn size_of_rays(&self) -> Option<u64> {
        self.rays.as_ref().map(|rays| rays.size)
    }

    /// `None` for what rays do not meet.
    fn mesh(&self, batch: &Batch) -> Option<Mesh> {
        let PipelineKey {
            mixing,
            is_two_sided,
            ..
        } = batch.pipeline;
        let corners = match (batch.source, batch.pose) {
            (Source::Strip, _) => Corners::Strip,
            (_, Some(pose)) => Corners::Moving(batch.is_face, self.moving.as_ref()?.address(pose)),
            _ if batch.pipeline.is_moving => return None,
            _ if batch.pipeline.is_model => Corners::Model,
            _ => Corners::Map,
        };
        let is_water = batch.pipeline.is_water;
        Some(Mesh {
            corners,
            indices: batch.indices.clone(),
            first_vertex: batch.first_vertex,
            look: batch.look,
            mixing,
            picture: self.first_pictures[batch.material],
            // The eyes are inside of the box with the sky.
            is_two_sided: is_two_sided || mixing == Mixing::Backdrop,
            is_thin: (mixing.is_see_through() || batch.layer > 0) && !is_water,
            is_sticker: batch.layer > 0,
            window: (mixing == Mixing::Window).then_some(false),
        })
    }

    /// Everything that stays for the whole map, and all models that something else may look like.
    fn still(&self) -> (Vec<Still>, Vec<Mesh>) {
        let mut still = Vec::new();
        for (batches, space) in [
            (&self.batches, rays::Space::Map),
            (&self.distant, rays::Space::Room),
            (&self.flat_sky, rays::Space::FlatSky),
        ] {
            let mut of_map: BTreeMap<Option<usize>, Vec<Mesh>> = BTreeMap::new();
            for batch in batches {
                let Some(mesh) = self.mesh(batch) else {
                    continue;
                };
                if mesh.corners == Corners::Map {
                    of_map.entry(batch.entity).or_default().push(mesh);
                    continue;
                }
                let place = |n: u32| rays::StillPlace {
                    rows: self.stands[0][n as usize],
                    placed: n,
                    fade: batch.fade,
                    is_clear: self.are_clear[n as usize],
                };
                still.push(Still {
                    meshes: vec![mesh],
                    space,
                    entity: None,
                    places: batch.instances.clone().map(place).collect(),
                });
            }
            if space == rays::Space::Map {
                for (is_flat, windows) in [true, false].into_iter().zip(&self.windows) {
                    for batch in windows {
                        let window = self.mesh(batch).map(|mesh| Mesh {
                            window: Some(is_flat),
                            ..mesh
                        });
                        of_map.entry(batch.entity).or_default().extend(window);
                    }
                }
            }
            for (entity, meshes) in of_map {
                still.extend(rays::alike(meshes).map(|meshes| Still {
                    meshes,
                    space,
                    entity,
                    places: Vec::new(),
                }));
            }
        }
        let shapes = self.looks.values().flatten();
        let shapes = shapes.filter_map(|batch| self.mesh(batch));
        (still, shapes.collect())
    }

    /// Everything that is only there in this frame, except for the hands: these do not see
    /// themselves.
    fn now(&self) -> Vec<Now> {
        let mut now = Vec::new();
        let place = |n: u32| (self.stands[1][n as usize], n | rays::OF_FRAME);
        for (batches, space) in [
            (&self.figures[0], rays::Space::Map),
            (&self.figures[1], rays::Space::Room),
            (&self.lights[0], rays::Space::FlatSky),
        ] {
            let mut strips = Vec::new();
            let mut poses: BTreeMap<(usize, u32), Vec<Mesh>> = BTreeMap::new();
            for batch in batches {
                // Whether such a light is hidden was only looked up for the eyes.
                let mesh = self.mesh(batch).filter(|_| !batch.pipeline.is_in_front);
                match (mesh, batch.pose) {
                    (None, _) => {}
                    (Some(mesh), _) if batch.source == Source::Strip => strips.push(mesh),
                    (Some(mesh), Some(pose)) => {
                        let key = (pose, batch.instances.start);
                        poses.entry(key).or_default().push(mesh);
                    }
                    (Some(mesh), None) => now.push(Now {
                        meshes: vec![mesh],
                        space,
                        places: batch.instances.clone().map(place).collect(),
                    }),
                }
            }
            let still = [0, 1, 2].map(|n| Mat4::IDENTITY.row(n).into());
            now.extend(rays::alike(strips).map(|meshes| Now {
                meshes,
                space,
                places: vec![(still, 0)],
            }));
            for ((_, number), meshes) in poses {
                // The bones have moved them to their place already.
                now.extend(rays::alike(meshes).map(|meshes| Now {
                    meshes,
                    space,
                    places: vec![(still, place(number).1)],
                }));
            }
        }
        now
    }

    fn make_pipeline(
        &self,
        pass: &Pass,
        key: PipelineKey,
        shaders: &[vk::ShaderModule],
        is_for_soft: bool,
    ) -> Result<vk::Pipeline, vk::Result> {
        let PipelineKey {
            turn,
            mixing,
            is_two_sided,
            is_model,
            writes_depth,
            is_moving,
            is_in_front,
            is_water,
        } = key;
        // By number, see `surface.glsl`.
        // What does not hide the rest leaves the pictures beside the colors as they are.
        let splits = is_for_soft && writes_depth && turn == Turn::Whole && mixing != Mixing::Window;
        let constants = [
            mixing.number(),
            color::DIRECTED_LIGHT.to_bits(),
            u32::from(splits),
        ];
        let entries = [0, 1, 2].map(|number| {
            vk::SpecializationMapEntry::default()
                .constant_id(number)
                .offset(4 * number)
                .size(4)
        });
        let specialization = vk::SpecializationInfo::default()
            .map_entries(&entries)
            .data(bytes_of(&constants));
        let first_shader = if is_model { 2 } else { 0 };
        let mut stages = vec![
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(shaders[if is_moving { 4 } else { first_shader }])
                .name(c"main"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(shaders[if is_water { 5 } else { first_shader + 1 }])
                .name(c"main")
                .specialization_info(&specialization),
        ];
        let is_shadow = turn == Turn::Shadow;
        let is_bare = is_shadow || turn == Turn::Early;
        if is_bare {
            stages[1].module = self.shaders[6];
            stages[1].p_specialization_info = std::ptr::null();
        }
        if mixing == Mixing::Window || is_bare && mixing == Mixing::Solid {
            stages.truncate(1);
        }

        let (bindings, attributes) = match (is_model, is_moving) {
            (_, true) => moving_input(),
            (true, _) => model_input(),
            (false, _) => map_input(),
        };
        let input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attributes);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);

        // The size is set while drawing.
        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .cull_mode(if is_two_sided {
                vk::CullModeFlags::NONE
            } else {
                vk::CullModeFlags::BACK
            })
            .front_face(vk::FrontFace::CLOCKWISE)
            // A little farther than what comes later, or rounding could hide that.
            .depth_bias_enable(turn == Turn::Early)
            .depth_bias_constant_factor(-4.0)
            .line_width(1.0);
        let samples = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        // Nearer is larger, see `camera`.
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(mixing != Mixing::Backdrop && !is_in_front)
            .depth_write_enable(writes_depth)
            .depth_compare_op(vk::CompareOp::GREATER_OR_EQUAL);
        let (own, behind) = match mixing {
            Mixing::Added => (vk::BlendFactor::SRC_ALPHA, vk::BlendFactor::ONE),
            Mixing::Covering => (vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA),
            Mixing::Modulated => (vk::BlendFactor::DST_COLOR, vk::BlendFactor::ZERO),
            // Twice the product of both: one half changes nothing.
            Mixing::ModulatedTwice => (vk::BlendFactor::DST_COLOR, vk::BlendFactor::SRC_COLOR),
            _ => (
                vk::BlendFactor::SRC_ALPHA,
                vk::BlendFactor::ONE_MINUS_SRC_ALPHA,
            ),
        };
        // Alpha stays at 1: the picture itself is never transparent.
        let colors = match mixing {
            _ if turn == Turn::Depth || is_bare => vk::ColorComponentFlags::empty(),
            Mixing::Window => vk::ColorComponentFlags::empty(),
            _ => {
                vk::ColorComponentFlags::R | vk::ColorComponentFlags::G | vk::ColorComponentFlags::B
            }
        };
        let beside = vk::PipelineColorBlendAttachmentState::default().color_write_mask(if splits {
            vk::ColorComponentFlags::RGBA
        } else {
            vk::ColorComponentFlags::empty()
        });
        let blend = [
            vk::PipelineColorBlendAttachmentState::default()
                .color_write_mask(colors)
                .blend_enable(mixing.is_see_through() || turn == Turn::Colors)
                .src_color_blend_factor(own)
                .dst_color_blend_factor(behind),
            beside,
            beside,
        ];
        // A lamp sees no colors.
        let count = match (is_shadow, is_for_soft) {
            (true, _) => 0,
            (_, false) => 1,
            (_, true) => blend.len(),
        };
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend[..count]);
        let pass = if is_shadow { &self.shadow.pass } else { pass };

        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .dynamic_state(&dynamic)
            .rasterization_state(&raster)
            .multisample_state(&samples)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .layout(self.layout)
            .render_pass(pass.pass);
        let device = &self.storage.gpu.device;
        let cache = vk::PipelineCache::null();
        // SAFETY: all parts are alive and match the shaders.
        let made = unsafe { device.create_graphics_pipelines(cache, &[info], None) };
        made.map(|pipelines| pipelines[0])
            .map_err(|(_, result)| result)
    }

    /// Adds the commands that draw the map into one image of the target.
    pub fn draw(
        &mut self,
        commands: vk::CommandBuffer,
        target: &Target,
        image: usize,
        view: &View,
    ) -> Result<(), String> {
        let raw = self.fit_raw(target)?;
        let size = raw.as_ref().map_or(target.size, |raw| raw.target.size);
        if let Some(raw) = raw.as_ref().filter(|_| self.rays.is_some())
            && self.soft.is_none()
        {
            self.soft = Some(Soft::new(&self.storage.gpu, raw)?);
        }
        self.fit_mirror(target.pass.format, size)?;
        // Rays show what water mirrors, and every water its own.
        let mirror = self.mirror.as_ref().filter(|_| self.rays.is_none());
        let water = mirror.and_then(|_| self.water_in(view, size));
        // shortcut: water that belongs to a brush which moves has waves only on what it mirrors. Put
        // it among the pools when a map shows it alone.
        let is_seen =
            |(middle, radius): &(Vec3, f32)| camera::in_view(view, size, *middle, *radius);
        let has_waves = self.behind.is_some() && self.pools.iter().any(is_seen);
        let raw_now = raw.as_ref().filter(|_| {
            let is_changed = self.blend.is_some() || self.finish != Finish::default();
            has_waves || is_changed || self.soft.is_some()
        });
        let around_eyes = View {
            position: Vec3::ZERO,
            ..*view
        };
        // From some level on rays find the shadows of a beam themselves.
        let side = if self.storage.gpu.has_shadows && self.level < RayLevel::Shadows {
            self.shadow.size
        } else {
            0
        };
        self.fit_second(target.pass.format, target.size)?;
        let has_second = self.second.is_some();
        let film = self.film.filter(|film| {
            if has_second {
                return true;
            }
            let screens = self.screens.as_mut();
            screens.is_some_and(|screens| screens.is_due(film, self.seconds))
        });
        type Fog = [Option<Haze>; 2];
        let parts = |map: Mat4, sky: Mat4, eyes: Vec3, [fog, distant_fog]: Fog| {
            let room = self.sky_camera.map_or_else(
                || Part::new(map, eyes, 1.0, None),
                |sky| {
                    let matrix = map * sky.enlarge();
                    Part::new(matrix, sky.eyes(eyes), sky.scale, distant_fog)
                },
            );
            let near = Part::new(map, eyes, 1.0, fog)
                .with_glare(self.glare)
                .with_shines(&self.shines)
                .with_waves(self.seconds, false)
                .with_beam(self.beam.as_ref(), side);
            [
                Part::new(sky, Vec3::ZERO, 1.0, None),
                room.with_waves(self.seconds, false),
                near,
            ]
        };
        let (map, sky) = (
            camera::matrix(view, size),
            camera::matrix(&around_eyes, size),
        );
        let [a, b, c] = parts(map, sky, view.position, self.fog);
        let c = c
            .with_waves(self.seconds, has_waves)
            .with_mirror(size, water);
        let (map, sky, below) = camera::mirrored(view, size, water.unwrap_or_default());
        let [d, e, f] = parts(map, sky, below, self.fog);
        let filmed_size = match (&self.second, &self.screens) {
            (Some(second), _) => second.target.size,
            (None, screens) => screens.as_ref().map_or(size, Screens::size),
        };
        let filmed = film.map(|film| {
            let (map, sky) = camera::film(&film);
            let [sky, room, near] = parts(map, sky, film.view.position, film.fog);
            [sky, room, near.with_mirror(filmed_size, None)]
        });
        let cover = cover_of(self.fog, self.hides_sky);
        let around = self.around.as_mut().expect("it is made with the scene");
        // No fog comes between the eyes and the hands.
        let hands = Part::new(camera::hands(view, size), view.position, 1.0, None);
        let on_hands = self.beam.map(|beam| Beam {
            color: beam.color.map(|value| value * LAMP_ON_HANDS),
            ..beam
        });
        let hands = hands.with_beam(on_hands.as_ref(), 0);
        let lamp = self.beam.as_ref().map_or(Mat4::IDENTITY, camera::beam);
        let lamp = Part::new(lamp, Vec3::ZERO, 1.0, None);
        let mut all = vec![a, b, c, d, e, f, hands, lamp];
        all.extend(filmed.into_iter().flatten());
        around.store(self.frame, &all)?;
        if let Some(mut rays) = self.rays.take() {
            let now = self.now();
            let far = |place: Vec3| view.position.distance_squared(place);
            let is_large = |own: &Caster| own.radius.powi(2) > LEAST_CASTER * far(own.center);
            self.casters.retain(is_large);
            self.casters
                .sort_by(|a, b| far(a.center).total_cmp(&far(b.center)));
            let far = |glare: &Glare| view.position.distance_squared(glare.place);
            self.shining.sort_by(|a, b| far(a).total_cmp(&far(b)));
            let around = rays::Around {
                eyes: view.position,
                brushes: &self.brushes,
                room: self
                    .sky_camera
                    .map(|sky| (sky.origin, sky.scale, self.fog[1])),
                cover,
                pixel: camera::pixel(size),
                faces: self.faces[self.frame].0.buffer,
                strips: self.corners[self.frame].0.buffer,
                places: self.places[self.frame].0.buffer,
                level: self.level,
                beam: self.beam.as_ref(),
                shades: &Shades::new(view.position, &self.casters, &self.lamp_list),
                shining: &self.shining,
            };
            let built = rays.build(commands, self.frame, &now, &around);
            self.rays = Some(rays);
            built?;
        }

        let device = &self.storage.gpu.device;
        // SAFETY: the commands are being recorded, and everything used is alive.
        unsafe {
            // Everything that is drawn next can show a screen, also what water mirrors.
            if let Some(screens) = &self.screens {
                for picture in screens.pictures.iter().filter(|own| own.is_new) {
                    self.draw_picture(commands, &picture.target, 0, None, None, None);
                    device.cmd_end_render_pass(commands);
                }
            }
            if self.beam.is_some() && side > 0 || self.shadow.is_new {
                self.draw_shadows(commands, view.position);
            }
            if let Some(mirror) = self.mirror.as_ref().filter(|_| self.rays.is_none()) {
                // A new one has to be cleared at least: water reads it in any case.
                if water.is_some() || mirror.is_new {
                    let eyes = water.map(|_| (MIRRORED, below, cover));
                    self.draw_picture(commands, &mirror.target, 0, eyes, None, None);
                    device.cmd_end_render_pass(commands);
                }
            }
            if let Some(film) = film {
                let cover = cover_of(film.fog, film.hides_sky);
                let eyes = Some((FILMED, film.view.position, cover));
                if let Some(second) = &self.second {
                    self.draw_picture(commands, &second.target, 0, eyes, None, None);
                    device.cmd_end_render_pass(commands);
                } else if let Some(screens) = &self.screens {
                    self.draw_picture(commands, &screens.next().target, 0, eyes, None, None);
                    device.cmd_end_render_pass(commands);
                    screens.turn();
                }
            }
            let eyes = Some((0, view.position, cover));
            if let Some(raw) = raw_now {
                let behind = self.behind.as_ref().filter(|_| has_waves);
                let behind = behind.map(|behind| (behind, raw.image));
                self.draw_picture(commands, &raw.target, 0, eyes, behind, self.soft.as_ref());
                device.cmd_end_render_pass(commands);
                self.draw_picture(commands, target, image, None, None, None);
            } else {
                self.draw_picture(commands, target, image, eyes, None, None);
            }
            self.painter
                .draw(commands, target.size, raw_now.is_some(), self.blend);
            device.cmd_end_render_pass(commands);
        }
        self.raw = raw;
        self.shadow.is_new = false;
        if let Some(screens) = &mut self.screens {
            for picture in &mut screens.pictures {
                picture.is_new = false;
            }
        }
        if let Some(mirror) = &mut self.mirror
            && self.rays.is_none()
        {
            mirror.is_new = false;
        }
        Ok(())
    }

    /// Draws something of another size without a finish. What was made for the
    /// usual size stays for later. The card must not be drawing now.
    pub fn aside<T>(
        &mut self,
        draw: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let finish = std::mem::take(&mut self.finish);
        let (raw, mirror) = (self.raw.take(), self.mirror.take());
        let (behind, second) = (self.behind.take(), self.second.take());
        let soft = self.soft.take();
        let result = draw(self);
        self.storage.gpu.wait();
        self.soft = soft;
        (self.finish, self.raw) = (finish, raw);
        // The last step of a picture and water read those that were made last.
        if let Some(raw) = &self.raw {
            self.painter.finish(raw.view);
        }
        self.second = second;
        if let Some(second) = &self.second {
            self.painter.mix_with(second.view);
        }
        let sampler = self.sampler([false; 2], false)?;
        if let (Some(mirror), Some(around)) = (&mirror, &self.around) {
            around.show(MIRROR, mirror.view, sampler);
        }
        self.mirror = mirror;
        if let Some(behind) = behind {
            self.show_behind(behind)?;
        }
        result
    }

    /// Where to draw the map before a picture of this kind is finished. `None`: right into it.
    fn fit_raw(&mut self, target: &Target) -> Result<Option<Mirror>, String> {
        let gpu = self.storage.gpu.clone();
        let has_waves = gpu.bends_water && !self.pools.is_empty();
        let is_plain = self.finish == Finish::default() && self.blend.is_none();
        if is_plain && !has_waves && self.rays.is_none() {
            if self.raw.is_some() {
                gpu.wait();
            }
            self.raw = None;
            return Ok(None);
        }
        let percent = u64::from(self.finish.percent.clamp(1, 100));
        let own = target
            .size
            .map(|side| (u64::from(side) * percent).div_ceil(100) as u32);
        let fits = |raw: &Mirror| raw.size == target.size && raw.target.size == own;
        if let Some(raw) = self.raw.take_if(|raw| fits(raw)) {
            return Ok(Some(raw));
        }
        gpu.wait();
        self.raw = None;
        self.soft = None;
        let format = target.pass.format;
        let raw = Mirror::new(&gpu, format, target.size, own, has_waves)?;
        self.painter.finish(raw.view);
        if has_waves {
            self.show_behind(Behind::new(&gpu, format, own)?)?;
        }
        Ok(Some(raw))
    }

    /// Makes room for the second picture of `blend`, half as wide and half as high as the whole.
    fn fit_second(&mut self, format: vk::Format, size: [u32; 2]) -> Result<(), String> {
        let is_wanted = self.blend.is_some_and(|blend| blend.has_second) && self.film.is_some();
        let fits = |second: &Mirror| is_wanted && second.size == size;
        if self.second.as_ref().map_or(!is_wanted, fits) {
            return Ok(());
        }
        let gpu = self.storage.gpu.clone();
        gpu.wait();
        self.second = None;
        if is_wanted {
            let own = size.map(|side| side.div_ceil(2));
            let second = Mirror::new(&gpu, format, size, own, false)?;
            self.painter.mix_with(second.view);
            self.second = Some(second);
        }
        Ok(())
    }

    /// Water shows this from now on. The card must not be drawing now.
    fn show_behind(&mut self, behind: Behind) -> Result<(), String> {
        let samplers = [
            self.sampler([false; 2], false)?,
            // Not every device can smooth a depth.
            self.sampler([false; 2], true)?,
        ];
        let around = self.around.as_ref().expect("it is made with the scene");
        for ((binding, view), sampler) in BEHIND.into_iter().zip(behind.views).zip(samplers) {
            around.show(binding, view, sampler);
        }
        self.behind = Some(behind);
        Ok(())
    }

    /// Makes a mirror for pictures of this size, if the map needs one.
    fn fit_mirror(&mut self, format: vk::Format, size: [u32; 2]) -> Result<(), String> {
        let gpu = &self.storage.gpu;
        let fits = |mirror: &Mirror| mirror.size == size;
        if self.pools.is_empty()
            || gpu.is_dull
            || self.rays.is_some()
            || self.mirror.as_ref().is_some_and(fits)
        {
            return Ok(());
        }
        gpu.wait();
        let own = size.map(|side| side.div_ceil(smaller(gpu.is_weak)));
        let mirror = Mirror::new(gpu, format, size, own, false)?;
        let view = mirror.view;
        let sampler = self.sampler([false; 2], false)?;
        let around = self.around.as_ref().expect("it is made with the scene");
        around.show(MIRROR, view, sampler);
        self.mirror = Some(mirror);
        Ok(())
    }

    /// The height of the water that a mirror is worth: of all below the eyes that are seen the one
    /// that looks the largest from there. A higher one can lie behind a wall.
    /// shortcut: water at other heights shows the nearest cubemap. Give each its own mirror if two
    /// are ever seen at once.
    fn water_in(&self, view: &View, size: [u32; 2]) -> Option<f32> {
        let is_seen = |(middle, radius): &&(Vec3, f32)| {
            middle.z < view.position.z && camera::in_view(view, size, *middle, *radius)
        };
        let seen = self.pools.iter().filter(is_seen);
        let share = |(middle, radius): &&(Vec3, f32)| radius / middle.distance(view.position);
        let largest = seen.max_by(|a, b| share(a).total_cmp(&share(b)));
        largest.map(|(middle, _)| middle.z)
    }

    /// `from` tells the first of the three parts, see `around`, where the eyes are, and what lies behind
    /// everything in place of the sky. Without it the picture is only black. What is drawn next lies over
    /// it, and the caller ends the pass. With `behind`, which comes with the image of the target, the water
    /// and all that is drawn after it can read what was drawn before. With `soft` everything solid is drawn
    /// there first, and what comes out of it is what the rest lies over.
    ///
    /// # Safety
    /// Commands must be recorded, and no other picture may have been begun.
    unsafe fn draw_picture(
        &self,
        commands: vk::CommandBuffer,
        target: &Target,
        image: usize,
        from: Option<(usize, Vec3, Option<[f32; 3]>)>,
        behind: Option<(&Behind, vk::Image)>,
        soft: Option<&Soft>,
    ) {
        let device = &self.storage.gpu.device;
        let [width, height] = target.size;
        let area = vk::Rect2D::default().extent(vk::Extent2D { width, height });
        let back = |(.., cover): (_, _, Option<_>)| cover.unwrap_or(color::BACKGROUND);
        let [r, g, b] = from.map_or([0.0; 3], back);
        let plain = |float32| vk::ClearValue {
            color: vk::ClearColorValue { float32 },
        };
        let color = plain([r, g, b, 1.0]);
        let farthest = vk::ClearValue::default();
        let clear = [color, farthest];
        let clear_soft = [color, plain([0.0; 4]), plain(soft::CLEAR_SHADE), farthest];
        let pass = behind.map_or(target.pass.pass, |(behind, _)| behind.passes[0].pass);
        let begin = vk::RenderPassBeginInfo::default()
            .render_pass(pass)
            .framebuffer(target.framebuffers[image])
            .render_area(area)
            .clear_values(&clear);
        let begin_first = soft.map_or(begin, |soft| {
            begin
                .render_pass(soft.solids.pass)
                .framebuffer(soft.framebuffer)
                .clear_values(&clear_soft)
        });
        let first_set = if soft.is_some() {
            Set::Solid
        } else {
            Set::Usual
        };
        // Depth goes from this value far away to 1 near the eyes.
        let viewport = |farthest: f32| {
            vk::Viewport::default()
                .width(width as f32)
                .height(height as f32)
                .min_depth(farthest)
                .max_depth(1.0)
        };
        // SAFETY: the caller sees to it that commands are recorded.
        unsafe {
            device.cmd_begin_render_pass(commands, &begin_first, vk::SubpassContents::INLINE);
            device.cmd_set_viewport(commands, 0, &[viewport(0.0)]);
            device.cmd_set_scissor(commands, 0, &[area]);
            if let Some((first, eyes, cover)) = from.filter(|_| self.indices != vk::Buffer::null())
            {
                let is_filmed = first == FILMED;
                // The mirror cannot be read while it is drawn. And whether a lamp is hidden was
                // only looked up for the eyes, so it has none in front of everything.
                let hidden = self.film.filter(|_| is_filmed).and_then(|film| film.hides);
                let is_wanted = |(batch, _): &Item| match first {
                    MIRRORED => !(batch.pipeline.is_water || batch.pipeline.is_in_front),
                    _ => hidden.is_none() || batch.entity != hidden,
                };
                self.bind_buffers(commands);
                self.bind_rays(commands);
                if cover.is_none() {
                    let sky = self.flat_sky.iter();
                    let sky = sky.chain(&self.lights[usize::from(is_filmed)]);
                    self.draw_batches(commands, first + FLAT, first_set, sky.map(still));
                }
                if let Some(sky) = self.sky_camera
                    && cover.is_none()
                    && !(self.distant.is_empty()
                        && self.figures[1].is_empty()
                        && self.filmed[1].is_empty())
                {
                    // Nothing is nearer than these windows, so they stay without 3D sky.
                    // shortcut: also where a window of the other kind is in front of them.
                    device.cmd_set_viewport(commands, 0, &[viewport(1.0)]);
                    let windows = self.shown(&self.windows[0]);
                    self.draw_batches(commands, first + NEAR, first_set, windows);
                    device.cmd_set_viewport(commands, 0, &[viewport(0.0)]);
                    let eyes = sky.eyes(eyes);
                    let distant = self.with_figures(&self.distant, 1, eyes, is_filmed);
                    let distant = distant.filter(is_wanted);
                    let distant = in_order(distant, eyes, &[]);
                    self.draw_batches(commands, first + ROOM, first_set, distant);
                    // The map covers all of it, however near it seemed.
                    let depth = [vk::ClearAttachment::default()
                        .aspect_mask(vk::ImageAspectFlags::DEPTH)
                        .clear_value(clear[1])];
                    let everything = [vk::ClearRect::default().rect(area).layer_count(1)];
                    device.cmd_clear_attachments(commands, &depth, &everything);
                }
                if DOES_SKY_HIDE_MAP {
                    let windows = self.windows.iter().flat_map(|batches| self.shown(batches));
                    self.draw_batches(commands, first + NEAR, first_set, windows);
                }
                let batches = self.with_figures(&self.batches, 0, eyes, is_filmed);
                let batches = batches.filter(is_wanted);
                let mut batches = in_order(batches, eyes, &self.waters);
                if let Some(soft) = soft {
                    let solid = batches.iter().position(|(batch, _)| batch.is_sorted());
                    let rest = batches.split_off(solid.unwrap_or(batches.len()));
                    let early = batches
                        .iter()
                        .map(|(batch, way)| (Cow::Borrowed(&**batch), *way));
                    self.draw_batches(commands, first + NEAR, Set::Early, early);
                    self.draw_batches(commands, first + NEAR, Set::Solid, batches);
                    batches = rest;
                    device.cmd_end_render_pass(commands);
                    let over = &soft.over[usize::from(behind.is_some())];
                    let begin = begin.render_pass(over.pass);
                    device.cmd_begin_render_pass(commands, &begin, vk::SubpassContents::INLINE);
                    soft.draw(commands, self.level >= RayLevel::Shadows);
                    self.bind_rays(commands);
                }
                if let Some((behind, colors)) = behind {
                    let is_water = |(batch, _): &Item| batch.pipeline.is_water;
                    let water = batches.iter().position(is_water).unwrap_or(batches.len());
                    let rest = batches.split_off(water);
                    self.draw_batches(commands, first + NEAR, Set::Usual, batches);
                    batches = rest;
                    device.cmd_end_render_pass(commands);
                    behind.copy(commands, [colors, target.depth]);
                    // Nothing is cleared.
                    let begin = begin.render_pass(behind.passes[1].pass);
                    device.cmd_begin_render_pass(commands, &begin, vk::SubpassContents::INLINE);
                }
                self.draw_batches(commands, first + NEAR, Set::Usual, batches);
                // Not in the mirror: nobody sees the own arms there.
                if first == 0 && !self.hands.is_empty() {
                    // They are in front of everything, however near a wall is.
                    let depth = [vk::ClearAttachment::default()
                        .aspect_mask(vk::ImageAspectFlags::DEPTH)
                        .clear_value(clear[1])];
                    let everything = [vk::ClearRect::default().rect(area).layer_count(1)];
                    device.cmd_clear_attachments(commands, &depth, &everything);
                    let hands = in_order(self.hands.iter().map(still), eyes, &[]);
                    self.draw_batches(commands, HANDS, Set::Usual, hands);
                }
            }
        }
    }

    /// What the beam reaches first. Without a beam nothing is there.
    ///
    /// # Safety
    /// Commands must be recorded, and no picture may have been begun.
    unsafe fn draw_shadows(&self, commands: vk::CommandBuffer, eyes: Vec3) {
        let device = &self.storage.gpu.device;
        let size = self.shadow.size;
        let area = vk::Rect2D::default().extent(vk::Extent2D {
            width: size,
            height: size,
        });
        let viewport = vk::Viewport::default()
            .width(size as f32)
            .height(size as f32)
            .max_depth(1.0);
        // The farthest.
        let clear = [vk::ClearValue::default()];
        let begin = vk::RenderPassBeginInfo::default()
            .render_pass(self.shadow.pass.pass)
            .framebuffer(self.shadow.framebuffer)
            .render_area(area)
            .clear_values(&clear);
        // SAFETY: the caller sees to it that commands are recorded.
        unsafe {
            device.cmd_begin_render_pass(commands, &begin, vk::SubpassContents::INLINE);
            if self.beam.is_some() && self.indices != vk::Buffer::null() && size > 1 {
                device.cmd_set_viewport(commands, 0, &[viewport]);
                device.cmd_set_scissor(commands, 0, &[area]);
                self.bind_buffers(commands);
                let batches = self.with_figures(&self.batches, 0, eyes, false);
                let batches = batches.filter_map(|(batch, way)| {
                    let pipeline = batch.pipeline.bare(Turn::Shadow)?;
                    let batch = batch.into_owned();
                    Some((Cow::Owned(Batch { pipeline, ..batch }), way))
                });
                self.draw_batches(commands, FROM_LAMP, Set::Usual, batches);
            }
            device.cmd_end_render_pass(commands);
        }
    }

    /// # Safety
    /// Commands must be recorded.
    unsafe fn bind_rays(&self, commands: vk::CommandBuffer) {
        if let Some(rays) = &self.rays {
            let graphics = vk::PipelineBindPoint::GRAPHICS;
            let sets = [rays.set(self.frame)];
            // SAFETY: the set belongs to this frame.
            unsafe {
                let device = &self.storage.gpu.device;
                device.cmd_bind_descriptor_sets(commands, graphics, self.layout, RAYS, &sets, &[]);
            }
        }
    }

    /// # Safety
    /// Commands must be recorded, and the map must have triangles.
    unsafe fn bind_buffers(&self, commands: vk::CommandBuffer) {
        let device = &self.storage.gpu.device;
        // SAFETY: see above.
        unsafe {
            for (number, buffer) in (0..).zip(self.vertices) {
                if buffer != vk::Buffer::null() {
                    device.cmd_bind_vertex_buffers(commands, number, &[buffer], &[0]);
                }
            }
            device.cmd_bind_index_buffer(commands, self.indices, 0, vk::IndexType::UINT32);
        }
    }

    /// Batches with the way that they went since the start, once for each place where they are seen.
    fn shown<'a>(&'a self, batches: &'a [Batch]) -> impl Iterator<Item = Item<'a>> {
        const STILL: &[(Mat4, Paint)] = &[(Mat4::IDENTITY, Paint::PLAIN)];
        batches.iter().flat_map(|batch| {
            let ways = batch.entity.map(|entity| self.brushes.get(&entity));
            let ways = ways.map_or(STILL, |ways| ways.map_or(&[], Vec::as_slice));
            let ways = ways.iter().filter(|(_, paint)| paint.opacity > 0.0);
            ways.map(move |(way, paint)| {
                // The color does not count for brushes.
                let paint = Paint {
                    color: [1.0; 3],
                    ..*paint
                };
                let batch = match paint {
                    Paint::PLAIN => Cow::Borrowed(batch),
                    paint => Cow::Owned(batch.clone().painted(paint)),
                };
                (batch, *way)
            })
        })
    }

    /// The same together with the models and strips of this frame, as the player or a camera sees them.
    fn with_figures<'a>(
        &'a self,
        batches: &'a [Batch],
        kind: usize,
        eyes: Vec3,
        is_filmed: bool,
    ) -> impl Iterator<Item = Item<'a>> {
        let (strips, figures): (Vec<_>, Vec<_>) = self.figures[kind]
            .iter()
            .partition(|batch| batch.source == Source::Strip);
        // Only what lies on walls looks the same from everywhere.
        let is_turned = |batch: &&Batch| batch.layer != usize::MAX;
        let strips = strips
            .into_iter()
            .filter(move |batch| !(is_filmed && is_turned(batch)))
            .chain(self.filmed[kind].iter().filter(move |_| is_filmed));
        let figures = figures.into_iter().map(still);
        figures
            .chain(self.shown(batches).flat_map(move |item| faded(item, eyes)))
            .chain(strips.map(still))
    }

    /// # Safety
    /// Must be inside a render pass with the buffers bound.
    unsafe fn draw_batches<'a>(
        &self,
        commands: vk::CommandBuffer,
        part: usize,
        set: Set,
        batches: impl IntoIterator<Item = Item<'a>>,
    ) {
        let device = &self.storage.gpu.device;
        let graphics = vk::PipelineBindPoint::GRAPHICS;
        let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        // Only what differs from the batch before is set.
        let (mut pipeline, mut material, mut look) = (None, None, None);
        let (mut places, mut corners, mut around) = (None, None, None);
        let mut vertices = None;
        for (batch, way) in batches {
            let key = match set {
                // The shader for holes knows only one texture.
                Set::Early if batch.look.is_blend() => None,
                Set::Early => batch.pipeline.bare(Turn::Early),
                _ => Some(batch.pipeline),
            };
            let Some(key) = key else {
                continue;
            };
            let pose = batch.pose.zip(self.moving.as_ref());
            let pose = pose.map(|(number, moving)| moving.pose(number));
            unsafe {
                if batch.pipeline.is_model {
                    let buffer = match batch.source {
                        Source::Figure => self.places[self.frame].0.buffer,
                        _ => self.vertices[INSTANCES as usize],
                    };
                    if places.replace(buffer) != Some(buffer) {
                        device.cmd_bind_vertex_buffers(commands, INSTANCES, &[buffer], &[0]);
                    }
                    let buffer = if batch.is_face {
                        self.faces[self.frame].0.buffer
                    } else {
                        self.vertices[MOVING_VERTICES as usize]
                    };
                    if batch.pipeline.is_moving && vertices.replace(buffer) != Some(buffer) {
                        let (all, start) = ([buffer], [0]);
                        device.cmd_bind_vertex_buffers(commands, MOVING_VERTICES, &all, &start);
                    }
                } else {
                    let buffer = match batch.source {
                        Source::Strip => self.corners[self.frame].0.buffer,
                        _ => self.vertices[MAP_VERTICES as usize],
                    };
                    if corners.replace(buffer) != Some(buffer) {
                        device.cmd_bind_vertex_buffers(commands, MAP_VERTICES, &[buffer], &[0]);
                    }
                }
                let is_traced = batch.look.is_traced() || part == HANDS;
                // Rays know only the first picture of the screens, which may be drawn right now. And the
                // first picture of what a beam meets is drawn in any case.
                let is_usual = part >= FILMED || batch.pipeline.turn == Turn::Shadow;
                let is_traced = self.rays.is_some() && is_traced && !is_usual;
                let wanted = (is_traced, key);
                if pipeline.replace(wanted) != Some(wanted) {
                    let all = match (set, is_traced) {
                        (Set::Solid | Set::Early, _) => &self.solid,
                        (Set::Usual, true) => &self.traced,
                        (Set::Usual, false) => &self.pipelines,
                    };
                    device.cmd_bind_pipeline(commands, graphics, all[&key]);
                }
                let screens = self.screens.as_ref().filter(|_| batch.look.is_screen());
                let (own, set) = match screens.map(|screens| screens.of(batch.material)) {
                    Some((screen, set)) => (batch.look.at(screen, self.seconds), set),
                    None => (batch.look, self.sets[batch.material]),
                };
                // Windows read no textures.
                if batch.pipeline.mixing != Mixing::Window
                    && material.replace(batch.material) != Some(batch.material)
                {
                    let sets = [set];
                    device.cmd_bind_descriptor_sets(commands, graphics, self.layout, 0, &sets, &[]);
                }
                if around.replace(batch.cube) != Some(batch.cube) {
                    let all = self.around.as_ref().expect("it is made with the scene");
                    let (set, start) = all.set(self.frame, part, batch.cube);
                    let (sets, starts) = ([set], [start]);
                    let layout = self.layout;
                    device.cmd_bind_descriptor_sets(commands, graphics, layout, 1, &sets, &starts);
                }
                if look.replace((own, way)) != Some((own, way)) {
                    let constants = Constants {
                        way: [0, 1, 2].map(|n| way.row(n).into()),
                        look: own,
                    };
                    let bytes = bytes_of(std::slice::from_ref(&constants));
                    device.cmd_push_constants(commands, self.layout, stages, 0, bytes);
                }
                if let Some((set, start)) = pose {
                    let (sets, starts) = ([set], [start]);
                    let layout = self.layout;
                    device.cmd_bind_descriptor_sets(commands, graphics, layout, 2, &sets, &starts);
                }
                if batch.source == Source::Strip {
                    let Range { start, end } = batch.indices;
                    device.cmd_draw(commands, end - start, 1, start, 0);
                    continue;
                }
                device.cmd_draw_indexed(
                    commands,
                    batch.indices.len() as u32,
                    batch.instances.len() as u32,
                    batch.indices.start,
                    batch.first_vertex,
                    batch.instances.start,
                );
            }
        }
    }
}

/// What lies behind everything in place of the sky.
fn cover_of([fog, _]: [Option<Haze>; 2], hides_sky: bool) -> Option<[f32; 3]> {
    let fog = fog.filter(|fog| fog.covers_sky);
    let color = fog.map(|fog| fog.color);
    color.or(hides_sky.then_some([0.0; 3]))
}

fn shader(gpu: &Gpu, code: &[u8]) -> Result<vk::ShaderModule, String> {
    let code = read_spv(&mut std::io::Cursor::new(code))
        .map_err(|error| format!("a shader is damaged: {error}"))?;
    let info = vk::ShaderModuleCreateInfo::default().code(&code);
    // SAFETY: the code was made by a compiler and is part of the program.
    let shader = unsafe { gpu.device.create_shader_module(&info, None) };
    shader.map_err(explain("preparing shaders"))
}

type Input = (
    Vec<vk::VertexInputBindingDescription>,
    Vec<vk::VertexInputAttributeDescription>,
);

/// How `map.vert` gets its values.
fn map_input() -> Input {
    let binding = vk::VertexInputBindingDescription::default()
        .binding(MAP_VERTICES)
        .stride(size_of::<Vertex>() as u32);
    let places = [
        (offset_of!(Vertex, position), 3),
        (offset_of!(Vertex, normal), 3),
        // Together with `normal_uv`.
        (offset_of!(Vertex, uv), 4),
        // Together with `light_step`.
        (offset_of!(Vertex, light), 3),
        (offset_of!(Vertex, blend), 1),
    ];
    let places = places.map(|(offset, count)| (MAP_VERTICES, offset, count));
    (vec![binding], attributes(&places))
}

/// How `model.vert` gets its values.
fn model_input() -> Input {
    let vertices = vk::VertexInputBindingDescription::default()
        .binding(MODEL_VERTICES)
        .stride(size_of::<ModelVertex>() as u32);
    let instances = vk::VertexInputBindingDescription::default()
        .binding(INSTANCES)
        .stride(size_of::<Placed>() as u32)
        .input_rate(vk::VertexInputRate::INSTANCE);
    let mut places = vec![
        (MODEL_VERTICES, offset_of!(ModelVertex, position), 3),
        (MODEL_VERTICES, offset_of!(ModelVertex, normal), 3),
        (MODEL_VERTICES, offset_of!(ModelVertex, uvs), 4),
        (MODEL_VERTICES, offset_of!(ModelVertex, tangent), 4),
        (MODEL_VERTICES, offset_of!(ModelVertex, light), 4),
    ];
    let rows = (0..3).map(|n| (INSTANCES, offset_of!(Placed, rows) + 16 * n, 4));
    places.extend(rows.chain(light_input()));
    (vec![vertices, instances], attributes(&places))
}

/// The light of a place where a model stands.
fn light_input() -> impl Iterator<Item = (u32, usize, usize)> {
    let light = offset_of!(Placed, light);
    let sides = (0..6).map(move |n| (light + offset_of!(PlacedLight, cube) + 12 * n, 3));
    let lamps = (light + offset_of!(PlacedLight, lamps), 4);
    let places = sides.chain([lamps]);
    places.map(|(offset, count)| (INSTANCES, offset, count))
}

/// How `moving.vert` gets its values.
fn moving_input() -> Input {
    let (mut bindings, _) = model_input();
    bindings[0] = vk::VertexInputBindingDescription::default()
        .binding(MOVING_VERTICES)
        .stride(size_of::<moving::Vertex>() as u32);
    let fields = moving::FIELDS.map(|(offset, count)| (MOVING_VERTICES, offset, count));
    let places: Vec<_> = fields.into_iter().chain(light_input()).collect();
    let mut attributes = attributes(&places);
    attributes.push(
        vk::VertexInputAttributeDescription::default()
            .location(attributes.len() as u32)
            .binding(MOVING_VERTICES)
            .format(vk::Format::R8G8B8A8_UINT)
            .offset(offset_of!(moving::Vertex, bones) as u32),
    );
    (bindings, attributes)
}

/// One value after another: number of the buffer, place in its element, count of numbers.
/// Every device takes at least 16 values.
fn attributes(places: &[(u32, usize, usize)]) -> Vec<vk::VertexInputAttributeDescription> {
    const FORMATS: [vk::Format; 4] = [
        vk::Format::R32_SFLOAT,
        vk::Format::R32G32_SFLOAT,
        vk::Format::R32G32B32_SFLOAT,
        vk::Format::R32G32B32A32_SFLOAT,
    ];
    let attribute = |(location, (binding, offset, count)): (u32, &(u32, usize, usize))| {
        vk::VertexInputAttributeDescription::default()
            .location(location)
            .binding(*binding)
            .format(FORMATS[count - 1])
            .offset(*offset as u32)
    };
    (0..).zip(places).map(attribute).collect()
}

/// Models near or in the 3D sky. Their indices will lie behind `first_index` others. What can be
/// seen through is sorted by distance, so each place gets a batch of its own, as those that vanish do.
fn place(
    props: &Props,
    is_distant: bool,
    first_index: u32,
    materials: &Materials,
    reflects: bool,
) -> impl Iterator<Item = Batch> {
    let surfaces = props.surfaces.iter();
    let surfaces = surfaces.filter(move |surface| surface.is_distant == is_distant);
    surfaces.flat_map(move |surface| {
        let batch = batch_of(surface, first_index, materials, reflects);
        let fade = |own: &Instance| own.fade.map(|fade| (own.origin, fade));
        let is_alike =
            |a: &Instance, b: &Instance| !batch.is_sorted() && a.fade.is_none() && b.fade.is_none();
        let places = &props.instances[surface.instances.clone()];
        let mut first = surface.instances.start;
        let places = places.chunk_by(is_alike).map(|places| {
            let instances = first as u32..(first + places.len()) as u32;
            first += places.len();
            Batch {
                instances,
                center: places[0].center,
                fade: fade(&places[0]),
                ..batch.clone()
            }
        });
        places.collect::<Vec<_>>()
    })
}

/// The triangles of a model without a place.
fn batch_of(
    surface: &PropSurface,
    first_index: u32,
    materials: &Materials,
    reflects: bool,
) -> Batch {
    let material = &materials.materials[surface.material];
    let mixing = Mixing::new(surface.kind);
    let own = material.reflection.and_then(|reflection| reflection.cube);
    // Things that can move look for the nearest one in each frame.
    let has_cube = own.is_some() || !materials.cubemaps.is_empty();
    let Range { start, end } = surface.indices;
    Batch {
        entity: None,
        pipeline: PipelineKey {
            is_two_sided: material.is_two_sided,
            is_model: true,
            is_moving: surface.is_moving,
            ..PipelineKey::of(mixing)
        },
        material: surface.material,
        look: traced(
            Look::new(material, surface.kind, has_cube, reflects),
            surface.kind,
            materials,
            own,
        ),
        cube: own.or(surface.cube),
        indices: first_index + start as u32..first_index + end as u32,
        first_vertex: surface.first_vertex as i32,
        instances: 0..0,
        source: Source::Map,
        pose: None,
        is_face: surface.is_face,
        is_in_mouth: material.is_in_mouth,
        center: Vec3::ZERO,
        fade: None,
        layer: 0,
        is_on_glass: false,
    }
}

/// The same with rays if it reflects what is around it: `cube` is a picture of the map or none, and
/// not one that a material shows everywhere.
fn traced(look: Look, kind: Kind, materials: &Materials, cube: Option<usize>) -> Look {
    let is_water = kind == Kind::Water;
    let is_of_map = |cube| materials.cubemaps.iter().any(|(_, own)| *own == cube);
    if is_water || cube.is_none_or(is_of_map) {
        look.tracing(is_water)
    } else {
        look
    }
}

/// Where a texture `has_alpha` one sees through its corners, and what is behind it can be drawn later.
fn strip_pipeline(is_added: bool, is_in_front: bool, has_alpha: bool) -> PipelineKey {
    let mixing = if is_added {
        Mixing::Added
    } else if has_alpha {
        Mixing::Covering
    } else {
        Mixing::Over
    };
    PipelineKey {
        is_two_sided: true,
        writes_depth: !is_added && !has_alpha,
        is_in_front,
        ..PipelineKey::of(mixing)
    }
}

/// Room for this many vertices or places of this type.
pub fn room_for<T>(gpu: &Rc<Gpu>, count: usize) -> Result<(SharedBuffer, usize), String> {
    let size = (count * size_of::<T>()) as u64;
    let buffer = SharedBuffer::new(gpu, size, vk::BufferUsageFlags::VERTEX_BUFFER)?;
    Ok((buffer, count))
}

/// Stores these in a buffer that the card is not reading now. If it is too small, it gets a larger
/// one.
pub fn put<T: Copy>(
    gpu: &Rc<Gpu>,
    target: &mut (SharedBuffer, usize),
    values: &[T],
) -> Result<(), String> {
    if values.is_empty() {
        return Ok(());
    }
    if target.1 < values.len() {
        *target = room_for::<T>(gpu, values.len() * 2)?;
    }
    let values = bytes_of(values);
    (target.0).bytes(|bytes| bytes[..values.len()].copy_from_slice(values))
}

/// A level of a texture the way the card takes it.
fn pixels(
    texture: &Texture,
    frame: usize,
    level: usize,
    is_compressed: bool,
) -> Result<Cow<'_, [u8]>, String> {
    let level = texture.level_of(frame, level);
    if is_compressed {
        return Ok(level.data.into());
    }
    let unpacked = level.to_rgba();
    Ok(unpacked
        .map_err(|reason| format!("{}: {reason}", texture.name))?
        .into())
}

/// What a beam throws if the game has no picture for it: OUR CHOICE.
fn round_spot() -> Vec<u8> {
    let pixels = (0..ROUND * ROUND).flat_map(|n| {
        let [x, y] = [n % ROUND, n / ROUND].map(|side| (side as f32 + 0.5) / ROUND as f32 - 0.5);
        // From one at half of the way to the edge to nothing there.
        let share = (2.0 - 4.0 * x.hypot(y)).clamp(0.0, 1.0);
        [(share * 255.0) as u8; 4]
    });
    pixels.collect()
}

/// Heights of the surfaces of water, each once.
fn heights(geometry: &Geometry) -> Vec<f32> {
    let waters = geometry.surfaces.iter();
    let waters = waters.filter(|surface| surface.kind == Kind::Water && surface.entity.is_none());
    let mut heights: Vec<f32> = waters.map(|surface| surface.center.z).collect();
    heights.sort_unstable_by(f32::total_cmp);
    heights.dedup_by(|a, b| (*a - *b).abs() < SAME_HEIGHT);
    heights
}

/// The middle and the radius of balls around the surfaces that can be a mirror.
fn pools(geometry: &Geometry) -> Vec<(Vec3, f32)> {
    let corner = |number: &u32| geometry.vertices[*number as usize];
    let pools = geometry.surfaces.iter().filter(|surface| {
        let first = geometry.indices.get(surface.indices.start).map(corner);
        surface.kind == Kind::Water
            && surface.entity.is_none()
            && first.is_some_and(|vertex| vertex.normal[2] > 0.99)
    });
    let ball = |surface: &Surface| {
        let corners = geometry.indices[surface.indices.clone()].iter().map(corner);
        let distances = corners.map(|vertex| surface.center.distance(vertex.position.into()));
        (surface.center, distances.fold(0.0, f32::max))
    };
    pools.map(ball).collect()
}

fn still(batch: &Batch) -> Item<'_> {
    (Cow::Borrowed(batch), Mat4::IDENTITY)
}

/// Puts surfaces that are drawn alike next to each other, so that few commands are needed.
fn join<'a>(
    surfaces: impl Iterator<Item = &'a Surface>,
    geometry: &Geometry,
    materials: &Materials,
    reflects: bool,
    indices: &mut Vec<u32>,
) -> Vec<Batch> {
    let mut surfaces: Vec<_> = surfaces
        .map(|surface| {
            let material = &materials.materials[surface.material];
            let mixing = Mixing::new(surface.kind);
            let own = material.reflection.map(|reflection| {
                let nearest = || materials.nearest_cube(surface.center);
                reflection.cube.or_else(nearest)
            });
            let cube = own.flatten();
            let batch = Batch {
                entity: surface.entity,
                pipeline: PipelineKey {
                    is_two_sided: material.is_two_sided,
                    // Stickers cover each other by their order alone.
                    writes_depth: !mixing.is_see_through() && surface.layer == 0,
                    is_water: surface.kind == Kind::Water,
                    ..PipelineKey::of(mixing)
                },
                material: surface.material,
                look: traced(
                    Look::new(material, surface.kind, cube.is_some(), reflects),
                    surface.kind,
                    materials,
                    cube,
                ),
                cube,
                indices: 0..0,
                first_vertex: 0,
                instances: 0..1,
                source: Source::Map,
                pose: None,
                is_face: false,
                is_in_mouth: false,
                center: surface.center,
                fade: None,
                layer: surface.layer,
                is_on_glass: surface.is_on_glass,
            };
            (batch, surface.indices.clone())
        })
        .collect();
    surfaces.sort_by_key(|(batch, _)| {
        let kind = (batch.pipeline, batch.material, batch.entity, batch.cube);
        (batch.is_sorted(), batch.layer, kind)
    });
    let mut batches: Vec<Batch> = Vec::new();
    for (batch, own) in surfaces {
        let start = indices.len() as u32;
        indices.extend(&geometry.indices[own]);
        let end = indices.len() as u32;
        let key = |b: &Batch| (b.pipeline, b.material, b.look, b.entity, b.cube);
        if let Some(last) = batches.last_mut()
            && !batch.is_sorted()
            && key(last) == key(&batch)
        {
            last.indices.end = end;
            continue;
        }
        batches.push(Batch {
            indices: start..end,
            ..batch
        });
    }
    batches
}

/// Solid things and stickers as they are, then the rest from the farthest to the nearest.
///
/// Water is so large that its middle says little. But nobody sees a thing below its surface in
/// front of it from above, and none above it behind it. So what lies on the other side of the
/// water comes before it, and what lies on this side after it.
fn in_order<'a>(
    batches: impl Iterator<Item = Item<'a>>,
    eyes: Vec3,
    waters: &[f32],
) -> Vec<Item<'a>> {
    let rank = |(batch, way): &Item| {
        if !batch.is_sorted() {
            return (false, 0, 0.0);
        }
        let center = way.transform_point3(batch.center);
        let [low, high] = [center.z.min(eyes.z), center.z.max(eyes.z)];
        let is_between = |water: &&f32| **water > low + SAME_HEIGHT && **water < high - SAME_HEIGHT;
        let between = waters.iter().filter(is_between).count();
        let water = usize::from(batch.pipeline.is_water);
        (true, 2 * between + water, center.distance_squared(eyes))
    };
    let mut order: Vec<_> = batches.map(|item| (rank(&item), item)).collect();
    order.sort_by(
        |((a, a_between, a_far), (a_batch, _)), ((b, b_between, b_far), (b_batch, _))| {
            let [a_turn, b_turn] = [a_batch, b_batch].map(|batch| batch.pipeline.turn);
            a.cmp(b)
                .then(b_between.cmp(a_between))
                .then(b_far.total_cmp(a_far))
                .then(a_turn.cmp(&b_turn))
        },
    );
    order.into_iter().map(|(_, item)| item).collect()
}

impl Drop for Scene {
    fn drop(&mut self) {
        let gpu = &self.storage.gpu;
        gpu.wait();
        let device = &gpu.device;
        // SAFETY: the card is idle; null handles are ignored.
        unsafe {
            let all = [&self.pipelines, &self.traced, &self.solid];
            for pipeline in all.into_iter().flat_map(HashMap::values) {
                device.destroy_pipeline(*pipeline, None);
            }
            let traced = COLORS.iter().filter_map(|n| self.traced_shaders.get(*n));
            for shader in self.shaders.iter().chain(traced) {
                device.destroy_shader_module(*shader, None);
            }
            device.destroy_pipeline_layout(self.layout, None);
            for sampler in self.samplers.values() {
                device.destroy_sampler(*sampler, None);
            }
        }
    }
}

/// Only for types without gaps between their fields.
pub fn bytes_of<T: Copy>(values: &[T]) -> &[u8] {
    // SAFETY: all types this is used for consist of 4-byte numbers only, so every byte is set.
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast(), size_of_val(values)) }
}

#[cfg(test)]
mod tests {
    use headwater_files::Game;
    use headwater_test_game::{
        CRATE, GAME, GATE, MAP, Prop, map, static_props, temporary, write_file,
    };
    use headwater_world::models::Models;

    use super::*;

    #[test]
    fn thousands_of_models_take_few_commands() {
        let place = |n: u32| [f64::from(n % 60) * 8.0, f64::from(n / 60) * 7.0, 0.0];
        let crates = (0..3000).map(|n| Prop::new(CRATE, place(n)));
        let gates = (0..20).map(|n| Prop::new(GATE, place(n)));
        let mut file = map();
        file.static_props = static_props(&crates.chain(gates).collect::<Vec<_>>());
        let dir = temporary();
        write_file(
            &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
            file.encode(),
        );
        let mut game = Game::open(dir.path(), GAME).unwrap();
        let map = game.open_map(MAP.as_ref()).unwrap();
        let models = Models::load(&game, &map);
        let materials = Materials::load(&game, &map, &models);
        let props = Geometry::new(&map, &models, &materials).props;

        let batches: Vec<_> = super::place(&props, false, 0, &materials, true).collect();
        let count = |material: &str| {
            let batches = batches.iter().filter(|batch| {
                let name = materials.materials[batch.material].name.to_lowercase();
                name.ends_with(material)
            });
            let places = batches.clone().map(|batch| batch.instances.len());
            (batches.count(), places.sum::<usize>())
        };
        assert_eq!(count("/crate.vmt"), (1, 3000));
        assert_eq!(count("/iron.vmt"), (1, 20));
        // These are sorted by distance.
        assert_eq!(count("/pane.vmt"), (20, 20));
    }
}
