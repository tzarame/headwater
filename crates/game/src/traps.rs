//! What the traps of Ravenholm are made of: blades on motors, gas that something lights, and what blows
//! things away. `docs/behaviour/way-ravenholm.md`, section 4.
//!
//! Its section leaves open what sources of heat do at the start: they are off, each of the 14 on the maps
//! gets its `Enable` from a signal.

use std::cmp::Ordering;

use glam::{DAffine3, DQuat, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, Player, TICK};
use headwater_world::keep;
use headwater_world::placement::rotation;

use crate::damage::{Blow, harm};
use crate::decisions::{BLADE_CUTS_EVERY, BLADE_CUTS_FROM, BLADE_HARM, CART_SPEED, HEAT};
use crate::enemies::Noise;
use crate::joints::RAIL;
use crate::object::{Id, Keys, Kind, Object, PLAYER};
use crate::signals::steps;
use crate::{Event, Game};

/// `Damagetype` of things that cut: all blades on motors and nearly all saw blades, and nothing else that
/// is a prop. The fan of `d2_prison_03` is a [`FAN`] and has it too (`way-prison.md`, 3.2.1).
const CUTS: i64 = 1;
/// One with blades all around: as long as it turns fast it is a whole disc for whoever walks, and throws the
/// player back along its axis, so fast and so fast up.
const FAN: &str = "func_physbox";
const FAN_THROWS: [f64; 2] = [200.0, 140.0];
/// Whoever is as near as that has touched it: a step at a run is shorter.
const NEAR_DISC: f64 = 4.0;
/// Bits of an `env_microphone` (`docs/behaviour/map-logic.md`, 3.2): fights, bullets where they hit, and
/// explosions.
const HEARS_FIGHTS: u32 = 1;
const HEARS_HITS: u32 = 8;
const HEARS_BLASTS: u32 = 32;
/// `docs/formats/particles.md`, 5.6. No system can have more points.
pub const SYSTEM: &str = "info_particle_system";
const MOST_POINTS: usize = 64;
/// 5.5 there.
pub const SPARK: &str = "env_spark";
pub const UPRIGHT: &str = "phys_keepupright";
const SPARKS: &str = "DoSpark";
pub const SOUNDS: [&str; 1] = [SPARKS];
/// Bits: it sparks from the start, with a flash, without a sound, and where its angles point.
const SPARKS_AT_ONCE: u32 = 64;
const SHINES: u32 = 128;
const IS_SILENT: u32 = 256;
const IS_AIMED: u32 = 512;
/// The longest pause if the map tells none, in seconds.
const SHORT_PAUSE: f64 = 0.1;
/// As long as the longest of the sounds.
const SPARK_SOUNDS: f64 = 0.78;

/// So much farther than its box a blade gets in one step while it turns, in units.
const NEAR: f64 = 64.0;

/// What is torn or broken and gives off sparks: `env_spark`.
pub struct Wire {
    flags: u32,
    /// How many sparks, and how long their tails are, 1 for the least ones.
    magnitude: f64,
    length: f64,
    /// The longest one, in seconds.
    pause: f64,
    /// The step of the next sparks, `None` while it is off.
    next: Option<u64>,
    /// Until then the last ones are heard.
    sounds: u64,
}
keep!(struct Wire { flags, magnitude, length, pause, next, sounds });

pub enum Trap {
    /// `env_firesource`: warms every `env_fire` around it by so much in a second.
    Source { radius: f64, heat: f64, is_on: bool },
    /// `env_firesensor`: tells when it is hot around it for so many steps.
    HeatSensor {
        radius: f64,
        level: f64,
        time: u64,
        is_on: bool,
        /// Since when it is hot, and whether that was told.
        hot: Option<(u64, bool)>,
    },
    /// `env_microphone` that tells what it hears. Those with a speaker do not.
    Microphone { reach: f64, hears: u32, is_on: bool },
    /// `point_angularvelocitysensor`
    SpinSensor {
        target: String,
        /// Degrees a second, and for how many steps.
        threshold: f64,
        time: u64,
        /// How fast the thing turns, against the threshold: since when, and what was told.
        now: (i64, u64),
        told: Option<i64>,
    },
    /// `phys_thruster`
    /// shortcut: bit 1, on from the start, does nothing. None of the 9 on the maps has it.
    Thruster {
        target: String,
        /// Units a second in each second for bit 16, and else kilograms times that.
        force: DVec3,
        flags: u32,
        /// How long it pushes, `None` without an end.
        time: Option<u64>,
        /// The step in which it ends.
        ends: Option<u64>,
    },
    /// `phys_keepupright`: turns a thing until its upper side points there, by so many degrees in a second at most.
    Upright {
        target: String,
        up: DVec3,
        fastest: f64,
        is_on: bool,
    },
    /// `env_spark`
    Sparks { wire: Wire },
    /// `info_particle_system`: since which step it goes on, and its points. Only [`Game::flames`] needs it.
    Particles {
        since: Option<u64>,
        points: Vec<DVec3>,
    },
}
keep!(enum Trap {
    Source { radius, heat, is_on },
    HeatSensor { radius, level, time, is_on, hot },
    Microphone { reach, hears, is_on },
    SpinSensor { target, threshold, time, now, told },
    Thruster { target, force, flags, time, ends },
    Upright { target, up, fastest, is_on },
    Sparks { wire },
    Particles { since, points },
});

