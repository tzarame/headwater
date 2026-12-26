//! What can be different in the next picture: where the things of the map are, what they show, and
//! which light falls on them there. The renderer gets it finished, as a [`Frame`].

use std::collections::HashMap;

use glam::{Affine3A, DAffine3, DQuat, DVec3, Mat3, Mat4, Vec2, Vec3};
use headwater_formats::bsp::Map;

use crate::acting::{Stance, dialed};
use crate::air::{Fog, Haze, Paint, water_at};
use crate::arms::{COMBINE, MUZZLE};
use crate::chance::{chance, share};
use crate::decisions::{
    BALL_GLOW, BALL_TRAIL_TIME, BEAM_FLOWS, BEAM_REPEATS, BEAM_WIDTH, BLAST_RADIUS, BLAST_SIZE,
    BLAST_TIME, FLAME_FLICKERS, FLAME_RADIUS, FLASH_SIZE, FLASH_SIZE_OF_OTHERS, FLASH_TIME,
    GLARE_RADIUS, GLARE_TIME, HANDS_IN_MAP, HEADLIGHT_GRAZES, LAMP_COLOR, LAMP_ENDS, LAMP_FIELD,
    LAMP_FULL, LAMP_REACH, LASER_POINTS, LASER_WIDTH, PULLS, SNIPER_BEAM_WIDTH, TRACE_LENGTH,
    TRACE_SPEED, TRACE_WIDTH, WAITS, WAKE_OPACITY, WAKE_SIZES, WAKE_TIME,
};
use crate::direct::Direct;
use crate::effects::{Effects, Eyes, Space, State, Strengths, Strip, Strips};
use crate::enemies;
use crate::faces::{DARK, Features, Grimace, SEEN_FROM, Words, blinks_by_itself};
use crate::films::{self, Blend, Film, Lens, Pane, Showing};
use crate::geometry::Geometry;
use crate::keep;
use crate::light::Atlas;
use crate::lighting::{Light, Lighting, Switched};
use crate::limp::Limp;
use crate::materials;
use crate::models::Models;
use crate::objects::{LIES, Object};
use crate::overlay::Overlay;
use crate::particles::{self, Particles, Source};
use crate::pieces;
use crate::placement::{View, rotation};
use crate::pose::{Matrix, Motion};
use crate::props::{Instance, LookNumber};
use crate::screens::{self, CARRIER, Screens};
use crate::sky::{Openings, SkyCamera, leaf_at};
use crate::stars;

/// Which of [`Geometry::flashes`] are the fire of an explosion.
const CLOUDS: usize = 3;

/// What signals and the logic have made of the look of a thing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    /// `rendercolor` and `renderamt`, from 0 to 1.
    pub color: Option<[f32; 3]>,
    pub alpha: Option<f32>,
    /// Of a light in the air.
    pub scale: Option<f32>,
    /// How far below its place the tongue of a barnacle ends.
    pub tongue: Option<f32>,
    /// When the gun in its hand has fired last, in seconds after the start of the map.
    pub shot: Option<f64>,
}
keep!(struct Told { color, alpha, scale, tongue, shot });

/// Where a thing stands that is seen: brushes of the map, a file or a light in the air.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed<'a> {
    /// No other thing has it, also not later.
    pub id: u32,
    /// Number of the entity in the map. Copies made from templates share it.
    pub entity: usize,
    pub turn: DQuat,
    pub origin: DVec3,
    /// How it got there from the place that the text of the map names.
    pub motion: DAffine3,
    /// In place of the one that the map names.
    pub skin: Option<i32>,
    /// When it came into the map, in seconds after the start.
    pub since: f64,
    /// The movement that it was told to show, in lower case, and when that was.
    pub movement: Option<(&'a str, f64)>,
    /// The same for the one that it shows whenever it has nothing else to do.
    pub idle_movement: Option<(&'a str, f64)>,
    /// For people who can act, in place of both movements.
    pub stance: Option<Stance<'a>>,
    /// The class of what this person has in the hand, in lower case.
    pub holds: Option<&'a str>,
    /// The `id` of a thing and the name of a point of its model, in lower case, where this one is in
    /// place of `origin`.
    pub hangs: Option<(u32, &'a str)>,
    /// Somebody who has fallen is where the parts of the body are.
    pub limp: Option<Limp<'a>>,
    /// How its parts are turned, by the names of the parameters of its model.
    pub dials: Vec<(&'a str, f64)>,
    pub told: Told,
}

/// What the hands of the player do with a weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InHands {
    /// Number in `Arsenal::weapons`.
    pub weapon: usize,
    /// Number among its movements, and for how many seconds it is shown.
    pub movement: usize,
    pub seconds: f64,
    /// How far its claws are open, from 0 to 1.
    pub claws: f32,
    /// The middle of what a beam from it pulls or holds.
    pub pulls: Option<DVec3>,
}

/// Everything about one picture that the next one can have otherwise.
#[derive(Default)]
pub struct Frame {
    /// Since the start of the map: water moves with it.
    pub seconds: f32,
    /// For the entities with brushes that are seen: how far these are from where the map has them,
    /// once for each copy.
    pub brushes: HashMap<usize, Vec<(Mat4, Paint)>>,
    /// Those with the same look follow each other.
    pub figures: Vec<Figure>,
    /// What [`Figures::switch`] did to everything that stays where it is.
    pub switched: Option<Switched>,
    /// In the map and in the room of the 3D sky.
    pub fog: [Option<Haze>; 2],
    /// Black lies behind everything, see [`Openings`].
    pub hides_sky: bool,
    pub strips: Strips,
    /// What the player holds. It is seen by a camera of its own and in front of everything.
    pub hands: Vec<Figure>,
    pub glare: Option<Glare>,
    pub shines: Vec<Shine>,
    /// All shots, blasts and flames that shine now. Only rays have room for more than one.
    pub shining: Vec<Glare>,
    pub beam: Option<Beam>,
    /// What the screens in the map show, by [`Figures::film`]. `None`: nobody sees one, or it keeps its
    /// last picture. Or it is the second picture of `blend`, by [`Figures::look_through`].
    pub film: Option<Film>,
    /// `None`: the picture stays as it is.
    pub blend: Option<Blend>,
    pub overlay: Overlay,
}

/// The light of a shot, for a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glare {
    pub place: Vec3,
    /// How far it reaches.
    pub radius: f32,
    /// From 0 to 1.
    pub strength: f32,
}

/// A lamp that moves or is switched, without shadows: `docs/behaviour/opening.md`, 4.2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shine {
    pub place: Vec3,
    /// It ends there.
    pub reach: f32,
    /// As the screen shows it, and how many times brighter it is.
    pub color: [f32; 3],
    pub strength: f32,
    /// See `Styles`.
    pub style: i32,
    /// Where it shines and how far to each side, in degrees. `None`: to all sides.
    pub cone: Option<(Vec3, f32)>,
    /// Whether it lights the map, and models.
    pub lights: [bool; 2],
}

