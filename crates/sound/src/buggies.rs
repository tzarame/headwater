//! The engine of the buggy: `docs/behaviour/vehicles.md`, 15.9. Its script names a sound for each thing that it
//! does, and each of them ends in a steady part that goes on by itself.

use std::collections::BTreeMap;
use std::rc::Rc;

use headwater_game::{Game, Id, Motor};
use headwater_movement::TICK;

use crate::library::{Cue, Library};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

/// What it does, with the gear if it has gas. A gear that it goes on with after a while without gas has another
/// sound.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Starts,
    Idles,
    Pulls(usize),
    PullsAgain(usize),
    SlowsFast(usize),
    Slows(usize),
    Boosts,
    GoesBack,
}

/// Up to these shares of its top speed it is in one gear after the other, and then in the last one.
const GEARS: [f64; 4] = [0.27, 0.5, 0.75, 0.95];
/// Whoever lets go of the gas at this share of the top speed or more hears how it slows down from a high speed.
const FAST: f64 = 0.5;
/// Without gas and slower than this it is idle again.
const STANDS: f64 = 0.05;
const SOUNDS: [&str; 16] = [
    "ATV_engine_start",
    "ATV_engine_idle",
    "ATV_rev",
    "ATV_firstgear",
    "ATV_secondgear",
    "ATV_thirdgear",
    "ATV_fourthgear",
    "ATV_engine_idle",
    "ATV_firstgear_noshift",
    "ATV_secondgear_noshift",
    "ATV_thirdgear_noshift",
    "ATV_fourthgear_noshift",
    "ATV_throttleoff_fastspeed",
    "ATV_throttleoff_slowspeed",
    "ATV_turbo_on",
    "ATV_reverse",
];

impl State {
    /// Its place among the [`SOUNDS`].
    fn sound(self) -> usize {
        match self {
            Self::Starts => 0,
            Self::Idles => 1,
            Self::Pulls(gear) => 2 + gear,
            Self::PullsAgain(gear) => 7 + gear,
            Self::SlowsFast(_) => 12,
            Self::Slows(_) => 13,
            Self::Boosts => 14,
            Self::GoesBack => 15,
        }
    }

    /// For so many seconds at least it is heard.
    fn lasts(self) -> f64 {
        match self {
            Self::Starts => 4.0,
            Self::Idles => 0.0,
            Self::PullsAgain(0) => 0.75,
            Self::Pulls(_) | Self::PullsAgain(_) | Self::GoesBack => 0.5,
            Self::SlowsFast(_) | Self::Slows(_) => 2.0,
            Self::Boosts => 2.5,
        }
    }

    /// What comes after so many seconds of it.
    fn next(self, passed: f64, motor: &Motor) -> Self {
        if passed < self.lasts() {
            return self;
        }
        let gear = GEARS.iter().filter(|up_to| motor.speed >= **up_to).count();
        if motor.is_boosted {
            return Self::Boosts;
        }
        if motor.gas < 0.0 {
            return Self::GoesBack;
        }
        match self {
            Self::Pulls(own) | Self::PullsAgain(own) if motor.gas > 0.0 && own == gear => self,
            Self::SlowsFast(own) | Self::Slows(own) if motor.gas > 0.0 && own == gear => {
                Self::PullsAgain(gear)
            }
            _ if motor.gas > 0.0 => Self::Pulls(gear),
            Self::Slows(_) | Self::SlowsFast(_) if motor.speed >= STANDS => self,
            _ if motor.speed < STANDS => Self::Idles,
            _ if motor.speed >= FAST => Self::SlowsFast(gear),
            _ => Self::Slows(gear),
        }
    }
}

struct Engine {
    state: State,
    seconds: f64,
    voice: Option<VoiceId>,
}

#[derive(Default)]
pub struct Buggies {
    /// In the order of [`SOUNDS`], empty in a map without buggies.
    cues: Vec<Option<Rc<Cue>>>,
    /// Those with a driver.
    engines: BTreeMap<Id, Engine>,
}

impl Buggies {
    pub fn new(has_buggies: bool, library: &mut Library) -> Self {
        let names = SOUNDS.iter().filter(|_| has_buggies);
        Self {
            cues: names.map(|name| library.cue(name)).collect(),
            engines: BTreeMap::new(),
        }
    }

