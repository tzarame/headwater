//! What stops the player: brushes, displacements, the brushes of entities and models, as convex
//! pieces. Rules: `docs/formats/bsp-v20.md`, sections 6, 7, 9 and 15, `docs/formats/models.md`,
//! section 6.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

use glam::{DAffine3, DVec3, Vec3};
use headwater_formats::bsp::{Brush, BrushSide, Child, Displacement, Entity, Map};
use headwater_formats::{Warnings, printable};

use crate::geometry::Ground;
use crate::matter::{self, Matter};
use crate::models::{Model, Models, place};
use crate::objects::SOLID_BODIES;
use crate::placement;
use crate::sand;
use crate::sky::leaf_at;
use crate::vehicles::Vehicles;

const SOLID: u32 = 0x1;
const WINDOW: u32 = 0x2;
/// Nobody sees through this one, whatever else it is.
const OPAQUE: u32 = 0x80;
const GRATE: u32 = 0x8;
const PLAYERCLIP: u32 = 0x10000;
const MONSTERCLIP: u32 = 0x20000;
/// Contents that stop loose things (`docs/behaviour/map-physics.md`, 5.4).
const STOPS_THINGS: u32 = SOLID | WINDOW | GRATE;

/// A HYPOTHESIS until it is measured in the game (6.4): the contents that stop the player.
const STOPS_PLAYER: u32 = SOLID | WINDOW | GRATE | PLAYERCLIP;

/// An entity is not solid if its class starts like one of these, or if nothing but these materials
/// is on its brushes. That the brushes of all others are solid is a HYPOTHESIS (18, number 20).
///
/// No description names `func_illusionary`. It is here because such a brush fills the window that is
/// the only way out of the storage room of `d1_trainstation_01`, and a tunnel of `d1_canals_01`.
/// `func_clip_vphysics` stops only loose things (`docs/behaviour/map-physics.md`, 1.1).
const PASSABLE_CLASSES: [&[u8]; 7] = [
    b"trigger_",
    b"func_illusionary",
    b"func_clip_vphysics",
    b"func_vehicleclip",
    b"npc_heli_",
    b"info_apc_missile_hint",
    b"func_combine_ball_spawner",
];
const PASSABLE_MATERIALS: &[&[u8]] = &[
    b"materials/tools/toolstrigger.vmt",
    b"materials/tools/toolsareaportal.vmt",
    b"materials/tools/toolsoccluder.vmt",
];

/// `Solid` of a prop. A HYPOTHESIS until it is checked in the game (`docs/formats/models.md`, 6.2):
/// the source names the three kinds, but not their numbers. That the box turns together with the
/// model is a guess too.
const NOT_SOLID: u8 = 0;
const SOLID_BOX: u8 = 2;

/// How much a damaged map can keep the engine busy. A map with 10000 brushes needs a tenth of it.
const MOST_WORK: usize = 40_000_000;

/// Two corners closer than this are the same, and a body thinner than this has no volume. In
/// units; the planes of a map are not more exact.
const TOLERANCE: f64 = 0.005;

/// Nothing in a map is farther away on any axis, see `Map::read`.
const FARTHEST: f64 = 1e6;

