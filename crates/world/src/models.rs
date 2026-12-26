//! Models that the map places, read from the files of the game.
//! Rules: `docs/formats/models.md` and `docs/formats/animation.md`.
//!
//! Nothing here fails: a model that cannot be shown gets a visible substitute and one warning.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use glam::{Affine3A, Mat3, Vec3};
use headwater_files::Game;
use headwater_formats::bsp::{Entity, Map, StaticProp};
use headwater_formats::model::{
    Attachment, Binding, Bone, Eye, Face, Handling, HitBox, MAX_FILE, MAX_VVD, Mdl, Phy, Shape,
    ShapeMesh, Solid, Strength, Vertex, Vhv, Vvd, boxes, vtx_checksum,
};
use headwater_formats::scenes::Scene;
use headwater_formats::sound::Visemes;
use headwater_formats::{GamePath, Substance, keyvalues, printable};

use crate::acting::from_rows;
use crate::arms::Arsenal;
use crate::enemies;
use crate::limp::Ragdoll;
use crate::matter::Tables;
use crate::objects::{self, Choice, Counts, Held, Object, Shown, Wish};
use crate::occupations::{self, Occupations};
use crate::panes::{CLASS, Teeth};
use crate::particles::{self, Systems};
use crate::placement;
use crate::pose::{Library, Matrix, Motion, Pose, to_bone};
use crate::sand;
use crate::timing;
use crate::toughness::Kinds;
use crate::vehicles::{self, Vehicles};

/// Shown for a skin that the model does not have. A HYPOTHESIS (section 4): what the game does is
/// unknown, and its maps ask for such skins often.
const MISSING_SKIN: usize = 0;

/// Whether light falls on a model at the point that its file names, if the map does not choose
/// another. Otherwise at its origin. A HYPOTHESIS (section 7).
const IS_LIT_AT_POINT_OF_FILE: bool = true;

/// Half of the side of the box that stands for a model of unknown size.
const SUBSTITUTE: f32 = 16.0;

const MAX_SCRIPT: u64 = 1 << 20;

const VISEMES: &str = "expressions/phonemes.txt";

/// Models of women have this in their path.
const WOMAN: &str = "female";

/// The first one that fits is used. Only the first two have their vertices in the order in which
/// light is stored.
const VTX: [(&str, bool); 3] = [(".dx90.vtx", true), (".dx80.vtx", true), (".sw.vtx", false)];

/// The models of one map. Each is read once for each pose and body that the map shows.
#[derive(Default)]
pub struct Models {
    /// By [`Models::number`] and [`Object::model`]. `None` if nothing in the map uses it.
    pub models: Vec<Option<Model>>,
    /// Props and people that can move, in the order of the map.
    pub objects: Vec<Object>,
    /// What became of the entities that are such objects, by class.
    pub object_counts: BTreeMap<String, Counts>,
    /// Baked light for the vertices of each prop, if it has its own. By number in
    /// `StaticProps::props`.
    pub colors: Vec<Option<Vec<[u8; 3]>>>,
    /// For each element of `StaticProps::models` the first one that means the same file: maps write
    /// some names in several ways.
    first: Vec<usize>,
    /// The scenes of the map by number of their entity, and what is wrong with others.
    pub scenes: HashMap<usize, Rc<Scene>>,
    pub scene_warnings: Vec<String>,
    pub occupations: Occupations,
    /// How faces look while they say something. Empty if nobody has one.
    pub visemes: Visemes,
    pub arsenal: Rc<Arsenal>,
    /// What fires and the like of the map are made of.
    pub(crate) particles: Systems,
    pub vehicles: Vehicles,
    pub(crate) tables: Tables,
    /// Numbers of the texture data that are sand, see [`sand`].
    pub(crate) sand: HashSet<usize>,
    pub warnings: Vec<String>,
}

