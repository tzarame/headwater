//! A small map with a player in it. Everything is told by the notes about signals.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::rc::Rc;

use glam::{DVec3, dvec3};
use headwater_formats::bsp::{Entity, Map};
use headwater_game::{Game, Jump, Placed, add_company};
use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_test_game::{MapFile, map_of_boxes};
use headwater_world::keep::{Writer, differences};
use headwater_world::models::Models;
use headwater_world::placement;
use headwater_world::solid::{EntityShape, Solids};

pub type Boxes = Vec<[[f64; 3]; 2]>;

pub const IDLE: Controls = Controls {
    walk: [0.0; 2],
    is_fast: false,
    jump: false,
    crouch: false,
    up: 0.0,
    look: [0.0; 2],
};

pub fn walk(yaw: f32) -> Controls {
    look(0.0, yaw, 1.0)
}

pub fn look(pitch: f32, yaw: f32, forward: f32) -> Controls {
    Controls {
        walk: [forward, 0.0],
        look: [pitch, yaw],
        ..IDLE
    }
}

pub fn floor() -> [[f64; 3]; 2] {
    [[-2000.0, -2000.0, -16.0], [2000.0, 2000.0, 0.0]]
}

/// People without a file of a model: each entity of a class `npc_…` gets a body.
pub fn people(map: &Map) -> Vec<EntityShape> {
    let all = map.entities.iter().enumerate();
    let people = all.filter(|(_, entity)| {
        let class = entity.class();
        class.starts_with(b"npc_") && !class.ends_with(b"maker") || class == b"generic_actor"
    });
    people
        .map(|(entity, text)| EntityShape {
            entity,
            pieces: vec![(0..8).map(corner_of_a_person).collect()],
            place: placement::exact(text),
            is_solid: true,
            stands: true,
        })
        .collect()
}

pub fn corner_of_a_person(n: usize) -> DVec3 {
    let pick = |axis: usize, low: f64, high: f64| if n >> axis & 1 == 0 { low } else { high };
    DVec3::new(pick(0, -8.0, 8.0), pick(1, -8.0, 8.0), pick(2, 0.0, 70.0))
}

pub struct Play {
    pub game: Game,
    pub player: Player,
    pub jumps: Vec<Jump>,
    notes: Vec<String>,
    /// What the game was made from, to make it again from a save.
    origin: Option<(Rc<Map>, Solids)>,
    steps: u64,
    /// The maps that the player has left, by name: whoever came along when the player was there, and how it
    /// is there.
    left: BTreeMap<String, (Vec<Entity>, Vec<u8>)>,
    /// Whoever came along into this one.
    company: Vec<Entity>,
}

/// Entities as pairs of words: `class`, then keys and values. Boxes belong to `model` `*N`.
pub fn text(entities: &[&[(&str, &str)]]) -> String {
    let mut text = "{\n\"classname\" \"worldspawn\"\n}\n".to_owned();
    for pairs in entities {
        text += "{\n";
        for (key, value) in *pairs {
            text += &format!("\"{key}\" \"{value}\"\n");
        }
        text += "}\n";
    }
    text
}

impl Play {
    /// The world is a floor at height 0 and `walls`. The player stands at the given place.
    pub fn new(
        feet: [f64; 3],
        walls: Boxes,
        models: &[Boxes],
        entities: &[&[(&str, &str)]],
    ) -> Self {
        Self::with_shapes(feet, walls, models, entities, |_| Vec::new(), true)
    }

    pub fn with_shapes(
        feet: [f64; 3],
        mut walls: Boxes,
        models: &[Boxes],
        entities: &[&[(&str, &str)]],
        shapes: impl FnOnce(&Map) -> Vec<EntityShape>,
        is_new: bool,
    ) -> Self {
        walls.push(floor());
        let mut all = vec![walls];
        all.extend(models.iter().cloned());
        let file = map_of_boxes(&all, &text(entities));
        Self::of_map(&file, feet, shapes, is_new)
    }

