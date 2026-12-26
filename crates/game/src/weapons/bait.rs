//! Bait for antlions in the hand of the player: he throws it or squeezes it, and there is always more of it.
//! `docs/behaviour/weapons.md`, section 4.8.

use headwater_movement::Player;
use headwater_world::decisions::THROWN;

use super::{State, Throw};
use crate::Game;
use crate::grenades::{Charge, Missile};
use crate::signals::steps;

pub(super) const CLASS: &str = "weapon_bugbait";
pub(super) const SPLASHES: &str = "Weapon_Bugbait.Splat";
/// In seconds, if the movements do not tell it: until it is pulled back, until it leaves the hand, and how
/// long the throw and the squeeze take at least.
const PULLED_BACK: f64 = 0.13;
const LEAVES_AT: f64 = 0.03;
const THROWS_EVERY: f64 = 0.5;
const SQUEEZES_EVERY: f64 = 0.6;

impl Game {
    /// The first key is held, and the second one was just pressed.
    pub(super) fn work_bait(
        &mut self,
        player: &Player,
        look: [f32; 2],
        [first, second]: [bool; 2],
    ) {
        match self.hands.state {
            State::Ready if first => {
                self.move_hands("act_vm_haulback", PULLED_BACK);
                self.hands.state = State::PullsBack;
                self.hands.ends = u64::MAX;
                self.hands.other = self.now + steps(self.second_of("3900", PULLED_BACK));
            }
            State::Ready if second => {
                let time = self.move_hands("act_vm_secondaryattack", SQUEEZES_EVERY);
                self.enter(State::Strikes, time.max(SQUEEZES_EVERY));
                self.say(SPLASHES);
                self.squeeze_bait(player);
            }
            State::PullsBack if !first && self.now >= self.hands.other => {
                let time = self.move_hands("act_vm_throw", THROWS_EVERY);
                self.enter(State::Strikes, time.max(THROWS_EVERY));
                let leaves = self.now + steps(self.second_of("3005", LEAVES_AT));
                self.hands.leaves = Some((leaves, Throw::Far));
            }
            _ => {}
        }
        let is_due = |(step, _): &mut (u64, Throw)| *step <= self.now;
        if self.hands.leaves.take_if(is_due).is_some() {
            self.launch(player, look, THROWN, Charge::default(), Missile::Bait);
        }
    }
}
