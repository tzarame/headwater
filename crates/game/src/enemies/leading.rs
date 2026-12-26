//! How a helicopter stays before a boat and drops bombs there, and what it flies around.
//! `docs/behaviour/helicopter.md`, sections 2.2, 2.3 and 3.2.

use glam::DVec3;
use headwater_movement::Player;

use super::Enemy;
use super::helicopter::{Chopper, Manner, NEAR_POINT};
use crate::Game;
use crate::object::{Id, Keys, PLAYER};
use crate::signals::steps;

/// It is where the boat will be in so many seconds, and no nearer to it than this. A boat that is slower than
/// the last number stands: it does not get to a bomb so far before it. Then it stays above it.
const AHEAD_BY: f64 = 1.5;
const AHEAD: f64 = 500.0;
const STANDS: f64 = 50.0;
/// A bomb falls so often, if the boat is not farther away than this. Our own: from farther away it is over
/// before the boat is there.
const BOMB_EVERY: f64 = 1.2;
pub const BOMBS_WITHIN: f64 = 2000.0;
/// Bit of a sphere: it does not fly above or below it either. And one of its own: it does not care for them.
const IS_COLUMN: u32 = 65_536;
const KNOWS_NO_SPHERES: u32 = 524_288;
/// So far it stays away from the edge of a sphere, and from so far away it flies past it. Our own: from its full
/// speed it needs 900 units to stop.
const BESIDE: f64 = 100.0;
const TURNS_BEFORE: f64 = 1000.0;

/// The place on a leg of a path that is nearest to another place, or that is so if one looks from above.
fn nearest(leg: &[DVec3], place: DVec3, is_flat: bool) -> DVec3 {
    let flat = |way: DVec3| if is_flat { way.with_z(0.0) } else { way };
    let way = flat(leg[1] - leg[0]);
    let share = flat(place - leg[0]).dot(way) / way.length_squared().max(1.0);
    leg[0].lerp(leg[1], share.clamp(0.0, 1.0))
}

/// The middle of a boat and its velocity.
pub type Drive = (DVec3, DVec3);

impl Game {
    /// The boat in which its prey sits, if it shall stay before that. Our own: it hears where that drives and
    /// does not have to see it, or it would fly away from a boat behind the next bend.
    pub(super) fn boat_of_prey(&self, id: Id, enemy: &Enemy, chopper: &Chopper) -> Option<Drive> {
        let stays_before = matches!(chopper.manner, Manner::Bombs | Manner::Leads);
        if !stays_before || self.is_dead() || !self.hates(id, enemy, PLAYER) {
            return None;
        }
        let body = self.objects.get(&self.ridden()?)?.body?;
        Some((self.bodies.middle(body), self.bodies.velocity(body)))
    }

    /// Where the points of its path are, and the first one again if they make a circle.
    pub(super) fn places_of(&self, chopper: &Chopper) -> Vec<DVec3> {
        let route = &chopper.route;
        let points = route.points.iter().filter_map(|id| self.objects.get(id));
        let mut points: Vec<_> = points.map(|own| own.place.translation).collect();
        points.extend(points.first().copied().filter(|_| route.is_round));
        points
    }

    /// The place on its path where it is before a boat that drives, and above one that stands.
    pub(super) fn place_before(&self, chopper: &Chopper, (boat, velocity): Drive) -> Option<DVec3> {
        let points = self.places_of(chopper);
        let later = boat + velocity * AHEAD_BY;
        let far = |place: DVec3| (place - later).truncate().length();
        let legs = points.windows(2).enumerate();
        let legs = legs.map(|(n, leg)| (n, nearest(leg, later, true)));
        let (leg, place) = legs.min_by(|a, b| far(a.1).total_cmp(&far(b.1)))?;
        if velocity.truncate().length() < STANDS {
            return Some(place);
        }
        // Along the path to where the boat drives, until it is far enough ahead.
        let next: Vec<_> = if velocity.dot(points[leg + 1] - points[leg]) >= 0.0 {
            points[leg + 1..].to_vec()
        } else {
            points[..=leg].iter().rev().copied().collect()
        };
        let mut from = place;
        for to in next {
            let way = to - from;
            // No leg of the maps is longer than 100 of them.
            let pieces = (way.length() / NEAR_POINT).ceil().clamp(1.0, 1000.0) as usize;
            for n in 0..=pieces {
                let place = from + way * (n as f64 / pieces as f64);
                if (place - boat).truncate().length() >= AHEAD {
                    return Some(place);
                }
            }
            from = to;
        }
        Some(from)
    }

