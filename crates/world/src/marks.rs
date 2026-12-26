//! Marks that blows and bullets leave on walls. `docs/behaviour/weapons.md`, section 5.

use std::collections::{HashMap, VecDeque};

use glam::{DAffine3, Vec2, Vec3};
use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_formats::keyvalues::{self, Pair, Value, find_block, find_text};
use headwater_formats::sound::Surfaces;

use crate::arms::Arsenal;
use crate::decals::{Side, sides};
use crate::decisions::MOST_MARKS;
use crate::effects::{Strip, Strips};
use crate::geometry::{Geometry, Vertex};
use crate::keep;
use crate::materials::{Kind, Materials};
use crate::matter;
use crate::overlays::{Sticker, split};
use crate::panes::{self, Pane, Teeth};

const TABLE: &str = "scripts/decals_subrect.txt";
/// Groups of marks that do not come from bullets: explosions, the blades of manhacks and cans of paint.
const OTHER_GROUPS: [&str; 5] = [
    "scorch",
    "manhackcut",
    "paintsplatblue",
    "paintsplatgreen",
    "paintsplatpink",
];
const LARGEST_SCRIPT: u64 = 4 << 20;
/// Marks of all kinds together. The game has 89.
const MOST_PIECES: usize = 4096;
/// A mark lies on surfaces whose normal differs less from that of the wall that was hit, as a cosine.
const ALIKE: f32 = 0.7;

/// A part of a sheet with many marks.
#[derive(Clone, Debug, PartialEq)]
struct Piece {
    /// Name of the material of the sheet.
    sheet: String,
    /// In pixels of the sheet.
    corner: Vec2,
    size: Vec2,
    /// Units of the map for each pixel.
    scale: f32,
}

/// Which marks a kind of surface can get.
#[derive(Default)]
pub struct Table {
    surfaces: Surfaces,
    /// Name of the group by the letter of a kind of surface.
    letters: HashMap<String, String>,
    /// By name in lower case.
    groups: HashMap<String, Vec<Piece>>,
}

fn texts(pairs: &[Pair]) -> impl Iterator<Item = (&str, &str)> {
    pairs.iter().filter_map(|pair| match &pair.value {
        Value::Text(text) => Some((&*pair.key, &**text)),
        Value::Block(_) => None,
    })
}

impl Piece {
    fn read(game: &Game, name: &str) -> Result<Self, String> {
        let file = game.load(&format!("materials/{name}.vmt"), LARGEST_SCRIPT)?;
        let document = keyvalues::parse(&file)?;
        let block = find_block(&document.pairs, "Subrect").ok_or("it is not a part of a sheet")?;
        let pair = |key: &str| {
            let text = find_text(block, key)?.trim_matches(['[', ']', '"', ' ']);
            let mut numbers = text
                .split_whitespace()
                .map(|number| number.parse::<f32>().ok());
            let pair = Vec2::new(numbers.next()??, numbers.next()??);
            (pair.is_finite() && pair.min_element() >= 0.0).then_some(pair)
        };
        let scale = find_text(block, "$decalscale").and_then(|text| text.trim().parse().ok());
        let size = pair("$Size").filter(|size| size.min_element() > 0.0);
        Ok(Self {
            sheet: find_text(block, "$Material")
                .ok_or("it names no sheet")?
                .to_owned(),
            corner: pair("$Pos").ok_or("it has no place on its sheet")?,
            size: size.ok_or("it has no size")?,
            scale: scale
                .filter(|scale: &f32| *scale > 0.0 && *scale < 100.0)
                .unwrap_or(1.0),
        })
    }
}

impl Table {
    pub(crate) fn load(game: &Game, warnings: &mut Vec<String>) -> Self {
        let mut table = Self::default();
        if let Err(reason) = table.fill(game, warnings) {
            warnings.push(format!("{TABLE}: {reason}; nothing leaves marks"));
        }
        table
    }