pub struct Model {
    pub name: String,
    /// In the pose in which the map starts.
    pub shape: Shape,
    /// Only if the map lets it move.
    pub motion: Option<Rc<Motion>>,
    pub bounds: [Vec3; 2],
    /// For vertices of eyes where the picture of the iris lies on them, and how far they are in
    /// front of the middle of the eye. Then how many times the picture fits into one unit.
    pub(crate) irises: HashMap<usize, [f32; 4]>,
    /// Only for people who can act.
    pub(crate) face: Option<Face>,
    /// The model itself cannot be shown, `shape` is a box.
    pub is_substitute: bool,
    /// Convex bodies that stop the player.
    pub bodies: Option<Vec<Vec<[f32; 3]>>>,
    /// The same when its movement is over, if that ever ends.
    pub last_bodies: Option<Vec<Vec<[f32; 3]>>>,
    /// See [`Mdl::surface`] and [`Mdl::notes`].
    pub surface: Vec<u8>,
    pub notes: Vec<u8>,
    /// Of all its solids together, if the files tell it.
    pub substance: Option<Substance>,
    pub strength: Option<Strength>,
    pub(crate) boxes: Vec<HitBox>,
    /// The bone of each of `bodies`.
    body_bones: Vec<Option<usize>>,
    /// Skins that the map shows.
    pub skins: BTreeSet<usize>,
    /// Folders in which its materials are looked up, raw.
    pub folders: Vec<Vec<u8>>,
    /// Names of the materials, raw, and for each skin their numbers.
    materials: Vec<Vec<u8>>,
    skin_table: Vec<Vec<u16>>,
    light_point: Vec3,
    checksum: u32,
    /// Whether light for the vertices can be used.
    has_order_of_light: bool,
    /// Names of its bones and where they are in the pose of the start, in the space of the model.
    bones: Vec<(Vec<u8>, Affine3A)>,
    /// Places with names on these bones.
    points: Vec<Attachment>,
    /// Its solids, if it falls in several parts.
    limbs: Option<Phy>,
    /// The map has asked for a skin that is not there.
    lacks_skin: bool,
    /// It shows the very sequence that the map names.
    is_as_asked: bool,
}

impl Models {
    /// Reads every model that `map` places. It must be the map that is open in `game`, so that the
    /// files embedded in it are found.
    pub fn load(game: &Game, map: &Map) -> Self {
        let (scenes, warnings) = timing::load_scenes(game, map);
        Self {
            scene_warnings: warnings,
            ..Self::with_scenes(game, map, scenes)
        }
    }

