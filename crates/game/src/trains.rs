//! Things that ride along a path, lifts among them, and things that spin.
//! `docs/behaviour/map-logic.md`, section 3.8.

use glam::{DAffine3, DQuat, DVec3, EulerRot};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::keep;

use crate::decisions::{SPIN_UP, USUAL_FRICTION};
use crate::object::{Id, Keys, Kind, number};
use crate::{Game, Jump};

/// Stops that a train passes or looks at within one step. More of them lie in one place.
const MOST_STOPS: usize = 64;
/// A jump that is no longer than this is a step like others: it pushes the player aside, or waits. The secret
/// door of `d1_trainstation_04` begins with one of a unit, in units.
const SHORT_JUMP: f64 = 4.0;

/// `path_track`: a point of a path.
pub struct Stop {
    next: String,
    /// The other branch, and whether it is used now.
    branch: String,
    is_branch_open: bool,
    is_on: bool,
    /// The speed from here on, 0 if it does not change.
    speed: f64,
    turning: Turning,
    /// Bit 4: the branch is only for the way back.
    is_branch_for_way_back: bool,
    /// Bit 16: whoever goes here is here at once. Not where the path ends (3.8): the train on the bridge of
    /// `d2_coast_07` would never be seen on it.
    is_jump: bool,
    /// For those who fly: from so far away they count as here. 0 if the map does not say it.
    pub(crate) radius: f64,
}
keep!(struct Stop {
    next, branch, is_branch_open, is_on, speed, turning, is_branch_for_way_back, is_jump, radius,
});

#[derive(Clone, Copy, PartialEq)]
enum Turning {
    Never,
    /// Looks along the path.
    Along,
    /// Looks where the angles of the stop point.
    AsStop,
}
keep!(
    enum Turning {
        Never,
        Along,
        AsStop,
    }
);

impl Stop {
    pub fn new(entity: &Entity) -> Self {
        let flags = entity.flags();
        Self {
            next: entity.name("target"),
            branch: entity.name("altpath"),
            is_branch_open: false,
            is_on: flags & 1 == 0,
            speed: entity.number("speed").unwrap_or_default().max(0.0),
            turning: match entity.whole("orientationtype") {
                0 => Turning::Never,
                2 => Turning::AsStop,
                _ => Turning::Along,
            },
            is_branch_for_way_back: flags & 4 != 0,
            is_jump: flags & 16 != 0 && !entity.name("target").is_empty(),
            radius: entity.number("radius").unwrap_or_default().max(0.0),
        }
    }

    /// The name of the point that comes after this one.
    pub(crate) fn next(&self) -> &str {
        &self.next
    }

    pub fn tell(&mut self, input: &str) -> bool {
        match input {
            "enablepath" => self.is_on = true,
            "disablepath" => self.is_on = false,
            "enablealternatepath" => self.is_branch_open = true,
            "disablealternatepath" => self.is_branch_open = false,
            _ => return false,
        }
        true
    }
}

/// It goes round and round from one `path_corner` to the next and does not turn: `docs/behaviour/opening.md`, 4.1.
pub const ROUND: &str = "func_train";

pub fn is_round(entity: &Entity) -> bool {
    entity.class().eq_ignore_ascii_case(ROUND.as_bytes())
}

/// `func_tracktrain`.
pub struct Train {
    first: String,
    /// Between which stops it is, and how far from the first of them. Without the second it stands
    /// at the end of the path.
    segment: Option<(Id, Option<Id>)>,
    gone: f64,
    top_speed: f64,
    /// Units per second, never negative.
    speed: f64,
    pub is_moving: bool,
    is_going_back: bool,
    /// It stands on its first stop since the map began, and has not passed it.
    waits: bool,
    /// Whether the speed changes on the way between two stops, not at them, and whether it does so
    /// gently.
    is_smooth: bool,
    is_gentle: bool,
    /// What the speed was at the last stop.
    speed_before: f64,
    height: f64,
    /// From one axle to the other.
    wheels: f64,
    turns: bool,
    is_level: bool,
    is_unstoppable: bool,
}
keep!(struct Train { first, segment, gone, top_speed, speed, is_moving, is_going_back, waits, is_smooth, is_gentle, speed_before, height, wheels, turns, is_level, is_unstoppable });

