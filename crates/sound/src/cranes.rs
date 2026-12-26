//! What goes on and on in a crane: `docs/behaviour/vehicles.md`, 15.10. What is heard once is told by the game.

use std::collections::BTreeMap;
use std::rc::Rc;

use headwater_game::{Game, Id, Winch};

use crate::library::{Cue, Library};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

/// The engine while nothing else is heard of it, while it turns the crane, and while that comes to rest. And the
/// boom.
const LOOPS: [&str; 4] = [
    "Crane_engine_idle",
    "Crane_firstgear",
    "Crane_throttleoff_slowspeed",
    "Crane_extend_start",
];
/// The starting sound is over after so many seconds.
const STARTS_IN: f64 = 3.07;

#[derive(Default)]
pub struct Cranes {
    /// In the order of [`LOOPS`], empty in a map without cranes.
    cues: Vec<Option<Rc<Cue>>>,
    voices: BTreeMap<(Id, usize), VoiceId>,
}

impl Cranes {
    pub fn new(has_cranes: bool, library: &mut Library) -> Self {
        let names = LOOPS.iter().filter(|_| has_cranes);
        Self {
            cues: names.map(|name| library.cue(name)).collect(),
            voices: BTreeMap::new(),
        }
    }

    pub fn tick(&mut self, stage: &mut Stage, game: &Game) {
        if self.cues.is_empty() {
            return;
        }
        let winches = game.winches();
        let wanted: BTreeMap<_, _> = winches.map(|(id, own)| (id, are_heard(&own))).collect();
        self.voices.retain(|(id, n), voice| {
            let is_heard = wanted.get(id).is_some_and(|own| own[*n]);
            if !is_heard {
                stage.stop(*voice);
            }
            is_heard && stage.is_on(*voice)
        });
        for (id, own) in wanted {
            for (n, cue) in self.cues.iter().enumerate().filter(|(n, _)| own[*n]) {
                if let Some(cue) = cue
                    && !self.voices.contains_key(&(id, n))
                {
                    let start = Start {
                        repeats: true,
                        ..Start::new(cue, Source::Part(id, n), Place::Thing(id))
                    };
                    let voice = stage.start(start, game);
                    self.voices.extend(voice.map(|voice| ((id, n), voice)));
                }
            }
        }
    }
}

/// Which of the [`LOOPS`] are heard.
fn are_heard(winch: &Winch) -> [bool; LOOPS.len()] {
    let slows = winch.turns && !winch.is_turned;
    let is_idle = !winch.is_turned && !slows && winch.runs >= STARTS_IN;
    [is_idle, winch.is_turned, slows, winch.moves_boom]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table in 15.10.
    #[test]
    fn each_sound_has_its_time() {
        let winch = |runs, is_turned, turns, moves_boom| Winch {
            runs,
            is_turned,
            turns,
            moves_boom,
        };
        let heard = |own: Winch| are_heard(&own);
        assert_eq!(heard(winch(3.0, false, false, false)), [false; 4]);
        assert_eq!(
            heard(winch(3.1, false, false, false)),
            [true, false, false, false]
        );
        assert_eq!(
            heard(winch(1.0, true, false, true)),
            [false, true, false, true]
        );
        assert_eq!(
            heard(winch(9.0, false, true, false)),
            [false, false, true, false]
        );
    }
}