    /// The same for a map that plays these scenes, by number of their entity.
    pub fn with_scenes(game: &Game, map: &Map, scenes: HashMap<usize, Rc<Scene>>) -> Self {
        let mut result = Self {
            scenes,
            ..Self::default()
        };
        result.tables = Tables::load(game, map, &mut result.warnings);
        result.sand = sand::find(game, map);
        let names = &map.static_props.models;
        result.models.resize_with(names.len(), || None);
        let mut known = HashMap::new();
        let file = |name: &Option<GamePath>| name.as_ref().map(|name| name.lowercase().to_owned());
        let first = |(number, name)| *known.entry(file(name)).or_insert(number);
        result.first = names.iter().enumerate().map(first).collect();
        let mut library = Library::new(game);
        for prop in &map.static_props.props {
            let number = result.number(prop);
            let name = names[number].as_ref();
            let name = name.expect("props with unusable names are left out");
            result.show(number, name, &Shown::plain(name), prop.skin, &mut library);
            result.colors.push(None);
        }
        result.load_colors(game, map);

        let mut arsenal = Arsenal::load(game, &mut result.warnings);
        let is_pane = |entity: &Entity| entity.class().eq_ignore_ascii_case(CLASS.as_bytes());
        if map.entities.iter().any(is_pane) {
            arsenal.teeth = Teeth::load(game, &mut result.warnings);
        }
        if objects::has_busy_people(map) {
            result.occupations = occupations::load(game, &mut result.warnings);
        }
        let named = |own: &Entity, key| own.get(key).map(<[u8]>::to_ascii_lowercase);
        let is_stand = |own: &&Entity| own.class().eq_ignore_ascii_case(b"func_tank");
        let stands = map.entities.iter().filter(is_stand);
        let guns: HashSet<_> = stands.filter_map(|own| named(own, "parentname")).collect();
        let found = {
            let has = |file: &str| {
                let path = GamePath::new(file);
                path.is_ok_and(|path| game.find(&path).is_some())
            };
            objects::find(map, &result.scenes, &arsenal, &result.occupations, has)
        };
        result.object_counts = found.counts;
        result.warnings.extend(found.warnings);
        let known = known.into_iter();
        let mut known: HashMap<_, _> = known
            .filter_map(|(file, number)| Some((Shown::of(file?), number)))
            .collect();
        let mut weapons: HashMap<Vec<u8>, Option<GamePath>> = HashMap::new();
        for (name, mut shown, mut object, mut wishes) in found.objects {
            if objects::is_person(&map.entities[object.entity].class().to_ascii_lowercase()) {
                let mut say = |warning: &str| {
                    let warning = printable(warning.as_bytes());
                    if !result.warnings.contains(&warning) {
                        result.warnings.push(warning);
                    }
                };
                object.acts = library.acts(&name, &wishes, &mut say).map(Rc::new);
                shown.acts = object.acts.is_some();
                if shown.acts {
                    // All other wishes are part of the acts.
                    let is_other = |wish: &Wish| {
                        matches!(wish, Wish::Skin(_) | Wish::Body(..) | Wish::Hold(_))
                    };
                    wishes.retain(is_other);
                }
            }
            let entity = &map.entities[object.entity];
            // The parameters of their models turn some of their parts.
            let is_vehicle = vehicles::has_seat(entity);
            let flies = [
                &b"npc_helicopter"[..],
                b"npc_combinegunship",
                b"npc_strider",
            ]
            .iter()
            .any(|own| entity.class().eq_ignore_ascii_case(own));
            // A gun on a stand hangs on what one sees of it.
            let is_gun = named(entity, "targetname").is_some_and(|own| guns.contains(&own));
            let is_gun = is_gun || enemies::is_container(entity);
            let turrets = enemies::FIXED
                .iter()
                .chain(&[enemies::FLOOR_TURRET, enemies::HOPPER]);
            let is_turret = turrets
                .into_iter()
                .any(|own| entity.class().eq_ignore_ascii_case(own.as_bytes()));
            let is_gun = is_gun || is_turret;
            if is_vehicle || flies || is_gun {
                object.dials = library.dials(&name).into();
                // Its parts move, whatever its first sequence does.
                shown.acts = true;
            }
            let mut number = |shown: &Shown, models: &mut Vec<Option<Model>>| {
                let number = *known.entry(shown.clone()).or_insert(models.len());
                if number == models.len() {
                    models.push(None);
                }
                number
            };
            object.model = number(&shown, &mut result.models);
            result.show(object.model, &name, &shown, object.skin, &mut library);
            let model = result.models[object.model].as_mut();
            let model = model.expect("it was just loaded");
            if is_vehicle {
                let warnings = &mut result.warnings;
                let own = vehicles::load(game, entity, &name, model, &mut library, warnings);
                result.vehicles.insert(object.entity, own.into());
            }
            if enemies::is_fighter(&map.entities[object.entity]) {
                arsenal.groups.insert(object.entity, model.groups());
            }
            match &model.motion {
                Some(motion) => {
                    if let Some(acts) = object.acts.as_mut().and_then(Rc::get_mut) {
                        acts.measure(motion);
                    }
                }
                None => object.acts = None,
            }
            let mut all = vec![object.model];
            let mut held = Vec::new();
            for wish in wishes {
                let mut body = shown.body;
                let is_the_same = matches!(wish, Wish::Body(..));
                let (wanted, choice) = match wish {
                    Wish::Hold(class) => {
                        if !held.contains(&class) {
                            held.push(class);
                        }
                        continue;
                    }
                    Wish::Skin(skin) => {
                        object.skins.push(skin);
                        continue;
                    }
                    Wish::Movement(wanted) => (wanted.clone(), Choice::Named(wanted)),
                    Wish::Walk => (objects::WALK.into(), Choice::Walk),
                    // Whoever has no part to turn and nothing of all that stands through the scene.
                    Wish::Act(_) => continue,
                    Wish::Body(name, own) => {
                        body = own;
                        (name.into(), shown.choice.clone())
                    }
                };
                let shown = Shown {
                    choice,
                    body,
                    ..shown.clone()
                };
                let number = number(&shown, &mut result.models);
                result.show(number, &name, &shown, object.skin, &mut library);
                // What it cannot do, it is not asked for.
                if result.models[number]
                    .as_ref()
                    .is_some_and(|m| m.is_as_asked || is_the_same)
                {
                    object.movements.push((wanted, number));
                    all.push(number);
                }
            }
            for (number, skin) in all
                .iter()
                .flat_map(|n| object.skins.iter().map(move |s| (*n, *s)))
            {
                result.show(number, &name, &shown, skin, &mut library);
            }
            for class in held {
                let shown_class = String::from_utf8_lossy(&class).into_owned();
                let file = weapons.entry(class).or_insert_with_key(|class| {
                    let file = weapon_file(game, class);
                    let class = printable(class);
                    file.map_err(|reason| {
                        let warning = format!("the weapon {class} is not shown: {reason}");
                        result.warnings.push(warning);
                    })
                    .ok()
                });
                if let Some(name) = file {
                    let shown = Shown::plain(name);
                    let number = number(&shown, &mut result.models);
                    result.show(number, name, &shown, 0, &mut library);
                    let [holder, weapon] = [object.model, number].map(|n| &result.models[n]);
                    let pair = holder.as_ref().zip(weapon.as_ref());
                    let pair = pair.filter(|(_, weapon)| !weapon.is_substitute);
                    let held = pair.and_then(|(holder, weapon)| holder.hold(number, weapon));
                    object.held.extend(held.map(|held| (shown_class, held)));
                }
            }
            result.objects.push(object);
        }
        if result.models.iter().flatten().any(|m| m.face.is_some()) {
            let file = game.load(VISEMES, MAX_SCRIPT);
            match file.and_then(|data| Visemes::read(&data)) {
                Ok(visemes) => result.visemes = visemes,
                Err(reason) => {
                    let warning = format!("{VISEMES}: {reason}; mouths stay shut");
                    result.warnings.push(warning);
                }
            }
        }
        arsenal.load_views(&mut result.models, &mut library, &mut result.warnings);
        let kinds = Kinds::load(game, &mut result.warnings);
        let mut strengths = HashMap::new();
        for object in &result.objects {
            let model = result.models[object.model].as_ref();
            strengths.insert(
                object.entity,
                model.and_then(|model| model.strength.as_ref()),
            );
        }
        let entities = map.entities.iter().enumerate();
        let tough = entities.filter_map(|(number, entity)| {
            let strength = strengths.get(&number).copied().flatten();
            Some((number, kinds.of(entity, strength)?))
        });
        arsenal.toughness = tough.collect();
        let handled = strengths.iter().filter_map(|(number, strength)| {
            let handling = strength.as_ref()?.handling;
            (handling != Handling::default()).then_some((*number, handling))
        });
        arsenal.handling = handled.collect();
        let wanted = particles::wanted(map, !arsenal.weapons.is_empty());
        result.particles = Systems::load(game, &wanted, &mut result.warnings);
        result.arsenal = Rc::new(arsenal);
        result
    }