/// Solid things of a map.
#[derive(Clone, Default)]
pub struct Solids {
    /// What never moves: corners of convex bodies, some of them flat, and of the triangles of
    /// displacements.
    pub pieces: Vec<Vec<DVec3>>,
    /// The bodies of entities, which can move.
    pub entities: Vec<EntityShape>,
    /// How many of the last pieces of an entity stop only those who walk and not loose things. 0 is the
    /// world. Those without any are not here.
    pub clips: BTreeMap<usize, usize>,
    /// Of those entities that consist of nothing else, whether they hold the player, and whether they hold
    /// everybody else who walks.
    pub holds: BTreeMap<usize, [bool; 2]>,
    /// What the loose things are made of, by number of the entity.
    pub matter: BTreeMap<usize, Matter>,
    /// Those of them that stick to a magnet.
    pub magnetic: HashSet<usize>,
    /// What can be driven, and cranes.
    pub vehicles: Vehicles,
    /// What each of `pieces` is made of, and the same for those of each entity by its number.
    pub parts: Vec<Part>,
    pub entity_parts: HashMap<usize, Vec<Part>>,
    /// Pieces that stop bodies but no blows and no bullets: grates and walls only for the player. By
    /// number of the entity, `None` for the world, and of the piece.
    pub sieves: HashSet<(Option<usize>, usize)>,
    /// Those of them that are no grates: they stop only who walks, and no blow.
    pub fences: HashSet<(Option<usize>, usize)>,
    /// Those that hide nobody: the same, but not all of them, and panes of glass.
    pub panes: HashSet<(Option<usize>, usize)>,
    /// Those of `pieces` on which one stands on the sand of antlions, see [`sand`].
    pub sand: HashSet<usize>,
    pub warnings: Vec<String>,
}

/// Where the material of a piece is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Number of the brush: each of its sides has its own.
    Brush(usize),
    /// Number of the texture info of a displacement.
    Ground(Option<usize>),
    /// Number in [`Models::models`].
    Model(usize),
}

#[derive(Clone)]
pub struct EntityShape {
    /// Number of the entity in the map.
    pub entity: usize,
    /// In the space of the entity.
    pub pieces: Vec<Vec<DVec3>>,
    /// Where the text of the map puts the entity.
    pub place: DAffine3,
    /// `false` for triggers and others that stop nobody: then the pieces are their whole volume.
    pub is_solid: bool,
    /// See [`Object::stands`](crate::objects::Object::stands).
    pub stands: bool,
}

impl Solids {
    pub fn new(map: &Map, models: &Models) -> Self {
        let mut builder = Builder::new(map);
        let is_complete = builder.add_everything(models).is_some();
        // Only a report, so it takes what work is left.
        let _ = builder.report_sunken_ground();
        let mut solids = builder.finish(is_complete);
        solids.sieves = without(map, &solids, SOLID | WINDOW);
        solids.fences = without(map, &solids, STOPS_THINGS);
        solids.panes = without(map, &solids, SOLID | OPAQUE);
        solids.sand = sand::pieces(map, &solids, &models.sand);
        solids.vehicles = models.vehicles.clone();
        for (entity, vehicle) in &solids.vehicles {
            if let Some(matter) = solids.matter.get_mut(entity) {
                matter.mass = vehicle.mass;
            }
        }
        if solids.pieces.is_empty() {
            let warning = "nothing in the map is solid".to_owned();
            solids.warnings.push(warning);
        }
        solids
    }
}

/// All pieces of brushes that have none of these bits.
fn without(map: &Map, solids: &Solids, bits: u32) -> HashSet<(Option<usize>, usize)> {
    let of_entities = solids.entity_parts.iter();
    let of_entities = of_entities.map(|(entity, parts)| (Some(*entity), parts));
    let all = [(None, &solids.parts)].into_iter().chain(of_entities);
    let is_open = |part: &Part| {
        matches!(part, Part::Brush(number)
            if map.brushes[*number].contents & bits == 0)
    };
    let open = all.flat_map(|(entity, parts)| {
        let parts = parts.iter().enumerate();
        let open = parts.filter(move |(_, part)| is_open(part));
        open.map(move |(number, _)| (entity, number))
    });
    open.collect()
}

struct Plane {
    normal: DVec3,
    distance: f64,
}

impl Plane {
    /// How far a point lies in front of it.
    fn offset(&self, point: DVec3) -> f64 {
        self.normal.dot(point) - self.distance
    }
}

