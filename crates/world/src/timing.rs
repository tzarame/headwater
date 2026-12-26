//! How long scenes and movements take. The logic of a map has to wait for them, but the map itself
//! does not tell. Rules: `docs/behaviour/map-logic.md`, sections 5.3 and 6, and `docs/behaviour/acting.md`.

use std::collections::HashMap;
use std::rc::Rc;

use glam::{Affine3A, DAffine3, DQuat, DVec2, DVec3, Vec3};
use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::bsp::Map;
use headwater_formats::graph::{Graph, Wild};
use headwater_formats::model::{Event, Stretch};
pub use headwater_formats::scenes::Scene;
use headwater_formats::scenes::Scenes;
use headwater_formats::talker::Rules;

use crate::acting::{Act, Acts, Stance, Track};
use crate::arms::MUZZLE;
use crate::credits::Credits;
use crate::enemies;
use crate::limp::Ragdoll;
use crate::models::Models;
use crate::objects::{LIES, SOLID_BODIES};
use crate::occupations::Occupations;
use crate::pose::{Matrix, Motion};
use crate::radio::Radio;
use crate::talk;

pub const SCENE: &str = "logic_choreographed_scene";

const SCENES: &str = "scenes/scenes.image";
/// That of the game has 1 MB.
const MAX_SCENES: u64 = 256 << 20;
/// As many nodes and links as are read need 3 MB.
const MAX_GRAPH: u64 = 4 << 20;

#[derive(Default)]
pub struct Timing {
    /// By number of the entity. Those that the game does not have are missing.
    pub scenes: HashMap<usize, Rc<Scene>>,
    /// By number of the entity: the movements that signals, scripts and scenes can ask for, by their
    /// names in lower case.
    pub movements: HashMap<usize, HashMap<String, Pace>>,
    /// The ways that people know here. `None` if the game has none for the map.
    pub graph: Option<Graph>,
    /// The same for those who fly.
    pub air: Option<Graph>,
    /// The same for those who leap and climb, if the map has any of them.
    pub wild: Option<Wild>,
    /// What people can be busy with.
    pub occupations: Occupations,
    pub talk: Rc<Rules>,
    /// The own rules of each `env_speaker`, by number of its entity.
    pub speakers: HashMap<usize, Rc<Rules>>,
    /// If the map shows them and the game has them.
    pub credits: Option<Credits>,
    /// By number of the entity: people who can act.
    pub people: HashMap<usize, Build>,
    /// By number of the entity, for everything with a model.
    pub bodies: HashMap<usize, Body>,
    /// What soldiers and policemen say to each other.
    pub radio: Radio,
    pub warnings: Vec<String>,
}

/// Where the eyes and the mouth of somebody are who stands, and more, all in their own space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Build {
    pub eyes: DVec3,
    pub mouth: DVec3,
    /// The end of the barrel of the gun in the hand, standing and crouched. `None` for whoever does
    /// not aim.
    pub muzzles: Option<[DVec3; 2]>,
    /// What stops others and bullets when it hides, crouched. `None`: the same as always.
    pub hidden: Option<Rc<Vec<Vec<DVec3>>>>,
}

/// Something that others can hang on, and that can hold something.
#[derive(Default)]
pub struct Body {
    motion: Option<Rc<Motion>>,
    acts: Option<Rc<Acts>>,
    /// The bone and the place there, by name in lower case. Without a `motion` the place is that in
    /// the model.
    points: HashMap<String, (usize, Affine3A)>,
    /// Classes in lower case that have a model and fit into the hand.
    pub holds: Vec<String>,
    /// What it falls into, if it can fall.
    pub ragdoll: Option<Rc<Ragdoll>>,
    /// Where its bones are in the space of the model, if nothing but falling moves them.
    lies: Vec<Affine3A>,
}

impl Body {
    pub fn has_point(&self, name: &str) -> bool {
        self.points.contains_key(name)
    }

