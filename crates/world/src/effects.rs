//! Lights in the air, beams, ropes and the sun: flat pictures that are turned to the eyes anew for
//! each frame. Rules: `docs/formats/materials.md`, 10.11.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use glam::{Mat3, Vec2, Vec3};
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::vmt;

use crate::air::{amount, color_of};
use crate::arms::SNIPER_BEAM;
use crate::figures::Told;
use crate::geometry::{NO_LIGHT, SKY_DISTANCE, Vertex};
use crate::materials::Materials;
use crate::placement::{self, View};
use crate::ropes;
use crate::sky::Room;

// Choices of the engine, not facts about the game. All of them wait for a comparison with it.

/// The picture of glows for which the map names none.
const GLOW: &[u8] = b"sprites/light_glow03";
/// How many times wider the glow of a spotlight is than its beam. Two lamps behind the menu say 1.5
/// to 2.
const GLOW_OF_SPOTLIGHT: f32 = 2.0;
/// The beam of a spotlight at the lamp: its share of the full width, and how strong it is.
const START_OF_BEAM: f32 = 0.2;
const STRENGTH_OF_BEAM: f32 = 0.3;
/// How near to a lamp of a spotlight a ray has to come, as `GlowProxySize` tells it for others.
const PROXY: f32 = 8.0;
/// A glow gets in this many seconds from nothing to its full strength when it comes out of a wall.
const FADE: f64 = 0.1;
/// Half of the size of the sun for each unit of `size`, where 1 is the distance of the sun.
const SUN: f32 = 1.0 / 128.0;
/// Straight pieces of a rope that hangs.
const PIECES: usize = 12;
/// Pixels of the picture of a rope in one unit of the map. Known for chains.
const ROPE_PIXELS: f32 = 4.0;

/// Key of texts that no map has: a sprite with this radius lies flat where it is, and its picture is one plain color.
pub(crate) const CIRCLE: &str = "headwater_circle";
/// A circle has twice as many corners, and floats so far above its place that it does not flicker.
const ROUND: usize = 12;
const LIFT: f32 = 0.1;

/// This much `Slack` makes a rope as long as the way between its ends.
const TIGHT: f32 = 100.0;

/// `spawnflags`.
const SPRITE_STARTS_ON: u32 = 1;
const GLOW_IS_ONE_SIDED: u32 = 1;
const SPOTLIGHT_STARTS_ON: u32 = 1;
const BEAM_STARTS_ON: u32 = 1;
const BEAM_FADES_AT_START: u32 = 128;
const BEAM_FADES_AT_END: u32 = 256;
const BEAM_ENDS_IN_POINT: u32 = 512;

/// Classes of the things that this file draws, and of those where beams can end.
const CLASSES: [&[u8]; 8] = [
    b"env_sprite",
    b"env_glow",
    b"env_lightglow",
    b"point_spotlight",
    b"env_beam",
    b"move_rope",
    b"keyframe_rope",
    b"info_target",
];

/// Whether the place of such a thing matters although it has neither brushes nor a model.
pub fn is_effect(class: &[u8]) -> bool {
    CLASSES
        .iter()
        .any(|known| class.eq_ignore_ascii_case(known))
}

/// Whether a thing is seen when the map starts.
pub fn starts_on(entity: &Entity) -> bool {
    let [flags] = entity.numbers::<1>("spawnflags").unwrap_or_default();
    let has = |flag: u32| flags as u32 & flag != 0;
    let is_named = entity
        .get("targetname")
        .is_some_and(|name| !name.is_empty());
    match &entity.class().to_ascii_lowercase()[..] {
        // Nobody could switch one without a name on.
        b"env_sprite" | b"env_glow" => has(SPRITE_STARTS_ON) || !is_named,
        b"point_spotlight" => has(SPOTLIGHT_STARTS_ON),
        b"env_beam" => has(BEAM_STARTS_ON),
        b"keyframe_rope" => entity.get(ropes::WAITS).is_none(),
        // One with a name waits for its signal.
        b"infodecal" => !is_named,
        _ => true,
    }
}

