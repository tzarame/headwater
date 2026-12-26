//! The ball of the AR2: it flies without falling, bounces off everything, turns to an enemy who is near its
//! way, and whoever it touches is gone. `docs/behaviour/weapons.md`, section 4.9.
//!
//! What the document leaves open is decided here:
//! - Friends of the player and people without a gun stop it like a wall, as with all other weapons.
//! - It pushes things like the gravity gun does, at its end the less the farther away they are.

use glam::{DAffine3, DQuat, DVec3};
use headwater_movement::{Body, Player, TICK};
use headwater_world::decisions::{
    BALL_HARM, BALL_LIVES, BALL_PUSHES, BALL_SPEED, BALL_WIDTH, MOST_BALLS,
};
use headwater_world::items::BALL;
use headwater_world::keep;

use crate::Game;
use crate::damage::{Blow, harm};
use crate::decisions::{GUN_DISTANCE, PULL_WIDTH, PULLS_WITHIN, PUSHES_WITHIN};
use crate::kit::number;
use crate::object::{Id, Kind, PLAYER};
use crate::signals::steps;
use crate::sounds::Event;
use crate::weapons::{BULLET, Strike};

const BOUNCES: &str = "NPC_CombineBall.Impact";
const KILLS: &str = "NPC_CombineBall.KillImpact";
const EXPLODES: &str = "NPC_CombineBall.Explosion";
const IN_THE_GUN: &str = "NPC_CombineBall.HoldingInPhysCannon";
/// What somebody cries who is gone because of it.
pub const SCREAMS: &str = "NPC_CombineS.DissolveScream";
pub const SOUNDS: [&str; 5] = [BOUNCES, KILLS, EXPLODES, IN_THE_GUN, SCREAMS];

/// What moves through the map.
const SPHERE: Body = Body {
    width: BALL_WIDTH,
    height: BALL_WIDTH,
};
/// So much it takes from whoever it touches.
const ALL: f64 = 1e6;
/// It meets no more than so many walls, things and people in one step.
const MOST_MEETINGS: usize = 8;
/// It stays so far away from walls.
const GAP: f64 = 0.1;

#[derive(Default)]
pub struct Ball {
    pub velocity: DVec3,
    /// The step of its end.
    ends: u64,
    /// The gravity gun holds it.
    is_held: bool,
    /// The box in which it flies without end.
    pub nest: Option<Id>,
}
keep!(struct Ball { velocity, ends, is_held, nest });

impl Ball {
    pub fn in_nest(nest: Id, velocity: DVec3) -> Self {
        Self {
            velocity,
            nest: Some(nest),
            ..Self::default()
        }
    }
}

impl Game {
    /// Where the balls in the air are, and how fast.
    pub fn balls(&self) -> impl Iterator<Item = (DVec3, DVec3)> {
        self.objects
            .values()
            .filter_map(|object| match &object.kind {
                Kind::Ball(ball) => Some((object.place.translation, ball.velocity)),
                _ => None,
            })
    }

    /// The player shoots one. It is not born inside of a wall.
    pub(crate) fn launch_ball(&mut self, player: &Player, ahead: DVec3) {
        let flying = self.ids_of_balls().filter(|id| self.nest_of(*id).is_none());
        let flying: Vec<_> = flying.collect();
        if flying.len() >= MOST_BALLS {
            self.burst_ball(flying[0]);
        }
        let place = self.before_eyes(player, ahead, BALL_WIDTH);
        let Some(id) = self.make(BALL, DAffine3::from_translation(place)) else {
            return;
        };
        self.set_solid(id, false);
        if let Some(object) = self.objects.get_mut(&id) {
            object.kind = Kind::Ball(Ball {
                velocity: ahead * BALL_SPEED,
                ends: self.now + steps(BALL_LIVES),
                ..Ball::default()
            });
        }
        self.acting.insert(id);
    }

    fn nest_of(&self, id: Id) -> Option<Id> {
        match &self.objects.get(&id)?.kind {
            Kind::Ball(ball) => ball.nest,
            _ => None,
        }
    }

