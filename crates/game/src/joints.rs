//! What ties loose things to each other and to the world. `docs/behaviour/map-physics.md`, section 3.

use glam::{DAffine3, DQuat, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::TICK;
use headwater_world::keep;

use crate::bodies::{JointHandle, Link, NO_CORNERS};
use crate::decisions::{FASTEST_MOTOR, FRICTION_UNIT, JOINT_DAMPING, LOAD_UNIT, MOST_JOINTS};
use crate::hoist::Hoist;
use crate::object::{Id, Keys, Kind, number};
use crate::{Event, Game};

/// Shorter axes point nowhere, in units (6.3).
const SHORTEST_AXIS: f64 = 0.01;

pub(crate) const RAIL: &str = "phys_slideconstraint";

const CLASSES: [&str; 8] = [
    "phys_ballsocket",
    "phys_constraint",
    "phys_hinge",
    "phys_lengthconstraint",
    "phys_motor",
    "phys_ragdollconstraint",
    RAIL,
    "phys_spring",
];

pub struct Joint {
    /// Names of both ends, empty for the world.
    pub ends: [String; 2],
    /// Name of what is heard when it breaks.
    sound: String,
    /// Whether the ends pass through each other.
    passes: bool,
    starts_off: bool,
    /// Between two points only, or for a spring: it only pulls.
    is_limited: bool,
    /// It breaks above this force and this torque, 0 for never.
    strength: [f64; 2],
    pub(crate) handle: Option<JointHandle>,
    /// Things that pass through the world because of it.
    let_through: Option<Id>,
    /// The length from which a spring pulls.
    slack: Option<f64>,
    motor: Option<Motor>,
    /// What a signal pulls up or lets fall by it.
    pub hoist: Option<Hoist>,
}

/// `phys_motor` (3.7). Speeds in degrees per second.
struct Motor {
    speed: f64,
    /// Seconds from standing still to that speed.
    spinup: f64,
    is_on: bool,
    /// It holds the axis of its thing too.
    is_hinge: bool,
    /// How fast it turns now.
    now: f64,
}
keep!(struct Motor { speed, spinup, is_on, is_hinge, now });

impl Motor {
    fn new(entity: &Entity) -> Self {
        let flags = entity.flags();
        let number = |key: &str| entity.number(key).unwrap_or_default();
        Self {
            speed: number("speed").clamp(-FASTEST_MOTOR, FASTEST_MOTOR),
            spinup: number("spinup").max(0.0),
            is_on: flags & 1 != 0,
            is_hinge: flags & 4 != 0,
            now: 0.0,
        }
    }

    /// The speed in the next step.
    fn go_on(&mut self) -> f64 {
        let change = self.speed.abs() * TICK.as_secs_f64() / self.spinup.max(TICK.as_secs_f64());
        self.now += (self.speed - self.now).clamp(-change, change);
        self.now
    }
}
// What it ties, and how, is written with the bodies.
keep!(struct Joint {
    ends, sound, passes, starts_off, is_limited, strength, let_through, slack,
    motor, hoist,
} new { handle: None });

impl Joint {
    pub fn new(class: &str, entity: &Entity) -> Option<Self> {
        let flags = entity.flags();
        let limit = |key: &str| entity.number(key).unwrap_or_default().max(0.0) * LOAD_UNIT;
        let motor = (class == "phys_motor").then(|| Motor::new(entity));
        let passes = match class {
            "phys_spring" => 0,
            "phys_motor" => 2,
            _ => 1,
        };
        CLASSES.contains(&class).then(|| Self {
            ends: [entity.name("attach1"), entity.name("attach2")],
            sound: entity.text("breaksound"),
            passes: flags & passes != 0,
            starts_off: flags & 4 != 0 && motor.is_none(),
            is_limited: flags & if class == "phys_spring" { 1 } else { 2 } != 0,
            strength: [limit("forcelimit"), limit("torquelimit")],
            handle: None,
            let_through: None,
            slack: None,
            motor,
            hoist: None,
        })
    }
}

/// Whether the map itself tells how soon a thing loses its speed and its spin.
fn names_damping(entity: &Entity) -> [bool; 2] {
    let text = String::from_utf8_lossy(entity.get("overridescript").unwrap_or_default());
    let names = |key: &str| {
        let mut keys = text.split(',').step_by(2);
        keys.any(|own| own.trim().eq_ignore_ascii_case(key))
    };
    ["damping", "rotdamping"].map(names)
}

impl Game {
    /// Ties up what the new joints among these name.
    pub(crate) fn tie(&mut self, made: &[Id]) {
        for &id in made {
            self.with_kind(id, |game, kind| {
                if let Kind::Joint(joint) = kind
                    && !joint.starts_off
                {
                    game.join(id, joint);
                }
            });
        }
    }

    pub(crate) fn tell_joint(
        &mut self,
        id: Id,
        joint: &mut Joint,
        input: &str,
        parameter: &str,
    ) -> bool {
        if let Some(motor) = &mut joint.motor {
            match input {
                "turnon" => motor.is_on = true,
                "turnoff" => {
                    (motor.is_on, motor.now) = (false, 0.0);
                    if let Some(handle) = joint.handle {
                        self.bodies.turn(handle, None);
                    }
                }
                "setspeed" => {
                    if let Some(speed) = number(parameter) {
                        motor.speed = speed.clamp(-FASTEST_MOTOR, FASTEST_MOTOR);
                    }
                }
                _ => return false,
            }
            return true;
        }
        match input {
            "turnon" => self.join(id, joint),
            "break" | "turnoff" => self.unjoin(id, joint),
            "setvelocity" if self.objects[&id].class == RAIL => {
                return self.move_rail(id, joint, number(parameter).unwrap_or_default());
            }
            _ => return false,
        }
        true
    }

    fn join(&mut self, id: Id, joint: &mut Joint) {
        if joint.handle.is_some() || self.joints.len() >= MOST_JOINTS {
            return;
        }
        let mut ends = [None; 2];
        for (end, name) in ends.iter_mut().zip(&joint.ends) {
            if name.is_empty() {
                continue;
            }
            // Something that is not there does not mean the world (3.1).
            let Some(&found) = self.find(name).first() else {
                return;
            };
            *end = Some(found);
        }
        // Nothing would move.
        let is_thing = |end: &Option<Id>| end.is_some_and(|id| self.things.contains(&id));
        if !ends.iter().any(is_thing) || ends[0] == ends[1] {
            return;
        }
        let entities = self.entities.clone();
        let entity = &entities[self.objects[&id].entity];
        // Copies from templates can stand elsewhere than the text says.
        let object = &self.objects[&id];
        let shift = object.place * object.from_map;
        let is_first_loose = is_thing(&ends[0]);
        let Some((at, link)) = self.link_of(entity, shift, is_first_loose, joint) else {
            return;
        };
        let bodies = ends.map(|end| {
            let end = end?;
            let object = self.objects.get_mut(&end)?;
            // It may have no shape at all.
            let body = object.body;
            Some(body.unwrap_or_else(|| {
                let body = self.bodies.add_fixed(end, &[], NO_CORNERS, object.place);
                *object.body.insert(body)
            }))
        });
        joint.handle = Some(self.bodies.join(bodies, at, &link, !joint.passes));
        self.joints.insert(id);
        if !matches!(link, Link::Free) {
            for (end, body) in ends.into_iter().zip(bodies) {
                if let (Some(end), Some(body)) = (end, body) {
                    let named = names_damping(&self.entities[self.objects[&end].entity]);
                    self.bodies.slow_down(body, JOINT_DAMPING, named);
                }
            }
        }
        if joint.passes
            && let [Some(thing), None] | [None, Some(thing)] = ends
        {
            joint.let_through = Some(thing);
            self.let_through(thing, true);
        }
    }

    /// Whether a thing passes through all that never moves.
    fn let_through(&mut self, id: Id, passes: bool) {
        self.with_kind(id, |game, kind| {
            if let Kind::Thing(thing) = kind
                && let Some(body) = game.objects.get(&id).and_then(|object| object.body)
            {
                thing.is_let_through = passes;
                game.bodies.set_groups(body, &thing.loose(), true);
            }
        });
    }

    /// What hung on a joint moves by its own numbers again, unless another one holds it.
    fn calm_no_more(&mut self, joint: &Joint) {
        for name in &joint.ends {
            let Some(&end) = self.find(name).first() else {
                continue;
            };
            self.with_kind(end, |game, kind| {
                if let Kind::Thing(thing) = kind
                    && let Some(body) = game.objects.get(&end).and_then(|object| object.body)
                    && !game.bodies.is_tied(body)
                {
                    game.bodies.set_damping(body, &thing.matter);
                }
            });
        }
    }

    pub(crate) fn unjoin(&mut self, id: Id, joint: &mut Joint) {
        let Some(handle) = joint.handle.take() else {
            return;
        };
        if joint.motor.is_some() {
            self.bodies.turn(handle, None);
        }
        self.bodies.unjoin(handle);
        self.joints.remove(&id);
        self.calm_no_more(joint);
        if let Some(thing) = joint.let_through.take() {
            self.let_through(thing, false);
        }
        // It is heard where its ends are now: the joint itself does not go with them.
        let ends = joint
            .ends
            .iter()
            .filter_map(|name| self.find(name).first().copied());
        let end = ends.chain([id]).find(|end| self.objects.contains_key(end));
        if let Some(end) = end {
            self.tell(end, Event::Plays(joint.sound.clone()));
        }
        self.fire(id, "OnBreak", "", id);
    }

    /// Where a joint is, with its axis along x, and what it leaves free (3.2).
    fn link_of(
        &mut self,
        entity: &Entity,
        shift: DAffine3,
        is_first_loose: bool,
        joint: &mut Joint,
    ) -> Option<(DAffine3, Link)> {
        let point = |key: &str| {
            let point = entity.numbers::<3>(key)?.map(f64::from);
            Some(shift.transform_point3(point.into()))
        };
        let number = |key: &str| entity.number(key).unwrap_or_default();
        let origin = point("origin")?;
        let class = entity.name("classname");
        let along = |key: &str| point(key).map_or(DVec3::ZERO, |other| other - origin);
        let mut warn = |what: &str| {
            let line = format!("{class} at {origin:.0} has no direction, {what} is used");
            self.warnings.push(line);
        };
        let turned = |axis: DVec3| {
            let turn = DQuat::from_rotation_arc(DVec3::X, axis.normalize());
            DAffine3::from_rotation_translation(turn, origin)
        };
        let here = DAffine3::from_translation(origin);
        // The length of the joint, and in units of newtons a force along it.
        let newton = FRICTION_UNIT.sqrt();
        Some(match class.as_str() {
            "phys_constraint" => (here, Link::Rigid),
            "phys_hinge" | "phys_motor" => {
                let mut axis = along(if class == "phys_hinge" {
                    "hingeaxis"
                } else {
                    "axis"
                });
                if axis.length() < SHORTEST_AXIS {
                    warn("a vertical axis");
                    axis = DVec3::Z;
                }
                let is_free = joint.motor.as_ref().is_some_and(|motor| !motor.is_hinge);
                let friction = number("hingefriction").max(0.0) * FRICTION_UNIT;
                let link = if is_free {
                    Link::Free
                } else {
                    Link::Hinge(friction)
                };
                (turned(axis), link)
            }
            "phys_ballsocket" => {
                let free = Link::Ball {
                    limits: None,
                    friction: [0.0; 3],
                };
                (here, free)
            }
            "phys_ragdollconstraint" => {
                let (turn, _) = headwater_world::placement::of_entity(entity);
                let turn = DQuat::from_mat3(&turn.as_dmat3());
                let limit = |axis: &str| {
                    let [min, max] = ["min", "max"].map(|end| number(&format!("{axis}{end}")));
                    [min.min(max), min.max(max)]
                        .map(|angle| angle.clamp(-180.0, 180.0).to_radians())
                };
                let friction = |axis: &str| number(axis).max(0.0) * FRICTION_UNIT;
                let link = Link::Ball {
                    limits: Some(["x", "y", "z"].map(limit)),
                    friction: ["xfriction", "yfriction", "zfriction"].map(friction),
                };
                (here * DAffine3::from_quat(turn), link)
            }
            RAIL => {
                let mut axis = along("slideaxis");
                if axis.length() < SHORTEST_AXIS {
                    warn("a vertical axis");
                    axis = DVec3::Z;
                }
                // The way of the first end has the other sign: it is counted for the second.
                let length = axis.length();
                let limits = if is_first_loose {
                    [-length, 0.0]
                } else {
                    [0.0, length]
                };
                let link = Link::Slide {
                    limits: joint.is_limited.then_some(limits),
                    friction: number("slidefriction").max(0.0) * newton,
                };
                (turned(axis), link)
            }
            // shortcut: bit 2, exactly this length, and `minlength` are not kept: the library only
            // knows a longest length. No map before the third chapter has either.
            "phys_lengthconstraint" => {
                let other = point("attachpoint")?;
                let length = other.distance(origin) + number("addlength");
                let length = length.max(0.0);
                (here, Link::Rope { other, length })
            }
            "phys_spring" => {
                let other = point("springaxis")?;
                let length = number("length").max(0.0);
                joint.slack = joint.is_limited.then_some(length);
                let link = Link::Spring {
                    other,
                    length,
                    stiffness: number("constant").max(0.0),
                    damping: number("damping").max(0.0),
                };
                (here, link)
            }
            _ => return None,
        })
    }

    /// Motors turn, and springs that only pull do nothing while they hang loose.
    pub(crate) fn drive_joints(&mut self) {
        self.bodies.held.clear();
        for id in &self.joints {
            let object = self.objects.get_mut(id).expect("they go together");
            let Kind::Joint(joint) = &mut object.kind else {
                continue;
            };
            let Some(handle) = joint.handle else {
                continue;
            };
            // Whoever lives can break the others.
            if joint.strength == [0.0; 2] {
                let held = self.bodies.holds_fast(handle);
                self.bodies.held.extend(held);
            }
            if let Some(motor) = joint.motor.as_mut().filter(|motor| motor.is_on) {
                let speed = motor.go_on().to_radians();
                self.bodies.turn(handle, Some(speed));
            }
            if let Some(slack) = joint.slack {
                let stretch = self.bodies.stretch(handle).unwrap_or_default();
                self.bodies.let_pull(handle, stretch > slack);
            }
        }
    }

    /// Breaks what holds more than it can.
    pub(crate) fn check_joints(&mut self) {
        for id in self.joints.clone() {
            self.with_kind(id, |game, kind| {
                let Kind::Joint(joint) = kind else {
                    return;
                };
                let Some(load) = joint.handle.and_then(|handle| game.bodies.load(handle)) else {
                    // One of its ends is gone, and with it the joint.
                    joint.handle = None;
                    game.joints.remove(&id);
                    game.calm_no_more(joint);
                    return;
                };
                let is_too_much = |(load, most): (f64, f64)| most > 0.0 && load > most;
                if load.into_iter().zip(joint.strength).any(is_too_much) {
                    game.unjoin(id, joint);
                }
            });
        }
    }
}