/// The light of a lamp that throws a picture, [`Materials::spot`](crate::materials::Materials::spot), as the
/// flashlight of the player does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    /// Where it comes from, and where the middle of the picture goes.
    pub from: View,
    /// How wide the picture is, in degrees.
    pub field: f32,
    /// Nothing is lit from here on. On the last part of the way, which is so long, it gets dark.
    pub reach: f32,
    pub ends: f32,
    /// In the units of the light of the map.
    pub color: [f32; 3],
    /// As bright as can be up to this distance, then the weaker the farther.
    pub full: f32,
    /// Something that it only grazes is lit so many times as much, but never more than what faces it.
    pub grazes: f32,
}

impl Beam {
    /// That of the player.
    pub fn new(from: View) -> Self {
        Self {
            from,
            field: LAMP_FIELD,
            reach: LAMP_REACH,
            ends: LAMP_ENDS,
            color: LAMP_COLOR,
            full: LAMP_FULL,
            grazes: 1.0,
        }
    }

    /// That of a boat or a buggy, for the road before it.
    pub fn of_vehicle(from: View) -> Self {
        Self {
            grazes: HEADLIGHT_GRAZES,
            ..Self::new(from)
        }
    }
}

/// A model in one place.
pub struct Figure {
    pub look: LookNumber,
    pub instance: Instance,
    pub paint: Paint,
    /// Number of the cubemap that it reflects if its material does not name one.
    pub cube: Option<usize>,
    /// For each bone, `None` if the model stands still.
    pub pose: Option<Vec<Matrix>>,
    pub face: Option<Grimace>,
    /// How much light falls into its mouth.
    pub mouth: f32,
    /// Whether it stands in the small room of the 3D sky.
    pub is_distant: bool,
    /// Of a ball around `instance.center` that holds all of it.
    pub radius: f32,
}

/// How far a part of a body reaches from the bone that carries it, more than any of the game does.
const AROUND_PARTS: f32 = 48.0;
/// Stands for the hands where the light of things is remembered. No thing has this number.
const HANDS: u32 = u32::MAX;
/// The event of a movement at which a weapon flashes.
const MUZZLE_FLASH: &str = "ae_muzzleflash";

/// Makes a [`Frame`] for each picture.
pub struct Figures<'a> {
    models: Models,
    /// By number of the entity.
    objects: HashMap<usize, (Object, bool)>,
    lighting: Lighting<'a>,
    screens: Screens,
    /// Where each thing got its light last. Only what moves needs another one.
    /// shortcut: a lamp that a wall covers goes out at once, let it fade when people walk.
    light: HashMap<u32, (Vec3, Light)>,
    /// How the keys of each entity ask to show it.
    paints: Vec<Paint>,
    cubemaps: Vec<(Vec3, usize)>,
    /// What each piece of something broken has reflected from the start.
    cubes: HashMap<u32, Option<usize>>,
    effects: Effects,
    /// Those of the last frame, with their entities.
    lights: Vec<(usize, State)>,
    strengths: Strengths,
    /// The same for the camera that [`Self::film`] has chosen.
    strengths_of_film: Strengths,
    waters: HashMap<usize, Haze>,
    room: Option<(SkyCamera, Fog)>,
    openings: Openings,
    /// Numbers of the windows to the sky that are in the picture.
    open: Vec<usize>,
    /// Numbers of the materials of [`FLASHES`], as far as they are there.
    /// Of all weapons, and of those of the Combine in the hands of the player and of others.
    flashes: [Vec<usize>; 4],
    /// Fire, smoke and the like. Nobody else has to remember them.
    pub particles: Particles,
    /// The light of the fires that somebody has lit.
    burning: Vec<Glare>,
    /// See [`Geometry::pull`].
    pull: [Option<usize>; 2],
    /// See [`Geometry::ball`].
    ball: [Option<usize>; 2],
    beam: Option<usize>,
    laser: Option<usize>,
    wakes: Vec<usize>,
    trace: Option<usize>,
    star: Option<usize>,
    /// Guns in the hands of others that shine in this frame: where they end, since when, and which of
    /// [`Self::flashes`] they show.
    shots: Vec<(Vec3, f64, usize)>,
    /// By number of the model.
    faces: HashMap<usize, Features>,
    /// What mouths do while somebody speaks. Without it they only open and close.
    pub words: Words,
    /// Where the picture is taken from. Faces that are far from there stay calm.
    pub eyes: Vec3,
    /// See [`Geometry::screens`].
    monitors: HashMap<usize, Vec<Pane>>,
    /// Where a camera takes another picture from.
    films_from: Option<Vec3>,
}