impl Trap {
    /// `None` for classes and keys that do nothing here.
    pub fn new(class: &str, entity: &Entity) -> Option<Self> {
        let flags = entity.flags();
        let above_zero = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        let is_on = !entity.is_on("StartDisabled");
        Some(match class {
            "env_firesource" => Self::Source {
                radius: above_zero("fireradius"),
                heat: above_zero("firedamage"),
                is_on: false,
            },
            "env_firesensor" => Self::HeatSensor {
                radius: above_zero("fireradius"),
                level: above_zero("heatlevel"),
                time: steps(above_zero("heattime")),
                is_on,
                hot: None,
            },
            "env_microphone" if entity.name("SpeakerName").is_empty() => Self::Microphone {
                reach: above_zero("MaxRange"),
                hears: flags,
                is_on,
            },
            "point_angularvelocitysensor" => Self::SpinSensor {
                target: entity.name("target"),
                threshold: above_zero("threshold"),
                time: steps(above_zero("fireinterval")),
                now: (0, 0),
                told: None,
            },
            "phys_thruster" => {
                let to = rotation(entity.numbers("angles").unwrap_or_default()) * glam::Vec3::X;
                let time = above_zero("forcetime");
                Self::Thruster {
                    target: entity.name("attach1"),
                    force: to.as_dvec3() * entity.number("force").unwrap_or_default(),
                    flags,
                    time: (time > 0.0).then(|| steps(time)),
                    ends: None,
                }
            }
            UPRIGHT => {
                let turn = rotation(entity.numbers("angles").unwrap_or_default());
                Self::Upright {
                    target: entity.name("attach1"),
                    up: (turn * glam::Vec3::Z).as_dvec3(),
                    fastest: above_zero("angularlimit"),
                    // The only one with this bit is switched on by a signal.
                    is_on: flags & 1 == 0,
                }
            }
            // shortcut: `start_active` is not read. Only the two in the room of the sky have it.
            SYSTEM => Self::Particles {
                since: None,
                points: Vec::new(),
            },
            SPARK => {
                let positive = |key: &str, usual: f64| {
                    let own = entity.number(key).filter(|own: &f64| *own > 0.0);
                    own.unwrap_or(usual)
                };
                let wire = Wire {
                    flags,
                    // The largest ones on the maps are 8 and 3.
                    magnitude: positive("magnitude", 1.0).min(20.0),
                    length: positive("traillength", 1.0).min(20.0),
                    pause: positive("maxdelay", SHORT_PAUSE),
                    next: (flags & SPARKS_AT_ONCE != 0).then_some(0),
                    sounds: 0,
                };
                Self::Sparks { wire }
            }
            _ => return None,
        })
    }
}

impl Game {
    pub(crate) fn tell_trap(&mut self, id: Id, trap: &mut Trap, input: &str) -> bool {
        match trap {
            Trap::Thruster { ends, time, .. } => match input {
                "activate" => {
                    let end = time.map_or(u64::MAX, |time| self.now.saturating_add(time));
                    *ends = Some(end);
                }
                "deactivate" => *ends = None,
                _ => return false,
            },
            Trap::HeatSensor { is_on, hot, .. } => {
                let is_known = crate::logic::switch(is_on, input);
                if !*is_on {
                    // Switched on again it tells everything anew: the wheels for the gas count on that.
                    *hot = None;
                }
                return is_known;
            }
            Trap::Source { is_on, .. } | Trap::Microphone { is_on, .. } => {
                return crate::logic::switch(is_on, input);
            }
            Trap::Upright { is_on, .. } => match input {
                "turnon" => *is_on = true,
                "turnoff" => *is_on = false,
                _ => return false,
            },
            Trap::SpinSensor { .. } => return false,
            Trap::Particles { since, points } => match input {
                "start" if since.is_none() => {
                    *since = Some(self.now);
                    *points = self.points_of(id);
                }
                "start" => {}
                "stop" => *since = None,
                _ => return false,
            },
            Trap::Sparks { wire } => match input {
                "sparkonce" => self.give_off_sparks(id, wire),
                // Whoever sparks already goes on as before.
                "startspark" => wire.next = wire.next.or(Some(self.now)),
                "stopspark" => wire.next = None,
                "togglespark" => wire.next = wire.next.is_none().then_some(self.now),
                _ => return false,
            },
        }
        true
    }