    /// Makes sure that a model is there with a skin.
    fn show(
        &mut self,
        number: usize,
        name: &GamePath,
        shown: &Shown,
        skin: i32,
        library: &mut Library,
    ) {
        let model = self.models[number]
            .get_or_insert_with(|| Model::load(name, shown, library, &mut self.warnings));
        let (there, is_there) = model.skin(skin);
        model.skins.insert(there);
        let is_new = !is_there && !std::mem::replace(&mut model.lacks_skin, true);
        if is_new && !model.is_substitute {
            self.warnings.push(format!(
                "{}: there is no skin {skin} among {}, {there} is shown",
                model.name,
                model.skin_table.len()
            ));
        }
    }

    /// Number of the model of a prop in [`Models::models`].
    pub fn number(&self, prop: &StaticProp) -> usize {
        self.first[prop.model]
    }

    /// The model of a prop.
    pub fn of(&self, prop: &StaticProp) -> &Model {
        let model = self.models[self.number(prop)].as_ref();
        model.expect("models of all props are loaded")
    }

    fn load_colors(&mut self, game: &Game, map: &Map) {
        let mut unfit = 0;
        let mut first = None;
        for (place, prop) in map.static_props.props.iter().enumerate() {
            let kind = if map.is_hdr { "sp_hdr" } else { "sp" };
            let name = format!("{kind}_{}.vhv", prop.number);
            let path = GamePath::new(&name).expect("the name is good");
            let model = self.of(prop);
            if model.is_substitute || !model.has_order_of_light {
                continue;
            }
            let colors = match read(game, &path, MAX_FILE) {
                Ok(None) => continue,
                Ok(Some(file)) => Vhv::read(&file.data).and_then(|light| {
                    if light.checksum != model.checksum {
                        return Err("it belongs to another model".to_owned());
                    }
                    let meshes = model.shape.meshes.iter().map(|mesh| mesh.vertices.clone());
                    let colors = light.colors(model.shape.level, meshes);
                    colors.ok_or_else(|| "it does not fit the vertices".to_owned())
                }),
                Err(reason) => Err(reason),
            };
            match colors {
                Ok(colors) => self.colors[place] = Some(colors),
                Err(reason) => {
                    unfit += 1;
                    first.get_or_insert(format!("{name} ← {}: {reason}", model.name));
                }
            }
        }
        if let Some(first) = first {
            self.warnings.push(format!(
                "models without the light of their vertices: {unfit}, first: {first}"
            ));
        }
    }
}