/// The material that a thing needs, by the name that the map uses.
pub(crate) fn materials(entity: &Entity) -> Option<Vec<u8>> {
    let key = match &entity.class().to_ascii_lowercase()[..] {
        b"env_sprite" | b"env_glow" => "model",
        b"env_beam" => "texture",
        b"move_rope" | b"keyframe_rope" => "RopeMaterial",
        b"env_sun" => "material",
        b"npc_sniper" => return Some(SNIPER_BEAM.as_bytes().to_owned()),
        b"env_lightglow" | b"point_spotlight" => return Some(GLOW.to_owned()),
        _ => return None,
    };
    let name = entity.get(key).filter(|name| !name.is_empty());
    name.map(<[u8]>::to_owned)
}

/// Where strips stand, and so from where they are seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// Around the eyes, wherever these are.
    Sky,
    /// In the small room of the 3D sky.
    Room,
    Map,
    /// Where the hands of the player are, which have a camera of their own.
    Hands,
}

/// Triangles for one frame, all with one material.
#[derive(Clone, Debug)]
pub struct Strip {
    /// Number in [`Materials::materials`].
    pub material: usize,
    /// Place in [`Strips::vertices`], three for each triangle.
    pub vertices: Range<usize>,
    /// Multiplies the texture as the screen shows it.
    pub color: [f32; 3],
    pub opacity: f32,
    pub center: Vec3,
    pub space: Space,
    /// The alpha of its texture counts, whatever its material says of that.
    pub has_alpha: bool,
    /// Added to what is behind. Otherwise it covers that and hides what comes later.
    pub is_added: bool,
    /// Nothing hides it, it was looked up whether something does.
    pub is_in_front: bool,
    /// It lies on a wall and is mixed as its material says. `true`: on something that can be seen
    /// through.
    pub sticker: Option<bool>,
}

impl Strip {
    /// Light in the air of the map with all vertices since the last strip, see [`Strips::close`].
    pub(crate) fn new(material: usize, center: Vec3) -> Self {
        Self {
            material,
            vertices: 0..0,
            color: [1.0; 3],
            opacity: 1.0,
            center,
            space: Space::Map,
            has_alpha: false,
            is_added: true,
            is_in_front: false,
            sticker: None,
        }
    }
}

/// `Vertex::blend` tells how much of the opacity is gone there, and `Vertex::normal` is a color that
/// multiplies that of the strip, unless it is a sticker.
#[derive(Clone, Debug, Default)]
pub struct Strips {
    pub vertices: Vec<Vertex>,
    pub list: Vec<Strip>,
    /// So many at the start of the list are turned to the camera whose picture the screens show, and only
    /// seen there. It sees none of the others but stickers.
    pub filmed: usize,
}

/// What the logic of the map says about a thing that is there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct State {
    pub id: u32,
    pub turn: Mat3,
    pub origin: Vec3,
    pub told: Told,
}

#[derive(Clone, Debug)]
enum Shape {
    Sprite {
        size: Vec2,
        scale: f32,
        /// How near a ray has to come if it is the glow of a lamp.
        proxy: Option<f32>,
    },
    Circle {
        radius: f32,
    },
    Glow {
        size: Vec2,
        /// Not seen nearer than the first, seen fully from the second on, gone at the third.
        distances: [f32; 3],
        is_one_sided: bool,
        proxy: f32,
    },
    Spotlight {
        length: f32,
        width: f32,
    },
    Beam {
        /// Entities where it can start and end.
        ends: [Vec<usize>; 2],
        radius: f32,
        /// In lengths of the texture for each unit, and for each second.
        repeat: f32,
        scroll: f32,
        flags: u32,
        /// Seconds of light and of darkness. `None`: it always shines.
        /// shortcut: `NoiseAmplitude` does not shake it, no source tells how.
        rhythm: Option<[f64; 2]>,
    },
    Rope {
        /// The entity at the other end.
        end: usize,
        slack: f32,
        width: f32,
        repeat: f32,
    },
}

#[derive(Clone, Debug)]
struct Thing {
    shape: Shape,
    material: usize,
    color: [f32; 3],
    alpha: f32,
    is_distant: bool,
}

/// Everything of this kind in a map.
#[derive(Clone, Debug, Default)]
pub struct Effects {
    /// By number of the entity.
    things: HashMap<usize, Thing>,
    /// Material, color, direction and half of the size.
    sun: Option<(usize, [f32; 3], Vec3, f32)>,
    /// Materials that strips can have.
    pub materials: Vec<usize>,
    /// Entities whose places are needed.
    ends: HashMap<usize, Vec3>,
}

