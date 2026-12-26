//! From the names on the surfaces of a map and its models to materials and textures that can be drawn.
//! Rules: `docs/formats/materials.md` and `docs/formats/textures.md`.
//!
//! Nothing here fails: what is missing or unknown gets a visible substitute and one warning.

mod look;
mod of_model;
mod texture;

use std::collections::{BTreeMap, HashMap, HashSet};

use glam::Vec3;
use headwater_files::Game;
use headwater_formats::bsp::{Map, TextureInfo};
use headwater_formats::vmt::{self, Transform, Vmt};
use headwater_formats::vtf::{self, Vtf};
use headwater_formats::{GamePath, printable};

use crate::arms::{BALL_GLOWS, BALL_TRAIL};
use crate::chance::share;
use crate::models::{Models, needed};
use crate::stars;
use crate::vehicles;
use look::Request;
pub(crate) use look::kind_from_flags;
pub use texture::Texture;

use crate::{decals, effects};

const MAX_MATERIAL: u64 = 1 << 20;
const MAX_PATCHES: usize = 16;
/// How many warnings about one file are passed on.
const MAX_WARNINGS: usize = 8;
/// In characters: a damaged file can hold a value of any length.
const MAX_MESSAGE: usize = 400;

/// Number of the texture that stands for everything missing: a magenta and black checkerboard.
pub const CHECKERBOARD: usize = 0;

/// Number of the material for what has none, for example a box instead of a missing model. It is
/// not counted.
const NO_MATERIAL: usize = 0;

/// What the flashlight throws.
const SPOT: &str = "effects/flashlight001";

/// Endings of the names of the six sky materials, in the order of [`Materials::sky`].
pub const SKY_SIDES: [&str; 6] = ["rt", "lf", "bk", "ft", "up", "dn"];

/// The materials of one map. Each name is loaded once.
#[derive(Default)]
pub struct Materials {
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    /// The material of each element of `Map::texture_data`.
    of_texture_data: Vec<usize>,
    /// By number in `Models::models` and by skin: the material of each mesh.
    of_model: HashMap<(usize, usize), Vec<usize>>,
    /// Materials of the flat sky, see [`SKY_SIDES`]. Their textures must never repeat.
    pub sky: Option<[usize; 6]>,
    /// Pictures of the surroundings, six sides each in the order of the graphics card: +x, -x, +y,
    /// -y, +z, -z. The colors are those of the screen.
    pub cubes: Vec<[Texture; 6]>,
    /// Where the map has such pictures of itself, and their numbers in `cubes`.
    pub cubemaps: Vec<(Vec3, usize)>,
    /// Number of the texture that the flashlight throws. Without one it is a plain round spot.
    pub spot: Option<usize>,
    /// Materials that only the text of entities names, by [`Self::named`].
    of_entities: HashMap<Vec<u8>, usize>,
    pub material_counts: Counts,
    /// Without the checkerboard. A file used with two different frames counts twice.
    pub texture_counts: Counts,
    /// Parameters and blocks that have no effect yet, with the number of materials that have them.
    pub ignored: BTreeMap<String, usize>,
    /// Without the warnings of the game itself.
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Resolved,
    /// The file is missing or damaged.
    Substituted,
    /// The file is there but needs something the engine cannot do. What is shown is an
    /// approximation or a substitute.
    Unsupported,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub resolved: usize,
    pub substituted: usize,
    pub unsupported: usize,
}

impl Counts {
    fn add(&mut self, outcome: Outcome) {
        *match outcome {
            Outcome::Resolved => &mut self.resolved,
            Outcome::Substituted => &mut self.substituted,
            Outcome::Unsupported => &mut self.unsupported,
        } += 1;
    }
}