    /// Where a point is that it has, if it stands at `place` and is there for so many seconds.
    /// shortcut: a prop with several movements is taken as it is at the start. Ask for the one that
    /// it shows when a map creates something on a prop that moves.
    pub fn point(
        &self,
        name: &str,
        place: DAffine3,
        seconds: f64,
        stance: Option<&Stance>,
    ) -> Option<DAffine3> {
        let (bone, own) = self.points.get(name)?;
        let Some(motion) = &self.motion else {
            return Some(place * widened(*own));
        };
        let (shift, pose) = self.pose(motion, place, seconds, stance);
        Some(shift * widened(motion.bone(*bone, &pose) * *own))
    }

    /// Where all bones are then.
    pub fn bones(&self, place: DAffine3, seconds: f64, stance: Option<&Stance>) -> Vec<DAffine3> {
        let Some(motion) = self.motion.as_ref().filter(|_| self.lies.is_empty()) else {
            return self.lies.iter().map(|own| place * widened(*own)).collect();
        };
        let (shift, pose) = self.pose(motion, place, seconds, stance);
        let bones = (0..motion.bones()).map(|bone| shift * widened(motion.bone(bone, &pose)));
        bones.collect()
    }

    /// See [`Ragdoll::carried`].
    pub fn carried(&self, ragdoll: &Ragdoll, places: &[DAffine3]) -> Vec<(usize, DAffine3)> {
        let bones = self.motion.iter().flat_map(|motion| &motion.bones);
        let parents: Vec<_> = bones.map(|bone| bone.parent).collect();
        ragdoll.carried(&parents, places)
    }

    /// Where its bones are if those that another body has too are where these are there. The others keep
    /// their places against them. `None` if there are none, or if this one cannot fall.
    pub fn like(&self, other: &Self, places: &[DAffine3]) -> Option<Vec<DAffine3>> {
        let names = |body: &Self| -> Vec<Vec<u8>> {
            let bones = body.motion.iter().flat_map(|motion| &motion.bones);
            bones.map(|bone| bone.name.clone()).collect()
        };
        let (own, others) = (names(self), names(other));
        let there = own.iter().map(|name| {
            let number = others.iter().position(|other| other == name)?;
            places.get(number).copied()
        });
        let there: Vec<_> = there.collect();
        let first = there.iter().position(Option::is_some)?;
        let rest = |bone: usize| Some(widened(*self.lies.get(bone)?));
        let shift = there[first]? * rest(first)?.inverse();
        let bones = there.into_iter().enumerate();
        bones
            .map(|(bone, place)| place.or_else(|| Some(shift * rest(bone)?)))
            .collect()
    }

    /// The matrices of the bones, and the shift that they still need.
    fn pose(
        &self,
        motion: &Motion,
        place: DAffine3,
        seconds: f64,
        stance: Option<&Stance>,
    ) -> (DAffine3, Vec<Matrix>) {
        // The numbers of a pose are small enough only near the middle of a map.
        let shift = DAffine3::from_translation(place.translation);
        let turn = (shift.inverse() * place).as_affine3a();
        let stance = stance.map(|stance| Stance {
            looks: Vec::new(),
            ..stance.clone()
        });
        let pose = match self.acts.as_ref().zip(stance.as_ref()) {
            Some((acts, stance)) => acts.pose(motion, turn, seconds, stance, (&[], &[])),
            None => motion.matrices(turn, seconds),
        };
        (shift, pose)
    }
}