impl Train {
    pub fn new(entity: &Entity) -> Self {
        let flags = entity.flags();
        let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        let velocity = entity.whole("velocitytype");
        Self {
            first: entity.name("target"),
            segment: None,
            gone: 0.0,
            top_speed: number("startspeed"),
            speed: number("speed"),
            is_moving: number("speed") > 0.0,
            is_going_back: false,
            waits: number("speed") <= 0.0,
            is_smooth: velocity != 0,
            is_gentle: velocity == 2,
            speed_before: number("speed"),
            height: entity.number("height").unwrap_or_default(),
            wheels: number("wheels"),
            turns: entity.whole("orientationtype") != 0 && flags & 16 == 0,
            is_level: flags & 1 != 0,
            is_unstoppable: flags & 512 != 0,
        }
    }

    /// One that is [`ROUND`]. It waits for a signal, and `speed` is what it has then.
    pub fn round(entity: &Entity) -> Self {
        let speed = entity.number("speed").unwrap_or_default().max(0.0);
        Self {
            top_speed: speed,
            speed: 0.0,
            is_moving: false,
            waits: true,
            speed_before: 0.0,
            turns: false,
            ..Self::new(entity)
        }
    }

    fn set_speed(&mut self, speed: f64) {
        self.speed = speed.max(0.0);
        self.speed_before = self.speed;
        self.is_moving = self.speed > 0.0;
    }

    fn start(&mut self, is_going_back: bool) {
        self.is_going_back = is_going_back;
        self.resume();
    }

    fn resume(&mut self) {
        self.waits = false;
        let speed = if self.speed > 0.0 {
            self.speed
        } else {
            self.top_speed
        };
        self.set_speed(speed);
    }

    pub fn tell(&mut self, input: &str, parameter: &str) -> bool {
        match input {
            "startforward" | "start" => self.start(false),
            "startbackward" => self.start(true),
            "stop" => self.is_moving = false,
            "resume" => self.resume(),
            "toggle" if self.is_moving => self.is_moving = false,
            "toggle" => self.resume(),
            "reverse" => self.is_going_back = !self.is_going_back,
            "setspeed" => {
                let share = number(parameter).unwrap_or_default();
                self.set_speed(self.top_speed * share.clamp(0.0, 1.0));
            }
            "setspeedreal" => self.set_speed(number(parameter).unwrap_or_default()),
            _ => return false,
        }
        true
    }
}

impl Game {
    fn stop(&self, id: Id) -> Option<&Stop> {
        match &self.objects.get(&id)?.kind {
            Kind::Stop(stop) => Some(stop),
            _ => None,
        }
    }

    pub(crate) fn next_stop(&self, id: Id) -> Option<Id> {
        let stop = self.stop(id)?;
        let takes_branch = stop.is_branch_open && !stop.is_branch_for_way_back;
        let name = if takes_branch {
            &stop.branch
        } else {
            &stop.next
        };
        self.stop_named(name)
    }

    fn stop_named(&self, name: &str) -> Option<Id> {
        let is_open = |id: &Id| self.stop(*id).is_some_and(|stop| stop.is_on);
        self.find(name).into_iter().find(is_open)
    }

    fn stop_before(&self, id: Id) -> Option<Id> {
        let stop = self.stop(id)?;
        if stop.is_branch_open && stop.is_branch_for_way_back {
            return self.stop_named(&stop.branch);
        }
        let stops = self
            .objects
            .iter()
            .filter_map(|(id, object)| match &object.kind {
                Kind::Stop(stop) if stop.is_on => Some(*id),
                _ => None,
            });
        // Only those that name it, or this would look up every name of the map.
        let name = &self.objects[&id].name;
        let mut stops = stops.filter(|other| {
            self.stop(*other)
                .is_some_and(|other| other.next == *name || other.branch == *name)
        });
        stops.find(|other| *other != id && self.next_stop(*other) == Some(id))
    }