/// What kind of surface it is. A blend of two textures is not here but in [`Material::second`],
/// because such a surface can be transparent too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Opaque,
    /// A pixel is drawn if the alpha of the texture reaches the threshold. That an equal value is
    /// enough is a hypothesis.
    Cutout {
        threshold: f32,
    },
    /// Mixed with what is behind it: `opacity`, times the alpha of the texture if that counts.
    Transparent {
        uses_texture_alpha: bool,
        /// Added to what is behind instead. Whether the alpha of the texture still counts then
        /// is unknown.
        is_additive: bool,
    },
    /// Multiplies what is behind it, both as the screen shows them.
    Modulated {
        /// Twice the product, so that middle grey changes nothing.
        is_doubled: bool,
    },
    Water,
    /// A window to the sky, not drawn itself.
    Sky {
        /// Shows only the flat sky, without the distant buildings.
        is_flat: bool,
    },
    NotDrawn,
}

/// What the colors of [`Material::normals`] mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Normals {
    /// A direction: along u, along v, away from the surface. Each goes from -1 to 1.
    Directions,
    /// Shares of the light from the three directions that some surfaces of a map have.
    Shares,
}

/// How the waves of water look and move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Waves {
    /// Number in [`Materials::textures`]: how much they lean, one frame after the other. The alpha
    /// makes them weaker. `None`: the water is calm.
    pub picture: Option<usize>,
    /// Frames in a second.
    pub rate: f32,
    /// How far each of three layers moves in a second, 1 for the whole picture. If the last two do
    /// not move they are missing.
    pub shifts: [[f32; 2]; 3],
    /// How much they bend what the water mirrors and what is seen through it, as a share of half of
    /// the picture for waves that lean by 1.
    pub bends_mirrored: f32,
    pub bends_seen: f32,
}

/// How a surface shows what a camera of the map sees. `docs/formats/materials.md`, 10.6.1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// In place of [`Material::color`], for red, green and blue: between which two numbers it goes to and
    /// fro, and within how many seconds.
    pub colors: [([f32; 2], f32); 3],
    /// How far `second` moves in a second, 1 for the whole picture.
    pub shift: [f32; 2],
    /// 0 is grey, 1 the full color.
    pub saturation: f32,
}

impl Screen {
    /// What is faster than two frames of a usual display would only flicker by chance.
    const FASTEST: f32 = 1.0 / 30.0;

    pub fn color(&self, seconds: f64) -> [f32; 3] {
        self.colors.map(|([low, high], period)| {
            let share = if period > Self::FASTEST {
                let turn = (seconds / f64::from(period)).fract() * std::f64::consts::TAU;
                (turn.sin() as f32 + 1.0) / 2.0
            } else {
                0.5
            };
            low + (high - low) * share
        })
    }

    /// Where `second` lies, from 0 to 1 in both directions. Snow is somewhere else in every frame.
    pub fn place(&self, seconds: f64) -> [f32; 2] {
        self.shift.map(|shift| {
            if shift.abs() >= 1.0 / Self::FASTEST {
                share(seconds, 0)
            } else {
                (seconds * f64::from(shift)).rem_euclid(1.0) as f32
            }
        })
    }
}

/// What the texture in [`Material::second`] does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Second {
    /// Covers `base` where the alpha of a displacement is high. Surfaces without a displacement
    /// show only `base`.
    Covers,
    /// Its colors multiply those of `base`. On a map it lies as [`Material::normal_transform`]
    /// says.
    Multiplies,
    /// Lies on the front of an eye and covers `base` by its own alpha.
    Iris,
    /// Its alpha tells which parts glow, in place of that of `base`.
    GlowAlpha,
    /// The same for its color, which is grey.
    GlowColor,
}

/// What a shiny surface shows of its surroundings. `docs/formats/materials.md`, 10.2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reflection {
    /// Number in [`Materials::cubes`]. `None`: the cubemap that is nearest to the thing.
    pub cube: Option<usize>,
    /// Multiplies the light that comes back.
    pub tint: [f32; 3],
    /// 0 leaves the colors as they are, 1 squares them. Between them they are mixed, which is a
    /// HYPOTHESIS, as is the same for `saturation`.
    pub contrast: f32,
    /// 0 is grey, 1 the full color.
    pub saturation: f32,
    pub mask: Mask,
}