/// `None` from the methods means that there is too much work.
struct Builder<'a> {
    map: &'a Map,
    pieces: Vec<Vec<DVec3>>,
    entities: Vec<EntityShape>,
    parts: Vec<Part>,
    entity_parts: HashMap<usize, Vec<Part>>,
    clips: BTreeMap<usize, usize>,
    holds: BTreeMap<usize, [bool; 2]>,
    /// Pieces that stop only those who walk, on their way to the end of `pieces`.
    clip_pieces: Vec<(Vec<DVec3>, Part)>,
    world_clips: Vec<(Vec<DVec3>, Part)>,
    matter: BTreeMap<usize, Matter>,
    magnetic: HashSet<usize>,
    warnings: Warnings,
    work_left: usize,
    /// Brushes met in the current model.
    seen: Vec<bool>,
}

impl<'a> Builder<'a> {
    fn new(map: &'a Map) -> Self {
        Self {
            map,
            pieces: Vec::new(),
            entities: Vec::new(),
            clips: BTreeMap::new(),
            holds: BTreeMap::new(),
            clip_pieces: Vec::new(),
            world_clips: Vec::new(),
            matter: BTreeMap::new(),
            magnetic: HashSet::new(),
            parts: Vec::new(),
            entity_parts: HashMap::new(),
            warnings: Warnings::default(),
            work_left: MOST_WORK,
            seen: vec![false; map.brushes.len()],
        }
    }

    fn finish(mut self, is_complete: bool) -> Solids {
        if !self.world_clips.is_empty() {
            self.clips.insert(0, self.world_clips.len());
            for (piece, part) in self.world_clips {
                self.pieces.push(piece);
                self.parts.push(part);
            }
        }
        let mut warnings = self.warnings.into_lines();
        if !is_complete {
            warnings.push("collisions are incomplete, the map is too complex".to_owned());
        }
        Solids {
            pieces: self.pieces,
            entities: self.entities,
            clips: self.clips,
            holds: self.holds,
            matter: self.matter,
            magnetic: self.magnetic,
            vehicles: Vehicles::new(),
            parts: self.parts,
            entity_parts: self.entity_parts,
            sieves: HashSet::new(),
            fences: HashSet::new(),
            panes: HashSet::new(),
            sand: HashSet::new(),
            warnings,
        }
    }

    fn work(&mut self, amount: usize) -> Option<()> {
        self.work_left = self.work_left.checked_sub(amount)?;
        Some(())
    }

    fn add_everything(&mut self, models: &Models) -> Option<()> {
        let map = self.map;
        let is_loose =
            |entity: &Entity| matter::is_loose(entity.class()) || matter::gets_loose(map, entity);
        let is_added = self.add_model(0, None);
        self.world_clips = std::mem::take(&mut self.clip_pieces);
        is_added?;
        for (number, entity) in map.entities.iter().enumerate() {
            let Some(model) = entity.model else {
                continue;
            };
            let first = self.pieces.len();
            let is_solid = self.add_model(model, Some(entity.class()));
            // In any case: these pieces are not where the fixed ones are.
            let mut pieces = self.pieces.split_off(first);
            let mut parts = self.parts.split_off(first);
            if is_loose(entity) {
                let substance = map.substances.get(&model);
                let matter = models.tables.matter(entity, substance, &pieces);
                self.matter.insert(number, matter);
            }
            if !self.clip_pieces.is_empty() {
                self.clips.insert(number, self.clip_pieces.len());
                if pieces.is_empty() {
                    self.holds.insert(number, self.held_by_clips());
                }
                for (piece, part) in self.clip_pieces.drain(..) {
                    pieces.push(piece);
                    parts.push(part);
                }
            }
            self.entity_parts.insert(number, parts);
            self.entities.push(EntityShape {
                entity: number,
                pieces,
                place: placement::exact(entity),
                is_solid: is_solid?,
                stands: false,
            });
        }
        for prop in &self.map.static_props.props {
            let (turn, origin) = place(prop);
            let bodies = self.bodies(models.of(prop), prop.solid)?;
            let corner = |corner: &[f32; 3]| (origin + turn * Vec3::from(*corner)).as_dvec3();
            let pieces = bodies.iter().map(|body| body.iter().map(corner).collect());
            self.pieces.extend(pieces);
            let part = Part::Model(models.number(prop));
            self.parts.resize(self.pieces.len(), part);
        }
        for object in &models.objects {
            let model = models.models[object.model].as_ref();
            let model = model.expect("models of all objects are loaded");
            let bodies = self.bodies(model, object.solid)?;
            // shortcut: later a body only takes the pose in which a movement ends, see
            // `Pace::bodies`. Let it move with the figure if that is ever too late.
            let corner = |corner: &[f32; 3]| Vec3::from(*corner).as_dvec3();
            let pieces = bodies.iter().map(|body| body.iter().map(corner).collect());
            let pieces: Vec<Vec<DVec3>> = pieces.collect();
            let parts = vec![Part::Model(object.model); pieces.len()];
            self.entity_parts.insert(object.entity, parts);
            let entity = &map.entities[object.entity];
            if is_loose(entity) {
                let substance = model.substance.as_ref();
                let matter = models.tables.matter(entity, substance, &pieces);
                self.matter.insert(object.entity, matter);
                if substance.is_some_and(|own| models.tables.is_magnetic(own)) {
                    self.magnetic.insert(object.entity);
                }
            }
            self.entities.push(EntityShape {
                entity: object.entity,
                is_solid: !pieces.is_empty(),
                pieces,
                place: placement::exact(entity),
                stands: object.stands,
            });
        }
        Some(())
    }

