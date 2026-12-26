use std::time::Duration;

use glam::{DVec2, DVec3};
use headwater_world::keep;
use headwater_world::placement::rotation;

use crate::collision::{Body, Collision};
use crate::ladder::Climb;
use crate::numbers::Numbers;
use crate::water::Water;

/// Movement always advances by this much, no matter how often pictures are drawn. A choice of the
/// engine.
pub const TICK: Duration = Duration::from_millis(10);

/// Speeds of the fly mode. A choice of the engine, the game has nothing to compare with.
const FLY_SPEED: f64 = 400.0;
const FAST_FLY_SPEED: f64 = 1600.0;

/// The distance kept from everything solid, in units (`docs/behaviour/movement.md`, 14). It lies in the
/// middle between 0.002, the error of the largest numbers of the maps, and 0.01, the smallest step and
/// the smallest slit that somebody has built.
pub const GAP: f64 = 1.0 / 256.0;

/// How high the body of somebody is who sits, in units.
const SEATED_HEIGHT: f64 = 40.0;

/// How often the way can bend within one tick.
const MOST_BENDS: usize = 8;
/// Whoever would slide down by less than this share of a free fall does not slide at all.
const HELD: f64 = 0.05;

/// How far around a blocked player a free place is looked for.
const SEARCH: f64 = 256.0;

/// What the user wants during one tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// Forwards and to the left, from -1 to 1.
    pub walk: [f32; 2],
    pub is_fast: bool,
    /// The key was pressed since the last tick. Has no meaning in the air.
    pub jump: bool,
    pub crouch: bool,
    /// Only for the fly mode, in water and for the brakes of a boat, from -1 to 1.
    pub up: f32,
    /// Pitch and yaw in degrees.
    pub look: [f32; 2],
}

/// How the fly mode ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Landing {
    Here,
    /// Something was in the way. The place is this far from the old one.
    Moved(f64),
    /// There is no usable place near, the player still flies.
    StillFlying,
}

#[derive(Clone)]
pub struct Player {
    pub(crate) numbers: Numbers,
    feet: DVec3,
    /// Compared with the thing that the player stands on.
    velocity: DVec3,
    /// Of the thing below the feet, if it moved the player since the last tick.
    ride: DVec3,
    /// The last tick ended a fall.
    has_landed: bool,
    pub(crate) climbs: Option<Climb>,
    /// Direction away from the floor the player stands on, `None` in the air.
    floor: Option<DVec3>,
    is_flying: bool,
    /// Where the eyes of somebody are who sits in something that moves, against the feet.
    seat: Option<DVec3>,
    /// The water at the feet. Whoever moves the player sets it before each tick.
    pub water: Option<Water>,
    pub(crate) swims: bool,
    /// From 0, standing, to 1, crouched. The eyes follow it.
    lowered: f64,
    /// The body is small only at the end of crouching, so the eyes are always inside it.
    is_small: bool,
    legs: Legs,
    /// They have gone up since the player was on a floor, and do that only once.
    has_tucked: bool,
}
keep!(struct Player {
    numbers, feet, velocity, ride, has_landed, climbs, floor, is_flying, seat, water, swims, lowered,
    is_small, legs, has_tucked,
});

/// What the legs of somebody do who crouches in the air (`docs/behaviour/movement.md`, 7.1): the body shrinks
/// towards its middle there, and not towards the floor.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Legs {
    /// As on a floor: only the head goes down.
    Down,
    /// Until the body is small only the eyes show it: they sink less far. Then the feet go up at once, inside of
    /// where the body was.
    Rise,
    Up,
}
keep!(
    enum Legs {
        Down,
        Rise,
        Up,
    }
);

impl Player {
    /// Starts in the air, the fly mode is off. The place does not have to be free: see
    /// [`Player::stop_flying`].
    pub fn new(numbers: Numbers, feet: DVec3) -> Self {
        Self {
            numbers,
            feet,
            velocity: DVec3::ZERO,
            ride: DVec3::ZERO,
            has_landed: false,
            climbs: None,
            floor: None,
            is_flying: false,
            seat: None,
            water: None,
            swims: false,
            lowered: 0.0,
            is_small: false,
            legs: Legs::Down,
            has_tucked: false,
        }
    }