impl Model {
    pub(crate) fn load(
        path: &GamePath,
        shown: &Shown,
        library: &mut Library,
        warnings: &mut Vec<String>,
    ) -> Self {
        let game = library.game;
        let name = path.to_string();
        let mut say = |file: &str, warning: &str| {
            let warning = printable(warning.as_bytes());
            warnings.push(format!("{name}{file}: {warning}"));
        };
        let substitute = |bounds| Self {
            name: name.clone(),
            shape: cuboid(bounds),
            motion: None,
            bounds,
            irises: HashMap::new(),
            face: None,
            is_substitute: true,
            bodies: None,
            last_bodies: None,
            surface: Vec::new(),
            notes: Vec::new(),
            substance: None,
            strength: None,
            boxes: Vec::new(),
            body_bones: Vec::new(),
            skins: BTreeSet::new(),
            folders: Vec::new(),
            materials: Vec::new(),
            skin_table: Vec::new(),
            light_point: Vec3::ZERO,
            checksum: 0,
            has_order_of_light: false,
            bones: Vec::new(),
            points: Vec::new(),
            limbs: None,
            lacks_skin: false,
            is_as_asked: false,
        };
        let unknown = [Vec3::splat(-SUBSTITUTE), Vec3::splat(SUBSTITUTE)];
        let Some(stem) = path.lowercase().strip_suffix(b".mdl") else {
            say("", "it is not a .mdl file, a box is shown");
            return substitute(unknown);
        };
        let files = Files { game, stem };
        let mdl = files.read(".mdl", MAX_FILE).and_then(|file| {
            let file = file.ok_or("the file is not found")?;
            let mdl = Mdl::read(&file.data)?;
            let face = if shown.acts {
                Face::read(&file.data)
            } else {
                Ok(None)
            };
            let boxes = boxes(&file.data).unwrap_or_default();
            Ok((mdl, face, file.place, boxes))
        });
        let (mdl, face, place, boxes) = match mdl {
            Ok(mdl) => mdl,
            Err(reason) => {
                say("", &format!("{reason}; a box is shown"));
                return substitute(unknown);
            }
        };
        mdl.warnings.iter().for_each(|warning| say("", warning));
        let bounds = mdl.bounds.map(Vec3::from);
        let boxed = if (bounds[1] - bounds[0]).max_element() < 1.0 {
            unknown
        } else {
            bounds
        };
        let face = face.unwrap_or_else(|reason| {
            say("", &format!("its face stays still: {reason}"));
            None
        });
        let (mut shape, has_order_of_light) = match files.shape(&mdl, &place, shown.body, &mut say)
        {
            Ok(shape) => shape,
            Err(reason) => {
                say("", &format!("{reason}; a box is shown"));
                return substitute(boxed);
            }
        };
        shape.warnings.iter().for_each(|warning| say("", warning));
        let shifts = std::mem::take(&mut shape.shifts);
        shape.shifts = face.as_ref().map_or(Vec::new(), |face| face.usable(shifts));
        let phy = files.solids(&mdl, &place, &mut say);
        let solids = phy.as_ref().map(|phy| &phy.solids[..]);
        let mut model = Self {
            shape,
            motion: None,
            bounds,
            irises: HashMap::new(),
            face,
            is_substitute: false,
            bodies: None,
            last_bodies: None,
            surface: mdl.surface,
            notes: mdl.notes,
            substance: solids.and_then(together),
            strength: mdl.strength,
            boxes,
            body_bones: Vec::new(),
            skins: BTreeSet::new(),
            folders: mdl.folders,
            materials: mdl.materials,
            skin_table: mdl.skins,
            light_point: mdl.middle.into(),
            checksum: mdl.checksum,
            has_order_of_light,
            bones: Vec::new(),
            points: Vec::new(),
            limbs: None,
            lacks_skin: false,
            is_as_asked: false,
            name: name.clone(),
        };
        if mdl.is_still {
            let bodies = solids.map(|solids| solids.iter().flat_map(|s| s.bodies.iter().cloned()));
            model.bodies = bodies.map(Iterator::collect);
            return model;
        }

        let turns = |bones: &[Bone]| turns(&shown.turns, solids, bones);
        let mut say_all = |warning: &str| say("", warning);
        let moves = shown.acts || shown.is_limp;
        match library.pose(path, &shown.choice, moves, turns, &mut say_all) {
            Ok(pose) => model.take(pose, phy),
            Err(reason) => {
                say("", &format!("{reason}; a box is shown"));
                return substitute(boxed);
            }
        }
        model
    }

    /// Moves everything from where the files have it to where the bones are.
    fn take(&mut self, pose: Pose, phy: Option<Phy>) {
        let solids = phy.as_ref().map(|phy| &phy.solids[..]);
        let vertices = self.shape.vertices.clone();
        for mesh in &self.shape.meshes {
            // Without its bone an eye stays white.
            if let Some(eye) = mesh.eye
                && let Some(bone) = pose.bones.get(eye.bone)
            {
                let own = vertices[mesh.vertices.clone()].iter();
                let places = irises(&eye, bone, own.map(|vertex| vertex.position.into()));
                self.irises.extend(mesh.vertices.clone().zip(places));
            }
        }
        pose.apply(&mut self.shape.vertices);
        let places = self.shape.vertices.iter().map(|v| Vec3::from(v.position));
        self.bounds = places.fold([Vec3::INFINITY, Vec3::NEG_INFINITY], |[min, max], place| {
            [min.min(place), max.max(place)]
        });
        // In which space the point of the file lies for such models is unknown, so this one is a
        // choice of the engine.
        self.light_point = self.bounds[0].midpoint(self.bounds[1]);
        self.bodies = solids.map(|solids| bodies_at(solids, &pose.bones, &pose.places));
        self.body_bones = solids.map_or_else(Vec::new, |solids| {
            let of = |solid: &Solid| vec![bone_of(solid, &pose.bones); solid.bodies.len()];
            let is_placed = |bone: &Option<usize>| bone.is_some() || solids.len() == 1;
            solids.iter().flat_map(of).filter(is_placed).collect()
        });
        self.last_bodies = solids
            .zip(pose.last_places)
            .map(|(solids, places)| bodies_at(solids, &pose.bones, &places));
        self.limbs = phy.filter(|phy| phy.solids.len() > 1);
        let names = pose.bones.iter().map(|bone| bone.name.clone());
        self.bones = names.zip(pose.places.iter().copied()).collect();
        self.points = pose.points;
        self.is_as_asked = pose.is_as_asked;
        self.motion = pose
            .clip
            .map(|clip| Rc::new(Motion::new(vertices, pose.bones, clip)));
    }

