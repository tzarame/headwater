//! `env_fade`: the whole picture goes over into a color, or comes out of one. Rules:
//! `docs/behaviour/opening.md`, 3.1.
//!
//! shortcut: the bit 2 would multiply the picture with the color, and here it covers it like all others. Nobody
//! sends a signal to the two that have it.

use headwater_formats::bsp::Entity;

use crate::Game;
use crate::object::Keys;

/// `spawnflags`: it begins with the full color.
const CLEARS: u32 = 1;
/// It stays until the next one comes.
const STAYS: u32 = 8;

#[derive(Clone, Copy)]
pub(crate) struct Veil {
    /// Red, green, blue and how opaque it gets, from 0 to 1.
    color: [f64; 4],
    clears: bool,
    /// Seconds for the change, and for the full color.
    change: f64,
    holds: f64,
    since: u64,
    /// So many seconds had passed in the map before.
    passed: f64,
}

impl Veil {
    pub(crate) fn new(entity: &Entity, now: u64) -> Self {
        let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        let [r, g, b] = entity.numbers::<3>("rendercolor").unwrap_or_default();
        let most = entity.number("renderamt").unwrap_or(255.0);
        let color = [f64::from(r), f64::from(g), f64::from(b), most];
        let stays = entity.flags() & STAYS != 0;
        Self {
            color: color.map(|part| (part / 255.0).clamp(0.0, 1.0)),
            clears: entity.flags() & CLEARS != 0,
            change: number("duration"),
            holds: if stays {
                f64::INFINITY
            } else {
                number("holdtime")
            },
            since: now,
            passed: 0.0,
        }
    }

    /// How much of the full color is there. `None`: it is over.
    fn share(&self, seconds: f64) -> Option<f64> {
        let passed = self.passed + seconds - crate::seconds(self.since);
        if passed >= self.change + self.holds {
            None
        } else if self.clears {
            let left = self.change + self.holds - passed;
            let is_whole = left >= self.change;
            Some(if is_whole { 1.0 } else { left / self.change })
        } else {
            let is_whole = passed >= self.change;
            Some(if is_whole { 1.0 } else { passed / self.change })
        }
    }

    /// For the next map, where the time begins anew.
    pub(crate) fn carried(&self, now: u64) -> Self {
        Self {
            since: 0,
            passed: self.passed + crate::seconds(now) - crate::seconds(self.since),
            ..*self
        }
    }
}

impl Game {
    /// What lies over the picture at the moment of [`Game::time`], below all numbers and texts: red, green, blue
    /// and how opaque.
    pub fn veil(&self, share: f64) -> Option<[f64; 4]> {
        let veil = self.veil.as_ref()?;
        let [r, g, b, most] = veil.color;
        Some([r, g, b, most * veil.share(self.time(share))?])
    }

    /// Whether the picture goes over into a color, or has done so.
    pub(crate) fn is_veiled(&self) -> bool {
        let veil = self.veil.as_ref().filter(|veil| !veil.clears);
        veil.is_some_and(|veil| veil.share(self.time(1.0)).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn veil(clears: bool, change: f64, holds: f64) -> Veil {
        Veil {
            color: [1.0; 4],
            clears,
            change,
            holds,
            since: 100,
            passed: 0.0,
        }
    }

    #[test]
    fn a_color_comes_or_goes_and_has_its_time_in_between() {
        let start = crate::seconds(100);
        let near = |veil: &Veil, seconds: f64, expected: Option<f64>| {
            let share = veil.share(start + seconds);
            let is_near = share.zip(expected).map(|(a, b)| (a - b).abs() < 1e-6);
            assert!(is_near.unwrap_or(share == expected), "{seconds}: {share:?}");
        };
        // The white of `d1_trainstation_04` holds first.
        let clears = veil(true, 3.0, 10.25);
        near(&clears, 0.0, Some(1.0));
        near(&clears, 10.2, Some(1.0));
        near(&clears, 11.75, Some(0.5));
        near(&clears, 13.3, None);
        let comes = veil(false, 1.5, 10.0);
        near(&comes, 0.0, Some(0.0));
        near(&comes, 0.75, Some(0.5));
        near(&comes, 11.4, Some(1.0));
        near(&comes, 11.6, None);
        // At once, and for ever.
        near(&veil(false, 0.0, 1.0), 0.0, Some(1.0));
        near(&veil(true, 0.0, 1.0), 0.5, Some(1.0));
        near(&veil(false, 0.5, f64::INFINITY), 1e6, Some(1.0));
        near(&veil(true, 0.0, 0.0), 0.0, None);

        // It goes on in the next map.
        let then = comes.carried(100 + crate::signals::steps(1.0));
        assert!((then.share(0.0).unwrap() - 1.0 / 1.5).abs() < 0.02);
        assert_eq!(then.share(10.4), Some(1.0));
        assert_eq!(then.share(10.6), None);
    }
}