impl Reflection {
    /// All the surroundings as they are.
    pub const PLAIN: Self = Self {
        cube: None,
        tint: [1.0; 3],
        contrast: 0.0,
        saturation: 1.0,
        mask: Mask::None,
    };
}

/// Which parts of a surface are shiny.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mask {
    None,
    /// Those where the alpha of the base texture is low.
    Base,
    /// Those where the alpha of the normals is high.
    Normals,
    /// The bright ones in [`Material::mask`].
    Texture,
}

#[derive(Clone, Debug)]
pub struct Material {
    /// File name, for messages.
    pub name: String,
    pub outcome: Outcome,
    pub kind: Kind,
    /// Number in [`Materials::textures`]. `None`: the surface is filled with `color`.
    pub base: Option<usize>,
    pub second: Option<usize>,
    pub second_does: Second,
    /// Multiplies the texture in linear space. Not limited to 1.
    /// For water this is the raw `$fogcolor`, whose color space is unknown.
    pub color: [f32; 3],
    pub opacity: f32,
    /// Whether the light of the map falls on it. Otherwise it is shown in full brightness.
    pub is_lit: bool,
    /// Lamps light a model softly, even a little beyond the edge of their light. `$halflambert`.
    pub is_softly_lit: bool,
    /// The flashlight lights it though the map does not. `$receiveflashlight`.
    pub takes_beam: bool,
    /// And wherever it faces. `$flashlightnolambert`.
    pub is_lit_evenly: bool,
    /// Teeth and tongues: as dark as the lips let the light in.
    pub is_in_mouth: bool,
    pub is_two_sided: bool,
    /// Applies to all textures but those with normals, not to the light.
    pub transform: Option<Transform>,
    /// Texture with small bumps, not a picture. Only for materials that light falls on.
    pub normals: Option<usize>,
    pub normals_hold: Normals,
    /// The same for `second`. `None`: `normals` cover it too.
    pub second_normals: Option<usize>,
    /// Applies to both textures with normals, or to one that multiplies `base`.
    /// shortcut: only on maps, on models `transform` counts for them too. No material of
    /// Half-Life 2 has it; give the vertices of models such coordinates when a game needs them.
    pub normal_transform: Option<Transform>,
    /// A fine pattern over the base textures, not a picture: middle grey changes nothing.
    pub detail: Option<usize>,
    /// How many times it repeats where the base texture lies once.
    pub detail_scale: f32,
    pub detail_strength: f32,
    /// Parts with high alpha in the texture shine in the color of the texture times this.
    pub glow: Option<[f32; 3]>,
    pub reflection: Option<Reflection>,
    /// It has no color of its own, see section 5.1: only what it reflects, or else the light of its place.
    pub is_mirror: bool,
    /// See [`Mask::Texture`].
    pub mask: Option<usize>,
    /// Whether the fog of the map covers it.
    pub has_fog: bool,
    /// For water: from which distance under it the color of the water is seen, and from which
    /// nothing else.
    pub murk: Option<[f32; 2]>,
    /// Only for water.
    pub waves: Waves,
    /// Shows what a camera sees in place of `base`.
    pub screen: Option<Screen>,
    /// All parameters after patches and conditions, for what is not interpreted yet. `None` if there is no
    /// readable file or it was not needed.
    pub source: Option<Vmt>,
}

impl Material {
    pub fn plain(name: String, outcome: Outcome, kind: Kind) -> Self {
        Self {
            name,
            outcome,
            kind,
            base: None,
            second: None,
            second_does: Second::Covers,
            color: [1.0; 3],
            opacity: 1.0,
            is_lit: false,
            is_softly_lit: false,
            takes_beam: false,
            is_lit_evenly: false,
            is_in_mouth: false,
            is_two_sided: false,
            transform: None,
            normals: None,
            normals_hold: Normals::Directions,
            second_normals: None,
            normal_transform: None,
            detail: None,
            detail_scale: 1.0,
            detail_strength: 0.0,
            glow: None,
            reflection: None,
            is_mirror: false,
            mask: None,
            has_fog: true,
            murk: None,
            waves: Waves::default(),
            screen: None,
            source: None,
        }
    }