impl Effects {
    pub(crate) fn new(map: &Map, materials: &Materials, room: Option<&Room>) -> Self {
        let mut result = Self::default();
        let mut names: HashMap<Vec<u8>, Vec<usize>> = HashMap::new();
        for (number, entity) in map.entities.iter().enumerate() {
            let name = entity.get("targetname").filter(|name| !name.is_empty());
            if let Some(name) = name {
                let named = names.entry(name.to_ascii_lowercase()).or_default();
                named.push(number);
            }
        }
        let find = |name: Option<&[u8]>| {
            let named = names.get(&name?.to_ascii_lowercase());
            named.cloned()
        };
        for (number, entity) in map.entities.iter().enumerate() {
            let material = self::materials(entity).and_then(|name| materials.named(&name));
            let Some(material) = material else {
                continue;
            };
            let value = |key: &str| entity.numbers::<1>(key).map(|[value]| value);
            let or = |key: &str, default: f32| value(key).unwrap_or(default);
            let flags = or("spawnflags", 0.0) as u32;
            let look = &materials.materials[material];
            let level = look.base.map(|base| materials.textures[base].level(0));
            let pixels = level.map_or(Vec2::ONE, |level| {
                Vec2::new(level.width as f32, level.height as f32)
            });
            let mut color = color_of(entity, "rendercolor").unwrap_or([1.0; 3]);
            let shape = match &entity.class().to_ascii_lowercase()[..] {
                b"env_sprite" if let Some(radius) = value(CIRCLE) => Shape::Circle { radius },
                b"env_sprite" | b"env_glow" => Shape::Sprite {
                    size: pixels,
                    // 0 would mean that it is never seen.
                    scale: value("scale").filter(|scale| *scale > 0.0).unwrap_or(1.0),
                    // What makes 3 and 9 different is unknown.
                    proxy: [3.0, 9.0]
                        .contains(&or("rendermode", 0.0))
                        .then(|| or("GlowProxySize", 2.0)),
                },
                b"env_lightglow" => Shape::Glow {
                    size: Vec2::new(or("HorizontalGlowSize", 0.0), or("VerticalGlowSize", 0.0)),
                    distances: ["MinDist", "MaxDist", "OuterMaxDist"].map(|key| or(key, 0.0)),
                    is_one_sided: flags & GLOW_IS_ONE_SIDED != 0,
                    proxy: or("GlowProxySize", 2.0),
                },
                b"point_spotlight" => Shape::Spotlight {
                    length: or("spotlightlength", 0.0),
                    width: or("spotlightwidth", 0.0),
                },
                b"env_beam" => {
                    let own = || Some(vec![number]);
                    let starts = find(entity.get("LightningStart")).or_else(own);
                    let ends = find(entity.get("LightningEnd"));
                    let (Some(starts), Some(ends)) = (starts, ends) else {
                        continue;
                    };
                    let radius = or("BoltWidth", 0.0);
                    let [life, dark] = ["life", "StrikeTime"].map(|key| f64::from(or(key, 0.0)));
                    Shape::Beam {
                        ends: [starts, ends],
                        radius,
                        // Neither is described: the picture keeps its shape, and the speed counts
                        // its pixels.
                        repeat: pixels.x / pixels.y / (2.0 * radius).max(0.1),
                        scroll: or("TextureScroll", 0.0) / pixels.y,
                        flags,
                        rhythm: (life > 0.0).then_some([life, dark.max(0.0)]),
                    }
                }
                b"move_rope" | b"keyframe_rope" => {
                    let next = find(entity.get("NextKey"));
                    let Some(end) = next.and_then(|next| next.first().copied()) else {
                        continue;
                    };
                    let source = look.source.as_ref();
                    let light = ["$minlight", "$maxlight"].map(|name| {
                        let light = source.and_then(|vmt| vmt.value(name, vmt::number).ok()?);
                        light.unwrap_or(1.0).max(0.0)
                    });
                    // shortcut: always the middle between them, whatever lamps are near. Nearly
                    // all ropes are black.
                    let light = ((light[0] + light[1]) / 2.0).powf(1.0 / 2.2);
                    color = [light; 3];
                    Shape::Rope {
                        end,
                        slack: or("Slack", TIGHT),
                        width: or("Width", 1.0),
                        repeat: ROPE_PIXELS / pixels.y,
                    }
                }
                // The picture of the game behind the menu does not show the second one of its map.
                b"env_sun" if result.sun.is_some() => continue,
                b"env_sun" => {
                    let angles = entity.numbers::<3>("angles").unwrap_or_default();
                    // The yaw is that of the light and not of the way to the sun: on all 45 maps
                    // it is near that of the lamp of the kind `Sun`.
                    let toward = [or("pitch", 0.0), angles[1] + 180.0, 0.0];
                    let toward = placement::rotation(toward) * Vec3::X;
                    let half = or("size", 16.0) * SUN;
                    result.sun = Some((material, color, toward, half));
                    result.materials.push(material);
                    continue;
                }
                _ => continue,
            };
            let origin = |number: usize| {
                let origin = map.entities[number].numbers::<3>("origin");
                Vec3::from(origin.unwrap_or_default())
            };
            match &shape {
                Shape::Beam { ends, .. } => {
                    let ends = ends.iter().flatten();
                    result.ends.extend(ends.map(|end| (*end, origin(*end))));
                }
                Shape::Rope { end, .. } => {
                    result.ends.insert(*end, origin(*end));
                }
                _ => {}
            }
            result.materials.push(material);
            result.things.insert(
                number,
                Thing {
                    shape,
                    material,
                    color,
                    alpha: amount(entity),
                    is_distant: room.is_some_and(|room| room.has(map, None, origin(number))),
                },
            );
        }
        result.materials.sort_unstable();
        result.materials.dedup();
        result
    }

