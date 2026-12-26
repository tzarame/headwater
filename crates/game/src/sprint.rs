//! Running takes the energy of the suit: `docs/behaviour/hud.md`, section 3. Nobody runs without one.

use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_world::decisions::{RUN_NEEDS, RUN_TIME};
use headwater_world::keep;

use crate::object::PLAYER;
use crate::{Event, Game};

const STARTS: &str = "HL2Player.SprintStart";
const DENIED: &str = "HL2Player.SprintNoPower";
pub const SOUNDS: [&str; 2] = [STARTS, DENIED];

#[derive(Default)]
pub(crate) struct Sprint {
    /// The key was held in the last step.
    is_held: bool,
    /// The player may run as long as it is held.
    is_on: bool,
    /// The player runs, or is still in the air after that. That takes energy.
    pub runs: bool,
}
keep!(struct Sprint { is_held, is_on, runs });

impl Game {
    /// Whether the player runs in this step.
    pub(crate) fn lets_run(&mut self, player: &Player, controls: &Controls) -> bool {
        // Whoever flies through walls is no player.
        if player.is_flying() {
            return controls.is_fast;
        }
        let is_held = controls.is_fast && self.kit.has_suit && !player.is_seated();
        let was_held = std::mem::replace(&mut self.sprint.is_held, is_held);
        if is_held && !was_held {
            self.sprint.is_on = self.breath.air >= RUN_NEEDS;
            if !self.sprint.is_on {
                self.tell(PLAYER, Event::Plays(DENIED.to_owned()));
            }
        }
        self.sprint.is_on &= is_held;
        let is_upright = !controls.crouch
            && player.body().height >= PLACEHOLDERS.standing_height
            && !player.is_swimming();
        let runs = if player.is_on_floor() {
            self.sprint.is_on && controls.walk != [0.0; 2] && is_upright
        } else {
            // Else one could run for nothing by jumps.
            self.sprint.runs && !player.is_swimming() && !player.is_on_ladder()
        };
        if runs && !self.sprint.runs {
            self.tell(PLAYER, Event::Plays(STARTS.to_owned()));
        }
        self.sprint.runs = runs;
        // For whoever drives, the same key is the boost of the buggy.
        self.sprint.is_on || player.is_seated() && controls.is_fast
    }

    /// What it takes from the energy of the suit in a second.
    pub(crate) fn sprint_takes(&self) -> f64 {
        if self.sprint.runs {
            1.0 / RUN_TIME
        } else {
            0.0
        }
    }

    /// Nothing is left.
    pub(crate) fn tire(&mut self) {
        if std::mem::take(&mut self.sprint.is_on) {
            self.tell(PLAYER, Event::Plays(DENIED.to_owned()));
        }
    }

    /// Whether running takes energy now.
    pub fn is_running(&self) -> bool {
        self.sprint.runs
    }
}