    fn checkerboard(name: String, outcome: Outcome) -> Self {
        Self {
            base: Some(CHECKERBOARD),
            ..Self::plain(name, outcome, Kind::Opaque)
        }
    }
}

/// What the surfaces of the map say about a material they share.
#[derive(Clone, Copy, Default)]
struct Usage {
    /// The surfaces are not those of the map but of a model.
    is_model: bool,
    is_water: bool,
    /// Set if none of the surfaces is drawn, so the file does not matter.
    hidden: Option<Kind>,
}

impl Usage {
    fn new(flags: u32) -> Self {
        Self {
            is_model: false,
            is_water: flags & look::SURF_WARP != 0,
            hidden: look::kind_from_flags(flags),
        }
    }

    fn join(self, other: Self) -> Self {
        Self {
            is_model: false,
            is_water: self.is_water || other.is_water,
            hidden: self.hidden.and(other.hidden),
        }
    }
}

impl Materials {
    /// Loads everything `map` and its `models` refer to. It must be the map that is open in `game`,
    /// so that the files embedded in it are found.
    pub fn load(game: &Game, map: &Map, models: &Models) -> Self {
        let paths: Vec<_> = map
            .texture_data
            .iter()
            .map(|data| map.material(data))
            .collect();
        let mut usages: HashMap<&[u8], Usage> = HashMap::new();
        for info in &map.texture_infos {
            if let Some(path) = &paths[info.data] {
                let usage = Usage::new(info.flags);
                usages
                    .entry(path.lowercase())
                    .and_modify(|known| *known = known.join(usage))
                    .or_insert(usage);
            }
        }

        let mut loader = Loader::new(game);
        // Before anything asks for the nearest one.
        loader.cubemaps(map);
        for path in &paths {
            let number = match path {
                Some(path) => {
                    let usage = usages.get(path.lowercase()).copied().unwrap_or_default();
                    loader.material(path, usage)
                }
                // The map has already reported the name.
                None => loader.unnamed_material(),
            };
            loader.result.of_texture_data.push(number);
        }
        for (number, model) in models.models.iter().enumerate() {
            for (model, &skin) in model
                .iter()
                .flat_map(|m| m.skins.iter().map(move |s| (m, s)))
            {
                let materials = loader.materials_of_model(model, skin);
                loader.result.of_model.insert((number, skin), materials);
            }
        }
        loader.result.sky = loader.sky(map);
        for entity in &map.entities {
            for name in decals::material(entity)
                .into_iter()
                .chain(effects::materials(entity))
            {
                loader.material_of_entity(&name);
            }
        }
        for name in models.arsenal.materials() {
            loader.material_of_entity(name.as_bytes());
        }
        for name in vehicles::pictures(map).chain(stars::pictures(map)) {
            loader.material_of_entity(name.as_bytes());
        }
        for name in models.particles.materials() {
            loader.material_of_entity(name.as_bytes());
        }
        // Only who has weapons can get a suit with a flashlight.
        if !models.arsenal.weapons.is_empty() {
            let request = Request {
                name: SPOT.to_owned(),
                frame: 0,
                is_compressed_hdr: false,
                has_all_frames: false,
            };
            loader.result.spot = loader.texture(&request, "the flashlight").ok();
        }
        loader.result
    }

    /// How to draw a surface. The kind comes from here and not from the material alone, because
    /// the map can hide a surface whatever its material says.
    pub fn of_surface(&self, info: &TextureInfo) -> (&Material, Kind) {
        let material = &self.materials[self.number(info)];
        let kind = look::kind_from_flags(info.flags).unwrap_or(material.kind);
        (material, kind)
    }

    /// Numbers of the materials of each mesh of a model that the map shows with this skin.
    pub fn of_model(&self, model: usize, skin: usize) -> &[usize] {
        &self.of_model[&(model, skin)]
    }