    pub(crate) fn run_trap(&mut self, id: Id, trap: &mut Trap, player: &Player) {
        let place = self.objects[&id].place.translation;
        match trap {
            Trap::Source {
                radius,
                heat,
                is_on: true,
            } => self.warm(place, *radius, *heat * TICK.as_secs_f64()),
            Trap::HeatSensor {
                radius,
                level,
                time,
                is_on: true,
                hot,
            } => {
                let is_hot = self.heat_at(place, *radius, player) > *level;
                let was_told = hot.is_some_and(|(_, was_told)| was_told);
                let since = hot.map_or(self.now, |(since, _)| since);
                let tells = is_hot && self.now >= since + *time;
                *hot = is_hot.then_some((since, tells));
                if tells != was_told {
                    let output = if tells {
                        "OnHeatLevelStart"
                    } else {
                        "OnHeatLevelEnd"
                    };
                    self.fire(id, output, "", id);
                }
            }
            Trap::SpinSensor {
                target,
                threshold,
                time,
                now,
                told,
            } => {
                let found = self.find(target).first().copied();
                let body = found.and_then(|found| self.objects[&found].body);
                let Some(body) = body else {
                    return;
                };
                let speed = self.bodies.spin(body).length().to_degrees();
                let order = speed.total_cmp(threshold);
                if now.0 != order as i64 {
                    *now = (order as i64, self.now);
                }
                if *told == Some(now.0) || self.now < now.1 + *time {
                    return;
                }
                *told = Some(now.0);
                let outputs: &[&str] = match order {
                    Ordering::Less => &["OnLessThan", "OnLessThanOrEqualTo"],
                    Ordering::Equal => {
                        &["OnEqualTo", "OnLessThanOrEqualTo", "OnGreaterThanOrEqualTo"]
                    }
                    Ordering::Greater => &["OnGreaterThan", "OnGreaterThanOrEqualTo"],
                };
                for output in outputs {
                    self.fire(id, output, "", id);
                }
            }
            Trap::Thruster {
                target,
                force,
                flags,
                ends: Some(end),
                ..
            } if self.now < *end => self.thrust(place, target, *force, *flags),
            Trap::Upright {
                target,
                up,
                fastest,
                is_on: true,
            } => self.keep_upright(target, *up, *fastest),
            Trap::Sparks { wire } if wire.next.is_some_and(|step| self.now >= step) => {
                self.give_off_sparks(id, wire);
                let pause = steps(wire.pause * self.random()).max(1);
                wire.next = Some(self.now + pause);
            }
            _ => {}
        }
    }

    /// The places of `cpoint1` and those after it, up to the first one that names nothing.
    fn points_of(&self, id: Id) -> Vec<DVec3> {
        let entity = &self.entities[self.objects[&id].entity];
        let names = (1..MOST_POINTS).map(|number| entity.name(&format!("cpoint{number}")));
        let places = names.map_while(|name| {
            let point = self.find(&name).first().copied()?;
            Some(self.objects[&point].place.translation)
        });
        places.collect()
    }

    fn give_off_sparks(&mut self, id: Id, wire: &mut Wire) {
        let has = |bit: u32| wire.flags & bit != 0;
        let own = self.objects[&id].place;
        let turn = if has(IS_AIMED) {
            let ahead = own.transform_vector3(DVec3::X).normalize_or(DVec3::Z);
            DQuat::from_rotation_arc(DVec3::Z, ahead)
        } else {
            DQuat::IDENTITY
        };
        let event = Event::Sparks {
            place: DAffine3::from_rotation_translation(turn, own.translation),
            magnitude: wire.magnitude as f32,
            length: wire.length as f32,
            shines: has(SHINES),
        };
        self.tell(id, event);
        if !has(IS_SILENT) && self.now >= wire.sounds {
            wire.sounds = self.now + steps(SPARK_SOUNDS);
            self.tell(id, Event::Plays(SPARKS.to_owned()));
        }
    }