    /// Somebody who comes in the middle of a movement.
    pub fn on_the_way(numbers: Numbers, feet: DVec3, velocity: DVec3, is_crouched: bool) -> Self {
        Self {
            velocity,
            lowered: if is_crouched { 1.0 } else { 0.0 },
            is_small: is_crouched,
            ..Self::new(numbers, feet)
        }
    }

    /// The body needs less room than that of somebody who stands.
    pub fn is_crouched(&self) -> bool {
        self.is_small
    }

    pub fn feet(&self) -> DVec3 {
        self.feet
    }

    pub fn velocity(&self) -> DVec3 {
        self.velocity
    }

    pub fn eyes(&self) -> DVec3 {
        if let Some(eyes) = self.seat {
            return self.feet + eyes;
        }
        let sinks = self.sinks(self.legs) * self.lowered;
        self.feet + DVec3::Z * (self.numbers.standing_eyes - sinks)
    }

    /// How far the feet go up in the air.
    fn tucks(&self) -> f64 {
        (self.numbers.standing_height - self.numbers.crouched_height) / 2.0
    }

    /// How far the eyes sink towards the feet until the body is small.
    fn sinks(&self, legs: Legs) -> f64 {
        let whole = self.numbers.standing_eyes - self.numbers.crouched_eyes;
        match legs {
            Legs::Rise => whole - self.tucks(),
            Legs::Down | Legs::Up => whole,
        }
    }

    /// Changes what the legs do, and leaves the eyes where they are.
    fn turn_legs(&mut self, legs: Legs) {
        self.lowered *= self.sinks(self.legs) / self.sinks(legs);
        self.legs = legs;
    }

    pub fn is_on_floor(&self) -> bool {
        self.floor.is_some()
    }

    pub fn is_flying(&self) -> bool {
        self.is_flying
    }

    pub fn is_seated(&self) -> bool {
        self.seat.is_some()
    }

    /// Whether nothing stops the player, and the player stops nothing.
    pub fn is_apart(&self) -> bool {
        self.is_flying || self.is_seated()
    }

    /// Something that moves by itself takes the player along, with the eyes and the feet at these
    /// places. Until [`Self::teleport`] nothing else moves the player.
    pub fn sit(&mut self, feet: DVec3, eyes: DVec3, velocity: DVec3) {
        self.leave_floor();
        self.climbs = None;
        self.swims = false;
        self.is_small = false;
        self.lowered = 0.0;
        self.legs = Legs::Down;
        self.feet = feet;
        self.velocity = velocity;
        self.seat = Some(eyes - feet);
    }

    /// Where the feet of somebody would be who has the eyes there and stands, or crouches if there is
    /// no room for that. The floor may lift whoever stands by a step.
    pub fn room_below(&self, eyes: DVec3, world: &Collision) -> Option<(DVec3, bool)> {
        let Numbers {
            standing_eyes,
            crouched_eyes,
            ..
        } = self.numbers;
        let is_free = |feet, is_small| world.is_free(self.body_of_size(is_small), feet);
        let feet = eyes - DVec3::Z * standing_eyes;
        let step = DVec3::Z * self.numbers.step_height;
        if is_free(feet + step, false) {
            let floor = world.sweep(self.body_of_size(false), feet + step, -step);
            let lifts = floor.map(|floor| step * (1.0 - floor.share) + DVec3::Z * GAP);
            return Some((feet + lifts.unwrap_or_default(), false));
        }
        let small = eyes - DVec3::Z * crouched_eyes;
        let ways = [(feet, false), (small, true)];
        ways.into_iter().find(|way| is_free(way.0, way.1))
    }

    /// Leaves the seat for a place of [`Self::room_below`]. The eyes rise from where they are.
    pub fn get_up(&mut self, (feet, is_small): (DVec3, bool), velocity: DVec3) {
        let next = Self::on_the_way(self.numbers, feet, velocity, is_small);
        let rises = next.eyes().z - self.eyes().z;
        let whole = self.numbers.standing_eyes - self.numbers.crouched_eyes;
        *self = Self {
            water: self.water,
            lowered: (next.lowered + rises / whole).clamp(next.lowered, 1.0),
            ..next
        };
    }

