//! What happens to the player when solid things move. `docs/behaviour/map-logic.md` leaves all of it
//! to the engine, sections 3.4 and 3.8: a thing first tries to carry the player or to push the
//! player aside, and stops if there is no room. The player is never left inside of anything.

use glam::{DAffine3, DVec3};

use crate::collision::{Collision, Hit};
use crate::player::{GAP, Player, TICK};

/// Things move by at most this much at once while the player is near, in units. Less than half of
/// any body, so that nothing gets to the other side of it.
const STRIDE: f64 = 4.0;

/// Nothing in a real map is so fast that it needs more. What a damaged map throws around does not
/// keep the engine busy, it only passes the player.
const MOST_STRIDES: usize = 256;

/// How often a push can change its direction.
const MOST_PUSHES: usize = 8;

/// Things that move together: the number of each and its new place.
pub type Moves = [(usize, DAffine3)];

impl Player {
    /// Moves things that hang together. Returns `false`, and leaves everything where it was, if the
    /// player is in the way. Things that are `unstoppable` put the player into a free place near
    /// instead, and stop only if there is none.
    pub fn make_way(&mut self, world: &mut Collision, moves: &Moves, unstoppable: bool) -> bool {
        let old: Vec<_> = moves.iter().map(|(n, _)| (*n, world.place(*n))).collect();
        let ridden = self.stands_on(world);
        let ridden = moves.iter().position(|(n, _)| Some(*n) == ridden);
        let way = moves.iter().zip(&old).map(|((mover, new), (_, old))| {
            let corners = corners(world.bounds(*mover));
            let change = *new * old.inverse();
            let far = corners.map(|c| change.transform_point3(c).distance(c));
            far.into_iter().fold(0.0, f64::max)
        });
        let way = way.fold(0.0, f64::max);
        let is_near = |(mover, _): &(usize, DAffine3)| {
            let [min, max] = world.bounds(*mover);
            let reach = way + GAP + self.body().width;
            let feet = self.feet();
            world.is_solid(*mover)
                && feet
                    .cmpgt(min - reach - DVec3::Z * self.body().height)
                    .all()
                && feet.cmplt(max + reach).all()
        };
        if self.is_apart() || (ridden.is_none() && !moves.iter().any(is_near)) {
            put(world, moves);
            return true;
        }

        let feet = self.feet();
        let strides = ((way / STRIDE).ceil() as usize).clamp(1, MOST_STRIDES);
        for stride in 1..=strides {
            let share = stride as f64 / strides as f64;
            let part = |((mover, new), (_, old)): (&(usize, DAffine3), &(usize, DAffine3))| {
                (*mover, between(*old, *new, share))
            };
            let next: Vec<_> = moves.iter().zip(&old).map(part).collect();
            if !self.give_way(world, &next, ridden, unstoppable) {
                put(world, &old);
                self.move_to(feet);
                return false;
            }
        }
        if ridden.is_some() {
            self.ride((self.feet() - feet) / TICK.as_secs_f64());
        }
        true
    }

    fn give_way(
        &mut self,
        world: &mut Collision,
        next: &Moves,
        ridden: Option<usize>,
        unstoppable: bool,
    ) -> bool {
        let mut is_held = false;
        if let Some((mover, new)) = ridden.map(|n| next[n]) {
            let change = new * world.place(mover).inverse();
            let way = change.transform_point3(self.feet()) - self.feet();
            let made = without(world, next, |world| self.slide(world, way));
            // Something above only matters if the player ends inside of the lift.
            let is_level = way.truncate().length() > way.z.abs();
            is_held = is_level && made < way.length() - GAP;
        }
        put(world, next);
        for _ in 0..MOST_PUSHES {
            let near = world.nearest(self.body(), self.feet(), GAP * 0.99);
            let Some((distance, away)) = near.filter(|(distance, _)| *distance < 0.0) else {
                break;
            };
            without(world, next, |world| {
                self.slide(world, away * (GAP - distance))
            });
        }
        let is_free = world.is_free(self.body(), self.feet());
        if is_free || !unstoppable {
            return is_free && (!is_held || unstoppable);
        }
        // Not behind a wall.
        let middle = DVec3::Z * self.body().height / 2.0;
        let from = self.feet() + middle;
        self.find_room(world, |feet| world.is_open(from, feet + middle))
    }

    /// Moves along what is in the way. Returns the length of the way that was made.
    fn slide(&mut self, world: &Collision, way: DVec3) -> f64 {
        let start = self.feet();
        let mut feet = start;
        let (share, met) = self.advance(world, &mut feet, way);
        if let Some(normal) = met {
            let rest = way * (1.0 - share);
            self.advance(world, &mut feet, rest - normal * rest.dot(normal).min(0.0));
        }
        self.move_to(feet);
        (feet - start).length()
    }

    /// The number of the movable thing below the feet.
    pub fn stands_on(&self, world: &Collision) -> Option<usize> {
        if !self.is_on_floor() {
            return None;
        }
        let below = world.sweep(self.body(), self.feet(), -DVec3::Z * 4.0 * GAP);
        below.and_then(|Hit { mover, .. }| mover)
    }
}

/// Puts all of them there, whoever is in the way.
pub fn put(world: &mut Collision, moves: &Moves) {
    for (mover, place) in moves {
        world.put(*mover, *place);
    }
}

/// Does something as if the moving things were not there.
fn without<T>(world: &mut Collision, moves: &Moves, act: impl FnOnce(&Collision) -> T) -> T {
    let solid: Vec<_> = moves.iter().filter(|(n, _)| world.is_solid(*n)).collect();
    for (mover, _) in &solid {
        world.set_solid(*mover, false);
    }
    let result = act(world);
    for (mover, _) in &solid {
        world.set_solid(*mover, true);
    }
    result
}

fn corners([min, max]: [DVec3; 2]) -> [DVec3; 8] {
    [0, 1, 2, 3, 4, 5, 6, 7].map(|n: usize| {
        let pick = |axis: usize| [min, max][n >> axis & 1][axis];
        DVec3::new(pick(0), pick(1), pick(2))
    })
}

/// A place on the way from one place to another.
pub fn between(from: DAffine3, to: DAffine3, share: f64) -> DAffine3 {
    if share == 1.0 {
        return to;
    }
    let (_, from_turn, from_origin) = from.to_scale_rotation_translation();
    let (_, to_turn, to_origin) = to.to_scale_rotation_translation();
    DAffine3::from_rotation_translation(
        from_turn.slerp(to_turn, share),
        from_origin.lerp(to_origin, share),
    )
}