    /// Where a bone is in the map. `place` is that of the model, and `pose` its matrices if it
    /// moves.
    pub(crate) fn bone(&self, place: Affine3A, bone: usize, pose: Option<&[Matrix]>) -> Affine3A {
        match self.motion.as_ref().zip(pose) {
            Some((motion, pose)) => motion.bone(bone, pose),
            None => place * self.bones[bone].1,
        }
    }

    /// Which part of the body each of `bodies` is, by its number in [`HitBox::group`]. A model without
    /// a file for them gets the boxes for blows as its bodies.
    fn groups(&mut self) -> Vec<u32> {
        // Of a damaged one no bone is there.
        self.boxes.retain(|own| own.bone < self.bones.len());
        if self.bodies.is_none() && !self.is_substitute && !self.boxes.is_empty() {
            self.bodies = Some(enemies::bodies(&self.boxes, &self.bones));
            self.body_bones = self.boxes.iter().map(|own| Some(own.bone)).collect();
        }
        let group = |bone: &Option<usize>| {
            let own = self.boxes.iter().find(|own| Some(own.bone) == *bone);
            own.map_or(0, |own| own.group)
        };
        self.body_bones.iter().map(group).collect()
    }

    /// [`Self::bodies`] when the bones are there, in the space of the model.
    pub(crate) fn bodies_with(&self, bones: &[Affine3A]) -> Option<Vec<Vec<[f32; 3]>>> {
        let own = self.bodies.iter().flatten().zip(&self.body_bones);
        own.map(|(body, bone)| {
            let bone = (*bone)?;
            Some(moved(body, bones[bone] * self.bones[bone].1.inverse()))
        })
        .collect()
    }

    /// Where a point with this name is, the same way.
    pub(crate) fn point(
        &self,
        place: Affine3A,
        name: &str,
        pose: Option<&[Matrix]>,
    ) -> Option<Affine3A> {
        let (bone, own) = self.points().find(|(own, ..)| *own == name)?.1;
        Some(self.bone(place, bone, pose) * own)
    }

    /// All of them that have a bone: their names in lower case, the bone and the place there.
    pub(crate) fn points(&self) -> impl Iterator<Item = (&str, (usize, Affine3A))> {
        let points = self.points.iter().filter(|p| p.bone < self.bones.len());
        points.map(|point| (&point.name[..], (point.bone, from_rows(point.place))))
    }

    /// How someone with this model holds a weapon: by the last bone that both have. Everything of
    /// the weapon follows that one.
    fn hold(&self, model: usize, weapon: &Self) -> Option<Held> {
        weapon.bones.iter().rev().find_map(|(name, place)| {
            let bone = self.bones.iter().position(|(own, _)| own == name)?;
            let grip = place.inverse();
            Some(Held { model, bone, grip })
        })
    }

    /// What it falls into. `None` if it stays in one piece, or as it is.
    pub(crate) fn ragdoll(&self, tables: &Tables) -> Option<Ragdoll> {
        let bones = &self.motion.as_ref()?.bones;
        Ragdoll::new(self.limbs.as_ref()?, bones, &self.boxes, tables)
    }

    /// Where the bones are at the start, in the space of the model.
    pub(crate) fn places(&self) -> impl Iterator<Item = Affine3A> {
        self.bones.iter().map(|(_, place)| *place)
    }

    /// Whose voice it has, as far as the files tell.
    pub fn is_woman(&self) -> bool {
        self.name.to_ascii_lowercase().contains(WOMAN)
    }

    /// The skin to show, and whether it is the one that the map asks for.
    pub fn skin(&self, skin: i32) -> (usize, bool) {
        let skin = usize::try_from(skin).ok();
        match skin.filter(|skin| *skin < self.skin_table.len()) {
            Some(skin) => (skin, true),
            None => (MISSING_SKIN, false),
        }
    }

    /// Raw name of the material of a mesh.
    pub fn material(&self, skin: usize, mesh: &ShapeMesh) -> Option<&[u8]> {
        let number = *self.skin_table.get(skin)?.get(mesh.slot)?;
        self.materials.get(usize::from(number)).map(Vec::as_slice)
    }