    fn fill(&mut self, game: &Game, warnings: &mut Vec<String>) -> Result<(), String> {
        self.surfaces = matter::surfaces(game, warnings);
        let document = keyvalues::parse(&game.load(TABLE, LARGEST_SCRIPT)?)?;
        let letters = find_block(&document.pairs, "TranslationData").unwrap_or_default();
        self.letters = texts(letters)
            .map(|(letter, group)| (letter.to_ascii_uppercase(), group.to_ascii_lowercase()))
            .collect();
        let mut count = 0;
        for pair in &document.pairs {
            let name = pair.key.to_ascii_lowercase();
            // Others are for blood and for what the engine does not have yet.
            let is_own = OTHER_GROUPS.contains(&&*name);
            if !is_own && !self.letters.values().any(|group| *group == name) {
                continue;
            }
            let mut pieces = Vec::new();
            for (name, _) in texts(pair.inside()) {
                count += 1;
                if count > MOST_PIECES {
                    return Err("it has too many marks".to_owned());
                }
                match Piece::read(game, name) {
                    Ok(piece) => pieces.push(piece),
                    Err(reason) => warnings.push(format!("the mark {name}: {reason}")),
                }
            }
            self.groups.insert(name, pieces);
        }
        Ok(())
    }

    /// Of the kind to which a surface belongs, in upper case; empty for one that nobody knows.
    pub fn letter(&self, surface: &str) -> String {
        let letter = self.surfaces.letter(surface).unwrap_or_default();
        letter.to_ascii_uppercase()
    }

    fn pieces(&self, surface: &str, group: Option<&str>) -> &[Piece] {
        let of_surface = self.letters.get(&self.letter(surface));
        // Where bullets leave nothing, for example in water, nothing else does.
        let group = of_surface.map(|own| group.unwrap_or(own));
        let pieces = group.and_then(|group| self.groups.get(group));
        pieces.map_or(&[], Vec::as_slice)
    }

    /// Names of the materials of all sheets, each once.
    pub(crate) fn sheets(&self) -> Vec<&str> {
        let pieces = self.groups.values().flatten();
        let mut sheets: Vec<_> = pieces.map(|piece| &*piece.sheet).collect();
        sheets.sort_unstable();
        sheets.dedup();
        sheets
    }
}

/// The thing that a mark lies on: its number, that of its entity, and where it is now.
pub type Bearer = (u32, usize, DAffine3);

/// Where a mark was left, and which one. What a save keeps of it: the rest follows from the map.
#[derive(Clone)]
pub struct Spot {
    /// The thing on which it lies, with that of its entity. The next two are where the map has that thing
    /// at first.
    bearer: Option<(u32, usize)>,
    point: Vec3,
    normal: Vec3,
    /// The name of its kind, and of the group of marks in place of that of the surface.
    surface: String,
    group: Option<String>,
    /// From 0 to 1.
    chances: [f64; 2],
}
keep!(struct Spot { bearer, point, normal, surface, group, chances });

struct Mark {
    spot: Spot,
    material: usize,
    /// Where the map has the thing at first on which it lies.
    vertices: Vec<Vertex>,
    center: Vec3,
    is_on_glass: bool,
}

/// The marks of a map.
pub struct Marks {
    /// Only what is needed to cut marks out of its surfaces.
    geometry: Geometry,
    sides: Vec<Side>,
    /// Number and size of the picture of each sheet.
    sheets: HashMap<String, (usize, Kind, Vec2)>,
    list: VecDeque<Mark>,
    /// By entity: the surfaces of the panes that can get holes.
    panes: HashMap<usize, Vec<usize>>,
}

