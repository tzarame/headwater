//! Things that go back and forth between two places: doors, buttons and wheels.
//! `docs/behaviour/map-logic.md`, sections 3.4 to 3.6 and `func_movelinear` in 3.8.

use glam::{DAffine3, DQuat, DVec2, DVec3, EulerRot};
use headwater_formats::bsp::Entity;
use headwater_movement::{Pieces, Player, TICK};
use headwater_world::keep;

use crate::damage::{Blow, harm};
use crate::decisions::{
    ASKS_DOORS_AGAIN, CLOSES_AGAIN, STILL_BUTTONS_REPORT_ENDS, TOGGLED_DOORS_CLOSE_THEMSELVES,
};
use crate::object::{Id, Keys, PLAYER, number};
use crate::signals::steps;
use crate::{Event, Game};

/// In units or degrees per second, if the map names none. The most frequent one in the game.
const SPEED: f64 = 100.0;
/// The same for the angle of a door.
const ANGLE: f64 = 90.0;
/// Whoever is this near to a door touches it, in units.
const NEAR: f64 = 0.1;

/// In the space of the thing itself, length 1.
#[derive(Clone, Copy)]
pub enum Motion {
    Line(DVec3),
    /// Around an axis through the origin.
    Turn(DVec3),
}
keep!(
    enum Motion {
        Line(direction),
        Turn(axis),
    }
);

impl Motion {
    /// How the place changes after so many units or degrees.
    pub fn by(self, amount: f64) -> DAffine3 {
        match self {
            Self::Line(direction) => DAffine3::from_translation(direction * amount),
            Self::Turn(axis) => DAffine3::from_axis_angle(axis, amount.to_radians()),
        }
    }