    /// Number of a material that an entity of the map names. `None` if it cannot be shown.
    pub fn named(&self, name: &[u8]) -> Option<usize> {
        self.of_entities.get(&name.to_ascii_lowercase()).copied()
    }

    /// Number in [`Self::cubes`] of the cubemap that is nearest to a point.
    pub fn nearest_cube(&self, point: Vec3) -> Option<usize> {
        nearest(&self.cubemaps, point)
    }

    /// Number of the material of a surface in [`Materials::materials`].
    pub fn number(&self, info: &TextureInfo) -> usize {
        self.of_texture_data[info.data]
    }
}

/// See [`Materials::nearest_cube`].
pub(crate) fn nearest(cubemaps: &[(Vec3, usize)], point: Vec3) -> Option<usize> {
    let distance = |place: &Vec3| place.distance_squared(point);
    let nearest = cubemaps
        .iter()
        .min_by(|a, b| distance(&a.0).total_cmp(&distance(&b.0)));
    nearest.map(|(_, number)| *number)
}

/// Name of the file, the frame, whether it is compressed HDR, and whether it has all frames.
type TextureKey = (Vec<u8>, u32, bool, bool);

struct Loader<'a> {
    game: &'a Game,
    result: Materials,
    /// By file name and whether it is for a model.
    material_numbers: HashMap<(Vec<u8>, bool), usize>,
    /// By file name and the rest of the request.
    texture_numbers: HashMap<TextureKey, Result<usize, Outcome>>,
    /// By file name.
    cube_numbers: HashMap<Vec<u8>, Option<usize>>,
    reported: HashSet<String>,
}

/// Why a material cannot be used, and which file is to blame.
pub(crate) struct Failure {
    file: String,
    reason: String,
}

impl<'a> Loader<'a> {
    fn new(game: &'a Game) -> Self {
        Self {
            game,
            result: Materials {
                materials: vec![Material::checkerboard(
                    "(none)".to_owned(),
                    Outcome::Substituted,
                )],
                textures: vec![Texture::checkerboard()],
                of_texture_data: Vec::new(),
                of_model: HashMap::new(),
                sky: None,
                cubes: Vec::new(),
                cubemaps: Vec::new(),
                spot: None,
                of_entities: HashMap::new(),
                material_counts: Counts::default(),
                texture_counts: Counts::default(),
                ignored: BTreeMap::new(),
                warnings: Vec::new(),
            },
            material_numbers: HashMap::new(),
            texture_numbers: HashMap::new(),
            cube_numbers: HashMap::new(),
            reported: HashSet::new(),
        }
    }

    /// Reports the first problem of each `subject` only.
    fn warn(&mut self, subject: &str, message: String) {
        if self.reported.insert(subject.to_owned()) {
            let message = message.chars().take(MAX_MESSAGE).collect();
            self.result.warnings.push(message);
        }
    }

    /// Problems that did not make a file unusable.
    fn pass_on(&mut self, file: &str, warnings: &[String]) {
        for warning in warnings.iter().take(MAX_WARNINGS) {
            let message = format!("{file}: {}", printable(warning.as_bytes()));
            self.warn(&message.clone(), message);
        }
        if warnings.len() > MAX_WARNINGS {
            let message = format!("{file}: {} more warnings", warnings.len() - MAX_WARNINGS);
            self.warn(&message.clone(), message);
        }
    }

    fn add(&mut self, material: Material) -> usize {
        self.result.material_counts.add(material.outcome);
        self.result.materials.push(material);
        self.result.materials.len() - 1
    }

    fn unnamed_material(&mut self) -> usize {
        let key = (Vec::new(), false);
        if let Some(&number) = self.material_numbers.get(&key) {
            return number;
        }
        let name = "(unusable name)".to_owned();
        let number = self.add(Material::checkerboard(name, Outcome::Substituted));
        self.material_numbers.insert(key, number);
        number
    }