    /// Whether [`Self::draw`] wants to know about this entity.
    pub(crate) fn has(&self, entity: usize) -> bool {
        self.things.contains_key(&entity) || self.ends.contains_key(&entity)
    }
}

/// Remembers how strong each glow was, so that none appears at once.
#[derive(Default)]
pub(crate) struct Strengths(HashMap<u32, (f32, f64)>);

impl Strengths {
    fn follow(&mut self, id: u32, is_seen: bool, now: f64) -> f32 {
        let wanted = if is_seen { 1.0 } else { 0.0 };
        let (strength, before) = self.0.entry(id).or_insert((wanted, now));
        let step = ((now - *before).max(0.0) / FADE) as f32;
        *strength += (wanted - *strength).clamp(-step, step);
        *before = now;
        *strength
    }
}

/// From where strips are seen.
pub(crate) struct Eyes {
    pub place: Vec3,
    pub ahead: Vec3,
    pub right: Vec3,
    pub up: Vec3,
}

impl Eyes {
    pub fn new(view: &View) -> Self {
        let turn = placement::rotation(view.angles);
        Self {
            place: view.position,
            ahead: turn.x_axis,
            right: -turn.y_axis,
            up: turn.z_axis,
        }
    }
}

/// A place in the middle of a ribbon: its two edges, v there, and how much has faded.
type Rung = ([Vec3; 2], f32, f32);

impl Strips {
    fn ribbon(&mut self, rungs: &[Rung]) {
        let corner = |(edges, v, fade): Rung, side: usize| Vertex {
            position: edges[side].into(),
            normal: [1.0; 3],
            uv: [side as f32, v],
            normal_uv: [side as f32, v],
            light: NO_LIGHT,
            light_step: 0.0,
            blend: fade,
        };
        for pair in rungs.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let corners = [(a, 0), (a, 1), (b, 1), (a, 0), (b, 1), (b, 0)];
            self.vertices
                .extend(corners.map(|(rung, side)| corner(rung, side)));
        }
    }

    /// A straight ribbon that shows its wide side to the eyes, with this part of the picture on it.
    pub(crate) fn line(&mut self, eyes: &Eyes, ends: [Vec3; 2], width: f32, part: [f32; 2]) {
        let way = ends[1] - ends[0];
        let rung = |n: usize| (across(ends[n], way, eyes, width), part[n], 0.0);
        self.ribbon(&[rung(0), rung(1)]);
    }

    /// A picture that looks at the eyes.
    pub(crate) fn picture(&mut self, eyes: &Eyes, middle: Vec3, half: Vec2) {
        let (right, up) = (eyes.right * half.x, eyes.up * half.y);
        let edges = |up: Vec3| [middle + up - right, middle + up + right];
        self.ribbon(&[(edges(up), 0.0, 0.0), (edges(-up), 1.0, 0.0)]);
    }

    /// A flat circle that looks up from its place.
    fn circle(&mut self, middle: Vec3, turn: Mat3, radius: f32) {
        let middle = middle + turn.z_axis * LIFT;
        let rung = |n: usize| {
            let (sin, cos) = (std::f32::consts::PI * n as f32 / ROUND as f32).sin_cos();
            let (up, right) = (turn.y_axis * cos, turn.x_axis * sin);
            let edges = [up - right, up + right].map(|edge| middle + edge * radius);
            (edges, 0.5, 0.0)
        };
        self.ribbon(&(0..=ROUND).map(rung).collect::<Vec<_>>());
    }

    /// Makes one strip of everything that was added since the last one.
    pub(crate) fn close(&mut self, strip: Strip) {
        let start = self.list.last().map_or(0, |last| last.vertices.end);
        self.list.push(Strip {
            vertices: start..self.vertices.len(),
            ..strip
        });
    }
}

