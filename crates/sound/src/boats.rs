//! What goes on and on in a boat: its engine, its propeller, the water and its gun.
//! `docs/behaviour/vehicles.md`, sections 8 and 9. What is heard once is told by the game.

use std::collections::BTreeMap;
use std::rc::Rc;

use headwater_game::{ENGINE_STARTS_IN, Engine, Game, Id};
use headwater_movement::TICK;

use crate::decisions::{GAS_COMES_IN, WATER_COMES_IN};
use crate::library::{Cue, Library};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

/// The sounds, with the lowest and the highest pitch of each.
const LOOPS: [(&str, [f64; 2]); 7] = [
    ("Airboat_engine_idle", [1.0, 1.6]),
    ("Airboat_engine_fullthrottle", [0.8, 1.3]),
    ("Airboat_fan_idle", [1.0, 1.2]),
    ("Airboat_fan_fullthrottle", [1.0, 1.2]),
    ("Airboat_water_stopped", [1.0; 2]),
    ("Airboat_water_fast", [1.0; 2]),
    ("Airboat.FireGunLoop", [1.0; 2]),
];

#[derive(Default)]
pub struct Boats {
    /// In the order of [`LOOPS`], empty in a map without boats.
    cues: Vec<Option<Rc<Cue>>>,
    boats: BTreeMap<Id, Boat>,
}

/// One that is in the map now.
#[derive(Default)]
struct Boat {
    voices: [Option<VoiceId>; LOOPS.len()],
    /// How far it has gone over from no gas to gas, and from still water to a wake.
    gas: f64,
    wake: f64,
}

impl Boats {
    pub fn new(has_boats: bool, library: &mut Library) -> Self {
        let names = LOOPS.iter().filter(|_| has_boats);
        Self {
            cues: names.map(|(name, _)| library.cue(name)).collect(),
            boats: BTreeMap::new(),
        }
    }

    pub fn tick(&mut self, stage: &mut Stage, game: &Game) {
        if self.cues.is_empty() {
            return;
        }
        let engines: BTreeMap<_, _> = game.engines().collect();
        self.boats.retain(|id, boat| {
            let is_there = engines.contains_key(id);
            if !is_there {
                boat.voices
                    .into_iter()
                    .flatten()
                    .for_each(|n| stage.stop(n));
            }
            is_there
        });
        for (id, engine) in engines {
            let boat = self.boats.entry(id).or_default();
            boat.tick(id, &engine, &self.cues, stage, game);
        }
    }
}

impl Boat {
    fn tick(
        &mut self,
        id: Id,
        engine: &Engine,
        cues: &[Option<Rc<Cue>>],
        stage: &mut Stage,
        game: &Game,
    ) {
        let come = |share: &mut f64, is_on: bool, seconds: f64| {
            let step = TICK.as_secs_f64() / seconds;
            *share += (f64::from(u8::from(is_on)) - *share).clamp(-step, step);
        };
        come(&mut self.gas, engine.has_gas, GAS_COMES_IN);
        come(&mut self.wake, engine.speed > 0.05, WATER_COMES_IN);
        let runs = engine.runs.is_some();
        let volumes = volumes(engine, self.gas, self.wake);
        let shares = [
            engine.speed,
            engine.speed,
            self.gas,
            self.gas,
            0.0,
            0.0,
            0.0,
        ];
        for (n, (_, [low, high])) in LOOPS.iter().enumerate() {
            let (volume, pitch) = (volumes[n], low + (high - low) * shares[n]);
            let Some(cue) = &cues[n] else {
                continue;
            };
            // Whoever gets out hears its engine stop at once.
            let is_over = volume == 0.0 && (n >= 4 || !runs);
            match self.voices[n].filter(|voice| stage.is_on(*voice)) {
                Some(voice) if is_over => {
                    stage.stop(voice);
                    self.voices[n] = None;
                }
                Some(voice) => {
                    stage.set_volume(voice, volume);
                    stage.set_pitch(voice, pitch, 0.0);
                }
                None if volume > 0.0 => {
                    // None of them ends another one.
                    let source = Source::Part(id, n);
                    let start = Start {
                        volume,
                        pitch,
                        repeats: true,
                        ..Start::new(cue, source, Place::Thing(id))
                    };
                    self.voices[n] = stage.start(start, game);
                }
                None => {}
            }
        }
    }
}

/// How loud each of the [`LOOPS`] is.
fn volumes(engine: &Engine, gas: f64, wake: f64) -> [f64; LOOPS.len()] {
    let runs = engine.runs.is_some();
    let has_started = engine.runs.is_some_and(|runs| runs >= ENGINE_STARTS_IN);
    let when = |is_on: bool, volume: f64| if is_on { volume } else { 0.0 };
    [
        when(has_started, 1.0 - gas),
        when(runs, gas),
        when(runs, 1.0 - gas),
        when(runs, gas),
        when(engine.is_afloat, 1.0 - wake),
        when(engine.is_afloat, engine.speed),
        when(engine.fires, 1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table in section 8.
    #[test]
    fn each_sound_has_its_time() {
        let engine = |runs, speed, is_afloat| Engine {
            runs,
            has_gas: false,
            speed,
            is_afloat,
            fires: false,
        };
        // Lies in the water, and on land.
        assert_eq!(
            volumes(&engine(None, 0.0, true), 0.0, 0.0)[4..],
            [1.0, 0.0, 0.0]
        );
        assert_eq!(volumes(&engine(None, 0.5, false), 0.0, 0.5), [0.0; 7]);
        // The engine is idle only after its starting sound.
        let idle = |runs| volumes(&engine(Some(runs), 0.0, false), 0.0, 0.0);
        assert_eq!(idle(3.1), [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(idle(3.2), [1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
        let fast = volumes(&engine(Some(9.0), 0.75, true), 0.25, 1.0);
        assert_eq!(fast, [0.75, 0.25, 0.75, 0.25, 0.0, 0.75, 0.0]);
        // The gun is as loud as its file says.
        let fires = Engine {
            fires: true,
            ..engine(None, 0.0, false)
        };
        assert_eq!(volumes(&fires, 0.0, 0.0)[6], 1.0);
    }
}