    /// One step of a `phys_keepupright`.
    fn keep_upright(&mut self, target: &str, up: DVec3, fastest: f64) {
        let id = self.find(target).first().copied();
        let body = id.and_then(|id| self.objects.get(&id)?.body);
        let awake =
            body.filter(|body| self.bodies.is_loose(*body) && !self.bodies.is_asleep(*body));
        let Some(body) = awake else {
            return;
        };
        let place = self.bodies.place(body);
        let own = place.transform_vector3(DVec3::Z);
        let left = own.angle_between(up);
        // One that points the other way rolls around its nose.
        let around = own.cross(up).try_normalize();
        let around = around.unwrap_or_else(|| place.transform_vector3(DVec3::Y));
        let pace = (left / TICK.as_secs_f64()).min(fastest.to_radians());
        let velocity = self.bodies.velocity(body);
        self.bodies.set_velocity(body, velocity, around * pace);
    }

    /// One step of a `phys_thruster`: bit 2 pushes, 4 turns, 8 goes with the thing, 16 does not look at its
    /// mass, and 32 pushes at its middle.
    fn thrust(&mut self, from: DVec3, target: &str, force: DVec3, flags: u32) {
        let has = |bit: u32| flags & bit != 0;
        let Some(id) = self.find(target).first().copied() else {
            return;
        };
        let object = &self.objects[&id];
        let Some(body) = object.body.filter(|body| self.bodies.is_loose(*body)) else {
            return;
        };
        // The player does not stop an engine.
        if has(2) {
            self.bodies.pulled.insert(id);
        }
        // Pulled along a rail it gets no faster than a cart.
        let is_rail = |own: &Object| {
            own.class == RAIL
                && matches!(&own.kind, Kind::Joint(own) if own.ends.iter().any(|end| end == target))
        };
        let speed = self.bodies.velocity(body);
        let is_fast = speed.length() >= CART_SPEED && speed.dot(force) > 0.0;
        if is_fast && self.objects.values().any(is_rail) {
            return;
        }
        let (mut force, mut from) = (force, from);
        if has(8) {
            // It was put there with the thing.
            let change = object.place * object.start.inverse();
            force = change.transform_vector3(force);
            from = change.transform_point3(from);
        }
        if has(16) {
            force *= self.bodies.mass(body);
        }
        let middle = self.bodies.middle(body);
        let at = if has(4) && !has(32) { from } else { middle };
        self.bodies.wake(body);
        self.bodies.press(body, force, at);
        // Only the turn is left of it.
        if !has(2) {
            self.bodies.press(body, -force, middle);
        }
    }

    /// How hot it is around a place: 10 for each fire and each burning thing in reach.
    fn heat_at(&self, place: DVec3, radius: f64, player: &Player) -> f64 {
        let burns = |id: &&Id| {
            let around = self.box_around(**id, player);
            place.distance(place.clamp(around[0], around[1])) < radius
        };
        let things = self.burning.keys().filter(burns).count();
        HEAT * (things + self.fires_near(place, radius)) as f64
    }

    /// Lets the microphones hear what was loud in this step: each place, and which bits hear it.
    pub(crate) fn listen_at_traps(&mut self) {
        let loud = self.events.iter().filter_map(|(_, event)| match event {
            Event::Struck(strike) if strike.is_bullet => Some((HEARS_HITS, strike.place)),
            Event::Exploded { place, .. } => Some((HEARS_BLASTS | HEARS_FIGHTS, *place)),
            _ => None,
        });
        let own = self.noises[Noise::Shot as usize].filter(|(step, ..)| *step == self.now);
        let now = Some(crate::seconds(self.now));
        let people = self.people.iter().map(|id| &self.objects[id]);
        let shooters = people.filter(|object| object.told.shot == now);
        let shooters = shooters.map(|object| object.place.translation);
        let shots = own.map(|(_, place, _)| place).into_iter().chain(shooters);
        let loud: Vec<_> = loud
            .chain(shots.map(|place| (HEARS_FIGHTS, place)))
            .collect();
        if loud.is_empty() {
            return;
        }
        let is_heard = |own: &Id| {
            let object = &self.objects[own];
            let Kind::Trap(trap) = &object.kind else {
                return false;
            };
            let Trap::Microphone {
                reach,
                hears,
                is_on: true,
            } = **trap
            else {
                return false;
            };
            let near = |place: DVec3| place.distance(object.place.translation) < reach;
            loud.iter()
                .any(|(bits, place)| hears & bits != 0 && near(*place))
        };
        let hearing: Vec<_> = self.acting.iter().copied().filter(is_heard).collect();
        for id in hearing {
            self.fire(id, "OnHeardSound", "", PLAYER);
        }
    }