fn widened(place: Affine3A) -> DAffine3 {
    let (scale, turn, shift) = place.to_scale_rotation_translation();
    DAffine3::from_scale_rotation_translation(scale.into(), turn.as_dquat(), shift.into())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pace {
    /// From the first to the last frame, whether it starts again then or not.
    pub seconds: f64,
    pub loops: bool,
    /// Units in a second at which the feet do not slide. 0 for what stays in its place.
    pub speed: f64,
    /// The same with its direction for somebody who does not look where the way leads: evenly from
    /// -180 to 180 degrees. Empty if there is only the walk ahead.
    pub sideways: Vec<DVec2>,
    /// With which part of its circle somebody who has stood begins to walk.
    pub first_step: f64,
    /// Seconds to appear and to go.
    pub fades: [f64; 2],
    /// How it moves whoever shows it. Empty if it does not.
    pub path: Vec<Leg>,
    /// Numbers for the script that wants it, with the share of the time that has passed then.
    pub signals: Vec<(f64, u8)>,
    /// When somebody who strikes with it hits, the same way.
    pub hits: Vec<f64>,
    /// When somebody who opens a package has it in the hand, the same way.
    pub gets: Option<f64>,
    /// Names of sounds that it makes, the same way.
    pub sounds: Vec<(f64, String)>,
    /// Names of everything else that happens, the same way.
    pub events: Vec<(f64, String)>,
    /// What stops the player when it is over, in the space of the thing. `None` if that stays as
    /// it was.
    pub bodies: Option<Rc<Vec<Vec<DVec3>>>>,
}

/// A part of the way of a movement (`docs/formats/animation.md`, 4.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    /// Which share of the whole time has passed at its end.
    pub until: f64,
    /// At its start and at its end.
    pub speeds: [f64; 2],
    /// Where one stands at its end, and how far one has turned to the left, in degrees.
    pub place: DVec3,
    pub turn: f64,
}

impl Pace {
    /// Where a movement ends that is shown once. The next moment would be its start again.
    pub const END: f64 = 1.0 - 1e-9;

    /// Whether something that happens at this share of the time does so between two moments, both in
    /// circles since the start.
    pub fn is_due(time: f64, [before, now]: [f64; 2]) -> bool {
        let time = time.min(Self::END);
        // What happens at the start belongs to the first step.
        let first = if before == 0.0 { -1.0 } else { before };
        let is_due = |circle: f64| (first < time + circle) && time + circle <= now;
        is_due(now.floor()) || is_due(before.floor())
    }

    /// Units in a second for somebody whose way leads so many degrees to the left of the look.
    pub fn speed_to(&self, side: f64) -> f64 {
        let [_, _, ..] = self.sideways[..] else {
            return self.speed;
        };
        let last = self.sideways.len() - 1;
        let place = ((side + 180.0) / 360.0).clamp(0.0, 1.0) * last as f64;
        let column = (place as usize).min(last - 1);
        let [a, b] = [0, 1].map(|n| self.sideways[column + n]);
        a.lerp(b, place - column as f64).length()
    }

    /// How far one gets from one moment to a later one, both in circles since the start.
    pub fn between(&self, before: f64, now: f64) -> DAffine3 {
        let back = self.along(before.fract()).inverse();
        let ahead = self.along(now.fract());
        if before.floor() == now.floor() {
            back * ahead
        } else {
            back * self.along(1.0) * ahead
        }
    }

    /// Where one stands, against the start, when this share of the time has passed.
    pub fn along(&self, time: f64) -> DAffine3 {
        let done = self.path.iter().take_while(|leg| leg.until <= time);
        let done = done.count();
        let (mut place, mut turn, mut from) = (DVec3::ZERO, 0.0, 0.0);
        if let Some(before) = done.checked_sub(1).map(|n| self.path[n]) {
            (place, turn, from) = (before.place, before.turn, before.until);
        }
        if let Some(leg) = self.path.get(done) {
            let share = ((time - from) / (leg.until - from)).max(0.0);
            let [first, last] = leg.speeds;
            let whole = first.midpoint(last);
            let way = first * share + (last - first) * share * share / 2.0;
            let way = if whole == 0.0 { share } else { way / whole };
            place = place.lerp(leg.place, way);
            // This one grows evenly.
            turn += (leg.turn - turn) * share;
        }
        DAffine3::from_rotation_translation(DQuat::from_rotation_z(turn.to_radians()), place)
    }
}