    fn material(&mut self, path: &GamePath, usage: Usage) -> usize {
        let key = (path.lowercase().to_owned(), usage.is_model);
        if let Some(&number) = self.material_numbers.get(&key) {
            return number;
        }
        let material = self.load_material(path, usage);
        let number = self.add(material);
        self.material_numbers.insert(key, number);
        number
    }

    fn load_material(&mut self, path: &GamePath, usage: Usage) -> Material {
        let name = path.to_string();
        if let Some(kind) = usage.hidden {
            return Material::plain(name, Outcome::Resolved, kind);
        }
        let vmt = self.read_material(path);
        if let Some(kind) = look::hidden_kind(vmt.as_ref().ok(), path) {
            return Material {
                source: vmt.ok(),
                ..Material::plain(name, Outcome::Resolved, kind)
            };
        }
        let vmt = match vmt {
            Ok(vmt) => vmt,
            Err(Failure { file, reason }) => {
                let owner = if file == name {
                    String::new()
                } else {
                    format!(" ← {name}")
                };
                self.warn(&file, format!("{file}{owner}: {reason}"));
                return if usage.is_water {
                    look::missing_water(name)
                } else {
                    Material::checkerboard(name, Outcome::Substituted)
                };
            }
        };
        if path.lowercase().starts_with(b"materials/tools/")
            && path.lowercase() != b"materials/tools/toolsblack.vmt"
        {
            let message = format!("{name}: an unknown tool material is drawn like any other");
            self.warn(&message.clone(), message);
        }

        let look = look::interpret(name.clone(), &vmt, usage.is_model);
        self.pass_on(&name, &look.warnings);
        if let Some(shader) = look.unknown_shader {
            let subject = format!("shader {}", shader.to_ascii_lowercase());
            let message =
                format!("shader {shader} ← {name}: not described, only its plain texture is shown");
            self.warn(&subject, message);
        }
        for name in look.ignored {
            *self.result.ignored.entry(name).or_default() += 1;
        }
        let (mut material, requests) = (look.material, look.requests);
        if let Some(request) = requests.base {
            match self.texture(&request, &name) {
                Ok(number) => material.base = Some(number),
                Err(outcome) => material = Material::checkerboard(name.clone(), outcome),
            }
        }
        // A material without one of these is still better than none.
        for (request, place) in [
            (requests.second, &mut material.second),
            (requests.normals, &mut material.normals),
            (requests.second_normals, &mut material.second_normals),
            (requests.detail, &mut material.detail),
            (requests.mask, &mut material.mask),
            (requests.waves, &mut material.waves.picture),
        ] {
            let Some(request) = request.filter(|_| material.base != Some(CHECKERBOARD)) else {
                continue;
            };
            match self.texture(&request, &name) {
                Ok(number) => *place = Some(number),
                Err(outcome) => material.outcome = outcome,
            }
        }
        if matches!(material.second_does, Second::GlowAlpha | Second::GlowColor)
            && material.second.is_none()
        {
            // Nothing tells which parts glow.
            material.glow = None;
        }
        self.check_normals(&mut material, usage);
        if let Some(reflection) = &mut material.reflection {
            if let Some(name) = requests.cube {
                reflection.cube = self.cube(&name, &material.name);
            }
            let is_masked = match reflection.mask {
                Mask::Normals => material.normals.is_none(),
                Mask::Texture => material.mask.is_none(),
                Mask::None | Mask::Base => false,
            };
            // Without what it needs it would shine everywhere.
            if is_masked || material.base == Some(CHECKERBOARD) {
                material.reflection = None;
            }
        }
        material.source = Some(vmt);
        material
    }

    /// The material and the texture both say what the texture holds.
    fn check_normals(&mut self, material: &mut Material, usage: Usage) {
        let Some(normals) = material.normals else {
            return;
        };
        let texture = &self.result.textures[normals];
        let by_texture = texture.flags & vtf::SELF_SHADOWED != 0;
        if by_texture != (material.normals_hold == Normals::Shares) {
            let (name, texture) = (&material.name, &texture.name);
            let message = format!("{name}: disagrees with {texture} about $ssbump, it is on");
            self.warn(&message.clone(), message);
            material.normals_hold = Normals::Shares;
        }
        if usage.is_model && material.normals_hold == Normals::Shares {
            let message = format!("{}: $ssbump does not work on models", material.name);
            self.warn(&message.clone(), message);
            material.normals = None;
        }
    }