    pub fn body(&self) -> Body {
        let body = self.body_of_size(self.is_small);
        Body {
            height: if self.is_seated() {
                SEATED_HEIGHT
            } else {
                body.height
            },
            ..body
        }
    }

    fn body_of_size(&self, is_small: bool) -> Body {
        Body {
            width: self.numbers.width,
            height: if is_small {
                self.numbers.crouched_height
            } else {
                self.numbers.standing_height
            },
        }
    }

    pub(crate) fn move_to(&mut self, feet: DVec3) {
        self.feet = feet;
    }

    /// Something below the feet moves with this velocity and has carried the player along.
    pub(crate) fn ride(&mut self, velocity: DVec3) {
        if std::mem::take(&mut self.has_landed) {
            self.velocity -= velocity.with_z(0.0);
        }
        self.ride += velocity;
    }

    pub(crate) fn leave_floor(&mut self) {
        self.floor = None;
        self.velocity = DVec3::ZERO;
    }

    pub(crate) fn leave_floor_with_speed(&mut self) {
        self.floor = None;
    }

    /// The speed along the horizon that the player tries to reach on foot.
    pub fn wanted(&self, controls: &Controls) -> DVec3 {
        let [forward, left] = controls.walk;
        let direction =
            rotation([0.0, controls.look[1], 0.0]) * glam::Vec3::new(forward, left, 0.0);
        let direction = direction.truncate().as_dvec2().clamp_length_max(1.0);
        (direction * self.speed(controls)).extend(0.0)
    }

    /// Changes the speed along the horizon.
    pub fn set_speed(&mut self, velocity: DVec3) {
        self.velocity = velocity.with_z(self.velocity.z);
    }

    /// What is in the way in this direction, length 1, gives way with this speed: the player does
    /// not have to start again from rest after touching it.
    pub fn keep_speed(&mut self, direction: DVec3, speed: f64) {
        self.velocity += direction * (speed - self.velocity.dot(direction)).max(0.0);
    }

    pub fn is_on_ladder(&self) -> bool {
        matches!(self.climbs, Some(Climb::Hangs | Climb::StepsOff(_)))
    }

    /// Puts the player somewhere else, or into the nearest place where there is room.
    pub fn teleport(&mut self, feet: DVec3, velocity: DVec3, world: &Collision) {
        self.leave_floor();
        self.climbs = None;
        self.swims = false;
        self.seat = None;
        self.legs = Legs::Down;
        self.feet = feet;
        self.velocity = velocity;
        let has_room = self.is_flying || world.is_free(self.body(), feet);
        if !has_room && !self.find_room(world, |_| true) {
            self.start_flying();
        }
    }

    /// Puts the player somewhere else together with the thing below the feet.
    pub fn carry_to(&mut self, feet: DVec3, world: &Collision) {
        if self.is_flying || world.is_free(self.body(), feet) {
            self.feet = feet;
        } else {
            self.teleport(feet, DVec3::ZERO, world);
        }
    }

    /// Moves to the nearest place where the player fits and that is wanted. Returns `false` if there
    /// is none.
    pub(crate) fn find_room(
        &mut self,
        world: &Collision,
        is_wanted: impl Fn(DVec3) -> bool,
    ) -> bool {
        let Some((feet, is_small)) = self.nearest_place(world, is_wanted) else {
            return false;
        };
        self.feet = feet;
        self.is_small = is_small;
        self.legs = Legs::Down;
        if is_small {
            self.lowered = 1.0;
        }
        true
    }

    pub fn start_flying(&mut self) {
        self.is_flying = true;
        self.seat = None;
        self.climbs = None;
        self.swims = false;
        self.leave_floor();
    }

    /// Ends the fly mode in the nearest place where the player fits and has something below.
    pub fn stop_flying(&mut self, world: &Collision) -> Landing {
        let before = self.feet;
        if !self.find_room(world, |_| true) {
            self.start_flying();
            return Landing::StillFlying;
        }
        let distance = self.feet.distance(before);
        self.is_flying = false;
        self.leave_floor();
        if distance == 0.0 {
            Landing::Here
        } else {
            Landing::Moved(distance)
        }
    }