    /// Where the light of a thing is taken from, unless the map says it.
    pub fn light_place(&self, turn: Mat3, origin: Vec3) -> Vec3 {
        if IS_LIT_AT_POINT_OF_FILE {
            origin + turn * self.light_point
        } else {
            origin
        }
    }
}

/// A thing with several solids moves as one: the first tells about it, and all weigh.
fn together(solids: &[Solid]) -> Option<Substance> {
    let mut substances = solids.iter().filter_map(|solid| solid.substance.as_ref());
    let mut first = substances.next()?.clone();
    first.mass += substances.map(|other| other.mass).sum::<f64>();
    Some(first)
}

/// `docs/formats/materials.md`, 10.8. The picture lies flat across the way the eye looks, and its
/// right side is on the right for someone who looks into the face.
fn irises(eye: &Eye, bone: &Bone, vertices: impl Iterator<Item = Vec3>) -> Vec<[f32; 4]> {
    let [middle, up, back] = [eye.middle, eye.up, eye.back].map(Vec3::from);
    let to_bone = to_bone(bone);
    let places: Vec<_> = vertices
        .map(|vertex| to_bone.transform_point3(vertex) - middle)
        .collect();
    // With some models of the game (Alyx, vortigaunts) it points ahead: where the vertices are.
    let is_ahead = places.iter().sum::<Vec3>().dot(back) > 0.0;
    let back = if is_ahead { -back } else { back };
    let right = back.cross(up);
    let place = |from_middle: &Vec3| {
        [
            0.5 + eye.scale * from_middle.dot(right),
            0.5 - eye.scale * from_middle.dot(up),
            -from_middle.dot(back),
            eye.scale,
        ]
    };
    places.iter().map(place).collect()
}

/// The bodies in the space of the model, where the bones put them.
fn bodies_at(solids: &[Solid], bones: &[Bone], places: &[Affine3A]) -> Vec<Vec<[f32; 3]>> {
    let bodies = solids.iter().flat_map(|solid| {
        // A single one that belongs to no bone is in the space of the model already.
        let place = match bone_of(solid, bones) {
            Some(bone) => Some(places[bone]),
            None => (solids.len() == 1).then_some(Affine3A::IDENTITY),
        };
        let bodies = solid.bodies.iter();
        bodies.filter_map(move |body| Some(moved(body, place?)))
    });
    bodies.collect()
}

/// The model of a weapon as others see it: `docs/formats/animation.md`, 7.1.
fn weapon_file(game: &Game, class: &[u8]) -> Result<GamePath, String> {
    let script = GamePath::new([b"scripts/", class, b".txt"].concat())?;
    let file = read(game, &script, MAX_SCRIPT)?.ok_or("its script is not found")?;
    let script = keyvalues::parse(&file.data)?;
    let data = script.pairs.iter().find_map(|pair| match &pair.value {
        keyvalues::Value::Block(block) => keyvalues::find_text(block, "playermodel"),
        keyvalues::Value::Text(_) => None,
    });
    GamePath::new(data.ok_or("its script names no model")?)
}

/// `docs/formats/animation.md`, section 8.
fn bone_of(solid: &Solid, bones: &[Bone]) -> Option<usize> {
    bones.iter().position(|bone| bone.name == solid.name)
}

fn moved(body: &[[f32; 3]], place: Affine3A) -> Vec<[f32; 3]> {
    let corners = body.iter();
    corners
        .map(|corner| place.transform_point3((*corner).into()).into())
        .collect()
}

/// Reads `angleOverride`: a solid and three angles, again and again. The turns are those of its
/// bone in the space of the model. `docs/formats/animation.md`, 5.1.
fn turns(text: &[u8], solids: Option<&[Solid]>, bones: &[Bone]) -> Vec<(usize, Mat3)> {
    let text = String::from_utf8_lossy(text);
    let fields: Vec<_> = text.split(',').collect();
    let pairs = fields.as_chunks::<2>().0.iter();
    pairs
        .filter_map(|[number, angles]| {
            let solid = solids?.get(number.trim().parse::<usize>().ok()?)?;
            let angles = angles.split_whitespace().map(|angle| angle.parse().ok());
            let angles: Option<Vec<f32>> = angles.collect();
            let angles: [f32; 3] = angles?.try_into().ok()?;
            let is_usable = angles.iter().all(|angle| angle.is_finite());
            is_usable.then_some((bone_of(solid, bones)?, placement::rotation(angles)))
        })
        .collect()
}

/// How a prop is turned and where it stands.
pub fn place(prop: &StaticProp) -> (Mat3, Vec3) {
    (placement::rotation(prop.angles), prop.origin.into())
}

pub(crate) struct File {
    pub data: Vec<u8>,
    /// What it was read from, for messages.
    place: String,
}

