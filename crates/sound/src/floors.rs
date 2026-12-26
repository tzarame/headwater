//! What the player stands on. `docs/behaviour/sound.md`, section 2.1.

use std::collections::HashMap;
use std::rc::Rc;

use glam::{DVec3, Vec3};
use headwater_formats::bsp::Map;
use headwater_game::{Game, Strike};
use headwater_movement::{Body, Hit, Player};
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::pieces::brush_sounds;
use headwater_world::solid::{Part, Solids};

use crate::decisions::{KNEE, LOOK_THROUGH, WAIST};
use crate::doors;

/// Materials that nobody sees.
const TOOLS: &[u8] = b"materials/tools/";
const WATER: u32 = 0x10 | 0x20;

const DEFAULT: &str = "default";
/// The end of a ray, as thin as the collision world allows.
pub const POINT: Body = Body {
    width: 0.1,
    height: 0.1,
};
/// It starts this much above the feet, in units.
const ABOVE: f64 = 1.0;

/// A wall is at most this far from where the simulation touches it, in units.
const WALL_WITHIN: f64 = 2.0;

/// What a surface sounds like.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// Not seen: what is below counts.
    Hidden,
    /// Its name in the scripts.
    Named(String),
}

/// How deep the feet are in water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Dry,
    Feet,
    Knees,
    Waist,
}

/// The kinds of all surfaces of a map.
pub struct Floors {
    map: Rc<Map>,
    /// By number of the texture data.
    materials: Vec<Kind>,
    /// By number of the model.
    models: Vec<Kind>,
    /// Doors name their own.
    doors: HashMap<usize, Kind>,
    parts: Vec<Part>,
    entity_parts: HashMap<usize, Vec<Part>>,
    pub has_water: bool,
}

impl Floors {
    /// Takes what it needs out of `solids`.
    pub fn new(map: &Rc<Map>, models: &Models, materials: &Materials, solids: &mut Solids) -> Self {
        let named = |name: Option<&str>| Kind::Named(name.unwrap_or(DEFAULT).to_owned());
        let mut kinds = vec![Kind::Hidden; map.texture_data.len()];
        for info in &map.texture_infos {
            let is_tool = map
                .material(&map.texture_data[info.data])
                .is_some_and(|path| path.lowercase().starts_with(TOOLS));
            if !is_tool {
                let material = &materials.materials[materials.number(info)];
                let source = material.source.as_ref();
                kinds[info.data] = named(source.and_then(|vmt| vmt.text("$surfaceprop")));
            }
        }
        let of_model = models.models.iter().map(|model| {
            let surface = model.as_ref().map(|model| &model.surface[..]);
            let surface = surface.filter(|surface| !surface.is_empty());
            named(surface.map(String::from_utf8_lossy).as_deref())
        });
        let of_door = models.objects.iter().filter_map(|object| {
            let notes = &models.models[object.model].as_ref()?.notes;
            let surface = doors::surface(&map.entities[object.entity], notes)?;
            Some((object.entity, Kind::Named(surface)))
        });
        Self {
            materials: kinds,
            models: of_model.collect(),
            doors: of_door.collect(),
            parts: std::mem::take(&mut solids.parts),
            entity_parts: std::mem::take(&mut solids.entity_parts),
            has_water: map.leaves.iter().any(|leaf| leaf.contents & WATER != 0),
            map: map.clone(),
        }
    }