impl Timing {
    pub fn load(game: &Game, map: &Map, models: &Models) -> Self {
        let mut timing = Self {
            scenes: models.scenes.clone(),
            occupations: models.occupations.clone(),
            talk: Rc::new(talk::load(game)),
            speakers: talk::speakers(game, map),
            credits: (map.entities.iter())
                .any(|entity| entity.class().eq_ignore_ascii_case(b"env_credits"))
                .then(|| Credits::load(game))
                .flatten(),
            warnings: models.scene_warnings.clone(),
            ..Self::default()
        };
        timing.load_graph(game, map);
        timing.radio = Radio::load(game, map, &mut timing.warnings);
        // By number of the model.
        let mut ragdolls: HashMap<usize, Option<Rc<Ragdoll>>> = HashMap::new();
        for object in &models.objects {
            let model = models.models[object.model].as_ref();
            if let Some(model) = model {
                let points = model.points().map(|(name, (bone, own))| {
                    let at_rest = || model.bone(Affine3A::IDENTITY, bone, None) * own;
                    let is_moving = model.motion.is_some();
                    let own = if is_moving { own } else { at_rest() };
                    (name.to_owned(), (bone, own))
                });
                let entity = &map.entities[object.entity];
                let lies = entity.class().eq_ignore_ascii_case(LIES);
                let falls = lies || enemies::is_fighter(entity);
                let ragdoll = || model.ragdoll(&models.tables).map(Rc::new);
                let ragdoll = falls.then(|| ragdolls.entry(object.model).or_insert_with(ragdoll));
                let body = Body {
                    ragdoll: ragdoll.cloned().flatten(),
                    lies: model.places().filter(|_| lies).collect(),
                    points: points.collect(),
                    motion: model.motion.clone(),
                    acts: object.acts.clone(),
                    holds: object.held.iter().map(|(class, _)| class.clone()).collect(),
                };
                timing.bodies.insert(object.entity, body);
            }
            if let Some(acts) = &object.acts
                && let Some(motion) = model.and_then(|model| model.motion.as_ref())
            {
                let point = |point: Option<Vec3>| point.unwrap_or(Vec3::ZERO).as_dvec3();
                let [eyes, mouth] = acts.standing_points(motion);
                let mut build = Build {
                    eyes: point(eyes),
                    mouth: point(mouth.or(eyes)),
                    ..Build::default()
                };
                let weapon = map.entities[object.entity].get("additionalequipment");
                let mut aims = enemies::AIMS.iter();
                let who = enemies::fighter(&map.entities[object.entity]);
                let aim = aims.find(|aim| {
                    who == aim.who
                        && weapon.is_some_and(|own| own.eq_ignore_ascii_case(aim.weapon.as_bytes()))
                });
                if let Some((aim, model)) = aim.zip(model) {
                    let mut held = object.held.iter();
                    let held = held.find(|(class, _)| class == aim.weapon);
                    let muzzle = |movement: &str| {
                        let (_, held) = held.as_ref()?;
                        let weapon = models.models[held.model].as_ref()?;
                        let hand = acts.end_of(motion, movement)?[held.bone];
                        let muzzle = weapon.point(hand * held.grip, MUZZLE, None)?;
                        Some(Vec3::from(muzzle.translation).as_dvec3())
                    };
                    let [standing, low] = aim.movements.map(muzzle);
                    build.muzzles = standing.zip(low).map(|(standing, low)| [standing, low]);
                    let bones = acts.end_of(motion, aim.hides);
                    let hidden = bones.and_then(|bones| model.bodies_with(&bones));
                    build.hidden = hidden.map(|bodies| corners_of(&bodies).into());
                }
                timing.people.insert(object.entity, build);
                let named = acts.named.iter();
                let paces = named.map(|(name, own)| {
                    let mut pace = Pace::of(&own.act);
                    if !pace.sideways.is_empty() && pace.seconds > 0.0 {
                        let first = acts.first_step(own, motion, pace.speed as f32);
                        pace.first_step = first.into();
                    }
                    (name.clone(), pace)
                });
                timing.movements.insert(object.entity, paces.collect());
                continue;
            }
            let movements = object.movements.iter().map(|(name, number)| {
                let model = models.models[*number].as_ref();
                let motion = model.and_then(|model| model.motion.as_ref());
                let bodies = model.and_then(|model| model.last_bodies.as_ref());
                let bodies = bodies.filter(|_| object.solid == SOLID_BODIES);
                let pace = Pace {
                    bodies: bodies.map(|bodies| corners_of(bodies).into()),
                    seconds: motion.map_or(0.0, |motion| usable(motion.round())),
                    loops: motion.is_some_and(|motion| motion.length().is_none()),
                    speed: motion.map_or(0.0, |motion| usable(motion.speed())),
                    ..motion.map_or_else(Pace::default, |motion| {
                        let clip = &motion.clip;
                        Pace::moves(&clip.stretches, motion.frames(), &clip.events)
                    })
                };
                (String::from_utf8_lossy(name).into_owned(), pace)
            });
            let movements: HashMap<_, _> = movements.collect();
            if !movements.is_empty() {
                timing.movements.insert(object.entity, movements);
            }
        }
        timing
    }