    /// The bits that doors which turn have in common.
    fn around(flags: u32) -> Self {
        Self::Turn(if flags & 64 != 0 {
            DVec3::X
        } else if flags & 128 != 0 {
            DVec3::Y
        } else {
            DVec3::Z
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Closed,
    Opening,
    Open,
    Closing,
    /// Told to stop on the way, only `func_movelinear`.
    Between,
}
keep!(
    enum State {
        Closed,
        Opening,
        Open,
        Closing,
        Between,
    }
);

/// What the same door in the next map has to know (`docs/behaviour/map-transition.md`, section 3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ajar {
    /// How far it is open: 0 closed, 1 open, below 0 to the other side.
    pub share: f64,
    pub is_open: bool,
    pub is_locked: bool,
}

/// What the outputs of a thing are called: when it begins to open, when it is open, when it begins
/// to close and when it is closed.
type Outputs = [&'static str; 4];

const DOOR: Outputs = ["OnOpen", "OnFullyOpen", "OnClose", "OnFullyClosed"];
const START_OPEN: Outputs = ["OnOpen", "OnFullyClosed", "OnClose", "OnFullyOpen"];
const BUTTON: Outputs = ["OnPressed", "OnIn", "", "OnOut"];
const LINEAR: Outputs = ["", "OnFullyOpen", "", "OnFullyClosed"];

pub struct Door {
    pub motion: Motion,
    /// How far it is from the place where it is closed.
    pub at: f64,
    /// Where `at` is when it is open. Negative for the other direction.
    length: f64,
    /// Where it goes now.
    goal: f64,
    /// Per second, never negative.
    speed: f64,
    state: State,
    /// Steps until it closes by itself.
    wait: Option<u64>,
    closes_at: Option<u64>,
    is_locked: bool,
    /// Whether one can close it with what opened it.
    is_toggle: bool,
    by_use: bool,
    by_touch: bool,
    /// Whether people open it themselves, and when they last did.
    by_people: bool,
    pub asked: Option<u64>,
    /// Whether it swings away from whoever opens it.
    swings_away: bool,
    /// Whether it waits for someone in its way to leave, and does not go back.
    is_patient: bool,
    /// `blockdamage`: what it takes in each step from who is in its way.
    crushes: f64,
    /// Someone was in its way in the last step.
    is_held: bool,
    /// It had to go back while it closed, and closes again after a while.
    tries_again: bool,
    /// The middle of its body, in its own space.
    middle: DVec3,
    outputs: Outputs,
    activator: Id,
}
keep!(struct Door { motion, at, length, goal, speed, state, wait, closes_at, is_locked, is_toggle, by_use, by_touch, by_people, asked, swings_away, is_patient, crushes, is_held, tries_again, middle, outputs, activator });

impl Door {
    pub fn stands_open(&self) -> bool {
        matches!(self.state, State::Open)
    }

    fn new(entity: &Entity, motion: Motion, length: f64, wait: &str) -> Self {
        let flags = entity.flags();
        let speed = entity.number("speed").filter(|speed| *speed > 0.0);
        let wait = entity.number(wait).unwrap_or(-1.0);
        Self {
            motion,
            at: 0.0,
            length,
            goal: 0.0,
            speed: speed.unwrap_or(SPEED),
            state: State::Closed,
            wait: (wait >= 0.0).then(|| steps(wait)),
            closes_at: None,
            is_locked: flags & 2048 != 0,
            is_toggle: flags & 32 != 0,
            by_use: flags & 256 != 0,
            by_touch: flags & 1024 != 0,
            by_people: flags & (256 | 1024) != 0 && flags & 512 == 0,
            asked: None,
            swings_away: false,
            is_patient: entity.is_on("forceclosed"),
            crushes: 0.0,
            is_held: false,
            tries_again: false,
            middle: DVec3::ZERO,
            outputs: DOOR,
            activator: PLAYER,
        }
    }

    fn starting_open(mut self, is_open: bool) -> Self {
        if is_open {
            self.at = self.length;
            self.goal = self.length;
            self.state = State::Open;
        }
        self
    }

    /// `func_door`.
    pub fn sliding(entity: &Entity, place: DAffine3, size: DVec3) -> Self {
        let (motion, length) = slide(entity, place, size);
        let is_open = entity.flags() & 1 != 0;
        let door = Self {
            // The bridge on `d3_c17_11` waits for that (`docs/behaviour/way-city.md`, 3.13). Those
            // that turn do not: the switch on `d2_coast_04` starts open and tells when it is closed.
            outputs: if is_open { START_OPEN } else { DOOR },
            ..Self::new(entity, motion, length, "wait")
        };
        door.starting_open(is_open)
    }

    /// `func_door_rotating`.
    pub fn swinging(entity: &Entity, shape: Option<&Pieces>) -> Self {
        let flags = entity.flags();
        let angle = entity.number("distance").unwrap_or(ANGLE);
        let angle = if flags & 2 != 0 { -angle } else { angle };
        let door = Self {
            swings_away: flags & 16 == 0,
            middle: middle(shape),
            ..Self::new(entity, Motion::around(flags), angle, "wait")
        };
        // One in the whole game has this key: it turns the long plank of `d3_c17_06b` to the next roof.
        door.starting_open(flags & 1 != 0 || entity.whole("spawnpos") == 1)
    }

    /// `prop_door_rotating`.
    pub fn of_model(entity: &Entity, shape: Option<&Pieces>) -> Self {
        let flags = entity.flags();
        let angle = entity.number("distance").filter(|angle| *angle != 0.0);
        let mut door = Self {
            is_toggle: flags & 8192 != 0,
            by_use: flags & 32768 == 0,
            by_touch: false,
            by_people: true,
            swings_away: true,
            middle: middle(shape),
            ..Self::new(
                entity,
                Motion::Turn(DVec3::Z),
                angle.unwrap_or(ANGLE),
                "returndelay",
            )
        };
        match entity.whole("spawnpos") {
            2 => {
                door.length = -door.length;
                door = door.starting_open(true);
                door.length = -door.length;
            }
            3 => {
                // The files show that these are angles in the map, not from the closed door.
                let yaw = |key| {
                    entity
                        .numbers::<3>(key)
                        .map_or(0.0, |angles| f64::from(angles[1]))
                };
                door.at = (yaw("ajarangles") - yaw("angles") + 180.0).rem_euclid(360.0) - 180.0;
            }
            place => door = door.starting_open(place == 1 || flags & 1 != 0),
        }
        door
    }

    /// `func_button`.
    pub fn button(entity: &Entity, place: DAffine3, size: DVec3) -> Self {
        let flags = entity.flags();
        let (motion, length) = slide(entity, place, size);
        let length = if flags & 1 != 0 { 0.0 } else { length };
        Self {
            by_use: flags & 1024 != 0,
            by_touch: flags & 256 != 0,
            by_people: false,
            is_patient: true,
            outputs: BUTTON,
            ..Self::new(entity, motion, length, "wait")
        }
    }

    /// `func_rot_button`: a button that turns as doors do. The document does not tell what its bit 1 means:
    /// with it the levers of `d2_prison_03` turn, so it does not keep a button still as in `func_button`.
    pub fn turning_button(entity: &Entity) -> Self {
        let flags = entity.flags();
        let angle = entity.number("distance").unwrap_or(ANGLE);
        let angle = if flags & 2 != 0 { -angle } else { angle };
        Self {
            by_use: flags & 1024 != 0,
            by_touch: flags & 256 != 0,
            by_people: false,
            is_patient: true,
            outputs: BUTTON,
            ..Self::new(entity, Motion::around(flags), angle, "wait")
        }
    }

    /// `func_movelinear`.
    pub fn linear(entity: &Entity, place: DAffine3) -> Self {
        let length = entity.number("movedistance").unwrap_or_default();
        Self {
            is_locked: false,
            is_toggle: false,
            by_use: false,
            by_touch: false,
            by_people: false,
            is_patient: true,
            crushes: entity.number("blockdamage").unwrap_or_default().max(0.0),
            outputs: LINEAR,
            ..Self::new(entity, slide(entity, place, DVec3::ZERO).0, length, "")
        }
    }

    /// Whoever leaves does not see the end of a movement.
    pub fn ajar(&self) -> Ajar {
        let at = match self.state {
            State::Opening => self.goal,
            State::Closing => 0.0,
            State::Closed | State::Open | State::Between => self.at,
        };
        Ajar {
            share: if self.length == 0.0 {
                0.0
            } else {
                at / self.length
            },
            is_open: matches!(self.state, State::Opening | State::Open),
            is_locked: self.is_locked,
        }
    }

    fn is_button(&self) -> bool {
        self.outputs == BUTTON
    }

    pub fn is_usable(&self) -> bool {
        self.by_use
    }

    pub fn is_locked(&self) -> bool {
        self.is_locked
    }

    /// Whether somebody who comes to it tries to open it now.
    pub fn waits_for_people(&self, now: u64) -> bool {
        let is_shut = !matches!(self.state, State::Open | State::Opening);
        let was_asked = self
            .asked
            .is_some_and(|step| now < step + steps(ASKS_DOORS_AGAIN));
        self.by_people && is_shut && !was_asked
    }

    /// How long it opens.
    pub fn seconds(&self) -> f64 {
        self.length.abs() / self.speed
    }

    /// From the hinge to the other side of a door that turns like one: when it is closed, and now.
    pub fn leaf(&self, place: DAffine3) -> Option<[DVec2; 2]> {
        let Motion::Turn(DVec3::Z) = self.motion else {
            return None;
        };
        let end = |place: DAffine3| place.transform_vector3(self.middle * 2.0).truncate();
        Some([end(place * self.motion.by(-self.at)), end(place)])
    }
}

/// Direction and length of the way of something that slides out of its place.
fn slide(entity: &Entity, place: DAffine3, size: DVec3) -> (Motion, f64) {
    let angles = entity.numbers::<3>("movedir").unwrap_or_default();
    let [pitch, yaw, roll] = angles.map(|angle| f64::from(angle).to_radians());
    let turn = DQuat::from_euler(EulerRot::ZYX, yaw, pitch, roll);
    let direction = turn * DVec3::X;
    let lip = entity.number("lip").unwrap_or_default();
    // The map names a direction in the map.
    let own = place.inverse().transform_vector3(direction);
    (Motion::Line(own), size.dot(direction.abs()) - lip)
}

fn middle(shape: Option<&Pieces>) -> DVec3 {
    let corners = || {
        shape
            .into_iter()
            .flat_map(|pieces| pieces.iter().flatten().copied())
    };
    let min = corners().reduce(DVec3::min).unwrap_or_default();
    min.midpoint(corners().reduce(DVec3::max).unwrap_or_default())
}

impl Game {
    pub(crate) fn tell_door(
        &mut self,
        id: Id,
        door: &mut Door,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        match input {
            "press" if door.is_button() => self.operate(id, door, None, activator),
            "lock" => door.is_locked = true,
            "unlock" => {
                if std::mem::take(&mut door.is_locked) {
                    self.tell(id, Event::Unlocked);
                }
            }
            "setspeed" => {
                if let Some(speed) = number(parameter).filter(|speed| *speed > 0.0) {
                    door.speed = speed;
                }
            }
            "setposition" if door.outputs == LINEAR => {
                if let Some(share) = number(parameter) {
                    door.goal = door.length * share.clamp(0.0, 1.0);
                    door.state = State::Opening;
                    door.activator = activator;
                }
            }
            _ if door.is_button() => return false,
            "open" => self.open(id, door, None, activator),
            "close" => self.close(id, door, activator),
            "toggle" if matches!(door.state, State::Open | State::Opening) => {
                if !door.is_locked {
                    self.close(id, door, activator);
                }
            }
            "toggle" => self.open(id, door, None, activator),
            "openawayfrom" => {
                let from = self.find_for(&parameter.to_ascii_lowercase(), id, activator);
                let from = from.first().map(|id| self.objects[id].place.translation);
                self.open(id, door, from, activator);
            }
            "setrotationdistance" => {
                if let Some(angle) = number(parameter) {
                    door.length = angle;
                }
            }
            _ => return false,
        }
        true
    }

    /// Puts it where the same door was in the map before.
    pub(crate) fn leave_ajar(&mut self, id: Id, door: &mut Door, ajar: Ajar) {
        let at = door.length * ajar.share;
        let place = self.objects[&id].place * door.motion.by(at - door.at);
        self.put(id, place);
        (door.at, door.goal) = (at, at);
        door.state = if ajar.is_open {
            State::Open
        } else {
            State::Closed
        };
        door.is_locked = ajar.is_locked;
    }

    /// Someone presses or touches it. Not called for things that react to neither.
    pub(crate) fn operate(&mut self, id: Id, door: &mut Door, from: Option<DVec3>, activator: Id) {
        if door.is_locked {
            if door.is_button() {
                self.fire(id, "OnUseLocked", "", activator);
            }
            return;
        }
        match door.state {
            State::Open if door.is_toggle => {
                if door.is_button() {
                    self.fire(id, "OnPressed", "", activator);
                    self.tell(id, Event::Pressed);
                }
                self.close(id, door, activator);
            }
            // A button has to come back first.
            State::Closing if door.is_button() => {}
            _ => {
                self.open(id, door, from, activator);
                if let Some(from) = from {
                    self.open_other_leaf(id, from, activator);
                }
            }
        }
    }

    pub(crate) fn open(&mut self, id: Id, door: &mut Door, from: Option<DVec3>, activator: Id) {
        // `SetPosition` can have sent it only a part of the way.
        let is_opening = door.state == State::Opening && door.goal.abs() == door.length.abs();
        if door.is_locked || door.state == State::Open || is_opening {
            return;
        }
        let is_there = from.is_some_and(|from| self.opens_towards(id, door, from));
        let is_back = match door.state {
            State::Closed => is_there,
            // On the side where it is already.
            _ => door.at * door.length < 0.0,
        };
        door.goal = if is_back { -door.length } else { door.length };
        self.begin(id, door, State::Opening, activator);
    }

    /// Whether someone stands on the side to which a door swings.
    fn opens_towards(&self, id: Id, door: &Door, from: DVec3) -> bool {
        let Motion::Turn(axis) = door.motion else {
            return false;
        };
        let place = self.objects[&id].place;
        let middle = place.transform_vector3(door.middle);
        let way = place.transform_vector3(axis).cross(middle) * door.length;
        door.swings_away && way.dot(from - place.translation) > 0.0
    }

    /// Also one that is locked: maps lock a door and close it then (`docs/behaviour/map-logic.md`, 3.4).
    fn close(&mut self, id: Id, door: &mut Door, activator: Id) {
        let is_closed = door.state == State::Closed && door.at == 0.0;
        if !is_closed && door.state != State::Closing {
            self.begin(id, door, State::Closing, activator);
        }
    }

    fn begin(&mut self, id: Id, door: &mut Door, state: State, activator: Id) {
        door.state = state;
        door.closes_at = None;
        door.is_held = false;
        door.tries_again = false;
        door.activator = activator;
        let (output, event) = match state {
            State::Opening if door.is_button() => (0, Event::Pressed),
            State::Opening => (0, Event::Opens),
            _ => (2, Event::Closes),
        };
        self.fire(id, door.outputs[output], "", activator);
        self.tell(id, event);
        if door.length == 0.0 {
            self.finish(id, door);
        }
    }

    /// It has arrived.
    fn finish(&mut self, id: Id, door: &mut Door) {
        let is_at_end = door.at.abs() == door.length.abs();
        let output = if door.state == State::Opening && is_at_end {
            door.state = State::Open;
            if !door.is_toggle || TOGGLED_DOORS_CLOSE_THEMSELVES && !door.is_button() {
                door.closes_at = door.wait.map(|wait| self.now.saturating_add(wait));
            }
            if std::mem::take(&mut door.tries_again) {
                door.closes_at.get_or_insert(self.now + steps(CLOSES_AGAIN));
            }
            1
        } else if door.at == 0.0 {
            door.state = State::Closed;
            3
        } else {
            door.state = State::Between;
            return;
        };
        let event = if output == 1 {
            Event::Opened
        } else {
            Event::Closed
        };
        self.tell(id, event);
        let is_still = door.is_button() && door.length == 0.0;
        if !is_still || STILL_BUTTONS_REPORT_ENDS {
            self.fire(id, door.outputs[output], "", door.activator);
        }
    }

    pub(crate) fn move_door(&mut self, id: Id, door: &mut Door, player: &mut Player) {
        if door.by_touch
            && matches!(door.state, State::Closed | State::Closing)
            && self.is_near(id, player)
        {
            self.operate(id, door, Some(player.feet()), PLAYER);
        }
        if let Some(time) = door.closes_at {
            if self.is_doorway_used(id, door) {
                door.closes_at = Some(time + 1);
            } else if time <= self.now {
                let activator = door.activator;
                self.begin(id, door, State::Closing, activator);
            }
        }
        let goal = match door.state {
            State::Opening => door.goal,
            State::Closing => 0.0,
            _ => return,
        };
        // A damaged save can hold any speed.
        let step = door.speed.abs() * TICK.as_secs_f64();
        let change = (goal - door.at).clamp(-step, step);
        if change != 0.0 {
            let place = self.objects[&id].place * door.motion.by(change);
            let mut pinched = self.pinched_by(id, place);
            // No thing stands that (`docs/behaviour/way-prison.md`, 3.4.1): it breaks or stays in the wall. But
            // a boat does not, in the lock of `d1_canals_13`.
            let gives_in = |thing: &Id| door.crushes > 0.0 && !self.boats.contains_key(thing);
            if let Some(thing) = pinched.filter(gives_in) {
                self.squeeze(id, thing, door.crushes);
                pinched = None;
            }
            if pinched.is_some() || !self.push(id, place, player, false) {
                if pinched.is_none() && door.crushes > 0.0 {
                    self.squeeze(id, PLAYER, door.crushes);
                }
                self.stop_door(id, door, pinched.unwrap_or(PLAYER));
                return;
            }
        }
        door.is_held = false;
        door.at += change;
        // Less than a step was left.
        if change.abs() < step || door.at == goal {
            door.at = goal;
            self.finish(id, door);
        }
    }

    fn squeeze(&mut self, id: Id, who: Id, amount: f64) {
        let blow = Blow {
            amount,
            kind: harm::CRUSH,
            from: None,
            at: None,
            by: id,
        };
        self.hurt(who, blow);
    }

    /// Someone or something is in the way.
    fn stop_door(&mut self, id: Id, door: &mut Door, by: Id) {
        if std::mem::replace(&mut door.is_held, true) {
            return;
        }
        let is_opening = door.state == State::Opening;
        if door.outputs == DOOR || door.outputs == START_OPEN {
            let output = if is_opening {
                "OnBlockedOpening"
            } else {
                "OnBlockedClosing"
            };
            self.fire(id, output, "", by);
        }
        if !door.is_patient {
            let back = if is_opening {
                State::Closing
            } else {
                State::Opening
            };
            self.begin(id, door, back, by);
            // The map can wait for `OnFullyClosed`, like the way out of `d1_eli_01`.
            door.tries_again = !is_opening && !door.is_button();
        }
    }

    fn is_near(&self, id: Id, player: &Player) -> bool {
        let Some(mover) = self.objects[&id].mover else {
            return false;
        };
        let sides = [
            DVec3::X,
            -DVec3::X,
            DVec3::Y,
            -DVec3::Y,
            DVec3::Z,
            -DVec3::Z,
        ];
        !player.is_apart()
            && sides.iter().any(|side| {
                let (body, feet) = (player.body(), player.feet());
                self.world.meet(mover, body, feet, *side * NEAR).is_some()
            })
    }
}

/// `momentary_rot_button`: turns for as long as someone holds the use key, or to where a signal wants
/// it. What `docs/behaviour/map-logic.md`, 3.6, leaves open is decided here: locked it only moves for
/// signals, like the one that opens the gate of the cemetery on `d1_town_02a`, and where a signal has
/// sent it, it stays until somebody turns it.
pub struct Wheel {
    motion: Motion,
    at: f64,
    /// The whole angle in degrees, negative for the other direction.
    length: f64,
    speed: f64,
    /// How fast it goes back by itself, 0 if it stays.
    speed_back: f64,
    /// Whether the player can turn it, and not only signals.
    has_grip: bool,
    is_locked: bool,
    /// Where a signal wants it.
    goal: Option<f64>,
    /// Since the last step, and in the one before.
    is_used: bool,
    was_used: bool,
}
keep!(struct Wheel { motion, at, length, speed, speed_back, has_grip, is_locked, goal, is_used, was_used });

/// Bits of `spawnflags`.
const STAYS: u32 = 32;
const HAS_GRIP: u32 = 1024;
const IS_LOCKED: u32 = 2048;

impl Wheel {
    pub fn new(entity: &Entity) -> Self {
        let flags = entity.flags();
        let number = |key: &str| entity.number(key).unwrap_or_default();
        let length: f64 = number("distance");
        Self {
            // The description does not say which way it turns. As doors do.
            motion: Motion::around(flags),
            at: 0.0,
            length,
            speed: number("speed").max(0.0),
            speed_back: if flags & STAYS != 0 {
                0.0
            } else {
                number("returnspeed").max(0.0)
            },
            has_grip: flags & HAS_GRIP != 0,
            is_locked: flags & IS_LOCKED != 0,
            goal: None,
            is_used: false,
            was_used: false,
        }
    }

    /// The player holds the use key. Returns `false` if it is locked.
    pub fn hold(&mut self) -> bool {
        self.is_used = self.has_grip && !self.is_locked;
        !(self.has_grip && self.is_locked)
    }
}

impl Game {
    pub(crate) fn tell_wheel(
        &mut self,
        id: Id,
        wheel: &mut Wheel,
        input: &str,
        parameter: &str,
        player: &mut Player,
    ) -> bool {
        let goal = number(parameter).map(|share| share.clamp(0.0, 1.0) * wheel.length.abs());
        match input {
            "setposition" => wheel.goal = goal.or(wheel.goal),
            "setpositionimmediately" => {
                if let Some(goal) = goal {
                    wheel.goal = Some(goal);
                    self.turn_to_place(id, wheel, goal, player);
                }
            }
            "lock" | "disable" => wheel.is_locked = true,
            "unlock" | "enable" => wheel.is_locked = false,
            _ => return false,
        }
        true
    }

    pub(crate) fn turn_wheel(&mut self, id: Id, wheel: &mut Wheel, player: &mut Player) {
        let is_used = std::mem::take(&mut wheel.is_used);
        if std::mem::replace(&mut wheel.was_used, is_used) && !is_used {
            self.fire(id, "OnUnpressed", "", PLAYER);
        }
        if wheel.is_locked && wheel.goal.is_none() {
            return;
        }
        let end = wheel.length.abs();
        let (goal, speed) = match wheel.goal {
            _ if is_used => (end, wheel.speed),
            Some(goal) => (goal, wheel.speed),
            None => (0.0, wheel.speed_back),
        };
        if is_used {
            wheel.goal = None;
        }
        let most = speed.abs() * TICK.as_secs_f64();
        let at = wheel.at + (goal - wheel.at).clamp(-most, most);
        if at == wheel.at {
            return;
        }
        if self.turn_to_place(id, wheel, at, player) && at == goal && wheel.goal.is_some() {
            self.fire(id, "OnReachedPosition", "", PLAYER);
        }
    }

    /// Returns `false` if somebody is in the way.
    fn turn_to_place(&mut self, id: Id, wheel: &mut Wheel, at: f64, player: &mut Player) -> bool {
        let turn = (at - wheel.at) * wheel.length.signum();
        let place = self.objects[&id].place * wheel.motion.by(turn);
        if at == wheel.at || !self.push(id, place, player, false) {
            return false;
        }
        wheel.at = at;
        let end = wheel.length.abs();
        self.fire(id, "Position", &(at / end).to_string(), PLAYER);
        // The names are the other way round than one would think.
        if at == end {
            self.fire(id, "OnFullyClosed", "", PLAYER);
        } else if at == 0.0 {
            self.fire(id, "OnFullyOpen", "", PLAYER);
        }
        true
    }
}