    pub fn of_map(
        file: &MapFile,
        feet: [f64; 3],
        shapes: impl FnOnce(&Map) -> Vec<EntityShape>,
        is_new: bool,
    ) -> Self {
        Self::with_map(Map::read(&file.encode()).unwrap(), feet, shapes, is_new)
    }

    pub fn with_map(
        map: Map,
        feet: [f64; 3],
        shapes: impl FnOnce(&Map) -> Vec<EntityShape>,
        is_new: bool,
    ) -> Self {
        assert_eq!(map.warnings, [""; 0]);
        let mut solids = Solids::new(&map, &Models::default());
        assert_eq!(solids.warnings, [""; 0]);
        solids.entities.extend(shapes(&map));
        Self::begin(map, solids, feet, is_new)
    }

    pub fn of_solids(map: Map, solids: Solids, feet: [f64; 3]) -> Self {
        Self::begin(map, solids, feet, true)
    }

    fn begin(map: Map, solids: Solids, feet: [f64; 3], is_new: bool) -> Self {
        let origin = (Rc::new(map), solids);
        let mut game = Game::new(origin.0.clone(), origin.1.clone(), is_new);
        game.is_traced = true;
        let mut player = Player::new(PLACEHOLDERS, DVec3::from(feet) + DVec3::Z * 0.05);
        player.stop_flying(&game.world);
        Self {
            game,
            player,
            jumps: Vec::new(),
            notes: Vec::new(),
            origin: Some(origin),
            steps: 0,
            left: BTreeMap::new(),
            company: Vec::new(),
        }
    }

    pub fn in_game(mut game: Game, player: Player) -> Self {
        game.is_traced = true;
        Self {
            game,
            player,
            jumps: Vec::new(),
            notes: Vec::new(),
            origin: None,
            steps: 0,
            left: BTreeMap::new(),
            company: Vec::new(),
        }
    }

    /// Goes on in the next map, whatever the exit calls it, or tells why that is not possible. Where the
    /// player has been before everything is as it was, if the test does not forget it.
    pub fn go_on(&mut self, mut map: Map) -> Result<(), String> {
        let exit = self.game.exit.take().expect("the player is in an exit");
        let back = self.left.remove(&map.name);
        let of_file = map.entities.len();
        if let Some((company, _)) = &back {
            add_company(&mut map, company);
        }
        let luggage = match back {
            Some(_) => self.game.pack_again(&exit, &mut map)?,
            None => self.game.pack(&exit, &mut map)?,
        };
        let company = map.entities[of_file..].to_vec();
        let company = std::mem::replace(&mut self.company, company);
        let state = self.game.leave_behind(&luggage)?;
        let name = self.origin.as_ref().map(|(map, _)| map.name.clone());
        self.left.insert(name.unwrap_or_default(), (company, state));

        let mut solids = Solids::new(&map, &Models::default());
        solids.entities.extend(people(&map));
        let origin = (Rc::new(map), solids);
        let (map, solids) = origin.clone();
        let (timing, arms) = (Default::default(), Rc::default());
        (self.game, self.player) = match back {
            Some((_, data)) => {
                let own = &self.player;
                Game::come_back(map, solids, timing, arms, &data, &luggage, own)?
            }
            None => {
                let game = Game::arrive(map, solids, &luggage, &mut self.player);
                (game, self.player.clone())
            }
        };
        self.game.is_traced = true;
        self.origin = Some(origin);
        self.notes.clear();
        Ok(())
    }