    fn position(&self, stop: Id) -> DVec3 {
        self.objects[&stop].place.translation
    }

    fn length(&self, from: Id, to: Id) -> f64 {
        self.position(from).distance(self.position(to))
    }

    pub(crate) fn put_on_path(&mut self, id: Id, train: &mut Train) {
        if train.segment.is_none()
            // Even if it is switched off: that only keeps trains from going there.
            && let Some(first) = self.find(&train.first).into_iter().find(|id| self.stop(*id).is_some())
        {
            train.segment = Some((first, self.next_stop(first)));
            if let Some(place) = self.place_on_path(id, train) {
                self.put(id, place);
            }
            if !train.waits {
                self.fire(first, "OnPass", "", id);
            }
        }
    }

    /// One step of the way.
    pub(crate) fn drive(&mut self, id: Id, train: &mut Train, player: &mut Player) {
        // Its path can come later than the train itself.
        self.put_on_path(id, train);
        let is_there = |id: &Id| self.stop(*id).is_some();
        let segment = train
            .segment
            .filter(|(from, to)| is_there(from) && to.as_ref().is_none_or(is_there));
        let (true, Some(segment)) = (train.is_moving, segment) else {
            return;
        };
        // Only `SetSpeed` has left that (`docs/behaviour/map-logic.md`, 3.8). The wagons of
        // `d1_trainstation_01` need the signal now: later the third one would stop them all on the way.
        if std::mem::take(&mut train.waits) {
            self.fire(segment.0, "OnPass", "", id);
        }
        let before = (segment, train.gone, train.speed, train.speed_before);
        let mut left = self.speed_now(train, segment) * TICK.as_secs_f64();
        let (mut from, mut to) = segment;
        let mut passed = Vec::new();
        let mut has_jumped = false;
        // On the way back it can stand at the first stop of its segment, and has passed that already.
        let mut is_ahead = train.gone > 0.0;
        for _ in 0..MOST_STOPS {
            // The stop ahead, and how far it is.
            let ahead = if train.is_going_back {
                is_ahead.then_some((from, train.gone))
            } else {
                if train.gone == 0.0 || to.is_none() {
                    // The way can change while the train stands at a stop.
                    to = self.next_stop(from);
                }
                to.map(|to| (to, self.length(from, to) - train.gone))
            };
            if let Some((stop, distance)) = ahead {
                let is_jump = self.stop(stop).is_some_and(|stop| stop.is_jump);
                has_jumped |= is_jump;
                let distance = if is_jump { 0.0 } else { distance };
                if left < distance {
                    train.gone += if train.is_going_back { -left } else { left };
                    break;
                }
                left -= distance;
                passed.push(stop);
                if let Some(stop) = self.stop(stop).filter(|stop| stop.speed > 0.0) {
                    train.speed = stop.speed;
                }
                train.speed_before = train.speed;
            }
            // On to the next two.
            train.gone = 0.0;
            if !train.is_going_back {
                let Some((stop, _)) = ahead else {
                    train.is_moving = false;
                    break;
                };
                (from, to) = (stop, self.next_stop(stop));
            } else if let Some(previous) = self.stop_before(from) {
                train.gone = self.length(previous, from);
                (from, to) = (previous, Some(from));
                // Two stops can be at the same place.
                is_ahead = true;
            } else {
                train.is_moving = false;
                break;
            }
        }
        train.segment = Some((from, to));

        let place = self.place_on_path(id, train);
        let place = place.unwrap_or(self.objects[&id].place);
        let far = place
            .translation
            .distance(self.objects[&id].place.translation);
        if has_jumped && far > SHORT_JUMP {
            self.jump_to(id, place, player);
        } else if !self.push(id, place, player, train.is_unstoppable) {
            // It waits for the player to leave.
            let segment;
            (segment, train.gone, train.speed, train.speed_before) = before;
            train.segment = Some(segment);
            train.is_moving = true;
            return;
        }
        for stop in passed {
            self.fire(stop, "OnPass", "", id);
        }
    }