impl<'a> Figures<'a> {
    /// `geometry` must be made from the same models. Their shapes are not needed any more.
    pub fn new(map: &'a Map, mut models: Models, geometry: &Geometry) -> Self {
        let mut faces = HashMap::new();
        for (number, model) in models.models.iter_mut().enumerate() {
            let Some(model) = model else {
                continue;
            };
            let shape = std::mem::take(&mut model.shape);
            if let Some(face) = model.face.take() {
                let features = Features::new(face, shape.shifts, number, &geometry.props);
                faces.extend(features.map(|features| (number, features)));
            }
        }
        models.colors = Vec::new();
        let objects = std::mem::take(&mut models.objects).into_iter();
        let objects = objects.map(|object| {
            let is_distant = geometry.props.distant.contains(&object.entity);
            (object.entity, (object, is_distant))
        });
        let mut lighting = Lighting::new(map);
        lighting.watch(geometry);
        Self {
            objects: objects.collect(),
            models,
            lighting,
            screens: Screens::new(map, geometry),
            light: HashMap::new(),
            paints: map
                .entities
                .iter()
                .map(|entity| Paint::new(entity, None, None))
                .collect(),
            cubemaps: geometry.cubemaps.clone(),
            cubes: HashMap::new(),
            effects: geometry.effects.clone(),
            lights: Vec::new(),
            strengths: Strengths::default(),
            strengths_of_film: Strengths::default(),
            waters: geometry.waters.clone(),
            room: geometry.sky_camera.zip(geometry.sky_fog),
            openings: Openings::find(map),
            open: Vec::new(),
            flashes: geometry.flashes.clone(),
            particles: Particles::new(geometry.particles.clone()),
            burning: Vec::new(),
            pull: geometry.pull,
            ball: geometry.ball,
            beam: geometry.beam,
            laser: geometry.laser,
            wakes: geometry.wakes.clone(),
            trace: geometry.trace,
            star: geometry.star,
            shots: Vec::new(),
            faces,
            words: Words::default(),
            eyes: Vec3::ZERO,
            monitors: geometry.screens.clone(),
            films_from: None,
        }
    }

    /// What the nearest screen that is seen shows. Comes before [`Self::frame`]: people in front of its
    /// camera have to be there too, however far from the eyes. `fog` is that of the map, and `pixel` the size
    /// of a pixel at a distance of 1. `is_seen` tells whether a ball can be in the picture, and `films`
    /// whether a camera can see one.
    pub fn film(
        &mut self,
        showings: impl Iterator<Item = Showing>,
        fog: Option<&Fog>,
        (eyes, pixel): (Vec3, f32),
        is_seen: impl Fn(Vec3, f32) -> bool,
        films: impl Fn(&Film, Vec3, f32) -> bool,
    ) -> Option<Film> {
        self.films_from = None;
        if self.monitors.is_empty() {
            return None;
        }
        let map = self.lighting.map;
        let cluster = |point| map.leaves[leaf_at(map, point)].cluster;
        let visible = map.visibility.as_ref().zip(cluster(eyes));
        let visible = visible.and_then(|(all, cluster)| all.visible_from(cluster).ok());
        // One that is partly in a wall counts as seen: that only costs time.
        let is_open = |point: Vec3| match (&visible, cluster(point)) {
            (Some(visible), Some(cluster)) => visible.contains(cluster),
            _ => true,
        };
        // How many points the largest one takes.
        let mut largest = 0.0_f32;
        let seen = showings.filter_map(|showing| {
            let panes = self.monitors.get(&showing.entity)?.iter();
            let way = showing.way.as_affine3a();
            let panes = panes.filter_map(|pane| {
                let middle = pane.toward(&way, eyes)?;
                let is_there = is_seen(middle, pane.radius) && is_open(middle);
                is_there.then(|| (middle.distance(eyes), pane.radius))
            });
            let panes = panes.map(|(far, radius)| {
                largest = largest.max(2.0 * radius / (far * pixel));
                far
            });
            Some((panes.min_by(f32::total_cmp)?, showing.lens))
        });
        let (_, lens) = seen.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let lens = lens?;
        let pixel = 2.0 * (lens.field.to_radians() / 2.0).tan() / films::SIDE as f32;
        let film = self.look_through(&lens, (1.0, pixel), fog, films);
        Some(Film {
            // As few as the console has for the whole picture, where every other frame is enough.
            is_small: largest < films::SIDE as f32 / 2.0,
            ..film
        })
    }

    /// What a camera sees whose picture has this aspect and this size of a pixel. Like [`Self::film`] it comes
    /// before [`Self::frame`].
    pub fn look_through(
        &mut self,
        lens: &Lens,
        (aspect, pixel): (f32, f32),
        fog: Option<&Fog>,
        films: impl Fn(&Film, Vec3, f32) -> bool,
    ) -> Film {
        let view = lens.view;
        self.films_from = Some(view.position);
        let ahead = rotation(view.angles) * Vec3::X;
        let fog = Some(&lens.fog).filter(|own| own.is_on).or(fog);
        let mut film = Film {
            id: lens.id,
            view,
            field: lens.field,
            aspect,
            pixel,
            hides: lens.hides,
            fog: [fog, self.room.as_ref().map(|(_, fog)| fog)]
                .map(|fog| fog.and_then(|fog| fog.seen(ahead))),
            hides_sky: false,
            is_small: false,
        };
        let open = self
            .openings
            .seen(|middle, radius| films(&film, middle, radius));
        film.hides_sky = !(self.openings).show_sky(self.lighting.map, view.position, &open);
        film
    }