    /// Tries places in 26 directions, farther and farther away.
    fn nearest_place(
        &self,
        world: &Collision,
        is_wanted: impl Fn(DVec3) -> bool,
    ) -> Option<(DVec3, bool)> {
        const STEP: f64 = 2.0;
        let bottom = world.bottom()?;
        let sides = [-1.0, 0.0, 1.0];
        let directions = sides.map(|x| sides.map(|y| sides.map(|z| DVec3::new(x, y, z))));
        let directions = directions.as_flattened().as_flattened();
        let is_usable = |feet: DVec3, body: Body| {
            let down = DVec3::Z * (bottom - feet.z - 1.0).min(0.0);
            world.is_free(body, feet) && world.sweep(body, feet, down).is_some() && is_wanted(feet)
        };
        let steps = (0..=(SEARCH / STEP) as usize).map(|step| step as f64 * STEP);
        steps
            .flat_map(|distance| {
                directions
                    .iter()
                    .map(move |d| d.normalize_or_zero() * distance)
            })
            .flat_map(|offset| [false, true].map(|is_small| (self.feet + offset, is_small)))
            .find(|&(feet, is_small)| is_usable(feet, self.body_of_size(is_small)))
    }

    /// Moves the player for the time of one [`TICK`].
    pub fn tick(&mut self, controls: &Controls, world: &Collision) {
        let was_on_floor = self.floor.is_some();
        self.go(controls, world);
        // Whoever leaves a train keeps its speed. That nobody describes, see `carry`.
        if was_on_floor && self.floor.is_none() && !self.is_on_ladder() {
            self.velocity += self.ride;
        }
        self.has_landed = !was_on_floor && self.floor.is_some();
        self.ride = DVec3::ZERO;
    }

    fn go(&mut self, controls: &Controls, world: &Collision) {
        let time = TICK.as_secs_f64();
        let [pitch, yaw] = controls.look;
        let [forward, left] = controls.walk;
        if self.is_flying {
            let direction = (rotation([pitch, yaw, 0.0]) * glam::Vec3::new(forward, left, 0.0))
                .as_dvec3()
                + DVec3::Z * f64::from(controls.up);
            let speed = if controls.is_fast {
                FAST_FLY_SPEED
            } else {
                FLY_SPEED
            };
            self.feet += direction.clamp_length_max(1.0) * speed * time;
            self.lowered = (self.lowered - time / self.numbers.crouch_time).max(0.0);
            self.is_small = false;
            return;
        }

        self.find_water(world);
        // Whoever swims is as small as somebody who crouches, also on the way out.
        let pulls_up = matches!(self.climbs, Some(Climb::PullsUp(..)));
        self.crouch(controls.crouch || self.swims || pulls_up, time, world);
        let direction = rotation([0.0, yaw, 0.0]) * glam::Vec3::new(forward, left, 0.0);
        let direction = direction.truncate().as_dvec2().clamp_length_max(1.0);
        if self.climb(controls, direction, world) {
            return;
        }
        if self.swims {
            self.swim(controls, time, world);
            return;
        }
        let wanted = self.wanted(controls).truncate();
        let Some(floor) = self.floor else {
            if direction != DVec2::ZERO {
                let rate = self.numbers.steering_in_air;
                self.approach(wanted, rate, time);
            }
            self.fall(time, world);
            return;
        };
        let rate = if direction == DVec2::ZERO {
            self.numbers.stopping
        } else {
            self.numbers.speeding_up
        };
        // Braking at a ledge (movement.md, 6.1). Exponential braking from a run
        // covers at most speed / rate. Keep the ordinary rate when walking off.
        const EDGE: f64 = 24.0;
        let velocity = self.velocity.truncate();
        let slows = direction == DVec2::ZERO || direction.dot(velocity) < 0.0;
        let rate = if slows && velocity != DVec2::ZERO && !controls.jump {
            let ahead = self.feet + (velocity.normalize() * EDGE).extend(0.0);
            let below = world.sweep(self.body(), ahead, DVec3::NEG_Z * 60.0);
            if below.is_none_or(|hit| !self.is_floor(hit.normal)) {
                // The edge can first come into reach one tick before we notice.
                let speed = self.numbers.run_speed;
                rate.max(speed / (EDGE - speed * time).max(1.0))
            } else {
                rate
            }
        } else {
            rate
        };
        self.approach(wanted, rate, time);
        if controls.jump {
            let Numbers {
                gravity,
                jump_height,
                ..
            } = self.numbers;
            let climb = rise(floor, self.velocity).max(0.0);
            self.velocity.z = climb + (2.0 * gravity * jump_height).sqrt();
            self.floor = None;
            self.fall(time, world);
        } else {
            self.walk(floor, time, world);
        }
    }