impl Effects {
    /// Turns everything to the eyes. `states` holds what is there `now` with its entity, and
    /// `room_eyes` the place of the eyes in the room of the 3D sky. `pixel` is the size of a pixel
    /// of the picture at a distance of 1. `is_clear` tells whether nothing is between two points,
    /// except for the last units before the second one.
    pub(crate) fn draw(
        &self,
        strips: &mut Strips,
        (states, now): (&[(usize, State)], f64),
        strengths: &mut Strengths,
        (view, room_eyes): (&View, Option<Vec3>),
        pixel: f32,
        is_clear: impl Fn(Vec3, Vec3, f32) -> bool,
    ) {
        let axes = placement::rotation(view.angles);
        let eyes = |place| Eyes {
            place,
            ahead: axes.x_axis,
            right: -axes.y_axis,
            up: axes.z_axis,
        };
        if let Some((material, color, toward, half)) = self.sun {
            // As far as the flat sky, or it would be too near to be seen.
            let half = Vec2::splat(half * SKY_DISTANCE);
            strips.picture(&eyes(Vec3::ZERO), toward * SKY_DISTANCE, half);
            strips.close(Strip {
                color,
                space: Space::Sky,
                ..Strip::new(material, Vec3::ZERO)
            });
        }

        let mut places = self.ends.clone();
        places.extend(states.iter().map(|(entity, state)| (*entity, state.origin)));
        let mut ropes: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (entity, state) in states {
            let Some(thing) = self.things.get(entity) else {
                continue;
            };
            let (place, space) = match (thing.is_distant, room_eyes) {
                (false, _) => (view.position, Space::Map),
                (true, Some(place)) => (place, Space::Room),
                (true, None) => continue,
            };
            let eyes = eyes(place);
            let origin = state.origin;
            let way = origin - place;
            let alpha = state.told.alpha.unwrap_or(thing.alpha);
            // The walls of the map do not hide what stands in the room.
            let mut strength = |proxy: f32| {
                let is_seen = thing.is_distant || is_clear(place, origin, proxy);
                strengths.follow(state.id, is_seen, now)
            };
            let strip = Strip {
                color: state.told.color.unwrap_or(thing.color),
                opacity: alpha,
                space,
                ..Strip::new(thing.material, origin)
            };
            match &thing.shape {
                Shape::Sprite { size, scale, proxy } => {
                    let half = *size * state.told.scale.unwrap_or(*scale) / 2.0;
                    if way.dot(eyes.ahead) < -half.length() {
                        continue;
                    }
                    strips.picture(&eyes, origin, half);
                    strips.close(Strip {
                        opacity: alpha * proxy.map_or(1.0, &mut strength),
                        is_in_front: proxy.is_some(),
                        ..strip
                    });
                }
                Shape::Circle { radius } => {
                    strips.circle(origin, state.turn, *radius);
                    strips.close(Strip {
                        is_added: false,
                        ..strip
                    });
                }
                Shape::Glow {
                    size,
                    distances: [least, full, outer],
                    is_one_sided,
                    proxy,
                } => {
                    let distance = way.length();
                    let mut opacity = share(distance, *least, *full);
                    if outer > full {
                        opacity *= 1.0 - share(distance, *full, *outer);
                    }
                    let is_from_behind = *is_one_sided && way.dot(state.turn.x_axis) >= 0.0;
                    if way.dot(eyes.ahead) < 0.0 || is_from_behind || opacity <= 0.0 {
                        continue;
                    }
                    strips.picture(&eyes, origin, *size * state.told.scale.unwrap_or(1.0) / 2.0);
                    strips.close(Strip {
                        opacity: opacity * strength(*proxy),
                        is_in_front: true,
                        ..strip
                    });
                }
                Shape::Spotlight { length, width } => {
                    let ahead = state.turn.x_axis;
                    // How much one looks into the lamp.
                    let facing = ahead.dot(-way.normalize_or_zero()).max(0.0);
                    if facing > 0.0 && way.dot(eyes.ahead) > 0.0 {
                        let half = Vec2::splat(GLOW_OF_SPOTLIGHT * width / 2.0);
                        strips.picture(&eyes, origin, half);
                        strips.close(Strip {
                            opacity: alpha * facing * strength(PROXY),
                            is_in_front: true,
                            ..strip.clone()
                        });
                    }
                    let end = origin + ahead * *length;
                    // The middle row of the picture: it fades to both sides.
                    strips.ribbon(&[
                        (
                            across(origin, ahead, &eyes, START_OF_BEAM * width),
                            0.5,
                            0.0,
                        ),
                        (across(end, ahead, &eyes, *width), 0.5, 1.0),
                    ]);
                    strips.close(Strip {
                        opacity: STRENGTH_OF_BEAM * alpha * (1.0 - facing),
                        center: origin.midpoint(end),
                        ..strip
                    });
                }
                Shape::Beam {
                    ends: [starts, ends],
                    radius,
                    repeat,
                    scroll,
                    flags,
                    rhythm,
                } => {
                    let mut strike = 0;
                    if let Some([life, dark]) = rhythm {
                        let period = life + dark;
                        strike = (now / period) as usize;
                        if now % period >= *life {
                            continue;
                        }
                    }
                    // Another one for each strike, in an order that nobody notices.
                    let choose = |list: &[usize]| list[strike.wrapping_mul(7919) % list.len()];
                    let [start, end] = [starts, ends].map(|list| places[&choose(list)]);
                    let has = |flag: u32| flags & flag != 0;
                    let way = end - start;
                    let shift = (f64::from(*scroll) * now).fract() as f32;
                    strips.ribbon(&[0.0, 0.5, 1.0].map(|share: f32| {
                        let is_point = has(BEAM_ENDS_IN_POINT);
                        let width = 2.0 * radius * if is_point { 1.0 - share } else { 1.0 };
                        let has_faded = has(BEAM_FADES_AT_START) && share == 0.0
                            || has(BEAM_FADES_AT_END) && share == 1.0;
                        (
                            across(start + way * share, way, &eyes, width),
                            shift + way.length() * share * repeat,
                            if has_faded { 1.0 } else { 0.0 },
                        )
                    }));
                    strips.close(Strip {
                        center: start.midpoint(end),
                        ..strip
                    });
                }
                Shape::Rope { end, .. } => {
                    let key = (thing.material, thing.is_distant);
                    let rope = (strip, places[end], &thing.shape);
                    ropes.entry(key).or_default().push(rope);
                }
            }
        }

        // All that look alike go together: a map has hundreds.
        for ropes in ropes.into_values() {
            for (strip, end, shape) in &ropes {
                let Shape::Rope {
                    slack,
                    width,
                    repeat,
                    ..
                } = shape
                else {
                    continue;
                };
                let place = match strip.space {
                    Space::Room => room_eyes.unwrap_or_default(),
                    _ => view.position,
                };
                let points = hang(strip.center, *end, slack - TIGHT);
                strips.ribbon(&rungs(&points, &eyes(place), *width, *repeat, pixel));
            }
            strips.close(Strip {
                opacity: 1.0,
                is_added: false,
                ..ropes[0].0.clone()
            });
        }
    }
}

