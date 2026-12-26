//! The steps of the player. `docs/behaviour/sound.md`, section 2.

use std::collections::HashMap;
use std::rc::Rc;

use glam::DVec3;
use headwater_game::{Game, PLAYER};
use headwater_movement::{Player, TICK};

use crate::decisions::{LOUDEST_STEP, SHORTEST_FALL, SLOWEST_STEP, STEP_TIME, STRIDE};
use crate::floors::{Depth, Floors};
use crate::library::{Cue, Library};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

const LADDER: &str = "ladder";
/// Water below the knees and above them.
const SHALLOW: &str = "water";
const DEEP: &str = "wade";
const SWIM: &str = "Player.Swim";

/// Counts how far the player is on the way to the next step.
#[derive(Default)]
pub struct Gait {
    share: f64,
    /// Seconds in the air.
    fall: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// On a floor or on a ladder, with this speed.
    Steps(f64),
    Falls,
    Flies,
}

impl Gait {
    /// One tick. Returns the loudness of a step if there is one.
    pub fn tick(&mut self, way: Way) -> Option<f64> {
        let time = TICK.as_secs_f64();
        let speed = match way {
            Way::Steps(speed) => speed,
            Way::Falls => {
                self.fall += time;
                return None;
            }
            Way::Flies => {
                self.fall = 0.0;
                return None;
            }
        };
        if std::mem::take(&mut self.fall) >= SHORTEST_FALL {
            self.share = 0.0;
            return Some(1.0);
        }
        if speed < SLOWEST_STEP {
            self.share = 0.5;
            return None;
        }
        self.share += time / (STRIDE / speed + STEP_TIME);
        if self.share < 1.0 {
            return None;
        }
        self.share -= 1.0;
        Some((speed / LOUDEST_STEP).min(1.0))
    }
}

pub struct Steps {
    floors: Rc<Floors>,
    /// For each surface of the map one for each foot.
    cues: HashMap<String, [Option<Rc<Cue>>; 2]>,
    swim: Option<Rc<Cue>>,
    swimming: Option<VoiceId>,
    gait: Gait,
    /// 0 for the left one.
    foot: usize,
    feet: DVec3,
}

impl Steps {
    pub fn new(floors: Rc<Floors>, library: &mut Library) -> Self {
        let mut cues = HashMap::new();
        let water = [SHALLOW, DEEP].into_iter().filter(|_| floors.has_water);
        for name in floors.names().chain([LADDER]).chain(water) {
            if !cues.contains_key(name) {
                let step = |foot| Some(library.surfaces.step(name, foot)?.to_owned());
                let steps = [step(0), step(1)];
                let pair = steps.map(|step| library.cue(&step?));
                cues.insert(name.to_owned(), pair);
            }
        }
        Self {
            cues,
            swim: floors.has_water.then(|| library.cue(SWIM)).flatten(),
            swimming: None,
            floors,
            gait: Gait::default(),
            foot: 0,
            feet: DVec3::ZERO,
        }
    }

    pub fn tick(&mut self, stage: &mut Stage, game: &Game, player: &Player) {
        let before = std::mem::replace(&mut self.feet, player.feet());
        let climbed = (self.feet.z - before.z).abs() / TICK.as_secs_f64();
        let is_climbing = player.is_on_ladder();
        // Compared with what the player stands on: nobody walks by riding a train.
        let velocity = player.velocity();
        let speed = velocity.truncate().length();
        let way = if player.is_apart() {
            Way::Flies
        } else if is_climbing {
            Way::Steps(climbed)
        } else if player.is_on_floor() {
            Way::Steps(speed)
        } else {
            Way::Falls
        };
        let step = self.gait.tick(way);
        let depth = if way == Way::Flies || is_climbing {
            Depth::Dry
        } else {
            self.floors.depth(game, self.feet)
        };
        if depth == Depth::Waist {
            let is_swimming = self.swimming.is_some_and(|id| stage.is_on(id));
            if velocity.length() >= SLOWEST_STEP && !is_swimming {
                self.swimming = play(&self.swim, 1.0, stage, game);
            }
            return;
        }
        let Some(loudness) = step else {
            return;
        };
        let surface = match depth {
            _ if is_climbing => LADDER,
            Depth::Feet => SHALLOW,
            Depth::Knees => DEEP,
            _ => self.floors.below(game, player),
        };
        // A name that no script describes sounds like `default`, see `Surfaces::step`.
        if let Some(cues) = self.cues.get(surface) {
            play(&cues[self.foot], loudness, stage, game);
        }
        self.foot = 1 - self.foot;
    }
}

fn play(cue: &Option<Rc<Cue>>, volume: f64, stage: &mut Stage, game: &Game) -> Option<VoiceId> {
    let start = Start {
        volume,
        attenuation: 0.0,
        // One step does not end the one before, whatever the entry says.
        adds: true,
        ..Start::new(cue.as_ref()?, Source::Feet, Place::Thing(PLAYER))
    };
    stage.start(start, game)
}
