//! Ladders. The map gives their ends and places to get off (`docs/behaviour/map-logic.md`, 3.13); how
//! one climbs is not described anywhere, so the rest is a decision of the engine:
//!
//! - who walks towards a ladder and looks up or ahead climbs up, who looks down climbs down;
//! - without a key for walking the player hangs still;
//! - a jump leads to the nearest place to get off on the side where the player wants to go. Without
//!   one it lets go;
//! - at the upper end the player steps to the nearest such place, first of all where the eyes look. If
//!   there is none, to the nearest floor.

use glam::{DVec2, DVec3};

use headwater_world::keep;

use crate::collision::Collision;
use crate::player::{Controls, GAP, Player, TICK, closest_allowed};

/// Who looks down more steeply than this climbs down, in degrees.
const DOWNWARDS: f32 = 15.0;
/// How far from the upper end a floor is looked for, in units.
const STEP_OFF: f64 = 72.0;

/// Places to get off are not farther than this from the feet, aside and up or down, in units. Most are
/// about 48 aside and 5 above their floor.
const REACH_OF_EXITS: [f64; 2] = [80.0, 24.0];

/// What the player does on a ladder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Climb {
    Hangs,
    /// Goes from the ladder to a floor.
    StepsOff(DVec3),
    /// Gets out of the water: from the place below, up and onto an edge, with this speed.
    PullsUp(DVec3, DVec3, f64),
    /// Let go, and does not hold on again before there is a floor, or the ladder is out of reach in water.
    LetsGo,
}
keep!(
    enum Climb {
        Hangs,
        StepsOff(there),
        PullsUp(below, there, speed),
        LetsGo,
    }
);

impl Player {
    /// Moves a player who is on a ladder, or gets onto one. Returns `false` if the player is not on a
    /// ladder and has to move in another way.
    pub(crate) fn climb(
        &mut self,
        controls: &Controls,
        direction: DVec2,
        world: &Collision,
    ) -> bool {
        let time = TICK.as_secs_f64();
        if self.climbs == Some(Climb::LetsGo) {
            // In water there is no floor, and it is enough to be away from it.
            let is_away = self.swims && self.ladders_beside(world).next().is_none();
            if !self.is_on_floor() && !is_away {
                return false;
            }
            self.climbs = None;
        }
        if let Some(Climb::StepsOff(there)) = self.climbs {
            self.step_off(there, time, world);
            return self.climbs.is_some();
        }
        if let Some(Climb::PullsUp(below, there, speed)) = self.climbs {
            self.pull_up(below, there, speed * time, world);
            return self.climbs.is_some();
        }
        let is_on = self.climbs.is_some();
        let up = f64::from(controls.walk[0])
            * if controls.look[0] > DOWNWARDS {
                -1.0
            } else {
                1.0
            };
        let feet = self.feet();
        let numbers = self.numbers;
        let near = self.ladders_beside(world).filter(|&(aside, bottom, top)| {
            // Nobody gets onto a ladder without wanting to go along it.
            is_on
                || direction.dot(aside) >= 0.0
                    && (up > 0.0 && feet.z < top.z - GAP
                        || up < 0.0 && feet.z > bottom.z + 2.0 * GAP)
        });
        let nearest = near.min_by(|a, b| a.0.length().total_cmp(&b.0.length()));
        let Some((aside, bottom, top)) = nearest else {
            self.climbs = None;
            return false;
        };
        if is_on && controls.jump {
            let exit = self.exit(direction, world);
            self.climbs = Some(exit.map_or(Climb::LetsGo, Climb::StepsOff));
            return exit.is_some();
        }
        self.climbs = Some(Climb::Hangs);
        self.leave_floor();

        let speed = numbers.climb_speed * time;
        let mut feet = feet;
        let towards = aside.clamp_length_max(speed).extend(0.0);
        let (share, met) = self.advance(world, &mut feet, towards);
        if let Some(rail) = met {
            // Along it, or whoever comes from the side hangs there for ever.
            let rest = closest_allowed(towards * (1.0 - share), &[rail]);
            self.advance(world, &mut feet, rest.with_z(0.0));
        }
        let left = if up > 0.0 { top.z } else { bottom.z } - feet.z;
        let way = (up * speed).clamp(left.min(0.0), left.max(0.0));
        let (_, met) = self.advance(world, &mut feet, DVec3::Z * way);
        self.move_to(feet);
        if up > 0.0 && feet.z >= top.z - 2.0 * GAP {
            let ahead = DVec2::from_angle(f64::from(controls.look[1]).to_radians());
            let exit = [ahead, DVec2::ZERO].into_iter();
            let exit = exit.filter_map(|side| self.exit(side, world)).next();
            if let Some(there) = exit.or_else(|| self.floor_beside(top, ahead, world)) {
                self.climbs = Some(Climb::StepsOff(there));
            }
        } else if up < 0.0 && (feet.z <= bottom.z + GAP || met.is_some_and(|n| self.is_floor(n))) {
            // Falls the last bit or already stands.
            self.climbs = None;
        }
        true
    }