/// `None` if there is no such file, or only an empty one.
pub(crate) fn read(game: &Game, path: &GamePath, limit: u64) -> Result<Option<File>, String> {
    let Some(found) = game.find(path).filter(|found| !found.is_empty()) else {
        return Ok(None);
    };
    let data = game.read_limited(&found, limit)?;
    let place = found.path().display().to_string();
    Ok(Some(File { data, place }))
}

/// The same for a file that has to be there.
pub(crate) fn needed(game: &Game, path: &GamePath, limit: u64) -> Result<Vec<u8>, String> {
    let file = read(game, path, limit)?;
    Ok(file.ok_or("the file is not found")?.data)
}

/// The files of one model. Each is looked up on its own, so they can come from different places.
struct Files<'a> {
    game: &'a Game,
    stem: &'a [u8],
}

impl Files<'_> {
    fn read(&self, ending: &str, limit: u64) -> Result<Option<File>, String> {
        let path = GamePath::new([self.stem, ending.as_bytes()].concat())?;
        read(self.game, &path, limit)
    }

    /// The triangles, and whether their vertices are in the order of the light for them.
    fn shape(
        &self,
        mdl: &Mdl,
        place: &str,
        body: usize,
        say: &mut impl FnMut(&str, &str),
    ) -> Result<(Shape, bool), String> {
        let differs = |checksum: u32, other: &str| {
            let own = mdl.checksum;
            format!("checksum {checksum:08x} in {other}, but {own:08x} in {place}")
        };
        let about = |ending: &str, reason: String| format!("{ending}: {reason}");
        let file = self.read(".vvd", MAX_VVD)?.ok_or("there is no .vvd file")?;
        let vvd = Vvd::read(&file.data).map_err(|reason| about(".vvd", reason))?;
        if vvd.checksum != mdl.checksum {
            return Err(about(".vvd", differs(vvd.checksum, &file.place)));
        }
        let mut problem = None;
        for (ending, has_order_of_light) in VTX {
            let shape = self.read(ending, MAX_FILE).and_then(|file| {
                let Some(file) = file else {
                    return Ok(None);
                };
                let checksum = vtx_checksum(&file.data)?;
                if checksum != mdl.checksum {
                    return Err(differs(checksum, &file.place));
                }
                Shape::read(mdl, &vvd, &file.data, body).map(Some)
            });
            match shape {
                Ok(None) => {}
                Ok(Some(shape)) => {
                    if let Some(problem) = problem {
                        say("", &format!("{problem}; {ending} is used"));
                    }
                    return Ok((shape, has_order_of_light));
                }
                Err(reason) => problem = problem.or(Some(about(ending, reason))),
            }
        }
        Err(problem.unwrap_or_else(|| "there is no .vtx file".to_owned()))
    }

    fn solids(&self, mdl: &Mdl, place: &str, say: &mut impl FnMut(&str, &str)) -> Option<Phy> {
        const ENDING: &str = " .phy";
        let read = self.read(".phy", MAX_FILE).transpose()?;
        let phy = read.and_then(|file| Ok((Phy::read(&file.data)?, file.place)));
        match phy {
            Ok((phy, other)) => {
                phy.warnings.iter().for_each(|warning| say(ENDING, warning));
                if phy.checksum != mdl.checksum {
                    let (theirs, own) = (phy.checksum, mdl.checksum);
                    let reason = format!(
                        "checksum {theirs:08x} in {other}, but {own:08x} in {place}; it is used \
                         nevertheless"
                    );
                    say(ENDING, &reason);
                }
                Some(phy)
            }
            Err(reason) => {
                say(ENDING, &reason);
                None
            }
        }
    }
}

/// A box, seen from outside.
fn cuboid([min, max]: [Vec3; 2]) -> Shape {
    let mut shape = Shape::default();
    for axis in 0..3 {
        for direction in [-1.0, 1.0] {
            let axes = [Vec3::X, Vec3::Y, Vec3::Z];
            let normal = axes[axis] * direction;
            let right = axes[(axis + 1) % 3];
            let down = normal.cross(right) * -1.0;
            let first = shape.vertices.len() as u32;
            for [u, v] in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
                let corner = normal + right * (2.0 * u - 1.0) + down * (2.0 * v - 1.0);
                shape.vertices.push(Vertex {
                    position: (min.midpoint(max) + corner * (max - min) / 2.0).into(),
                    normal: normal.into(),
                    uv: [u, v],
                    binding: Binding::ROOT,
                });
            }
            let corners = [0, 1, 2, 0, 2, 3].map(|corner| first + corner);
            shape.indices.extend(corners);
        }
    }
    shape.meshes.push(ShapeMesh {
        slot: 0,
        vertices: 0..shape.vertices.len(),
        indices: 0..shape.indices.len(),
        eye: None,
    });
    shape
}