impl Marks {
    /// Takes over the walls of a map that the graphics card has already.
    pub fn new(geometry: Geometry, map: &Map, materials: &Materials, arsenal: &Arsenal) -> Self {
        let geometry = Geometry {
            vertices: geometry.vertices,
            indices: geometry.indices,
            surfaces: geometry.surfaces,
            ..Geometry::default()
        };
        let sheets = arsenal.marks.sheets().into_iter().filter_map(|name| {
            let number = materials.named(name.as_bytes())?;
            let material = &materials.materials[number];
            let level = materials.textures[material.base?].level(0);
            let size = Vec2::new(level.width as f32, level.height as f32);
            Some((name.to_owned(), (number, material.kind, size)))
        });
        let mut marks = Self {
            sheets: sheets.collect(),
            sides: Vec::new(),
            geometry,
            list: VecDeque::new(),
            panes: HashMap::new(),
        };
        for (number, surface) in marks.geometry.surfaces.iter().enumerate() {
            let is_pane = |entity: &usize| {
                let class = map.entities[*entity].class();
                class.eq_ignore_ascii_case(panes::CLASS.as_bytes())
            };
            if let Some(entity) = surface.entity.filter(is_pane) {
                marks.panes.entry(entity).or_default().push(number);
            }
        }
        if !marks.sheets.is_empty() {
            marks.sides = sides(&marks.geometry, map);
            // On those that the map has itself no other one is laid.
            let layers = &marks.geometry.surfaces;
            marks.sides.retain(|side| layers[side.place.1].layer == 0);
        }
        marks
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Leaves a mark at a point of a wall. `surface` is the name of its kind, and `chances` are two
    /// numbers from 0 to 1.
    pub fn add(
        &mut self,
        arsenal: &Arsenal,
        wall: (Vec3, Vec3),
        bearer: Option<Bearer>,
        surface: &str,
        chances: [f64; 2],
    ) {
        self.add_from(arsenal, wall, bearer, (surface, None), chances);
    }

    /// The same with a mark of this group in place of that of the surface.
    pub fn add_from(
        &mut self,
        arsenal: &Arsenal,
        (point, normal): (Vec3, Vec3),
        bearer: Option<Bearer>,
        (surface, group): (&str, Option<&str>),
        chances: [f64; 2],
    ) {
        // To where the map has the thing.
        let back = bearer.map_or(DAffine3::IDENTITY, |(.., place)| place.inverse());
        let normal = back.transform_vector3(normal.as_dvec3()).as_vec3();
        let spot = Spot {
            bearer: bearer.map(|(id, entity, _)| (id, entity)),
            point: back.transform_point3(point.as_dvec3()).as_vec3(),
            normal: normal.normalize_or_zero(),
            surface: surface.to_owned(),
            group: group.map(str::to_owned),
            chances,
        };
        self.leave(arsenal, spot);
    }

    /// What a save keeps, the oldest first.
    pub fn kept(&self) -> Vec<Spot> {
        self.list.iter().map(|mark| mark.spot.clone()).collect()
    }

    /// Leaves the marks of a save again.
    pub fn resume(&mut self, arsenal: &Arsenal, kept: Vec<Spot>) {
        for spot in kept.into_iter().take(MOST_MARKS) {
            self.leave(arsenal, spot);
        }
    }

    fn leave(&mut self, arsenal: &Arsenal, spot: Spot) {
        let (point, normal, chances) = (spot.point, spot.normal, spot.chances);
        let pieces = arsenal.marks.pieces(&spot.surface, spot.group.as_deref());
        let Some(piece) = pieces.get((chances[0] * pieces.len() as f64) as usize) else {
            return;
        };
        let Some(&(material, kind, sheet)) = self.sheets.get(&piece.sheet) else {
            return;
        };
        let entity = spot.bearer.map(|(_, entity)| entity);
        let half = piece.size * piece.scale / 2.0;
        let reach = Vec3::splat(half.length());
        let (from, to) = (piece.corner / sheet, (piece.corner + piece.size) / sheet);
        let mut mark = Mark {
            spot,
            material,
            vertices: Vec::new(),
            center: point,
            is_on_glass: false,
        };
        for side in &self.sides {
            let own = &self.geometry.surfaces[side.place.1];
            let [min, max] = side.bounds;
            let is_near = (min - reach).cmple(point).all() && (max + reach).cmpge(point).all();
            if own.entity != entity || !is_near {
                continue;
            }
            let Some((own_normal, middle)) = side.below(&self.geometry, point) else {
                continue;
            };
            if own_normal.dot(normal) < ALIKE {
                continue;
            }
            let right = own_normal.any_orthonormal_vector();
            let up = own_normal.cross(right);
            let (sin, cos) = (chances[1] * std::f64::consts::TAU).sin_cos();
            let (sin, cos) = (sin as f32, cos as f32);
            let axes = [right * cos + up * sin, up * cos - right * sin];
            let corners = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]];
            let uvs = [
                [from.x, to.y],
                [from.x, from.y],
                [to.x, from.y],
                [to.x, to.y],
            ];
            let sticker = Sticker {
                halves: split(
                    middle,
                    axes,
                    corners.map(|corner| Vec2::from(corner) * half),
                    uvs.map(Vec2::from),
                ),
                normal: own_normal,
                material,
                kind,
                places: Vec::new(),
                owner: None,
            };
            for polygon in sticker.pieces(&self.geometry, own.indices.clone(), None) {
                for next in 2..polygon.len() {
                    let corners = [0, next - 1, next].map(|corner| polygon[corner]);
                    mark.vertices.extend(corners);
                }
            }
            mark.is_on_glass |= matches!(own.kind, Kind::Transparent { .. });
        }
        if mark.vertices.is_empty() {
            return;
        }
        if self.list.len() == MOST_MARKS {
            self.list.pop_front();
        }
        self.list.push_back(mark);
    }

    /// Adds what is left of panes with holes.
    pub fn show_panes<'p>(
        &self,
        strips: &mut Strips,
        teeth: &Teeth,
        panes: impl Iterator<Item = (usize, &'p Pane, DAffine3)>,
    ) {
        for (entity, pane, place) in panes {
            for number in self.panes.get(&entity).into_iter().flatten() {
                let surface = &self.geometry.surfaces[*number];
                let first = &self.geometry.indices[surface.indices.clone()];
                if let Some(first) = first.first_chunk::<3>() {
                    let face = first.map(|corner| self.geometry.vertices[corner as usize]);
                    pane.draw(strips, teeth, (face, surface.material), place);
                }
            }
        }
    }

    /// Adds the marks to what is drawn in the air. `place` tells where a thing is now, `None` if it
    /// is gone.
    pub fn show(&mut self, strips: &mut Strips, place: impl Fn(u32) -> Option<DAffine3>) {
        self.list
            .retain(|mark| mark.spot.bearer.is_none_or(|(id, _)| place(id).is_some()));
        // Those of one sheet go together, except on glass, which has its own place in the order.
        let mut order: Vec<_> = self.list.iter().collect();
        order.sort_by_key(|mark| (mark.is_on_glass, mark.material));
        let is_alike = |a: &&Mark, b: &&Mark| !b.is_on_glass && a.material == b.material;
        for alike in order.chunk_by(is_alike) {
            for mark in alike {
                let way = mark.spot.bearer.and_then(|(id, _)| place(id));
                let way = way.unwrap_or(DAffine3::IDENTITY);
                let way = way.as_affine3a();
                strips
                    .vertices
                    .extend(mark.vertices.iter().map(|vertex| Vertex {
                        position: way.transform_point3(vertex.position.into()).into(),
                        normal: way.transform_vector3(vertex.normal.into()).into(),
                        ..*vertex
                    }));
            }
            let first = alike[0];
            strips.close(Strip {
                is_added: false,
                sticker: Some(first.is_on_glass),
                ..Strip::new(first.material, first.center)
            });
        }
    }
}