    fn load_graph(&mut self, game: &Game, map: &Map) {
        let name = format!("maps/graphs/{}.ain", map.name);
        let file = GamePath::new(&name);
        let file = file.and_then(|path| crate::models::read(game, &path, MAX_GRAPH));
        let graph = match file {
            Ok(None) => return,
            Ok(Some(file)) => {
                self.air = Graph::read_air(&file.data).ok();
                let mut entities = map.entities.iter();
                if entities.any(enemies::climbs) {
                    self.wild = Wild::read(&file.data).ok();
                }
                Graph::read(&file.data)
            }
            Err(reason) => Err(reason),
        };
        match graph {
            Ok(graph) => self.graph = Some(graph),
            Err(reason) => {
                let warning = format!("{name}: {reason}; people only walk straight ahead");
                self.warnings.push(warning);
            }
        }
    }
}

fn corners_of(bodies: &[Vec<[f32; 3]>]) -> Vec<Vec<DVec3>> {
    let corner = |corner: &[f32; 3]| Vec3::from(*corner).as_dvec3();
    let bodies = bodies.iter();
    bodies
        .map(|body| body.iter().map(corner).collect())
        .collect()
}

/// Damaged movements can last for ever, or stand still.
fn usable(number: f64) -> f64 {
    if number.is_finite() { number } else { 0.0 }
}

impl Pace {
    fn of(act: &Act) -> Self {
        let main = &act.columns[act.main];
        let speed = |track: &Track| {
            let end = track.stretches.last();
            let end = end.map_or(Vec3::ZERO, |end| end.place.into()).as_dvec3();
            let speed = end.truncate() / track.seconds();
            if speed.is_finite() {
                speed
            } else {
                DVec2::ZERO
            }
        };
        // Everything else about directions of a walk is only known for a full circle.
        let is_round = act.range == [-180.0, 180.0] && act.columns.len() > 1;
        let sideways = act.columns.iter().filter(|_| is_round).map(speed);
        Self {
            seconds: usable(main.seconds()),
            loops: act.loops,
            speed: speed(main).length(),
            sideways: sideways.collect(),
            first_step: 0.0,
            fades: act.fades.map(f64::from),
            ..Self::moves(&main.stretches, main.frames, &act.events)
        }
    }