    /// Names of all surfaces of the map.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let all = self.materials.iter().chain(&self.models);
        let named = all
            .chain(self.doors.values())
            .filter_map(|kind| match kind {
                Kind::Named(name) => Some(name.as_str()),
                Kind::Hidden => None,
            });
        named.chain([DEFAULT])
    }

    /// The name of the surface below the player.
    pub fn below(&self, game: &Game, player: &Player) -> &str {
        let from = player.feet() + DVec3::Z * ABOVE;
        let way = DVec3::NEG_Z * (ABOVE + LOOK_THROUGH);
        // The middle of the feet can hang over an edge.
        for body in [POINT, player.body()] {
            for hit in game.world.all_on_way(body, from, way) {
                if let Some(Kind::Named(name)) = self.kind(game, &hit) {
                    return name;
                }
            }
        }
        DEFAULT
    }

    fn kind(&self, game: &Game, hit: &Hit) -> Option<&Kind> {
        let Some(mover) = hit.mover else {
            return self.side(None, hit.piece, hit.normal);
        };
        let normal = game
            .world
            .place(mover)
            .inverse()
            .transform_vector3(hit.normal);
        self.side(Some(game.entity_of(mover)?), hit.piece, normal)
    }

    /// The color of the surface where something was hit, as the screen shows it and as bright as it can be:
    /// white for a model.
    pub fn color(&self, strike: &Strike) -> Vec3 {
        let color = self.shade(strike);
        let brightest = color.max_element();
        if brightest > 0.0 {
            color / brightest
        } else {
            Vec3::ONE
        }
    }

    /// The same as dark as it is under white light.
    pub fn shade(&self, strike: &Strike) -> Vec3 {
        let entity = strike.thing.map(|(_, entity)| entity);
        let normal = strike.at.inverse().transform_vector3(strike.normal);
        let data = self
            .part(entity, strike.piece)
            .and_then(|part| self.texture(part, normal));
        let color = data.map_or(Vec3::ONE, |data| {
            Vec3::from(self.map.texture_data[data].reflectivity)
        });
        let color = color.max(Vec3::ZERO).powf(1.0 / 2.2);
        if color.is_finite() { color } else { Vec3::ONE }
    }

    /// The name of the surface where something was hit.
    pub fn struck(&self, strike: &Strike) -> &str {
        let entity = strike.thing.map(|(_, entity)| entity);
        // In the space of the brushes of the map.
        let normal = strike.at.inverse().transform_vector3(strike.normal);
        match self.side(entity, strike.piece, normal) {
            Some(Kind::Named(name)) => name,
            _ => DEFAULT,
        }
    }

    /// What a thing is made of, by the first of its pieces.
    pub fn of_thing(&self, entity: usize) -> &str {
        match self.side(Some(entity), 0, DVec3::Z) {
            Some(Kind::Named(name)) => name,
            _ => DEFAULT,
        }
    }

    /// What everything that could move is made of.
    pub fn of_things(&self) -> impl Iterator<Item = &str> {
        self.entity_parts
            .keys()
            .map(|entity| self.of_thing(*entity))
    }

    /// The name of the surface of the map at a point that something touches, coming from the other side.
    pub fn wall(&self, game: &Game, at: DVec3, towards: DVec3) -> &str {
        let way = towards * 2.0 * WALL_WITHIN;
        let all = game
            .world
            .all_on_way(POINT, at - towards * WALL_WITHIN, way);
        let kinds = all.iter().filter(|hit| hit.mover.is_none());
        let mut kinds = kinds.filter_map(|hit| self.kind(game, hit));
        kinds
            .find_map(|kind| match kind {
                Kind::Named(name) => Some(name.as_str()),
                Kind::Hidden => None,
            })
            .unwrap_or(DEFAULT)
    }

    /// Its own sounds for a blow and for its end, if it is a brush that the map tells the material of.
    pub fn brush_sounds(&self, entity: usize) -> Option<[&'static str; 2]> {
        brush_sounds(&self.map.entities[entity])
    }

    /// The side of a piece that looks along `normal`, in the space of its entity.
    fn part(&self, entity: Option<usize>, piece: usize) -> Option<Part> {
        let parts = match entity {
            None => &self.parts,
            Some(entity) => self.entity_parts.get(&entity)?,
        };
        parts.get(piece).copied()
    }

    /// Number of the texture data on this side of a part, `None` for a model.
    fn texture(&self, part: Part, normal: DVec3) -> Option<usize> {
        let info = match part {
            Part::Model(_) => return None,
            Part::Ground(info) => info?,
            Part::Brush(brush) => {
                let sides = &self.map.brush_sides[self.map.brushes[brush].sides.clone()];
                let along = |plane: usize| {
                    Vec3::from(self.map.planes[plane].normal)
                        .as_dvec3()
                        .dot(normal)
                };
                let side = sides
                    .iter()
                    .filter(|side| !side.is_bevel)
                    .max_by(|a, b| along(a.plane).total_cmp(&along(b.plane)))?;
                side.texture_info?
            }
        };
        Some(self.map.texture_infos.get(info)?.data)
    }

    fn side(&self, entity: Option<usize>, piece: usize, normal: DVec3) -> Option<&Kind> {
        if let Some(kind) = entity.and_then(|entity| self.doors.get(&entity)) {
            return Some(kind);
        }
        match self.part(entity, piece)? {
            Part::Model(model) => self.models.get(model),
            part => self.materials.get(self.texture(part, normal)?),
        }
    }

    pub fn depth(&self, game: &Game, feet: DVec3) -> Depth {
        let is_wet = |height: f64| game.is_wet(feet + DVec3::Z * height);
        if !self.has_water || !is_wet(ABOVE) {
            Depth::Dry
        } else if !is_wet(KNEE) {
            Depth::Feet
        } else if !is_wet(WAIST) {
            Depth::Knees
        } else {
            Depth::Waist
        }
    }
}