    fn read_material(&mut self, path: &GamePath) -> Result<Vmt, Failure> {
        let game = self.game;
        read_patched(game, path, &mut |file, warnings| {
            self.pass_on(&file.to_string(), warnings);
        })
    }

    fn texture(&mut self, request: &Request, owner: &str) -> Result<usize, Outcome> {
        let loaded = vmt::texture_file(&request.name).map(|file| {
            let key = (
                file.lowercase().to_owned(),
                request.frame,
                request.is_compressed_hdr,
                request.has_all_frames,
            );
            (file, key)
        });
        let (file, key) = match loaded {
            Ok(loaded) => loaded,
            Err(reason) => {
                self.warn(&reason.clone(), format!("texture ← {owner}: {reason}"));
                return Err(Outcome::Substituted);
            }
        };
        if let Some(known) = self.texture_numbers.get(&key) {
            return *known;
        }
        let name = file.to_string();
        let result = match self.load_texture(&file, request) {
            Ok(texture) => {
                self.result.textures.push(texture);
                Ok(self.result.textures.len() - 1)
            }
            Err((outcome, reason)) => {
                self.warn(&name, format!("{name} ← {owner}: {reason}"));
                Err(outcome)
            }
        };
        self.result
            .texture_counts
            .add(result.err().unwrap_or(Outcome::Resolved));
        self.texture_numbers.insert(key, result);
        result
    }

    fn load_texture(
        &mut self,
        file: &GamePath,
        request: &Request,
    ) -> Result<Texture, (Outcome, String)> {
        let data = needed(self.game, file, vtf::MAX_SIZE)
            .map_err(|reason| (Outcome::Substituted, reason))?;
        let vtf = Vtf::read(data).map_err(|error| {
            let outcome = match error {
                vtf::Error::Damaged(_) => Outcome::Substituted,
                vtf::Error::Unsupported(_) => Outcome::Unsupported,
            };
            (outcome, error.to_string())
        })?;
        let name = file.to_string();
        self.pass_on(&name, &vtf.warnings);
        let (texture, warnings) =
            Texture::new(name, &vtf, request).map_err(|reason| (Outcome::Unsupported, reason))?;
        self.pass_on(&texture.name, &warnings);
        Ok(texture)
    }

    /// The pictures that the game made of this map. Many maps have none, then less is reflected.
    fn cubemaps(&mut self, map: &Map) {
        for cubemap in &map.cubemaps {
            let [x, y, z] = cubemap.origin;
            let name = format!("maps/{}/c{x}_{y}_{z}", map.name);
            let is_there = |file: &GamePath| self.game.find(file).is_some();
            if vmt::texture_file(&name).is_ok_and(|file| is_there(&file))
                && let Some(number) = self.cube(&name, "the map")
            {
                let place = Vec3::from(cubemap.origin.map(|v| v as f32));
                self.result.cubemaps.push((place, number));
            }
        }
    }

    /// Number of a texture with six sides. What cannot be used is not reflected.
    fn cube(&mut self, name: &str, owner: &str) -> Option<usize> {
        let file = match vmt::texture_file(name) {
            Ok(file) => file,
            Err(reason) => {
                self.warn(&reason.clone(), format!("texture ← {owner}: {reason}"));
                return None;
            }
        };
        if let Some(known) = self.cube_numbers.get(file.lowercase()) {
            return *known;
        }
        let sides = needed(self.game, &file, vtf::MAX_SIZE).and_then(|data| {
            let vtf = Vtf::read(data).map_err(|error| error.to_string())?;
            Texture::sides(&file.to_string(), &vtf)
        });
        let number = match sides {
            Ok(sides) => {
                self.result.cubes.push(sides);
                Some(self.result.cubes.len() - 1)
            }
            Err(reason) => {
                self.warn(&file.to_string(), format!("{file} ← {owner}: {reason}"));
                None
            }
        };
        self.cube_numbers
            .insert(file.lowercase().to_owned(), number);
        number
    }