    fn speed(&self, controls: &Controls) -> f64 {
        let speed = if self.is_small {
            self.numbers.crouch_speed
        } else if controls.is_fast {
            self.numbers.run_speed
        } else {
            self.numbers.walk_speed
        };
        // Evenly from the shore to where one swims, so that the speed jumps at neither. Whoever is
        // slower than a swimmer anyway is not held up.
        let share = (self.depth() / self.numbers.wading_depth).clamp(0.0, 1.0);
        speed + (self.numbers.swimming_speed - speed).min(0.0) * share
    }

    /// Changes the speed along the horizon.
    fn approach(&mut self, wanted: DVec2, rate: f64, time: f64) {
        // So close that the rest cannot be noticed.
        const CLOSE: f64 = 0.5;
        let missing = wanted - self.velocity.truncate();
        let change = if missing.length() < CLOSE {
            missing
        } else {
            missing * (1.0 - (-rate * time).exp())
        };
        self.velocity += change.extend(0.0);
    }

    fn crouch(&mut self, is_wanted: bool, time: f64, world: &Collision) {
        let change = time / self.numbers.crouch_time;
        let up = DVec3::Z * self.tucks();
        if self.floor.is_some() || self.climbs.is_some() || self.swims {
            self.turn_legs(Legs::Down);
            self.has_tucked = false;
        } else if is_wanted && self.has_tucked && self.legs == Legs::Rise {
            self.turn_legs(Legs::Down);
        } else if is_wanted
            && !self.has_tucked
            && self.lowered * self.sinks(Legs::Down) <= self.sinks(Legs::Rise)
        {
            // Whoever has crouched farther already goes on with that.
            self.turn_legs(Legs::Rise);
        }
        if is_wanted {
            self.lowered = (self.lowered + change).min(1.0);
            if self.lowered == 1.0 && !self.is_small {
                self.is_small = true;
                if self.legs == Legs::Rise {
                    self.feet += up;
                    (self.legs, self.has_tucked) = (Legs::Up, true);
                }
            }
            return;
        }
        let tall = self.body_of_size(false);
        if self.is_small && self.legs == Legs::Up && world.is_free(tall, self.feet - up) {
            self.feet -= up;
            (self.legs, self.is_small) = (Legs::Rise, false);
        }
        self.is_small &= !world.is_free(tall, self.feet);
        if !self.is_small {
            if self.legs == Legs::Up {
                self.legs = Legs::Down;
            }
            self.lowered = (self.lowered - change).max(0.0);
        }
    }

    pub(crate) fn is_floor(&self, normal: DVec3) -> bool {
        normal.z >= self.numbers.steepest_floor.to_radians().cos() - 1e-6
    }

    /// Moves a body until it is almost at something. Returns the share of the way that it made,
    /// and the normal of what stopped it.
    pub(crate) fn advance(
        &self,
        world: &Collision,
        feet: &mut DVec3,
        way: DVec3,
    ) -> (f64, Option<DVec3>) {
        let body = self.body();
        let hit = world.sweep(body, *feet, way);
        let share = hit.map_or(1.0, |hit| {
            let approach = -way.dot(hit.normal);
            if approach > 0.0 {
                (hit.share - GAP / approach).max(0.0)
            } else {
                0.0
            }
        });
        *feet += way * share;
        // The way can also pass close to other things or end there without meeting them.
        if let Some((distance, away)) = world.nearest(body, *feet, GAP * 0.99) {
            let back = GAP - distance;
            // If there is no room for the gap on the other side too, it stays in the middle between both.
            let reach = back + GAP;
            let hit = world.sweep(body, *feet, away * reach);
            let back = hit.map_or(back, |hit| {
                ((hit.share * reach - distance) / 2.0).clamp(0.0, back)
            });
            *feet += away * back;
        }
        (share, hit.map(|hit| hit.normal))
    }