    /// Calls `draw` with a view and the size of a pixel for all that is turned to whoever looks: first for the
    /// camera of [`Self::film`], if there is one, and then for the eyes of the player.
    pub fn for_each_view(
        &mut self,
        frame: &mut Frame,
        (view, pixel): (&View, f32),
        mut draw: impl FnMut(&mut Self, &mut Frame, &View, f32),
    ) {
        if let Some(film) = frame.film {
            std::mem::swap(&mut self.strengths, &mut self.strengths_of_film);
            draw(self, frame, &film.view, film.pixel);
            std::mem::swap(&mut self.strengths, &mut self.strengths_of_film);
            frame.strips.filmed = frame.strips.list.len();
            // The same shots shine for both.
            frame.shining.clear();
        }
        draw(self, frame, view, pixel);
    }

    /// Tells how the lamps of the map shine from now on: for a style of light whether it is on, and
    /// its pattern.
    pub fn switch<'t>(&mut self, lamps: impl IntoIterator<Item = (u8, (bool, &'t str))>) {
        if self.lighting.switch(lamps) {
            self.light.clear();
        }
    }

    /// The lamps that shine on the walls of the map, whose baked light this is.
    pub fn direct(&self, light: &Atlas) -> Direct {
        Direct::new(self.lighting.map, light)
    }

    /// Whether rays look for the shadows of lamps in each pixel. Then things name more lamps, also those
    /// that reach only a part of them.
    pub fn set_rays(&mut self, has_rays: bool) {
        if self.lighting.has_rays != has_rays {
            self.lighting.has_rays = has_rays;
            // What is remembered names other lamps.
            self.light.clear();
        }
    }

    /// What to draw of these things at a time, in seconds after the start of the map. Models that
    /// nobody sees are left out, told by a ball around them.
    pub fn frame<'t>(
        &mut self,
        things: impl Iterator<Item = Placed<'t>>,
        now: f64,
        is_seen: impl Fn(Vec3, f32) -> bool,
    ) -> Frame {
        self.lighting.start_frame();
        let mut frame = Frame {
            seconds: now as f32,
            switched: self.lighting.take_switched(),
            ..Frame::default()
        };
        self.lights.clear();
        self.shots.clear();
        self.open = self.openings.seen(&is_seen);
        let mut things: Vec<_> = things.collect();
        for n in 0..things.len() {
            if let Some(place) = self.hang(&things, n, now) {
                (_, things[n].turn, things[n].origin) =
                    place.as_daffine3().to_scale_rotation_translation();
            }
        }
        for thing in &things {
            if self.effects.has(thing.entity) {
                let state = State {
                    id: thing.id,
                    turn: Mat3::from_quat(thing.turn.as_quat()),
                    origin: thing.origin.as_vec3(),
                    told: thing.told,
                };
                self.lights.push((thing.entity, state));
            }
            let paint = match thing.told {
                Told {
                    color: None,
                    alpha: None,
                    ..
                } => self.paints[thing.entity],
                told => {
                    let entity = &self.lighting.map.entities[thing.entity];
                    Paint::new(entity, told.color, told.alpha)
                }
            };
            let Some((object, is_distant)) = self.objects.get(&thing.entity) else {
                let way = thing.motion.as_affine3a().into();
                let brushes = frame.brushes.entry(thing.entity).or_default();
                brushes.push((way, paint));
                continue;
            };
            let (number, seconds) = self.movement(object, thing, now);
            let model = self.models.models[number].as_ref();
            let model = model.expect("models of all objects are loaded");
            let turn = Mat3::from_quat(thing.turn.as_quat());
            let origin = thing.origin.as_vec3();
            let acts = object.acts.as_ref().zip(thing.stance.as_ref());
            let [mut min, max] = match (&model.motion, acts) {
                (Some(_), Some((acts, _))) => acts.reach,
                (Some(motion), None) => motion.reach,
                (None, _) => model.bounds,
            };
            if let Some(length) = thing.told.tongue {
                min.z = min.z.min(-length);
            }
            let mut center = origin + turn * min.midpoint(max);
            let mut radius = min.distance(max) / 2.0;
            let limp = thing.limp.as_ref().filter(|_| model.motion.is_some());
            if let Some((middle, far)) = limp.map(Limp::ball) {
                (center, radius) = (middle.as_vec3(), far as f32 + AROUND_PARTS);
            }
            // Those in the room of the 3D sky are seen through another camera, and are few.
            if !is_distant && !is_seen(center, radius) {
                continue;
            }
            // shortcut: only skins that a connection of the map names are loaded, not those whose
            // number comes out of a counter. No map of Half-Life 2 has any.
            let told = thing.skin.filter(|skin| object.skins.contains(skin));
            let (skin, _) = model.skin(told.unwrap_or(object.skin));
            let mut lit_at = model.light_place(turn, origin);
            let place = Affine3A::from_mat3_translation(turn, origin);
            let pose = model.motion.as_ref().map(|motion| {
                if let Some(limp) = limp {
                    lit_at = center;
                    return motion.placed(Affine3A::IDENTITY, &limp.places(), [0.0; 2]);
                }
                let entity = &self.lighting.map.entities[thing.entity];
                if entity.class().eq_ignore_ascii_case(LIES) {
                    let places: Vec<_> = model.places().collect();
                    return motion.placed(place, &places, [0.0; 2]);
                }
                let mut pose = pose(object, thing, motion, place, seconds);
                lit_at += motion.way(place, &pose);
                if let Some(length) = thing.told.tongue {
                    enemies::stretch_tongue(motion, &mut pose, origin, length);
                }
                pose
            });
            if self.particles.asks_for(thing.id)
                && let Some((motion, pose)) = model.motion.as_ref().zip(pose.as_ref())
            {
                let boxes = model.boxes.iter().filter(|own| own.bone < motion.bones());
                let boxes =
                    boxes.map(|own| (motion.bone(own.bone, pose), own.corners.map(Vec3::from)));
                self.particles.know_body(thing.id, boxes.collect());
            }
            let light = lit(&self.lighting, &mut self.light, thing.id, lit_at);
            let mut cube = materials::nearest(&self.cubemaps, lit_at);
            if pieces::is_piece(&self.lighting.map.entities[thing.entity]) {
                // What a shard shows does not jump while it flies.
                cube = *self.cubes.entry(thing.id).or_insert(cube);
            }
            let stance = thing.stance.as_ref();
            let mut eyes = [Some(self.eyes), self.films_from].into_iter().flatten();
            let is_near = eyes.any(|eyes| center.distance(eyes) < SEEN_FROM);
            let face = self.faces.get(&number).filter(|_| is_near).zip(stance);
            let face = face.map(|(face, stance)| {
                let known = &self.words[usize::from(model.is_woman())];
                let words = stance.words.and_then(|said| known.get(said.sound));
                let words = words.map(Vec::as_slice);
                let blink = blinks_by_itself(thing.id, now);
                face.show(skin, stance, words, &self.models.visemes, blink)
            });
            // Nobody looks into the mouth of somebody far away.
            let is_somebody = self.faces.contains_key(&number) || stance.is_some();
            let mouth = if is_somebody { DARK } else { 1.0 };
            let (face, mouth) = face.unwrap_or((None, mouth));
            let held = object.held.iter();
            let held = held.filter(|(class, _)| thing.holds == Some(class));
            for (class, held) in held {
                let place = model.bone(place, held.bone, pose.as_deref()) * held.grip;
                if let Some(shot) = thing.told.shot
                    && (0.0..GLARE_TIME).contains(&(now - shot))
                    && let Some(weapon) = &self.models.models[held.model]
                    && let Some(muzzle) = weapon.point(place, MUZZLE, None)
                {
                    let kind = if class == "weapon_ar2" { 2 } else { 0 };
                    self.shots.push((muzzle.translation.into(), shot, kind));
                }
                frame.figures.push(Figure {
                    look: (held.model, 0),
                    instance: Instance {
                        turn: place.matrix3.into(),
                        origin: place.translation.into(),
                        light,
                        lit_at: Some(lit_at),
                        center,
                        fade: None,
                        is_clear: false,
                    },
                    paint,
                    cube,
                    pose: None,
                    face: None,
                    mouth: 1.0,
                    is_distant: *is_distant,
                    // Whoever holds it is around it.
                    radius: 0.0,
                });
            }
            frame.figures.push(Figure {
                look: (number, skin),
                instance: Instance {
                    turn,
                    origin,
                    light,
                    lit_at: Some(lit_at),
                    center,
                    fade: None,
                    is_clear: false,
                },
                paint,
                cube,
                pose,
                face,
                mouth,
                is_distant: *is_distant,
                radius,
            });
        }
        frame
            .figures
            .sort_by_key(|figure| (figure.is_distant, figure.look));
        if self.light.len() > 2 * things.len() + 256 {
            // Of things that are long gone.
            self.light.clear();
        }
        if self.cubes.len() > 2 * things.len() + 256 {
            self.cubes.clear();
        }
        frame
    }

    /// Adds what depends on the eyes: lights in the air, ropes and fog. Comes right after
    /// [`Self::frame`], for the same moment. `fog` is that of the map now. `pixel` is the size of a
    /// pixel of the picture at a distance of 1. `hides` tells whether something that can move is
    /// between the eyes and a lamp.
    pub fn add_air(
        &mut self,
        frame: &mut Frame,
        fog: Option<&Fog>,
        view: &View,
        pixel: f32,
        now: f64,
        hides: impl Fn(Vec3, Vec3, f32) -> bool,
    ) {
        let ahead = rotation(view.angles) * Vec3::X;
        frame.hides_sky = !self
            .openings
            .show_sky(self.lighting.map, view.position, &self.open);
        frame.fog = match water_at(self.lighting.map, view.position) {
            Some(water) => [self.waters.get(&water).copied(); 2],
            None => [
                fog.and_then(|fog| fog.seen(ahead)),
                self.room.and_then(|(_, fog)| fog.seen(ahead)),
            ],
        };
        let room_eyes = self.room.map(|(camera, _)| camera.eyes(view.position));
        self.effects.draw(
            &mut frame.strips,
            (&self.lights, now),
            &mut self.strengths,
            (view, room_eyes),
            pixel,
            |from, to, near| {
                let outside = screens::out_of_wall(self.lighting.map, from, to);
                self.lighting.is_clear(from, outside, near)
                    && !self.screens.hide(from, to, near)
                    && !hides(from, to, near.max(CARRIER))
            },
        );
        // The nearest one gives the light: there is room for one.
        let near = |(muzzle, ..): &(Vec3, f64, usize)| muzzle.distance_squared(view.position);
        let shots = self.shots.iter();
        let nearest = shots.min_by(|a, b| near(a).total_cmp(&near(b)));
        let glare = |(place, shot, _): &(Vec3, f64, usize)| Glare {
            place: *place,
            radius: GLARE_RADIUS,
            strength: 1.0 - ((now - shot) / GLARE_TIME) as f32,
        };
        frame.glare = nearest.map(glare);
        frame.shining.extend(self.shots.iter().map(glare));
        for (muzzle, shot, kind) in &self.shots {
            if now - shot < FLASH_TIME {
                let half = size_of(FLASH_SIZE_OF_OTHERS, *shot);
                let look = (*kind, *shot, 1.0);
                self.flash(frame, view, (*muzzle, half), look, Space::Map);
            }
        }
    }

    /// Adds stars that fly past the eyes, so dense. Only the player sees them, no camera does.
    pub fn add_stars(&self, frame: &mut Frame, density: f32, view: &View, now: f64) {
        if let Some(material) = self.star {
            stars::draw(&mut frame.strips, material, &Eyes::new(view), density, now);
        }
    }

    /// Adds lamps that move, as bright as their style lets them be now.
    pub fn add_shines(&self, frame: &mut Frame, shines: impl Iterator<Item = Shine>) {
        frame.shines.extend(shines.map(|shine| Shine {
            strength: shine.strength * self.lighting.bright(shine.style),
            ..shine
        }));
    }

    /// Where a thing is that hangs on a point of another one. `None` if it does not, or if that one
    /// has no such point.
    /// shortcut: only one level, let it go down when a map hangs such things on each other.
    fn hang(&self, things: &[Placed], thing: usize, now: f64) -> Option<Affine3A> {
        let (holder, point) = things[thing].hangs?;
        let holder = things.iter().find(|thing| thing.id == holder)?;
        let (object, _) = self.objects.get(&holder.entity)?;
        let (number, seconds) = self.movement(object, holder, now);
        let model = self.models.models[number].as_ref()?;
        let place = DAffine3::from_rotation_translation(holder.turn, holder.origin).as_affine3a();
        let motion = model.motion.as_ref();
        let pose = motion.map(|motion| pose(object, holder, motion, place, seconds));
        model.point(place, point, pose.as_deref())
    }

    /// Adds what the hands do. Comes after [`Self::add_air`], for the same moment.
    pub fn add_hands(&mut self, frame: &mut Frame, held: InHands, view: &View, now: f64) {
        let arsenal = self.models.arsenal.clone();
        let weapon = &arsenal.weapons[held.weapon];
        let movement = &weapon.movements[held.movement];
        let (Some(number), Some(motion)) = (weapon.view, &movement.motion) else {
            return;
        };
        let turn = rotation(view.angles);
        let place = Affine3A::from_mat3_translation(turn, view.position);
        let pose = match &weapon.claws {
            Some(claws) => claws.on(motion, place, held.seconds, held.claws),
            None => motion.matrices(place, held.seconds),
        };
        if weapon.claws.is_some()
            && let Some(muzzle) = weapon.muzzle(motion, &pose)
        {
            self.add_pull(frame, view, muzzle.translation.into(), held.pulls, now);
        }
        // shortcut: the light of the place of the eyes, also for the end of a long barrel.
        let light = lit(&self.lighting, &mut self.light, HANDS, view.position);
        for (after, name, words) in &movement.events {
            let passed = held.seconds - after;
            if name != MUZZLE_FLASH || !(0.0..GLARE_TIME).contains(&passed) {
                continue;
            }
            let Some(muzzle) = weapon.muzzle(motion, &pose) else {
                continue;
            };
            let muzzle = Vec3::from(muzzle.translation);
            let glare = Glare {
                place: muzzle,
                radius: GLARE_RADIUS,
                strength: 1.0 - (passed / GLARE_TIME) as f32,
            };
            frame.glare = Some(glare);
            frame.shining.push(glare);
            if passed < FLASH_TIME {
                let shot = now - held.seconds;
                let half = size_of(FLASH_SIZE, shot);
                let is_combine = words.to_ascii_lowercase().starts_with(COMBINE);
                let look = (usize::from(is_combine), shot, 1.0);
                self.flash(frame, view, (muzzle, half), look, Space::Hands);
            }
        }
        frame.hands.push(Figure {
            look: (number, 0),
            instance: Instance {
                turn,
                origin: view.position,
                light,
                lit_at: Some(view.position),
                center: view.position,
                fade: None,
                is_clear: false,
            },
            paint: Paint::PLAIN,
            cube: materials::nearest(&self.cubemaps, view.position),
            pose: Some(pose),
            face: None,
            mouth: 1.0,
            is_distant: false,
            radius: 0.0,
        });
    }

    /// The light at the end of the gravity gun, and its beam to what it holds.
    fn add_pull(
        &self,
        frame: &mut Frame,
        view: &View,
        muzzle: Vec3,
        pulls: Option<DVec3>,
        now: f64,
    ) {
        let turn = rotation(view.angles);
        let eyes = Eyes::new(view);
        let strip = |material: usize, space: Space, opacity: f32| Strip {
            opacity,
            space,
            is_in_front: space == Space::Hands,
            ..Strip::new(material, muzzle)
        };
        let [core, beam] = self.pull;
        if let Some(core) = core {
            let (half, opacity) = if pulls.is_some() { PULLS } else { WAITS };
            frame.strips.picture(&eyes, muzzle, Vec2::splat(half));
            frame.strips.close(strip(core, Space::Hands, opacity));
        }
        if let Some((beam, end)) = beam.zip(pulls) {
            // The hands are seen through another camera than the map. shortcut: this is right for the
            // usual field of view.
            let own = turn.transpose() * (muzzle - view.position);
            let aside = own * Vec3::new(1.0, HANDS_IN_MAP, HANDS_IN_MAP);
            let start = view.position + turn * aside;
            let end = end.as_vec3();
            let shift = (now * BEAM_FLOWS).fract() as f32;
            let length = start.distance(end) / BEAM_REPEATS;
            frame
                .strips
                .line(&eyes, [start, end], BEAM_WIDTH, [shift, shift + length]);
            frame.strips.close(strip(beam, Space::Map, 1.0));
        }
    }

    /// Adds explosions: where, and since when. Comes after [`Self::add_air`], for the same moment.
    pub fn add_blasts(
        &mut self,
        frame: &mut Frame,
        blasts: impl Iterator<Item = (Vec3, f64)>,
        view: &View,
        now: f64,
    ) {
        for (place, since) in blasts {
            let passed = ((now - since) / BLAST_TIME) as f32;
            if !(0.0..1.0).contains(&passed) {
                continue;
            }
            let glare = Glare {
                place,
                radius: BLAST_RADIUS,
                strength: 1.0 - passed,
            };
            frame.glare = Some(glare);
            frame.shining.push(glare);
            let [least, most] = BLAST_SIZE;
            let half = (least + (most - least) * passed.sqrt()) / 2.0;
            // Higher and nearer to the eyes, or the floor and the wall behind it would cut it off.
            let way = view.position - place;
            let ahead = way.clamp_length_max(half.min(way.length() / 2.0));
            let ahead = ahead + Vec3::Z * half / 2.0;
            for n in 0..3 {
                let salt = f64::from(n) * 0.007;
                let look = (CLOUDS, since + salt, 1.0 - passed);
                self.flash(frame, view, (place + ahead, half), look, Space::Map);
            }
        }
    }

    /// Moves fire, smoke and all else that is made of particles on, once for a picture: `sources` is what
    /// sends them out now, and `eyes` those of the player.
    pub fn move_particles<'t>(
        &mut self,
        sources: impl Iterator<Item = Source<'t>>,
        eyes: Vec3,
        now: f64,
    ) {
        let lighting = &self.lighting;
        // As bright as the screen shows white there, on average from all sides.
        let light = |place: Vec3| {
            let cube = lighting.here(place).map(|light| light.cube);
            cube.map_or(Vec3::ONE, |cube| {
                let sum = cube.iter().map(|side| Vec3::from(*side)).sum::<Vec3>();
                (sum / 6.0).clamp(Vec3::ZERO, Vec3::ONE).powf(1.0 / 2.2)
            })
        };
        // Those that somebody has lit shine, if rays show it. Beside its own fires, whose numbers are those
        // of things, a map has lamps already: at 172 of 195 of them within 150 units.
        let shining = &mut self.burning;
        shining.clear();
        let sources = sources.inspect(|own| {
            let is_fire = [particles::THING, particles::SOMEBODY].contains(&own.effect);
            if is_fire && own.id > u64::from(u32::MAX) {
                // The place of a body is at its feet, that of a thing in its middle.
                let up = if own.body.is_some() { 40.0 } else { 10.0 };
                // All of its tongues together, never quite still.
                let flicker = share((now * FLAME_FLICKERS).floor(), 91);
                shining.push(Glare {
                    place: own.place.translation.as_vec3() + Vec3::Z * up,
                    radius: FLAME_RADIUS,
                    strength: 0.5 + 0.2 * flicker,
                });
            }
        });
        self.particles.advance(sources, eyes, now, light);
    }

    /// Adds the particles, and the light of fires. `is_seen` is the same as in [`Self::frame`]. Comes after
    /// [`Self::add_air`] too.
    pub fn add_particles(
        &self,
        frame: &mut Frame,
        view: &View,
        is_seen: impl Fn(Vec3, f32) -> bool,
    ) {
        let eyes = Eyes::new(view);
        frame.shining.extend(&self.burning);
        self.particles.draw(&mut frame.strips, &eyes, is_seen);
    }

    /// Adds the beams of snipers, from one end to the other one. Comes after [`Self::add_air`] too.
    pub fn add_beams(
        &self,
        frame: &mut Frame,
        beams: impl Iterator<Item = [Vec3; 2]>,
        view: &View,
        now: f64,
    ) {
        let Some(material) = self.beam else {
            return;
        };
        let eyes = Eyes::new(view);
        let shift = (now * BEAM_FLOWS).fract() as f32;
        for ends in beams {
            let length = ends[0].distance(ends[1]) / BEAM_REPEATS;
            let line = [shift, shift + length];
            frame.strips.line(&eyes, ends, SNIPER_BEAM_WIDTH, line);
            frame.strips.close(Strip::new(material, ends[1]));
        }
    }

    /// Adds what is seen around the balls of the AR2: where they are, and how fast. Comes after
    /// [`Self::add_air`] too.
    pub fn add_balls(
        &self,
        frame: &mut Frame,
        balls: impl Iterator<Item = (Vec3, Vec3)>,
        view: &View,
    ) {
        let eyes = Eyes::new(view);
        for (place, velocity) in balls {
            let strip = |material| Strip {
                // These pictures are not black around the light, but clear.
                is_added: false,
                ..Strip::new(material, place)
            };
            let [glow, trail] = self.ball;
            if let Some(trail) = trail {
                let end = place - velocity * BALL_TRAIL_TIME;
                let line = [place, end];
                frame.strips.line(&eyes, line, BALL_GLOW, [0.0, 1.0]);
                frame.strips.close(strip(trail));
            }
            if let Some(glow) = glow {
                let half = Vec2::splat(BALL_GLOW / 2.0);
                frame.strips.picture(&eyes, place, half);
                frame.strips.close(strip(glow));
            }
        }
    }

    /// Adds the light where the laser of the player meets something, for a picture of so many points. Comes after
    /// [`Self::add_air`] too.
    pub fn add_laser(&self, frame: &mut Frame, place: Vec3, view: &View, pixel: f32) {
        let Some(material) = self.laser else {
            return;
        };
        let eyes = Eyes::new(view);
        let least = LASER_POINTS * pixel * place.distance(view.position);
        let half = Vec2::splat(LASER_WIDTH.max(least) / 2.0);
        // It lies on the wall and is not cut by that.
        let place = place - (place - view.position).normalize_or_zero();
        frame.strips.picture(&eyes, place, half);
        frame.strips.close(Strip::new(material, place));
    }

    /// Adds the rings on the water behind a boat: where they are, and since when. Comes after
    /// [`Self::add_air`] too.
    pub fn add_wakes(&self, frame: &mut Frame, wakes: impl Iterator<Item = (Vec3, f64)>, now: f64) {
        if self.wakes.is_empty() {
            return;
        }
        for (place, since) in wakes {
            let gone = ((now - since) / WAKE_TIME) as f32;
            if !(0.0..1.0).contains(&gone) {
                continue;
            }
            let (sin, cos) = (share(since, 1) * std::f32::consts::TAU).sin_cos();
            let flat = Eyes {
                place: Vec3::ZERO,
                ahead: Vec3::NEG_Z,
                right: Vec3::new(cos, sin, 0.0),
                up: Vec3::new(-sin, cos, 0.0),
            };
            let [least, most] = WAKE_SIZES;
            let size = least + (most - least) * gone;
            // The newest lies above the others.
            let place = place + Vec3::Z * (2.0 - gone);
            frame.strips.picture(&flat, place, Vec2::splat(size / 2.0));
            frame.strips.close(Strip {
                opacity: WAKE_OPACITY * (1.0 - gone),
                is_added: false,
                // Water can be seen through.
                sticker: Some(true),
                ..Strip::new(
                    self.wakes[chance(since, 3) as usize % self.wakes.len()],
                    place,
                )
            });
        }
    }

    /// Adds what is seen of the gun of a boat: the ends of the barrels that fire, and the bullets on their ways,
    /// each since when. Comes after [`Self::add_air`] too.
    pub fn add_cannons(
        &self,
        frame: &mut Frame,
        flashes: impl Iterator<Item = (Vec3, f64)>,
        traces: impl Iterator<Item = ([Vec3; 2], f64)>,
        view: &View,
        now: f64,
    ) {
        for (muzzle, since) in flashes {
            let half = size_of(FLASH_SIZE_OF_OTHERS, since);
            self.flash(frame, view, (muzzle, half), (0, since, 1.0), Space::Map);
        }
        let Some(material) = self.trace else {
            return;
        };
        let eyes = Eyes::new(view);
        for ([from, to], since) in traces {
            let far = from.distance(to);
            let head = (now - since) as f32 * TRACE_SPEED;
            let tail = (head - TRACE_LENGTH).max(0.0);
            if head <= 0.0 || tail >= far {
                continue;
            }
            let along = (to - from) / far;
            let ends = [tail, head.min(far)].map(|way| from + along * way);
            frame.strips.line(&eyes, ends, TRACE_WIDTH, [0.0, 1.0]);
            frame
                .strips
                .close(Strip::new(material, ends[0].midpoint(ends[1])));
        }
    }

    /// One of the pictures of a shot. `half` is half of its size, `kind` whose shot it is, `since` when it
    /// began, and `opacity` how much of it there is.
    fn flash(
        &self,
        frame: &mut Frame,
        view: &View,
        (muzzle, half): (Vec3, f32),
        (kind, since, opacity): (usize, f64, f32),
        space: Space,
    ) {
        let pictures = &self.flashes[kind];
        if pictures.is_empty() {
            return;
        }
        let (sin, cos) = (share(since, 1) * std::f32::consts::TAU).sin_cos();
        let turn = rotation(view.angles);
        let (right, up) = (-turn.y_axis, turn.z_axis);
        let eyes = Eyes {
            place: view.position,
            ahead: turn.x_axis,
            right: right * cos + up * sin,
            up: up * cos - right * sin,
        };
        frame.strips.picture(&eyes, muzzle, Vec2::splat(half));
        frame.strips.close(Strip {
            opacity,
            space,
            is_in_front: space == Space::Hands,
            ..Strip::new(pictures[chance(since, 3) as usize % pictures.len()], muzzle)
        });
    }

    /// Which model shows what a thing does now, and for how many seconds it does so.
    ///
    /// No description tells what comes after a movement that ends, so this is a decision of the
    /// engine: the one for idle times, if a signal has named one, and otherwise the thing stays as
    /// it is then.
    fn movement(&self, object: &Object, thing: &Placed, now: f64) -> (usize, f64) {
        let find = |(name, since): (&str, f64)| {
            let mut all = object.movements.iter();
            let (_, number) = all.find(|(own, _)| own == name.as_bytes())?;
            Some((*number, since))
        };
        let told = thing.movement.and_then(find);
        let idle = thing.idle_movement.and_then(find);
        match (told, idle) {
            (Some((number, since)), idle) => {
                let motion = |number: usize| self.models.models[number].as_ref()?.motion.as_ref();
                let end = since
                    + motion(number)
                        .map_or(Some(0.0), |m| m.length())
                        .unwrap_or(f64::INFINITY);
                match idle {
                    Some((idle, since)) if now >= end => (idle, now - end.max(since)),
                    _ => (number, now - since),
                }
            }
            (None, Some((number, since))) => (number, now - since),
            (None, None) => (object.model, now - thing.since),
        }
    }
}