    /// Its model is flat: that side looks at the player.
    pub(crate) fn put_ball(&mut self, id: Id, place: DVec3) {
        let way = self.player_eyes - place;
        let up = way.z.atan2(way.truncate().length());
        let turn = DQuat::from_rotation_z(way.y.atan2(way.x)) * DQuat::from_rotation_y(-up);
        self.put(id, DAffine3::from_rotation_translation(turn, place));
    }

    fn ids_of_balls(&self) -> impl Iterator<Item = Id> {
        let all = self.acting.iter().copied();
        all.filter(|id| {
            let object = self.objects.get(id);
            object.is_some_and(|own| matches!(own.kind, Kind::Ball(_)))
        })
    }

    /// The place this far ahead of the eyes, or before the wall that is nearer.
    fn before_eyes(&self, player: &Player, ahead: DVec3, far: f64) -> DVec3 {
        let half = DVec3::Z * SPHERE.height / 2.0;
        let way = ahead * far;
        let hit = self.world.sweep(SPHERE, player.eyes() - half, way);
        player.eyes() + way * hit.map_or(1.0, |hit| hit.share)
    }

    /// One step of its flight.
    pub(crate) fn fly_ball(&mut self, id: Id, ball: &mut Ball) {
        if ball.is_held {
            return;
        }
        if let Some(nest) = ball.nest {
            self.hover_ball(id, ball, nest);
            return;
        }
        if self.now >= ball.ends {
            self.burst_ball(id);
            return;
        }
        let mut place = self.objects[&id].place;
        let mut left = TICK.as_secs_f64();
        for _ in 0..MOST_MEETINGS {
            let from = place.translation;
            let Some(strike) = self.trace(SPHERE, from, ball.velocity * left) else {
                place.translation += ball.velocity * left;
                break;
            };
            place.translation = strike.place + strike.normal * SPHERE.width / 2.0;
            left -= place.translation.distance(from) / ball.velocity.length();
            left = left.max(0.0);
            if self.meet_ball(id, strike, ball) {
                continue;
            }
            let into = ball.velocity.dot(strike.normal).min(0.0);
            ball.velocity -= strike.normal * into * 2.0;
            place.translation += strike.normal * GAP;
            self.sparks.push((strike.place, strike.normal, self.now));
            self.tell(id, Event::Plays(BOUNCES.to_owned()));
            self.seek(ball, place.translation);
        }
        let bottom = self.world.bottom();
        let is_lost = bottom.is_none_or(|bottom| place.translation.z < bottom);
        if is_lost || !place.translation.is_finite() {
            self.remove(id, false);
        } else {
            self.put_ball(id, place.translation);
            self.enter_nest(ball, place.translation);
        }
    }

    /// It has touched something. Returns whether that is out of its way now.
    fn meet_ball(&mut self, id: Id, strike: Strike, ball: &Ball) -> bool {
        let Some((other, _)) = strike.thing else {
            return false;
        };
        let is_alive = self.people.contains(&other);
        if is_alive && !self.is_living_enemy(other) {
            return false;
        }
        let blow = Blow {
            amount: if is_alive { ALL } else { BALL_HARM },
            kind: if is_alive {
                harm::DISSOLVE
            } else {
                harm::CRUSH
            },
            from: Some(strike.place - ball.velocity),
            at: Some(strike.place),
            by: PLAYER,
        };
        let is_gone = self.hurt(other, blow);
        if is_gone && is_alive {
            self.tell(id, Event::Plays(KILLS.to_owned()));
        }
        is_gone
    }

    /// After a wall it turns to the nearest enemy who is hardly beside its way.
    fn seek(&self, ball: &mut Ball, place: DVec3) {
        let most = number(&self.arms.skill, "sk_combineball_seek_angle").to_radians();
        let ways = self.people.iter().filter_map(|id| {
            let object = &self.objects[id];
            let is_foe = object.is_visible && self.is_living_enemy(*id) && self.fights_player(*id);
            let [min, max] = self.world.bounds(object.mover.filter(|_| is_foe)?);
            let way = min.midpoint(max) - place;
            let is_near = way.angle_between(ball.velocity) <= most;
            (is_near && self.is_clear(place, place + way)).then_some(way)
        });
        let nearest = ways.min_by(|a, b| a.length().total_cmp(&b.length()));
        if let Some(way) = nearest {
            ball.velocity = way.normalize_or_zero() * ball.velocity.length();
        }
    }

