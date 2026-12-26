//! `env_credits`: the name of the game, names on the train, and those at the end. Rules:
//! `docs/behaviour/opening.md`, 3.2, and `docs/behaviour/way-citadel.md`, 4.

use headwater_world::credits::NAMES_AT_ONCE;
use headwater_world::keep;

use crate::Game;
use crate::object::Id;
use crate::signals::steps;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Roll {
    Logo,
    /// Those that come and go in groups.
    Names,
    /// The whole list, which goes up. The game waits for its end.
    End,
}
keep!(
    enum Roll {
        Logo,
        Names,
        End,
    }
);

impl Game {
    /// Returns `false` for an input that is not known.
    pub(crate) fn tell_credits(&mut self, id: Id, input: &str) -> bool {
        let roll = match input {
            "showlogo" => Roll::Logo,
            "rollcredits" => Roll::Names,
            "rolloutrocredits" => Roll::End,
            _ => return false,
        };
        self.credits = Some((id, roll, self.now));
        true
    }

    /// What is shown now, and for how many seconds already.
    pub fn credits(&self, share: f64) -> Option<(Roll, f64)> {
        let (_, roll, since) = self.credits?;
        Some((roll, self.time(share) - crate::seconds(since)))
    }

    /// Whether the last names are on their way.
    pub fn is_ending(&self) -> bool {
        matches!(self.credits, Some((_, Roll::End, _)))
    }

    /// The player does not want to see the rest.
    pub fn end_credits(&mut self) {
        if let Some((id, roll, _)) = self.credits.take()
            && roll == Roll::End
        {
            self.fire(id, "OnCreditsDone", "", id);
        }
    }

    pub(crate) fn follow_credits(&mut self) {
        let Some((_, roll, since)) = self.credits else {
            return;
        };
        let credits = self.timing.credits.as_ref();
        let length = credits.map_or(0.0, |own| match roll {
            Roll::Logo => own.logo_times.iter().sum(),
            Roll::Names => {
                let groups = own.names.len().div_ceil(NAMES_AT_ONCE);
                groups as f64 * own.period()
            }
            Roll::End => own.scroll,
        });
        if self.now >= since + steps(length) {
            self.end_credits();
        }
    }
}