    /// Moves along the floor. Its slope changes the height but not the speed along the horizon.
    fn walk(&mut self, floor: DVec3, time: f64, world: &Collision) {
        let wanted = self.velocity.with_z(0.0);
        let mut velocity = wanted;
        let mut floors = vec![floor];
        let mut walls: Vec<DVec3> = Vec::new();
        let mut time_left = time;
        for _ in 0..MOST_BENDS {
            // Walls limit only the direction along the horizon.
            velocity = closest_allowed(wanted, &walls);
            if velocity.length() * time_left < 1e-9 {
                break;
            }
            let climb = floors.iter().map(|floor| rise(*floor, velocity));
            let climb = climb.fold(f64::NEG_INFINITY, f64::max);
            let mut feet = self.feet;
            let way = velocity.with_z(climb) * time_left;
            let (share, met) = self.advance(world, &mut feet, way);
            self.feet = feet;
            time_left *= 1.0 - share;
            let Some(normal) = met else {
                break;
            };
            if share * way.length() > GAP {
                walls.clear();
            }
            if self.is_floor(normal) {
                floors.push(normal);
            } else if let Some(share) = self.step_up(velocity * time_left, world) {
                time_left *= 1.0 - share;
                floors = vec![DVec3::Z];
                walls.clear();
            } else {
                // The wall as it is met by someone who goes up and down with the floor.
                let floor = floors[floors.len() - 1];
                let wall = (normal - floor * (normal.z / floor.z)).with_z(0.0);
                let Some(wall) = wall.try_normalize() else {
                    velocity = DVec3::ZERO;
                    break;
                };
                walls.push(wall);
            }
        }
        self.velocity = velocity;
        self.floor = self.follow_floor(self.numbers.step_height, world);
    }

    /// Gets onto something low in front of the player. Returns the share of the way that is made
    /// after that, or `None` if it is not possible.
    fn step_up(&mut self, way: DVec3, world: &Collision) -> Option<f64> {
        let mut feet = self.feet;
        self.advance(world, &mut feet, DVec3::Z * self.numbers.step_height);
        let height = feet.z - self.feet.z;
        // Even the shortest way has to end above the thing and not in front of it.
        let length = way.length();
        let onwards = way * (4.0 * GAP / length).max(1.0);
        let before = feet;
        self.advance(world, &mut feet, onwards);
        let made = (feet - before).truncate().length();
        if height < GAP || made < 2.0 * GAP {
            return None;
        }
        let (_, met) = self.advance(world, &mut feet, -DVec3::Z * (height + 2.0 * GAP));
        if met.is_some_and(|normal| !self.is_floor(normal)) {
            return None;
        }
        self.feet = feet;
        Some((made / length).min(1.0))
    }

    /// Goes down to the floor if it is at most this far below. Returns its normal.
    fn follow_floor(&mut self, distance: f64, world: &Collision) -> Option<DVec3> {
        let mut feet = self.feet;
        let (_, met) = self.advance(world, &mut feet, -DVec3::Z * (distance + 2.0 * GAP));
        let normal = met?;
        if self.is_floor(normal) {
            self.feet = feet;
            return Some(normal);
        }
        // Something steep. It holds the player only together with something else.
        let floor = self.rests(world, feet, vec![normal])?;
        self.feet = feet;
        Some(floor)
    }

    /// What somebody stands on who touches these steep things and could slide only a little farther down:
    /// stuck between steep things is as good as standing, one can jump out.
    fn rests(&self, world: &Collision, feet: DVec3, mut steep: Vec<DVec3>) -> Option<DVec3> {
        for _ in 0..MOST_BENDS {
            let slide = closest_allowed(-DVec3::Z, &steep);
            if slide.length() < HELD {
                return Some(DVec3::Z);
            }
            let mut probe = feet;
            // The steeper a thing is, the farther away it is met with the same gap.
            let (_, met) = self.advance(world, &mut probe, slide * 4.0 * GAP / HELD);
            let normal = met?;
            if self.is_floor(normal) {
                return Some(normal);
            }
            steep.push(normal);
        }
        None
    }