    /// Its end, which harms nobody.
    fn burst_ball(&mut self, id: Id) {
        let place = self.objects[&id].place.translation;
        self.tell(id, Event::Plays(EXPLODES.to_owned()));
        for away in [DVec3::Z, DVec3::X, DVec3::Y, DVec3::NEG_X, DVec3::NEG_Y] {
            self.sparks.push((place, away, self.now));
        }
        for thing in self.things.clone() {
            let body = self.objects.get(&thing).and_then(|object| object.body);
            let Some(body) = body.filter(|body| self.bodies.is_loose(*body)) else {
                continue;
            };
            let middle = self.bodies.middle(body);
            let share = 1.0 - middle.distance(place) / BALL_PUSHES;
            // The thing itself does not count.
            let before = self.trace(BULLET, place, middle - place);
            let is_open = before.is_none_or(|own| own.thing.is_some_and(|(own, _)| own == thing));
            if share > 0.0 && is_open {
                let mass = self.bodies.mass(body);
                let way = (middle - place).normalize_or_zero();
                let push = way * Self::gun_speed(mass) * mass * share;
                self.bodies.strike(body, push, middle);
            }
        }
        self.remove(id, false);
    }

    // In the gravity gun.

    /// The gun catches a ball that comes by, holds it as long as the player wants, and sends it off again.
    /// Returns whether it has to do with one.
    pub(crate) fn work_ball(
        &mut self,
        player: &Player,
        ahead: DVec3,
        [pushes, pulls]: [bool; 2],
    ) -> Option<Caught> {
        if let Some(id) = self.claws.ball {
            if !self.objects.contains_key(&id) {
                self.claws.ball = None;
                return None;
            }
            let place = self.before_eyes(player, ahead, GUN_DISTANCE);
            self.put_ball(id, place);
            return Some(Caught::Holds);
        }
        if !(pushes || pulls) || self.is_holding() {
            return None;
        }
        let eyes = player.eyes();
        let reach = if pushes { PUSHES_WITHIN } else { PULLS_WITHIN };
        let near = self.ids_of_balls().filter_map(|id| {
            let place = self.objects[&id].place.translation;
            let along = (place - eyes).dot(ahead);
            let aside = place.distance(eyes + ahead * along);
            let is_before = (0.0..reach).contains(&along) && aside < PULL_WIDTH + BALL_WIDTH;
            (is_before && self.is_clear(eyes, place)).then_some((along, id))
        });
        let (_, id) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        self.claws.ball = Some(id);
        let nest = self.nest_of(id);
        self.with_ball(id, |ball| (ball.is_held, ball.nest) = (true, None));
        if let Some(nest) = nest {
            self.leave_nest(nest);
        }
        if pushes {
            self.let_ball_go(ahead * Self::gun_speed(0.0));
            return Some(Caught::Pushed);
        }
        self.tell(id, Event::Hums(IN_THE_GUN.to_owned()));
        Some(Caught::Takes)
    }

    fn with_ball(&mut self, id: Id, act: impl FnOnce(&mut Ball)) {
        if let Some(object) = self.objects.get_mut(&id)
            && let Kind::Ball(ball) = &mut object.kind
        {
            act(ball);
        }
    }

    /// The gun holds it no longer. All of its time begins anew.
    pub(crate) fn let_ball_go(&mut self, velocity: DVec3) {
        let Some(id) = self.claws.ball.take() else {
            return;
        };
        let ends = self.now + steps(BALL_LIVES);
        self.with_ball(id, |ball| {
            *ball = Ball {
                velocity,
                ends,
                ..Ball::default()
            }
        });
        self.tell(id, Event::Quiet(IN_THE_GUN.to_owned()));
    }
}

/// What the gravity gun does with a ball.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Caught {
    Takes,
    Holds,
    /// It has sent off one that was in the air.
    Pushed,
}