/// Half of the size of the picture of a shot.
fn size_of([least, most]: [f32; 2], since: f64) -> f32 {
    (least + (most - least) * share(since, 2)) / 2.0
}

fn pose(
    object: &Object,
    thing: &Placed,
    motion: &Motion,
    place: Affine3A,
    seconds: f64,
) -> Vec<Matrix> {
    match object.acts.as_ref().zip(thing.stance.as_ref()) {
        Some((acts, stance)) => {
            let dials = (&object.dials[..], &thing.dials[..]);
            acts.pose(motion, place, seconds, stance, dials)
        }
        None if !thing.dials.is_empty() => {
            dialed(motion, place, seconds, &object.dials, &thing.dials)
        }
        None => motion.matrices(place, seconds),
    }
}

/// The light for a thing whose light is taken from `point`. Where the map has none it keeps the one
/// that it had.
fn lit(
    lighting: &Lighting,
    known: &mut HashMap<u32, (Vec3, Light)>,
    id: u32,
    point: Vec3,
) -> Light {
    let light = match known.get(&id) {
        Some((before, light)) if *before == point => return *light,
        Some((_, light)) => lighting.here(point).unwrap_or(*light),
        None => lighting.at(point),
    };
    if !lighting.is_tired() {
        known.insert(id, (point, light));
    }
    light
}