    /// The ladders within reach: the way to each of them, its lower and its upper end.
    fn ladders_beside(&self, world: &Collision) -> impl Iterator<Item = (DVec2, DVec3, DVec3)> {
        let feet = self.feet();
        let numbers = self.numbers;
        let ends = world.ladders.iter();
        ends.filter_map(move |&[a, b]| {
            let [bottom, top] = if a.z < b.z { [a, b] } else { [b, a] };
            let height = (feet.z - bottom.z) / (top.z - bottom.z);
            let axis = bottom.lerp(top, height.clamp(0.0, 1.0));
            let aside = (axis - feet).truncate();
            let is_beside = aside.length() <= numbers.ladder_reach
                && feet.z > bottom.z - numbers.step_height
                && feet.z < top.z + numbers.step_height;
            is_beside.then_some((aside, bottom, top))
        })
    }

    /// The nearest place to get off the ladder on this side, if there is a free way to it.
    fn exit(&self, side: DVec2, world: &Collision) -> Option<DVec3> {
        let from = self.feet();
        let way = |place: &DVec3| *place - from;
        let [aside, up] = REACH_OF_EXITS;
        let near = world.ladder_exits.iter().filter(|place| {
            let way = way(place);
            let is_near = way.truncate().length() <= aside && way.z.abs() <= up;
            is_near && way.truncate().dot(side) >= 0.0
        });
        let free = near.filter(|place| {
            let mut feet = from;
            self.advance(world, &mut feet, DVec3::Z * way(place).z);
            self.advance(world, &mut feet, way(place).with_z(0.0));
            feet.distance(**place) < 0.5
        });
        free.min_by(|a, b| way(a).length().total_cmp(&way(b).length()))
            .copied()
    }

    /// The nearest floor around the upper end of a ladder that can be reached from there.
    fn floor_beside(&self, top: DVec3, ahead: DVec2, world: &Collision) -> Option<DVec3> {
        let step = self.numbers.step_height;
        // Straight ahead, then more and more to both sides.
        let turns =
            (0..=16).map(|n| f64::from(n / 2 + n % 2) * if n % 2 == 0 { 22.5 } else { -22.5 });
        let directions = turns.map(|turn| DVec2::from_angle(turn.to_radians()).rotate(ahead));
        directions
            .flat_map(|direction| {
                (2..=(STEP_OFF / 8.0) as usize).map(move |n| direction * (n as f64 * 8.0))
            })
            // Something can be right above, but not a little to the side.
            .flat_map(|aside| [0.0, 8.0].map(|first| (aside, aside.clamp_length_max(first))))
            .find_map(|(aside, first)| {
                let mut feet = self.feet();
                self.advance(world, &mut feet, first.extend(0.0));
                self.advance(world, &mut feet, DVec3::Z * step);
                self.advance(world, &mut feet, (aside - first).extend(0.0));
                if (feet - self.feet()).truncate().distance(aside) > 0.5 {
                    return None;
                }
                let (_, met) = self.advance(world, &mut feet, -DVec3::Z * 2.0 * step);
                let is_near = (feet.z - top.z).abs() < step;
                (is_near && met.is_some_and(|normal| self.is_floor(normal))).then_some(feet)
            })
    }

    fn step_off(&mut self, there: DVec3, time: f64, world: &Collision) {
        let speed = self.numbers.climb_speed * time;
        let mut feet = self.feet();
        let aside = (there - feet).truncate();
        // First as high as the floor and a little more, then over it.
        let rise = (there.z + 2.0 * GAP - feet.z).clamp(0.0, speed);
        self.advance(world, &mut feet, DVec3::Z * rise);
        let (share, _) = self.advance(world, &mut feet, aside.clamp_length_max(speed).extend(0.0));
        self.move_to(feet);
        if aside.length() <= speed || share == 0.0 && rise < speed {
            self.climbs = None;
        }
    }
}