    /// Puts the game into a save and goes on with what comes out of it. What cannot be saved yet goes on
    /// as it is, or fails if this is `strict`.
    fn reload(&mut self, is_strict: bool) {
        /// More of them take too long to do it before each step.
        const MOST_THINGS: usize = 1000;
        let Some((map, solids)) = &self.origin else {
            return;
        };
        if self.game.counts()[0] > MOST_THINGS || self.game.exit.is_some() || self.game.is_dead() {
            return;
        }
        let data = match self.game.save(&self.player) {
            Ok(data) => data,
            Err(reason) if is_strict => panic!("{reason}"),
            Err(_) => return,
        };
        let (map, solids) = (map.clone(), solids.clone());
        let timing = std::mem::take(&mut self.game.timing);
        let arms = self.game.arms.clone();
        let (mut game, player) = Game::restore(map, solids, timing, arms, &data).unwrap();
        if game.save(&player).unwrap() != data {
            let [a, b] = [(&self.game, &self.player), (&game, &player)].map(|(game, player)| {
                let mut to = Writer::with_marks();
                game.write(player, &mut to);
                to
            });
            panic!("not the same save again: {:?}", differences(&a, &b));
        }
        game.wants = self.game.wants;
        game.difficulty = self.game.difficulty;
        game.warnings = std::mem::take(&mut self.game.warnings);
        game.notes = std::mem::take(&mut self.game.notes);
        game.is_traced = true;
        (self.game, self.player) = (game, player);
    }

    pub fn step(&mut self, controls: Controls, is_using: bool) {
        // Nobody can forget to try out a save of something new: it happens here again and again.
        const EVERY: u64 = 16;
        let how = std::env::var("HEADWATER_RELOADS").unwrap_or_default();
        self.steps += 1;
        if how != "never" && (!how.is_empty() || self.steps.is_multiple_of(EVERY)) {
            self.reload(how == "strict");
        }
        let jump = self.game.tick(&mut self.player, &controls, is_using);
        self.jumps.extend(jump);
        self.notes.append(&mut self.game.notes);
        let (body, feet) = (self.player.body(), self.player.feet());
        assert!(
            self.player.is_apart() || self.game.world.is_free(body, feet),
            "inside of something at {feet}"
        );
    }

    pub fn run(&mut self, controls: Controls, seconds: f64) -> &mut Self {
        for _ in 0..(seconds * 100.0).round() as usize {
            self.step(controls, false);
        }
        self
    }

    pub fn wait(&mut self, seconds: f64) -> &mut Self {
        self.run(IDLE, seconds)
    }

    /// Presses the use key for a moment while looking somewhere.
    pub fn press(&mut self, pitch: f32, yaw: f32) -> &mut Self {
        self.step(look(pitch, yaw, 0.0), true);
        self.step(look(pitch, yaw, 0.0), false);
        self
    }

    /// Times in seconds of the signals with this end, for example `door.open()`.
    pub fn heard(&self, signal: &str) -> Vec<f64> {
        let lines = self.notes.iter().filter_map(|note| {
            let (sent, received) = note.split_once(" -> ")?;
            let (received, _) = received.split_once(", receivers: ")?;
            (received == signal).then(|| sent.split(' ').next().unwrap().parse().unwrap())
        });
        lines.collect()
    }

    pub fn count(&self, signal: &str) -> usize {
        self.heard(signal).len()
    }

    pub fn notes_with(&self, words: &str) -> Vec<&String> {
        self.notes
            .iter()
            .filter(|note| note.contains(words))
            .collect()
    }

    /// Everything that is seen of an entity, counted from 1.
    pub fn seen(&self, entity: usize) -> Vec<Placed<'_>> {
        let placed = self.game.placed(1.0);
        placed.filter(|placed| placed.entity == entity).collect()
    }

    /// How far a thing is from the place where the map has it.
    pub fn shift(&self, entity: usize) -> DVec3 {
        let [placed] = &self.seen(entity)[..] else {
            panic!("not one thing: {:?}", self.seen(entity));
        };
        placed.motion.translation
    }

    /// Its turn around the vertical axis in degrees.
    pub fn yaw(&self, entity: usize) -> f64 {
        let ahead = self.seen(entity)[0].turn * DVec3::X;
        ahead.y.atan2(ahead.x).to_degrees()
    }
}

pub fn assert_near(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a} is not {b}");
}

pub fn assert_close(a: DVec3, b: [f64; 3], tolerance: f64) {
    let b = dvec3(b[0], b[1], b[2]);
    assert!(a.distance(b) <= tolerance, "{a} is not {b}");
}