/// How far a value is on the way from one number to another, from 0 to 1.
fn share(value: f32, from: f32, to: f32) -> f32 {
    if to > from {
        ((value - from) / (to - from)).clamp(0.0, 1.0)
    } else if value >= from {
        1.0
    } else {
        0.0
    }
}

/// The two edges of a ribbon that goes along a direction and shows its wide side to the eyes.
fn across(place: Vec3, along: Vec3, eyes: &Eyes, width: f32) -> [Vec3; 2] {
    let side = along.cross(place - eyes.place).normalize_or(eyes.right);
    [place - side * width / 2.0, place + side * width / 2.0]
}

/// Points of a rope that is longer than the way between its ends. It hangs as a parabola.
fn hang(start: Vec3, end: Vec3, more: f32) -> Vec<Vec3> {
    let way = start.distance(end);
    if more <= 0.0 || way <= 0.0 {
        return vec![start, end];
    }
    // How long a parabola is that hangs down by `depth` in its middle.
    let length = |depth: f32| {
        let steep = 4.0 * depth / way;
        way / 2.0 * ((1.0 + steep * steep).sqrt() + steep.asinh() / steep)
    };
    // It gets longer with the depth, and is always longer than twice the depth.
    let (mut low, mut high) = (0.0, (way + more) / 2.0);
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if length(middle) < way + more {
            low = middle;
        } else {
            high = middle;
        }
    }
    let point = |n: usize| {
        let share = n as f32 / PIECES as f32;
        start.lerp(end, share) - Vec3::Z * 4.0 * high * share * (1.0 - share)
    };
    (0..=PIECES).map(point).collect()
}

