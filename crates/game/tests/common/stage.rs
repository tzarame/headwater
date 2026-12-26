//! People on a small stage: posts with the times of their movements, without any model.
#![allow(dead_code)]

use std::collections::HashMap;

use glam::DVec3;
use headwater_formats::bsp::Map;
use headwater_formats::graph::Graph;
use headwater_formats::scenes::Scenes;
use headwater_test_game::map_of_boxes;
use headwater_test_game::scenes::{SceneFile, scene, scenes_image};
use headwater_world::objects::{RUN, SHOVE, SWING, WALK};
use headwater_world::timing::{Build, Leg, Pace, Timing};

use crate::common::{self, Boxes, Play, text};

pub type Pairs = Vec<(&'static str, &'static str)>;

pub const FAR: [f64; 3] = [-500.0, 0.0, 0.0];

pub fn auto(signals: &[&'static str]) -> Pairs {
    let signals = signals.iter().map(|signal| ("OnMapSpawn", *signal));
    [("classname", "logic_auto")]
        .into_iter()
        .chain(signals)
        .collect()
}

/// A scene called `scene` whose times are in the file `a`.
pub fn scene_entity(more: &[(&'static str, &'static str)]) -> Pairs {
    let mut pairs = vec![
        ("classname", "logic_choreographed_scene"),
        ("targetname", "scene"),
        ("SceneFile", "scenes/a.vcd"),
    ];
    pairs.extend(more);
    pairs
}

/// Whoever plays it walks there and waves. `more` can want something else.
pub fn script(
    name: &'static str,
    who: &'static str,
    origin: &'static str,
    more: &[(&'static str, &'static str)],
) -> Pairs {
    let mut pairs = vec![
        ("classname", "scripted_sequence"),
        ("targetname", name),
        ("m_iszEntity", who),
        ("origin", origin),
        ("OnBeginSequence", "log,Begin,,0,-1"),
        ("OnEndSequence", "log,End,,0,-1"),
    ];
    pairs.extend(more);
    for (key, value) in [("m_iszPlay", "Wave"), ("m_fMoveTo", "1")] {
        if more.iter().all(|(own, _)| *own != key) {
            pairs.push((key, value));
        }
    }
    pairs
}

pub fn citizen(name: &'static str, origin: &'static str) -> Pairs {
    vec![
        ("classname", "npc_citizen"),
        ("targetname", name),
        ("origin", origin),
    ]
}

/// Everybody is a post 70 high, walks 100 units in a second and waves for one and a half.
pub struct Stage {
    /// Of the map.
    pub name: &'static str,
    pub feet: [f64; 3],
    pub walls: Boxes,
    pub models: Vec<Boxes>,
    pub scene: SceneFile,
    pub can_walk: bool,
    /// They have models that can show several things at once.
    pub can_act: bool,
    pub graph: Option<Graph>,
}

/// Where the eyes and the mouth of everybody are.
pub const EYES: DVec3 = DVec3::new(4.0, 0.0, 60.0);
pub const MOUTH: DVec3 = DVec3::new(4.0, 0.0, 55.0);

impl Default for Stage {
    fn default() -> Self {
        Self {
            name: "",
            feet: FAR,
            walls: Vec::new(),
            models: Vec::new(),
            scene: scene("scenes\\a.vcd", 3000, &[], None),
            can_walk: true,
            can_act: false,
            graph: None,
        }
    }
}

/// A sequence that takes a second and carries one 30 units ahead and a quarter to the left.
fn push() -> Pace {
    Pace {
        seconds: 1.0,
        fades: [0.2; 2],
        path: vec![Leg {
            until: 1.0,
            speeds: [1.0; 2],
            place: DVec3::X * 30.0,
            turn: 90.0,
        }],
        ..Pace::default()
    }
}

/// A blow that hits after 0.37 of its 0.8 seconds.
fn swing() -> Pace {
    Pace {
        seconds: 0.8,
        hits: vec![0.37 / 0.8],
        ..Pace::default()
    }
}

/// A push that comes after 0.37 seconds.
fn shove() -> Pace {
    Pace {
        seconds: 1.0,
        hits: vec![0.37],
        ..Pace::default()
    }
}

/// After one and a half of two seconds something is in the hand.
fn take() -> Pace {
    Pace {
        seconds: 2.0,
        gets: Some(0.75),
        ..Pace::default()
    }
}

/// A movement of a second that does something.
fn tell() -> Pace {
    Pace {
        seconds: 1.0,
        signals: vec![(0.25, 1), (1.0, 2)],
        sounds: vec![(0.0, "test.step".to_owned()), (0.5, "test.bang".to_owned())],
        ..Pace::default()
    }
}

impl Stage {
    pub fn play(self, entities: &[Pairs]) -> Play {
        let mut play = Play::with_map(self.map(entities), self.feet, common::people, true);
        play.game.timing = self.timing(entities);
        play
    }

    pub fn map(&self, entities: &[Pairs]) -> Map {
        let entities: Vec<_> = entities.iter().map(Vec::as_slice).collect();
        let mut models = vec![self.walls.clone()];
        models[0].push(common::floor());
        models.extend(self.models.iter().cloned());
        let file = map_of_boxes(&models, &text(&entities));
        let mut map = Map::read(&file.encode()).unwrap();
        map.name = self.name.to_owned();
        map
    }

    pub fn timing(self, entities: &[Pairs]) -> Timing {
        let mut timing = Timing::default();
        let pace = |seconds, loops, speed| Pace {
            seconds,
            loops,
            speed,
            fades: [0.2; 2],
            ..Pace::default()
        };
        let movements = HashMap::from([
            ("wave".to_owned(), pace(1.5, false, 0.0)),
            ("sit".to_owned(), pace(1.0, true, 0.0)),
            ("run".to_owned(), pace(0.5, true, 200.0)),
            (RUN.to_owned(), pace(0.5, true, 200.0)),
            ("push".to_owned(), push()),
            ("shove".to_owned(), push()),
            ("tell".to_owned(), tell()),
            (SHOVE.to_owned(), shove()),
            ("take".to_owned(), take()),
            (SWING.to_owned(), swing()),
        ]);
        let walk = HashMap::from([(WALK.to_owned(), pace(1.0, true, 100.0))]);
        let scenes = Scenes::read(scenes_image(&[self.scene])).unwrap();
        for (number, pairs) in (1..).zip(entities) {
            let value = |wanted: &str| pairs.iter().find(|(key, _)| *key == wanted).map(|p| p.1);
            if let Some(path) = value("SceneFile") {
                let scene = scenes.get(path.as_bytes()).unwrap();
                let scene = scene.map(|scene| (number, scene.into()));
                timing.scenes.extend(scene);
            }
            let mut own = movements.clone();
            own.extend(walk.clone().into_iter().filter(|_| self.can_walk));
            own.extend(walk.get(WALK).map(|pace| ("walk".to_owned(), pace.clone())));
            timing.movements.insert(number, own);
            if self.can_act && value("classname").is_some_and(|class| class.starts_with("npc_")) {
                let build = Build {
                    eyes: EYES,
                    mouth: MOUTH,
                    ..Build::default()
                };
                timing.people.insert(number, build);
            }
        }
        timing.graph = self.graph;
        timing
    }
}