    /// It tells the map of the points of its path also while it does not fly from one to the next.
    pub(super) fn pass_on_the_way(&mut self, id: Id, chopper: &mut Chopper) {
        let own = self.objects[&id].place.translation;
        let is_there = |point: &Id| {
            self.objects.get(point).is_some_and(|object| {
                object.place.translation.distance(own) <= self.radius_of(*point)
            })
        };
        let Some(at) = chopper.route.points.iter().position(is_there) else {
            return;
        };
        let point = chopper.route.points[at];
        chopper.route.at = at;
        chopper.route.is_there = true;
        if chopper.passed.replace(point) != Some(point) {
            self.fire(point, "OnPass", "", id);
        }
    }

    /// Lets bombs fall before a boat, and where the map wants them.
    pub(super) fn bomb(
        &mut self,
        id: Id,
        chopper: &mut Chopper,
        boat: Option<Drive>,
        player: &Player,
    ) {
        for (target, is_ruthless) in std::mem::take(&mut chopper.targets) {
            self.drop_bomb_at(id, target, is_ruthless, player);
        }
        if chopper.manner != Manner::Bombs || self.now < chopper.bombs {
            return;
        }
        let own = self.objects[&id].place.translation;
        let is_before = boat.is_some_and(|(boat, velocity)| {
            let way = (own - boat).truncate();
            way.length() < BOMBS_WITHIN
                && velocity.truncate().length() >= STANDS
                && way.dot(velocity.truncate()) > 0.0
        });
        if is_before {
            chopper.bombs = self.now + steps(BOMB_EVERY);
            self.drop_bomb(id, chopper.velocity);
        }
    }

    /// How it has to fly to get around the spheres and boxes that the map wants it to avoid.
    pub(super) fn past_spheres(
        &self,
        enemy: &Enemy,
        path: &[DVec3],
        middle: DVec3,
        mut wanted: DVec3,
        most: f64,
    ) -> DVec3 {
        if enemy.flags & KNOWS_NO_SPHERES != 0 {
            return wanted;
        }
        for own in self.objects.values() {
            let (center, radius, is_column) = match &own.class[..] {
                "npc_heli_avoidsphere" => {
                    let entity = &self.entities[own.entity];
                    let radius = entity.number("radius").unwrap_or_default();
                    let is_column = entity.flags() & IS_COLUMN != 0;
                    (own.place.translation, radius.max(0.0), is_column)
                }
                "npc_heli_avoidbox" => {
                    let Some(mover) = own.mover else {
                        continue;
                    };
                    let [min, max] = self.world.bounds(mover);
                    (min.midpoint(max), min.distance(max) / 2.0, false)
                }
                _ => continue,
            };
            let flat = |way: DVec3| if is_column { way.with_z(0.0) } else { way };
            // Its path counts for more than any of them. They keep it away where it turns, and where it flies
            // from one path to another.
            let enters = |leg: &[DVec3]| {
                flat(nearest(leg, center, is_column) - center).length() < radius + BESIDE
            };
            if path.windows(2).any(enters) {
                continue;
            }
            let to = flat(center - middle);
            let speed = flat(wanted);
            let ahead = speed.normalize_or_zero();
            let along = to.dot(ahead);
            let aside = to - ahead * along;
            let left = to.length() - radius;
            if left < 0.0 {
                // It gets out on the shortest way.
                let out = -to.normalize_or(DVec3::Z);
                wanted += out * (most * (1.0 + left.abs() / radius.max(1.0)));
            } else if along > 0.0 && left < TURNS_BEFORE && aside.length() < radius + BESIDE {
                // On the side where it passes the middle anyway.
                let side = (-aside)
                    .try_normalize()
                    .unwrap_or(ahead.any_orthonormal_vector());
                let edge = to + side * (radius + BESIDE);
                wanted += edge.normalize_or_zero() * speed.length() - speed;
            }
        }
        wanted.clamp_length_max(most)
    }
}