    /// Takes whoever and whatever stands on the train along to a place far away.
    fn jump_to(&mut self, id: Id, place: DAffine3, player: &mut Player) {
        let ridden = player.stands_on(&self.world);
        let mut family = self.family(id, place);
        let own = family
            .iter()
            .find(|(id, _)| self.objects[id].mover == ridden);
        let feet = own.filter(|_| ridden.is_some()).map(|(id, place)| {
            let change = *place * self.objects[id].place.inverse();
            change.transform_point3(player.feet())
        });
        let change = place * self.objects[&id].place.inverse();
        let people = self.add_riders(&mut family);
        let things = self.riders(&family);
        self.put(id, place);
        for (rider, there) in family
            .iter()
            .filter(|(id, _)| people.iter().any(|r| r.0 == *id))
        {
            self.put(*rider, *there);
        }
        self.carry(&people);
        for thing in things {
            self.put(thing, change * self.objects[&thing].place);
        }
        if let Some(feet) = feet {
            player.carry_to(feet, &self.world);
            self.jump = Some(Jump { look: None });
        }
    }

    fn speed_now(&self, train: &Train, (from, to): (Id, Option<Id>)) -> f64 {
        let (Some(to), true) = (to, train.is_smooth) else {
            return train.speed;
        };
        let length = self.length(from, to);
        let ahead = if train.is_going_back { from } else { to };
        let wanted = self.stop(ahead).map_or(0.0, |stop| stop.speed);
        if wanted == 0.0 || length == 0.0 {
            return train.speed;
        }
        let share = (train.gone / length).clamp(0.0, 1.0);
        let share = if train.is_going_back {
            1.0 - share
        } else {
            share
        };
        let share = if train.is_gentle {
            share * share * (3.0 - 2.0 * share)
        } else {
            share
        };
        train.speed_before + (wanted - train.speed_before) * share
    }

    /// Where the train stands now and how it is turned: with both axles on the path.
    fn place_on_path(&self, id: Id, train: &Train) -> Option<DAffine3> {
        let (from, to) = train.segment?;
        let origin = self.along((from, to), train.gone);
        let turn = self.turn_on_path(train, (from, to));
        let turn = turn.unwrap_or_else(|| DQuat::from_affine3(&self.objects[&id].place));
        Some(DAffine3::from_rotation_translation(
            turn,
            origin + DVec3::Z * train.height,
        ))
    }

    fn turn_on_path(&self, train: &Train, segment: (Id, Option<Id>)) -> Option<DQuat> {
        let (from, to) = segment;
        if !train.turns {
            return None;
        }
        match self.stop(from)?.turning {
            Turning::Never => None,
            Turning::AsStop => {
                let turn = |stop: Id| DQuat::from_affine3(&self.objects[&stop].place);
                let is_next = |stop: &Id| {
                    self.stop(*stop)
                        .is_some_and(|stop| stop.turning == Turning::AsStop)
                };
                Some(match to.filter(is_next) {
                    Some(to) if to != from => {
                        let share = train.gone / self.length(from, to).max(f64::MIN_POSITIVE);
                        turn(from).slerp(turn(to), share.clamp(0.0, 1.0))
                    }
                    _ => turn(from),
                })
            }
            Turning::Along => {
                let half = train.wheels.max(2.0) / 2.0;
                let front = self.along(segment, train.gone + half);
                let mut way = front - self.along(segment, train.gone - half);
                if train.is_level {
                    way.z = 0.0;
                }
                let way = way.try_normalize()?;
                let pitch = -way.z.atan2(way.truncate().length());
                let yaw = way.y.atan2(way.x);
                Some(DQuat::from_euler(EulerRot::ZYX, yaw, pitch, 0.0))
            }
        }
    }