    /// The bodies of a model in its own space, none if it stops nobody.
    fn bodies<'m>(&mut self, model: &'m Model, solid: u8) -> Option<Cow<'m, [Vec<[f32; 3]>]>> {
        self.work(1)?;
        let [min, max] = model.bounds.map(|corner| corner.to_array());
        let bodies = match (solid, &model.bodies) {
            (NOT_SOLID, _) => Vec::new().into(),
            // What stands for a missing model stops nobody.
            _ if model.is_substitute => Vec::new().into(),
            (SOLID_BODIES, Some(bodies)) => Cow::from(bodies),
            (SOLID_BODIES, None) => {
                let name = || model.name.clone();
                self.warnings
                    .add("solid models without a shape for collisions", name);
                Vec::new().into()
            }
            (SOLID_BOX, _) => {
                let corner = |n: usize| [0, 1, 2].map(|axis| [min, max][n >> axis & 1][axis]);
                vec![(0..8).map(corner).collect()].into()
            }
            (other, _) => {
                self.warnings
                    .add("models that are solid in an unknown way", || {
                        format!("{} of {}", other, model.name)
                    });
                Vec::new().into()
            }
        };
        self.work(bodies.iter().map(Vec::len).sum())?;
        Some(bodies)
    }

    /// See [`Solids::holds`].
    fn held_by_clips(&self) -> [bool; 2] {
        [PLAYERCLIP, MONSTERCLIP].map(|bit| {
            self.clip_pieces.iter().any(|(_, part)| {
                matches!(part, Part::Brush(number) if self.map.brushes[*number].contents & bit != 0)
            })
        })
    }

    /// Adds what stops the player, in the space of the model. If nothing does, or if the class of the
    /// owner lets everybody through, adds all brushes and returns `Some(false)`.
    fn add_model(&mut self, model: usize, class: Option<&[u8]>) -> Option<bool> {
        let map = self.map;
        let brushes = self.brushes(model)?;
        let sides = brushes.iter().map(|&brush| map.brushes[brush].sides.len());
        self.work(sides.sum())?;
        let has = |bits: u32| move |brush: &usize| map.brushes[*brush].contents & bits != 0;
        // A wall that is there for people only, and others that hold not everybody
        // (`docs/behaviour/way-prison.md`, 2.1). shortcut: those of the world itself hold nobody, take them
        // too when somebody walks where the authors did not want that.
        let is_wall_for_some = class.is_some() && !brushes.iter().any(has(STOPS_THINGS));
        let stops = has(if is_wall_for_some {
            PLAYERCLIP | MONSTERCLIP
        } else {
            STOPS_PLAYER
        });
        let is_passable = |brush: &usize| self.is_passable(&map.brushes[*brush]);
        let is_solid = class.is_none_or(|class| {
            let class = class.to_ascii_lowercase();
            !PASSABLE_CLASSES
                .iter()
                .any(|start| class.starts_with(start))
                && !brushes.iter().all(is_passable)
                && brushes.iter().any(stops)
        });
        for number in brushes {
            if is_solid && !stops(&number) {
                continue;
            }
            let is_clip = is_solid && map.brushes[number].contents & STOPS_THINGS == 0;
            match self.corners(&map.brushes[number])? {
                Ok(corners) if is_clip => self.clip_pieces.push((corners, Part::Brush(number))),
                Ok(corners) => {
                    self.pieces.push(corners);
                    self.parts.push(Part::Brush(number));
                }
                Err(reason) => self.warnings.add("brushes that stop nobody", || {
                    let owner = class.map_or("the world".to_owned(), printable);
                    format!("{number} of {owner}, {reason}")
                }),
            }
        }
        for face in &map.faces[map.models[model].faces.clone()] {
            self.work(1)?;
            let displacement = face
                .displacement
                .and_then(|n| map.displacements[n].as_ref());
            if let Some(displacement) = displacement
                && displacement.contents & STOPS_PLAYER != 0
            {
                self.add_ground(displacement)?;
                let part = Part::Ground(face.texture_info);
                self.parts.resize(self.pieces.len(), part);
            }
        }
        Some(is_solid)
    }

    /// Brushes of a model: those in the leaves of its tree (6.3), each once.
    fn brushes(&mut self, model: usize) -> Option<Vec<usize>> {
        let map = self.map;
        let mut found = Vec::new();
        let mut children = vec![map.models[model].root];
        while let Some(child) = children.pop() {
            self.work(1)?;
            match child {
                Child::Node(node) => children.extend(map.nodes[node].children),
                Child::Leaf(leaf) => {
                    let brushes = &map.leaf_brushes[map.leaves[leaf].brushes.clone()];
                    self.work(brushes.len())?;
                    for &brush in brushes {
                        let brush = usize::from(brush);
                        if !std::mem::replace(&mut self.seen[brush], true) {
                            found.push(brush);
                        }
                    }
                }
            }
        }
        found.iter().for_each(|&brush| self.seen[brush] = false);
        // The order must not depend on the shape of the tree.
        found.sort_unstable();
        Some(found)
    }

    fn is_passable(&self, brush: &Brush) -> bool {
        let materials = self.map.brush_sides[brush.sides.clone()]
            .iter()
            .filter_map(|side| {
                let info = &self.map.texture_infos[side.texture_info?];
                self.map.material(&self.map.texture_data[info.data])
            });
        let mut materials = materials.peekable();
        materials.peek().is_some()
            && materials.all(|material| PASSABLE_MATERIALS.contains(&material.lowercase()))
    }

    /// Reports ground that lies inside something solid, where the player cannot get down to it.
    ///
    /// Whether such brushes are solid in the game is unknown (6.3). Here all of them are.
    fn report_sunken_ground(&mut self) -> Option<()> {
        /// In units. Less than this makes no difference to the player.
        const DEEP: f64 = 8.0;
        let map = self.map;
        for (number, displacement) in map.displacements.iter().enumerate() {
            let Some(displacement) = displacement else {
                continue;
            };
            if displacement.contents & STOPS_PLAYER == 0 {
                continue;
            }
            // Ground dips into other brushes too, where a building stands in it for example.
            let base = map.faces[displacement.face].plane;
            for point in Ground::new(map, displacement).points {
                self.work(map.tree_depth)?;
                let leaf = &map.leaves[leaf_at(map, point.position)];
                let point = point.position.as_dvec3();
                let mut is_sunken = false;
                for &brush in &map.leaf_brushes[leaf.brushes.clone()] {
                    let brush = &map.brushes[usize::from(brush)];
                    let sides = &map.brush_sides[brush.sides.clone()];
                    self.work(sides.len())?;
                    let is_deep = |side| self.plane(side).offset(point) < -DEEP;
                    is_sunken |= brush.contents & STOPS_PLAYER != 0
                        && sides.iter().any(|side| side.plane == base)
                        && sides.iter().all(is_deep);
                }
                if is_sunken {
                    self.warnings
                        .add("displacements partly inside a solid brush", || {
                            format!("{number} at {point}")
                        });
                    break;
                }
            }
        }
        Some(())
    }

    fn plane(&self, side: &BrushSide) -> Plane {
        let plane = &self.map.planes[side.plane];
        let normal = Vec3::from(plane.normal).as_dvec3();
        let length = normal.length();
        Plane {
            normal: normal / length,
            distance: f64::from(plane.distance) / length,
        }
    }

    /// Corners of the body behind all sides of a brush, or the reason why there is no such body.
    fn corners(&mut self, brush: &Brush) -> Option<Result<Vec<DVec3>, &'static str>> {
        let sides = &self.map.brush_sides[brush.sides.clone()];
        if sides.len().saturating_mul(sides.len()) > self.work_left {
            return Some(Err("it has too many sides"));
        }
        let planes: Vec<_> = sides.iter().map(|side| self.plane(side)).collect();
        let mut corners = Vec::new();
        for (number, plane) in planes.iter().enumerate() {
            // The whole plane, then only what is behind the others.
            let (u, v) = plane.normal.any_orthonormal_pair();
            let middle = plane.normal * plane.distance;
            let [u, v] = [u, v].map(|axis| axis * FARTHEST * 8.0);
            let mut polygon = vec![
                middle - u - v,
                middle + u - v,
                middle + u + v,
                middle - u + v,
            ];
            for (other, plane) in planes.iter().enumerate() {
                self.work(polygon.len() + 1)?;
                if other != number {
                    polygon = behind(&polygon, plane);
                }
            }
            corners.extend(polygon);
        }

        let key = |corner: &DVec3| (*corner / TOLERANCE).round().to_array().map(|v| v as i64);
        corners.sort_by_key(key);
        corners.dedup_by_key(|corner| key(corner));
        self.work(corners.len() * planes.len())?;
        let is_flat = |plane: &Plane| {
            let is_near = |corner: &DVec3| plane.offset(*corner) > -TOLERANCE;
            corners.iter().all(is_near)
        };
        Some(if corners.is_empty() || planes.iter().any(is_flat) {
            Err("it has no volume")
        } else if corners
            .iter()
            .any(|corner| corner.abs().max_element() > FARTHEST)
        {
            Err("its sides do not close it")
        } else {
            Ok(corners)
        })
    }

    fn add_ground(&mut self, displacement: &Displacement) -> Option<()> {
        let ground = Ground::new(self.map, displacement);
        self.work(ground.triangles.len() * 8)?;
        for triangle in ground.triangles {
            let corners = triangle.map(|n| ground.points[n as usize].position.as_dvec3());
            let [a, b, c] = corners;
            let is_far = |corner: &DVec3| corner.abs().max_element() > FARTHEST;
            // Written so that it also catches what is not a number.
            let has_area = (b - a).cross(c - a).length() > TOLERANCE;
            if has_area && !corners.iter().any(is_far) {
                self.pieces.push(corners.to_vec());
            } else {
                self.warnings
                    .add("triangles of displacements that stop nobody", || {
                        format!("at {a}")
                    });
            }
        }
        Some(())
    }
}

/// The part of a convex polygon that is not in front of the plane.
fn behind(polygon: &[DVec3], plane: &Plane) -> Vec<DVec3> {
    let mut part = Vec::with_capacity(polygon.len() + 1);
    let next = polygon.iter().cycle().skip(1);
    for (&from, &to) in polygon.iter().zip(next) {
        let (a, b) = (plane.offset(from), plane.offset(to));
        if a <= TOLERANCE {
            part.push(from);
        }
        // Only edges that really cross it, so nothing is divided by zero.
        if a.min(b) < -TOLERANCE && a.max(b) > TOLERANCE {
            part.push(from.lerp(to, a / (a - b)));
        }
    }
    part
}