    /// Only the way of a movement of so many frames, and what happens there.
    fn moves(stretches: &[Stretch], frames: usize, events: &[Event]) -> Self {
        let last = (frames - 1).max(1) as f64;
        let leg = |stretch: &Stretch| Leg {
            until: stretch.frame as f64 / last,
            speeds: stretch.speeds.map(f64::from),
            place: Vec3::from(stretch.place).as_dvec3(),
            turn: stretch.turn.into(),
        };
        let mut pace = Self {
            path: stretches.iter().map(leg).collect(),
            ..Self::default()
        };
        // The first two are described (`animation.md`, 4.9). What the others mean is up to whoever
        // looks for them.
        for event in events {
            let time = f64::from(event.share);
            let words = event.text.trim();
            match event.name.as_str() {
                "1003" => {
                    let number = words.parse().ok().filter(|number| (1..=8).contains(number));
                    pace.signals.extend(number.map(|number| (time, number)));
                }
                "3001" | "ae_metropolice_shove" => pace.hits.push(time),
                "ae_citizen_get_package" => pace.gets = Some(time),
                "1004" | "ae_cl_playsound" if !words.is_empty() => {
                    pace.sounds.push((time, words.to_ascii_lowercase()));
                }
                // People take something into the hand and throw it, and this is its name.
                name @ ("2040" | "2041") => {
                    let words = words.to_ascii_lowercase();
                    pace.events.push((time, format!("{name} {words}")));
                }
                name => pace.events.push((time, name.to_owned())),
            }
        }
        pace
    }
}

/// The scenes that a map plays, by number of their entity, and what is wrong with others.
pub(crate) fn load_scenes(game: &Game, map: &Map) -> (HashMap<usize, Rc<Scene>>, Vec<String>) {
    let entities = map.entities.iter().enumerate();
    let wanted = entities.filter(|(_, e)| e.class().eq_ignore_ascii_case(SCENE.as_bytes()));
    let wanted: Vec<_> = wanted.collect();
    let (mut found, mut warnings) = (HashMap::new(), Vec::new());
    if wanted.is_empty() {
        return (found, warnings);
    }
    let scenes = match game.load(SCENES, MAX_SCENES).and_then(Scenes::read) {
        Ok(scenes) => scenes,
        Err(reason) => {
            let warning = format!("{SCENES}: {reason}; all scenes end as soon as they begin");
            return (found, vec![warning]);
        }
    };
    for (number, entity) in wanted {
        let path = entity.get("SceneFile").unwrap_or_default();
        let (reason, what) = match scenes.get(path) {
            Ok(Some(scene)) => {
                let damage = scene.damage.clone();
                found.insert(number, Rc::new(scene));
                match damage {
                    Some(damage) => (damage, "nobody acts in it"),
                    None => continue,
                }
            }
            Ok(None) => ("it is not found".to_owned(), "it ends as soon as it begins"),
            Err(reason) => (reason, "it ends as soon as it begins"),
        };
        let path = headwater_formats::printable(path);
        warnings.push(format!("scene {path}: {reason}; {what}"));
    }
    (found, warnings)
}

#[cfg(test)]
mod tests {
    use super::Pace;

    /// How often something happens at this share of a movement of ten steps.
    fn count(time: f64, steps: usize, repeats: bool) -> usize {
        let at = |step: usize| {
            let circles = step as f64 / 10.0;
            if repeats {
                circles
            } else {
                circles.min(Pace::END)
            }
        };
        let is_due = |step: &usize| Pace::is_due(time, [at(*step), at(step + 1)]);
        (0..steps).filter(is_due).count()
    }

    #[test]
    fn everything_in_a_movement_happens_once_in_a_round() {
        for time in [0.0, 0.05, 0.5, 0.999, 1.0] {
            assert_eq!(count(time, 25, false), 1, "{time}");
        }
        for time in [0.05, 0.5, 0.95] {
            assert_eq!(count(time, 30, true), 3, "{time}");
        }
    }
}