    pub fn tick(&mut self, stage: &mut Stage, game: &Game) {
        if self.cues.is_empty() {
            return;
        }
        let motors: BTreeMap<_, _> = game.motors().collect();
        self.engines.retain(|id, engine| {
            let runs = motors.contains_key(id);
            if let Some(voice) = engine.voice.filter(|_| !runs) {
                stage.stop(voice);
            }
            runs
        });
        for (id, motor) in motors {
            let engine = self.engines.entry(id).or_insert(Engine {
                state: State::Starts,
                seconds: 0.0,
                voice: None,
            });
            let next = engine.state.next(engine.seconds, &motor);
            let is_new = next != engine.state || engine.voice.is_none();
            engine.seconds += TICK.as_secs_f64();
            if !is_new {
                continue;
            }
            if next != engine.state {
                engine.seconds = 0.0;
            }
            engine.state = next;
            if let Some(voice) = engine.voice.take() {
                stage.stop(voice);
            }
            if let Some(cue) = &self.cues[next.sound()] {
                let start = Start::new(cue, Source::Part(id, 0), Place::Thing(id));
                engine.voice = stage.start(start, game);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn motor(speed: f64, gas: f64) -> Motor {
        Motor {
            speed,
            gas,
            is_boosted: false,
        }
    }

    /// The table in 15.9.
    #[test]
    fn each_state_has_its_sound_and_its_time() {
        let sound = |state: State| SOUNDS[state.sound()];
        assert_eq!(sound(State::Starts), "ATV_engine_start");
        assert_eq!(sound(State::Pulls(0)), "ATV_rev");
        assert_eq!(sound(State::Pulls(4)), "ATV_fourthgear");
        assert_eq!(sound(State::PullsAgain(1)), "ATV_firstgear_noshift");
        assert_eq!(sound(State::PullsAgain(4)), "ATV_fourthgear_noshift");
        assert_eq!(sound(State::Slows(3)), "ATV_throttleoff_slowspeed");
        assert_eq!(sound(State::Boosts), "ATV_turbo_on");
        // The start is heard to its end.
        assert_eq!(State::Starts.next(3.9, &motor(0.5, 1.0)), State::Starts);
        assert_eq!(State::Starts.next(4.0, &motor(0.0, 0.0)), State::Idles);
        assert_eq!(State::Starts.next(4.0, &motor(0.3, 1.0)), State::Pulls(1));
        // Up through the gears, and out of them.
        assert_eq!(State::Idles.next(0.0, &motor(0.0, 1.0)), State::Pulls(0));
        assert_eq!(State::Pulls(0).next(0.4, &motor(0.3, 1.0)), State::Pulls(0));
        assert_eq!(State::Pulls(0).next(0.5, &motor(0.3, 1.0)), State::Pulls(1));
        assert_eq!(State::Pulls(3).next(9.0, &motor(1.0, 1.0)), State::Pulls(4));
        assert_eq!(
            State::Pulls(3).next(9.0, &motor(0.8, 0.0)),
            State::SlowsFast(3)
        );
        assert_eq!(State::Pulls(1).next(9.0, &motor(0.3, 0.0)), State::Slows(1));
        // Only the moment counts in which the gas ends.
        assert_eq!(
            State::Pulls(2).next(9.0, &motor(0.5, 0.0)),
            State::SlowsFast(2)
        );
        assert_eq!(
            State::Pulls(1).next(9.0, &motor(0.49, 0.0)),
            State::Slows(1)
        );
        assert_eq!(
            State::SlowsFast(2).next(9.0, &motor(0.2, 0.0)),
            State::SlowsFast(2)
        );
        // Gas again in the same gear, and in another one.
        assert_eq!(
            State::Slows(1).next(2.0, &motor(0.3, 1.0)),
            State::PullsAgain(1)
        );
        assert_eq!(
            State::SlowsFast(3).next(2.0, &motor(0.3, 1.0)),
            State::Pulls(1)
        );
        assert_eq!(State::Slows(1).next(9.0, &motor(0.1, 0.0)), State::Slows(1));
        assert_eq!(State::Slows(1).next(9.0, &motor(0.04, 0.0)), State::Idles);
        assert_eq!(State::Slows(0).next(1.9, &motor(0.0, 0.0)), State::Slows(0));
        // Without a gear it goes on a bit longer before it shifts.
        let again = State::PullsAgain(0);
        assert_eq!(again.next(0.74, &motor(0.3, 1.0)), again);
        assert_eq!(again.next(0.75, &motor(0.3, 1.0)), State::Pulls(1));
        assert_eq!(State::Idles.next(9.0, &motor(0.0, -1.0)), State::GoesBack);
        let boosted = Motor {
            is_boosted: true,
            ..motor(1.2, 1.0)
        };
        assert_eq!(State::Pulls(4).next(0.5, &boosted), State::Boosts);
        assert_eq!(State::Boosts.next(2.4, &motor(1.3, 1.0)), State::Boosts);
        assert_eq!(State::Boosts.next(2.5, &motor(1.3, 1.0)), State::Pulls(4));
    }
}