    /// Blades on motors cut whoever they are about to touch. They go on through everybody, also while they are
    /// slow: a zombie in the circle would keep them from ever getting fast.
    pub(crate) fn cut_with_blades(&mut self, player: &mut Player) {
        let is_blade = |id: &&Id| {
            let Some(object) = self
                .objects
                .get(id)
                .filter(|own| own.class == "prop_physics" || own.class == FAN)
            else {
                return false;
            };
            object.body.is_some_and(|body| self.bodies.is_tied(body))
                && self.entities[object.entity].whole("Damagetype") == CUTS
        };
        let blades: Vec<_> = self.awake.iter().filter(is_blade).copied().collect();
        for blade in blades {
            let object = &self.objects[&blade];
            let (Some(mover), Some(body)) = (object.mover, object.body) else {
                continue;
            };
            let middle = self.bodies.middle(body);
            let is_fast = self.bodies.spin(body).length() > BLADE_CUTS_FROM.to_radians();
            let [min, max] = self.world.bounds(mover);
            // Its axis, how far it reaches from there, and half of its thickness.
            let disc = (object.class == FAN && is_fast).then(|| {
                let axis = self.bodies.spin(body).normalize();
                let corners = self.world.shape(mover).0.iter().flatten();
                let place = self.world.place(mover);
                let corners = corners.map(|own| place.transform_point3(*own) - middle);
                corners.fold((axis, 0.0_f64, 0.0_f64), |(axis, wide, deep), own| {
                    let along = own.dot(axis);
                    let aside = (own - axis * along).length();
                    (axis, wide.max(aside), deep.max(along.abs()))
                })
            });
            for (who, feet, own) in self.everybody(player) {
                // Nobody else gets there in one step.
                let reach = DVec3::new(own.width, own.width, own.height) + NEAR;
                if feet.cmplt(min - reach).any() || feet.cmpgt(max + reach).any() {
                    continue;
                }
                if let Some(other) = self.objects.get(&who).and_then(|own| own.body) {
                    self.bodies.keep_apart([body, other]);
                }
                let height = middle.z.clamp(feet.z, feet.z + own.height);
                let at = feet.with_z(height);
                // Seen from the blade everybody else comes towards it.
                let way = self.bodies.velocity_at(body, at) * -TICK.as_secs_f64();
                let pair = [blade, who];
                let is_met = match disc {
                    Some(disc) => {
                        let side = meets_disc(middle, disc, own, feet);
                        if let Some(side) = side.filter(|_| who == PLAYER) {
                            let [back, up] = FAN_THROWS;
                            let away = disc.0 * side * back + DVec3::Z * up;
                            player.teleport(feet, away, &self.world);
                        }
                        side.is_some()
                    }
                    None => is_fast && self.world.meet(mover, own, feet, way).is_some(),
                };
                if !is_met || self.hits.contains_key(&pair) {
                    continue;
                }
                self.hits.insert(pair, self.now + steps(BLADE_CUTS_EVERY));
                let blow = Blow {
                    amount: BLADE_HARM,
                    kind: harm::CLAWS | harm::BLADE,
                    from: Some(middle),
                    at: Some(at),
                    by: blade,
                };
                self.hurt(who, blow);
            }
        }
    }
}

/// On which side of a disc somebody touches it, 1 or -1. `None`: not at all.
fn meets_disc(
    middle: DVec3,
    (axis, wide, deep): (DVec3, f64, f64),
    body: Body,
    feet: DVec3,
) -> Option<f64> {
    let half = DVec3::new(body.width, body.width, body.height) / 2.0;
    let way = feet + DVec3::Z * half.z - middle;
    let along = way.dot(axis);
    // Of the box of the body.
    let reach = axis.abs().dot(half);
    let nearest = (-way).clamp(-half, half) + way;
    let aside = (nearest - axis * nearest.dot(axis)).length();
    (along.abs() < reach + deep + NEAR_DISC && aside < wide).then(|| 1.0_f64.copysign(along))
}
