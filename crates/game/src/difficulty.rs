//! How hard the game is, as the user has chosen: `docs/behaviour/weapons.md`, 2.2. It can change at any
//! moment and is no part of a save.
//!
//! shortcut: the rockets that a gunship stands depend on it too. Ask it there as for the strider.

use glam::DVec3;
use headwater_movement::Body;
use headwater_world::arms::Skill;

use crate::Game;
use crate::damage::harm;
use crate::enemies::TARGET;
use crate::kit::number;
use crate::object::{Keys, Kind, PLAYER};
use crate::weapons::BULLET;
use crate::wrecks::bounds;

/// Kinds of harm that are as bad for everybody.
const SAME_FOR_ALL: u32 = harm::FALL | harm::CRUSH | harm::DROWNING | harm::POISON | harm::DEADLY;
/// A box with so many rounds is never fuller or emptier.
const LARGE_BOX: (&str, u32) = ("357", 12);

/// So near to an enemy a shot is a hit on the easy level, in units: as wide as the chest of a soldier.
const HELPS_WITHIN: f64 = 14.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    #[default]
    Usual,
    Hard,
}

impl Difficulty {
    /// `number` as in the settings: 1 to 3.
    pub fn new(number: i32) -> Self {
        match number {
            1 => Self::Easy,
            3 => Self::Hard,
            _ => Self::Usual,
        }
    }

    /// How much of a blow of this kind harms the player.
    pub(crate) fn share_for_player(self, kind: u32, skill: &Skill) -> f64 {
        if kind & SAME_FOR_ALL != 0 {
            1.0
        } else {
            self.scale(skill)
        }
    }

    /// The same for enemies that the player hits. A push with the gravity gun counts by itself, and the ball
    /// of the AR2 leaves nothing in any case.
    pub(crate) fn share_for_enemy(self, kind: u32, skill: &Skill) -> f64 {
        if kind & (harm::PULSE | harm::DISSOLVE) != 0 {
            1.0
        } else {
            1.0 / self.scale(skill)
        }
    }

    fn scale(self, skill: &Skill) -> f64 {
        match self {
            Self::Easy => 0.5,
            Self::Usual => 1.0,
            // Damaged files can have anything there.
            Self::Hard => number(skill, "sk_dmg_take_scale3").clamp(0.1, 10.0),
        }
    }

    /// The rounds in a box.
    pub(crate) fn rounds(self, kind: &str, usual: u32) -> u32 {
        // In tenths, so that nothing gets lost.
        let tenths = match self {
            _ if (kind, usual) == LARGE_BOX => 10,
            Self::Easy => 12,
            Self::Usual => 10,
            Self::Hard => 6,
        };
        (usual * tenths / 10).max(1)
    }
}

impl Game {
    /// The way of a shot of the player. On the easy level one that nearly misses an enemy goes to the nearest
    /// point of the enemy instead, but not through a wall.
    pub(crate) fn aimed(&self, from: DVec3, way: DVec3) -> DVec3 {
        let met = |way: DVec3| {
            let strike = self.trace(BULLET, from, way)?;
            strike.thing.map(|(thing, _)| thing)
        };
        // Whoever hits has aimed well enough, at the head for example.
        if met(way).is_some_and(|id| self.people.contains(&id)) {
            return way;
        }
        let along = way.normalize_or_zero();
        let mut best = (f64::INFINITY, way);
        for (id, object) in &self.objects {
            let (Kind::Enemy(enemy), Some(mover)) = (&object.kind, object.mover) else {
                continue;
            };
            let reach = if object.class == TARGET {
                let own = self.entities[object.entity].number("autoaimradius");
                own.filter(|_| self.difficulty != Difficulty::Hard)
            } else {
                let is_enemy =
                    self.difficulty == Difficulty::Easy && self.hates(*id, enemy, PLAYER);
                is_enemy.then_some(HELPS_WITHIN)
            };
            let Some(reach) = reach.filter(|own| *own > 0.0) else {
                continue;
            };
            let wide = Body {
                width: 2.0 * reach,
                height: 2.0 * reach,
            };
            let below = from - DVec3::Z * reach;
            if self.world.meet(mover, wide, below, way).is_none() {
                continue;
            }
            // Where the way comes near, and the nearest box around a part of the body from there.
            let place = self.world.place(mover);
            for piece in self.world.shape(mover).0.iter() {
                let points = piece.iter().map(|point| place.transform_point3(*point));
                let Some([min, max]) = bounds(points) else {
                    continue;
                };
                let middle = min.midpoint(max);
                let passes = from + along * (middle - from).dot(along).max(0.0);
                let point = passes.clamp(min, max);
                let missed = passes.distance(point);
                // A little into it, so that the shot meets it.
                let to = point.lerp(middle, 0.2) - from;
                let new = to.normalize_or_zero() * way.length();
                if missed <= reach && missed < best.0 && met(new) == Some(*id) {
                    best = (missed, new);
                }
            }
        }
        best.1
    }
}
