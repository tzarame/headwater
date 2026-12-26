//! `env_shooter` throws pieces: concrete out of a wall, glass out of a car. `env_rotorshooter` does so in the wind
//! below a helicopter. Rules:
//! `docs/behaviour/map-physics.md`, 2.13.
//!
//! What the document wants otherwise, or leaves open:
//! - shortcut: those that would be a point there are things here too, with the box of their model. They cost
//!   more, but there are never more than [`MOST_DEBRIS`](crate::decisions::MOST_DEBRIS). Make them points if that
//!   is ever too much.
//! - All get paler in their last second, whether the player looks or not, as other pieces do.

use std::f64::consts::TAU;

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::TICK;
use headwater_world::keep;
use headwater_world::pieces::{self, OF, ROTOR_SHOOTER};
use headwater_world::placement::rotation;

use crate::Game;
use crate::object::{Id, Keys};
use crate::signals::steps;
use crate::wrecks::Piece;

/// Without this bit of `spawnflags` it is gone after the first time.
const REPEATS: u32 = 1;
/// The pieces burn.
const BURNS: u32 = 2;
/// How far the life of a piece differs from what the map says, as a share.
const DIFFERS: f64 = 0.05;
/// Turns in a second, and how much of that the slowest has.
const TURNS: f64 = 1.0;
const SLOWEST_TURN: f64 = 0.1;
/// A damaged map can ask for any number of them.
const MOST_SERIES: usize = 16;
const MOST_AT_ONCE: i64 = 64;

/// So far aside and above a helicopter still blows things away, in units.
const WIND_ASIDE: f64 = 300.0;
const WIND_ABOVE: f64 = 550.0;
const HELICOPTER: &str = "npc_helicopter";
/// How steep they fly up then, in degrees.
const RISES: f64 = 30.0;
/// Each looks for a helicopter only every so many steps.
const LOOKS_EVERY: u64 = 10;

/// How many pieces are still to come, and when the next one does.
struct Series {
    left: i64,
    next: u64,
}
keep!(struct Series { left, next });

#[derive(Default)]
pub struct Shooter {
    series: Vec<Series>,
    /// It lies in the wind of a helicopter, which takes the pieces in this step.
    blown_at: Option<u64>,
}
keep!(struct Shooter { series, blown_at });

impl Game {
    /// `Shoot`.
    pub(crate) fn shoot_pieces(&mut self, id: Id, shooter: &mut Shooter) {
        let entity = &self.entities[self.objects[&id].entity];
        let left = entity.whole("m_iGibs").clamp(0, MOST_AT_ONCE);
        if shooter.series.len() < MOST_SERIES {
            let next = self.now;
            shooter.series.push(Series { left, next });
        }
        self.acting.insert(id);
    }

    /// From the point below a helicopter to this place, if that one is near.
    fn wind_at(&self, place: DVec3) -> Option<DVec3> {
        let all = self.objects.values();
        let ways = all.filter(|object| object.class == HELICOPTER);
        let mut ways = ways.map(|object| place - object.place.translation);
        ways.find(|way| way.truncate().length() < WIND_ASIDE && (0.0..WIND_ABOVE).contains(&-way.z))
            .map(|way| way.with_z(0.0))
    }

    /// Returns whether it is time for the pieces of an `env_rotorshooter`.
    fn is_blown(&mut self, id: Id, shooter: &mut Shooter) -> bool {
        if self.now % LOOKS_EVERY == u64::from(id) % LOOKS_EVERY {
            let is_in_wind = self.wind_at(self.seen_at(id).translation).is_some();
            if !is_in_wind {
                shooter.blown_at = None;
            } else if shooter.blown_at.is_none() {
                let entities = self.entities.clone();
                let entity = &entities[self.objects[&id].entity];
                let key = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
                let differs = key("rotortimevariance") * (2.0 * self.random() - 1.0);
                let wait = (key("rotortime") + differs).max(0.0);
                shooter.blown_at = Some(self.now + steps(wait));
            }
        }
        shooter.blown_at.is_some_and(|step| step <= self.now)
    }

    pub(crate) fn work_shooter(&mut self, id: Id, shooter: &mut Shooter) {
        let is_by_wind = self.objects[&id].class == ROTOR_SHOOTER;
        if is_by_wind && shooter.series.is_empty() && self.is_blown(id, shooter) {
            shooter.blown_at = None;
            self.shoot_pieces(id, shooter);
        }
        if shooter.series.is_empty() {
            return;
        }
        let entities = self.entities.clone();
        let entity = &entities[self.objects[&id].entity];
        let delay = entity.number("delay").unwrap_or_default().max(0.0);
        let mut count = 0;
        for series in &mut shooter.series {
            while series.left > 0 && series.next <= self.now {
                series.left -= 1;
                count += 1;
                if delay > 0.0 {
                    series.next += steps(delay).max(1);
                }
            }
        }
        shooter.series.retain(|series| series.left > 0);
        let is_it = |own: &Entity| {
            let of = pieces::of_shooter(entity);
            of.is_some_and(|of| own.get(OF) == Some(of.as_bytes()))
        };
        if let Some(number) = entities.iter().position(is_it) {
            let thrown = (0..count).map(|_| self.thrown_piece(id, entity, number));
            let thrown = thrown.collect();
            self.strew(thrown);
        }
        if shooter.series.is_empty() {
            if !is_by_wind {
                self.acting.remove(&id);
            }
            if entity.flags() & REPEATS == 0 {
                self.remove(id, false);
            }
        }
    }

    /// A point in a ball with a radius of 1 around 0, any as likely as any other.
    fn in_a_ball(&mut self) -> DVec3 {
        // Half of all points of a cube are in its ball, so nobody ever sees the last resort.
        let mut points = (0..32).map(|_| self.vector());
        let point = points.find(|point| point.length_squared() <= 1.0);
        point.unwrap_or_default()
    }

    fn thrown_piece(&mut self, id: Id, entity: &Entity, number: usize) -> Piece {
        let place = self.seen_at(id);
        let key = |key: &str| entity.number(key).unwrap_or_default();
        let ahead = match self.wind_at(place.translation) {
            // Nobody has turned those of the maps.
            Some(away) if self.objects[&id].class == ROTOR_SHOOTER => {
                let away = away.normalize_or(DVec3::X);
                away * RISES.to_radians().cos() + DVec3::Z * RISES.to_radians().sin()
            }
            _ => place.transform_vector3(DVec3::X).normalize_or(DVec3::X),
        };
        // A large one is to all sides, a small one a narrow beam that is round, wherever it goes.
        let aside = self.in_a_ball() * key("m_flVariance");
        let way = (ahead + aside).normalize_or(ahead);
        let life = key("m_flGibLife") * (1.0 + DIFFERS * (2.0 * self.random() - 1.0));
        let axis = self.vector().normalize_or(DVec3::Z);
        let turns = TURNS * TAU * self.between([SLOWEST_TURN, 1.0]);
        let angles = entity.numbers("gibangles").unwrap_or_default();
        let turn = rotation(angles).as_dmat3();
        Piece {
            number,
            place: DAffine3::from_mat3_translation(turn, place.translation),
            along: way * key("m_flVelocity"),
            around: axis * turns,
            lasts: Some(life.max(TICK.as_secs_f64())),
            burns: entity.flags() & BURNS != 0,
        }
    }
}