    /// A material that an entity names: from the folder of the materials or with it, and with any
    /// ending.
    fn material_of_entity(&mut self, name: &[u8]) {
        let key = name.to_ascii_lowercase();
        if self.result.of_entities.contains_key(&key) {
            return;
        }
        let stem = key.strip_prefix(b"materials/").unwrap_or(&key);
        let endings = [&b".spr"[..], b".vmt"];
        let stem = endings
            .iter()
            .find_map(|ending| stem.strip_suffix(*ending))
            .unwrap_or(stem);
        let path = GamePath::new([b"materials/", stem, b".vmt"].concat());
        let number = path.map(|path| self.material(&path, Usage::default()));
        match number {
            Ok(number) if self.result.materials[number].outcome != Outcome::Substituted => {
                if [BALL_GLOWS, BALL_TRAIL]
                    .iter()
                    .any(|own| own.as_bytes() == key)
                {
                    // The files do not say that these are clear around the light, but their pictures show
                    // it: they have one color there, and only their alpha fades.
                    self.result.materials[number].kind = Kind::Transparent {
                        uses_texture_alpha: true,
                        is_additive: false,
                    };
                }
                self.result.of_entities.insert(key, number);
            }
            Ok(_) => {}
            Err(reason) => self.warn(&reason.clone(), format!("material of an entity: {reason}")),
        }
    }

    fn sky(&mut self, map: &Map) -> Option<[usize; 6]> {
        let world = map
            .entities
            .iter()
            .find(|entity| entity.class().eq_ignore_ascii_case(b"worldspawn"))?;
        let name = world.get("skyname").filter(|name| !name.is_empty())?;
        let path = |side: &str| {
            GamePath::new([b"materials/skybox/", name, side.as_bytes(), b".vmt"].concat())
        };
        if let Err(reason) = path("") {
            self.warn(&reason.clone(), format!("the map has no sky: {reason}"));
            return None;
        }
        // Only the ending differs, so the other names are usable too.
        let paths = SKY_SIDES.map(|side| path(side).ok());
        Some(paths.map(|path| match path {
            Some(path) => self.material(&path, Usage::default()),
            None => self.unnamed_material(),
        }))
    }
}

/// Reads a material and everything it includes. `say` gets what is odd about each file.
pub(crate) fn read_patched(
    game: &Game,
    path: &GamePath,
    say: &mut impl FnMut(&GamePath, &[String]),
) -> Result<Vmt, Failure> {
    let mut files = vec![path.clone()];
    let mut patches = Vec::new();
    let mut material = loop {
        let file = &files[files.len() - 1];
        let fail = |reason| Failure {
            file: file.to_string(),
            reason,
        };
        let mut vmt = needed(game, file, MAX_MATERIAL)
            .and_then(|data| Vmt::parse(&data))
            .map_err(fail)?;
        let Some(include) = vmt.include() else {
            break vmt;
        };
        let include = include.map_err(fail)?;
        if files
            .iter()
            .any(|file| file.lowercase() == include.lowercase())
        {
            return Err(fail(format!("patches go in a circle through {include}")));
        }
        if patches.len() == MAX_PATCHES {
            return Err(fail(format!("more than {MAX_PATCHES} patches in a row")));
        }
        say(file, &std::mem::take(&mut vmt.warnings));
        patches.push(vmt);
        files.push(include);
    };
    let last = &files[files.len() - 1];
    say(last, &std::mem::take(&mut material.warnings));

    for (patch, file) in patches.into_iter().zip(&files).rev() {
        material.apply(patch).map_err(|reason| Failure {
            file: file.to_string(),
            reason,
        })?;
        say(file, &std::mem::take(&mut material.warnings));
    }
    material.apply_conditions();
    Ok(material)
}
