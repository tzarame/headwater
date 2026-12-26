//! Falling, water without air, death. `docs/behaviour/weapons.md`, sections 6.5 to 6.7.

use glam::DVec3;
use headwater_movement::{PLACEHOLDERS, Player, TICK};
use headwater_world::decisions::{
    AIR_RETURN, AIR_TIME, COLLAPSE, DEAD_WAIT, DROWNING, FALL_HEIGHTS, FULL_HEALTH, RECOVERY,
    SOFT_WATER,
};
use headwater_world::keep;

use crate::damage::{Blow, harm};
use crate::decisions::SOFTEST_LANDING;
use crate::enemies::{Noise, SOFT_FALL};
use crate::object::PLAYER;
use crate::{Event, Game};

const HITS_FLOOR: &str = "Player.FallDamage";
const STARTS_TO_DROWN: &str = "Player.DrownStart";
const DROWNS: &str = "Player.DrownContinue";
const DIES: &str = "Player.Death";
/// All that the player sounds like in danger.
pub const SOUNDS: [&str; 4] = [HITS_FLOOR, STARTS_TO_DROWN, DROWNS, DIES];

/// How the player gets on without air.
pub struct Breath {
    /// From 1 to 0: the energy of the suit.
    pub air: f64,
    /// Health that the water took and that comes back.
    owed: f64,
    /// Seconds since the last harm or help.
    passed: f64,
}
keep!(struct Breath { air, owed, passed });

impl Default for Breath {
    fn default() -> Self {
        Self {
            air: 1.0,
            owed: 0.0,
            passed: 0.0,
        }
    }
}

impl Game {
    /// How much of the air is left, from 0 to 1.
    pub fn air(&self) -> f64 {
        self.breath.air
    }

    /// The player has come down with this speed.
    pub(crate) fn land(&mut self, player: &Player, speed: f64) {
        let height = speed * speed / (2.0 * PLACEHOLDERS.gravity);
        let [harmless, deadly] = FALL_HEIGHTS;
        let share = (height - harmless) / (deadly - harmless);
        let falls_softly = std::mem::take(&mut self.falls_softly);
        if speed > SOFTEST_LANDING {
            self.make_noise(Noise::Step, player.feet());
        }
        if share <= 0.0 || self.is_wet(player.feet() + DVec3::Z * SOFT_WATER) {
            return;
        }
        self.tell(PLAYER, Event::Plays(HITS_FLOOR.to_owned()));
        if self.now < self.falls_free {
            return;
        }
        // Beyond that nobody survives, whatever the health is.
        let amount = if share > 1.0 {
            self.kit.health.max(FULL_HEALTH)
        } else {
            share * FULL_HEALTH
        };
        let amount = if falls_softly {
            amount.min(SOFT_FALL)
        } else {
            amount
        };
        let blow = Blow {
            amount,
            kind: harm::FALL,
            from: None,
            at: None,
            by: PLAYER,
        };
        self.hurt(PLAYER, blow);
    }

    /// One step in water or out of it.
    pub(crate) fn breathe(&mut self, player: &Player) {
        self.use_air(player);
        if self.breath.air <= 0.0 {
            self.darken();
            self.tire();
        }
    }

    fn use_air(&mut self, player: &Player) {
        let time = TICK.as_secs_f64();
        let is_below = !player.is_flying() && self.is_wet(player.eyes());
        // The same energy feeds the flashlight and whoever runs.
        let others = self.lamp_takes() + self.sprint_takes();
        let breath = &mut self.breath;
        if !is_below {
            let change = if others > 0.0 {
                -others
            } else {
                1.0 / AIR_RETURN
            };
            breath.air = (breath.air + time * change).clamp(0.0, 1.0);
        } else if breath.air > 0.0 {
            breath.air = (breath.air - time * (1.0 / AIR_TIME + others)).max(0.0);
            breath.passed = 0.0;
            // The first harm comes as soon as nothing is left.
            if breath.air > 0.0 {
                return;
            }
            breath.passed = 1.0;
        }
        breath.passed += time;
        if breath.passed < 1.0 || (!is_below && breath.owed <= 0.0) {
            return;
        }
        breath.passed = 0.0;
        if is_below {
            let is_first = breath.owed <= 0.0;
            breath.owed += DROWNING;
            let sound = if is_first { STARTS_TO_DROWN } else { DROWNS };
            self.tell(PLAYER, Event::Plays(sound.to_owned()));
            let blow = Blow {
                amount: DROWNING,
                kind: harm::DROWNING,
                from: None,
                at: None,
                by: PLAYER,
            };
            self.hurt(PLAYER, blow);
        } else {
            let back = breath.owed.min(RECOVERY);
            breath.owed -= back;
            self.kit.heal(back);
        }
    }

    pub(crate) fn die(&mut self) {
        self.darken();
        self.kit.poisoned = 0.0;
        self.died = Some(self.now);
        self.drop_all();
        self.tell(PLAYER, Event::Plays(DIES.to_owned()));
    }

    /// Seconds since the player has died.
    fn dead_for(&self, share: f64) -> Option<f64> {
        Some(self.time(share) - crate::seconds(self.died?))
    }

    /// How far the eyes have sunk to the floor, from 0 to 1.
    pub fn collapse(&self, share: f64) -> f64 {
        let passed = self.dead_for(share).unwrap_or_default();
        (passed / COLLAPSE).clamp(0.0, 1.0)
    }

    /// Whether the player is dead for long enough to start again.
    pub fn is_over(&self) -> bool {
        self.dead_for(1.0).is_some_and(|passed| passed >= DEAD_WAIT)
    }

    pub fn is_dead(&self) -> bool {
        self.died.is_some()
    }
}