/// A rope as a ribbon. It is never thinner than a pixel, or it would flicker, but fades instead.
fn rungs(points: &[Vec3], eyes: &Eyes, width: f32, repeat: f32, pixel: f32) -> Vec<Rung> {
    let mut length = 0.0;
    let rung = |n: usize| {
        let place = points[n];
        let before = points[n.saturating_sub(1)];
        let after = points[(n + 1).min(points.len() - 1)];
        length += before.distance(place);
        let least = pixel * eyes.place.distance(place);
        let shown = width.max(least).max(f32::MIN_POSITIVE);
        let edges = across(place, after - before, eyes, shown);
        (edges, length * repeat, 1.0 - width / shown)
    };
    (0..points.len()).map(rung).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eyes() -> Eyes {
        Eyes {
            place: Vec3::ZERO,
            ahead: Vec3::X,
            right: Vec3::NEG_Y,
            up: Vec3::Z,
        }
    }

    /// The length is checked by adding up many short pieces.
    #[test]
    fn a_rope_is_as_long_as_its_slack_says() {
        let (start, end) = (Vec3::new(0.0, 10.0, 50.0), Vec3::new(300.0, 410.0, 50.0));
        for more in [1.0, 20.0, 300.0, 900.0] {
            let points = hang(start, end, more);
            assert_eq!((points[0], points[PIECES]), (start, end));
            let depth = 50.0 - points[PIECES / 2].z;
            let place = |n: i32| {
                let share = n as f32 / 10_000.0;
                Vec2::new(500.0 * share, 4.0 * depth * share * (1.0 - share))
            };
            let length: f32 = (0..10_000).map(|n| place(n).distance(place(n + 1))).sum();
            assert!((length - 500.0 - more).abs() < 0.5, "{length} {more}");
            // Even in both halves.
            assert!((points[3].z - points[PIECES - 3].z).abs() < 0.01);
        }
        for more in [0.0, -100.0] {
            assert_eq!(hang(start, end, more), [start, end]);
        }
    }

    #[test]
    fn far_ropes_fade_instead_of_getting_thinner_than_a_pixel() {
        let pixel = 0.01;
        for (distance, width, shown, fade) in [
            (100.0, 2.0, 2.0, 0.0),
            (200.0, 2.0, 2.0, 0.0),
            (800.0, 2.0, 8.0, 0.75),
        ] {
            let points = [-1.0, 1.0].map(|y| Vec3::new(distance, y, 0.0));
            for (edges, _, faded) in rungs(&points, &eyes(), width, 1.0, pixel) {
                assert!((edges[0].distance(edges[1]) - shown).abs() < 0.01);
                assert!((faded - fade).abs() < 0.01, "{faded}");
            }
        }
    }

    #[test]
    fn glows_appear_and_go_within_their_time() {
        let mut strengths = Strengths::default();
        assert_eq!(strengths.follow(1, true, 5.0), 1.0);
        let half = strengths.follow(1, false, 5.0 + FADE / 2.0);
        assert!((half - 0.5).abs() < 1e-3);
        assert_eq!(strengths.follow(1, false, 6.0), 0.0);
        assert_eq!(strengths.follow(1, true, 7.0), 1.0);
    }
}
