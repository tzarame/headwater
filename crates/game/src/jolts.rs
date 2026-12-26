//! Claws push the view of the player aside for a moment. Where the player looks and goes does not
//! change, but what is shot goes to the middle of the screen. `docs/behaviour/enemies.md`, section 6.

use headwater_world::keep;

use crate::Game;
use crate::decisions::{JOLT_COMES, JOLT_GOES, JOLT_OF_HARM, LARGEST_JOLT};
use crate::signals::steps;

/// Where the hand goes that strikes, as somebody sees it who faces it.
#[derive(Clone, Copy)]
pub(crate) enum Swipe {
    Left,
    Right,
    Down,
}

pub struct Jolt {
    begun: u64,
    /// Pitch, yaw and roll at its height, in degrees.
    most: [f32; 3],
}
keep!(struct Jolt { begun, most });

impl Game {
    pub(crate) fn jolt(&mut self, harm: f64, swipe: Swipe) {
        let now = self.now;
        self.jolts
            .retain(|own| now < own.begun + steps(JOLT_COMES + JOLT_GOES));
        let far = (harm * JOLT_OF_HARM).min(LARGEST_JOLT) as f32;
        let most = match swipe {
            Swipe::Left => [0.0, far, -far / 5.0],
            Swipe::Right => [0.0, -far, far / 5.0],
            Swipe::Down => [far, 0.0, 0.0],
        };
        self.jolts.push(Jolt { begun: now, most });
    }

    /// What the view on the screen has more than the look of the player: pitch, yaw and roll, `share` of the
    /// way from the step before to the last one.
    pub fn jolted(&self, share: f64) -> [f32; 3] {
        let mut sum = [0.0; 3];
        for own in &self.jolts {
            let passed = self.time(share) - crate::seconds(own.begun);
            let part = (passed / JOLT_COMES)
                .min(1.0 - (passed - JOLT_COMES) / JOLT_GOES)
                .max(0.0);
            for (sum, most) in sum.iter_mut().zip(own.most) {
                *sum += most * part as f32;
            }
        }
        let far = sum[0].hypot(sum[1]);
        sum.map(|own| own * (LARGEST_JOLT as f32 / far).min(1.0))
    }

    /// The middle of the screen.
    pub(crate) fn aim(&self, [pitch, yaw]: [f32; 2]) -> [f32; 2] {
        let [down, aside, _] = self.jolted(1.0);
        [(pitch + down).clamp(-89.0, 89.0), yaw + aside]
    }
}