    /// Moves in water, along whatever is in the way.
    pub(crate) fn glide(&mut self, velocity: DVec3, flow: DVec3, time: f64, world: &Collision) {
        let mut limits: Vec<DVec3> = Vec::new();
        let mut time_left = time;
        for _ in 0..MOST_BENDS {
            let way = closest_allowed(velocity + flow, &limits) * time_left;
            let mut feet = self.feet;
            let (share, met) = self.advance(world, &mut feet, way);
            self.feet = feet;
            time_left *= 1.0 - share;
            let Some(normal) = met else {
                break;
            };
            if share * way.length() > GAP {
                limits.clear();
            }
            limits.push(normal);
        }
        self.velocity = closest_allowed(velocity, &limits);
    }

    fn fall(&mut self, time: f64, world: &Collision) {
        let start = self.velocity;
        let speed = start.z - self.numbers.gravity * time;
        self.velocity.z = speed.max(-self.numbers.fastest_fall);
        // With the middle speed the height of a jump does not depend on the length of a tick.
        let wanted = (start + self.velocity) / 2.0;
        let mut limits: Vec<DVec3> = Vec::new();
        let mut time_left = time;
        for _ in 0..MOST_BENDS {
            let way = closest_allowed(wanted, &limits) * time_left;
            let mut feet = self.feet;
            let (share, met) = self.advance(world, &mut feet, way);
            self.feet = feet;
            time_left *= 1.0 - share;
            let Some(normal) = met else {
                break;
            };
            if share * way.length() > GAP {
                limits.clear();
            }
            if self.is_floor(normal) {
                self.velocity = closest_allowed(self.velocity, &limits).with_z(0.0);
                self.walk(normal, time_left, world);
                return;
            }
            limits.push(normal);
            if normal.z > 0.0
                && let Some(wall) = normal.with_z(0.0).try_normalize()
            {
                // Nobody gets up a steep slope by pushing against it.
                limits.push(wall);
            }
        }
        self.velocity = closest_allowed(self.velocity, &limits);
        // What holds the player leaves a hair of speed upwards when it is rounded.
        if self.velocity.z < 1e-6 && !limits.is_empty() {
            self.floor = self.rests(world, self.feet, limits);
            if self.floor.is_some() {
                self.velocity.z = 0.0;
            }
        }
    }
}

/// How fast someone goes up who moves along a floor with this speed along the horizon.
fn rise(floor: DVec3, velocity: DVec3) -> f64 {
    -floor.truncate().dot(velocity.truncate()) / floor.z
}

/// The velocity closest to the wanted one that does not go against any of the normals. Never
/// longer than the wanted one.
pub(crate) fn closest_allowed(wanted: DVec3, normals: &[DVec3]) -> DVec3 {
    let is_allowed = |velocity: &DVec3| {
        let slack = 1e-7 * wanted.length();
        normals.iter().all(|normal| velocity.dot(*normal) >= -slack)
    };
    // It is the wanted one itself, or lies on one plane, or where two planes meet, or is zero.
    let on_plane = |normal: &DVec3| wanted - normal * wanted.dot(*normal);
    let on_edge =
        |a: &DVec3, b: &DVec3| wanted.project_onto_normalized(a.cross(*b).normalize_or_zero());
    let on_planes = normals.iter().map(on_plane);
    let on_edges = normals
        .iter()
        .enumerate()
        .flat_map(|(number, a)| normals[..number].iter().map(move |b| on_edge(a, b)));
    [wanted]
        .into_iter()
        .chain(on_planes)
        .chain(on_edges)
        .filter(is_allowed)
        .min_by(|a, b| {
            a.distance_squared(wanted)
                .total_cmp(&b.distance_squared(wanted))
        })
        .unwrap_or(DVec3::ZERO)
}