    /// A point of the path, counted from the first stop of the segment. Beyond both ends of the path
    /// it goes on straight.
    fn along(&self, (mut from, mut to): (Id, Option<Id>), mut gone: f64) -> DVec3 {
        let is_jump = |stop: Id| self.stop(stop).is_some_and(|stop| stop.is_jump);
        for _ in 0..MOST_STOPS {
            if gone < 0.0
                && !is_jump(from)
                && let Some(previous) = self.stop_before(from)
            {
                gone += self.length(previous, from);
                (from, to) = (previous, Some(from));
                continue;
            }
            let Some(next) = to else {
                // At the last stop: goes on as it came.
                return match self.stop_before(from).filter(|_| !is_jump(from)) {
                    Some(previous) => {
                        self.beyond(previous, from, self.length(previous, from) + gone)
                    }
                    None => self.position(from),
                };
            };
            let length = self.length(from, next);
            let after = self.next_stop(next).filter(|after| !is_jump(*after));
            match after {
                Some(after) if gone > length => {
                    gone -= length;
                    (from, to) = (next, Some(after));
                }
                _ => return self.beyond(from, next, gone),
            }
        }
        self.position(from)
    }

    fn beyond(&self, from: Id, to: Id, gone: f64) -> DVec3 {
        let (from, to) = (self.position(from), self.position(to));
        from + (to - from).normalize_or_zero() * gone
    }
}

/// `func_rotating`.
pub struct Rotor {
    axis: DVec3,
    /// Degrees per second, negative with bit 2.
    top_speed: f64,
    speed: f64,
    wanted: f64,
    /// How much faster or slower it gets in a second.
    gains: f64,
    /// Goes on until it stands as it did at the start.
    ends_at_start: bool,
    angle: f64,
}
keep!(struct Rotor { axis, top_speed, speed, wanted, gains, ends_at_start, angle });

impl Rotor {
    pub fn new(entity: &Entity) -> Self {
        let flags = entity.flags();
        let top_speed = entity.number("maxspeed").unwrap_or_default();
        let top_speed = if flags & 2 != 0 {
            -top_speed
        } else {
            top_speed
        };
        Self {
            axis: if flags & 4 != 0 {
                DVec3::X
            } else if flags & 8 != 0 {
                DVec3::Y
            } else {
                DVec3::Z
            },
            top_speed,
            speed: 0.0,
            wanted: if flags & 1 != 0 { top_speed } else { 0.0 },
            gains: if flags & 16 != 0 {
                let friction = entity.number("fanfriction").filter(|own| *own > 0.0);
                top_speed.abs() * friction.unwrap_or(USUAL_FRICTION) / SPIN_UP
            } else {
                f64::INFINITY
            },
            ends_at_start: false,
            angle: 0.0,
        }
    }

    pub fn tell(&mut self, input: &str, parameter: &str) -> bool {
        self.ends_at_start = false;
        self.wanted = match input {
            "start" => self.top_speed,
            "startforward" => self.top_speed.abs(),
            "startbackward" => -self.top_speed.abs(),
            "stop" => 0.0,
            "toggle" if self.wanted == 0.0 => self.top_speed,
            "toggle" => 0.0,
            "reverse" => -self.wanted,
            "stopatstartpos" => {
                self.ends_at_start = true;
                return true;
            }
            "setspeed" => self.top_speed * number(parameter).unwrap_or_default().clamp(0.0, 1.0),
            _ => return false,
        };
        true
    }
}

impl Game {
    pub(crate) fn spin(&mut self, id: Id, rotor: &mut Rotor, player: &mut Player) {
        let time = TICK.as_secs_f64();
        let change = rotor.gains * time;
        rotor.speed += (rotor.wanted - rotor.speed).clamp(-change, change);
        if rotor.speed == 0.0 {
            return;
        }
        let mut turn = rotor.speed * time;
        let angle = (rotor.angle + turn).rem_euclid(360.0);
        let is_past_start = (rotor.angle + turn).div_euclid(360.0) != 0.0 || angle == 0.0;
        let is_last = rotor.ends_at_start && (is_past_start || turn.abs() >= 360.0);
        if is_last {
            let left = if turn > 0.0 { 360.0 } else { 0.0 };
            turn = left - rotor.angle;
        }
        let place = self.objects[&id].place;
        let place = place * DAffine3::from_axis_angle(rotor.axis, turn.to_radians());
        if !self.push(id, place, player, false) {
            return;
        }
        rotor.angle = angle;
        if is_last {
            rotor.angle = 0.0;
            rotor.speed = 0.0;
            rotor.wanted = 0.0;
        }
    }
}
