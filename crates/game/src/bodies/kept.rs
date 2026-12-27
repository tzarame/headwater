//! What a save keeps of the simulation, and how it goes on from there
//! (`docs/behaviour/menu-saves.md`, 4.6).
//!
//! The library remembers forces between things that touch, and gives them to nobody. Therefore everything
//! takes some steps on the spot after loading: each time all of it is put back to where it was. Then a heap
//! holds itself up as before, and whoever has slept goes on sleeping.

use headwater_world::keep;

use super::*;

/// How often everything steps on the spot.
const ON_THE_SPOT: usize = 12;

/// Whose body or shape something is. The numbers of the library are others after loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner {
    /// A shape of the map, by its number: they are always made in the same order.
    Wall(u32),
    /// The world as one end of a joint.
    World,
    /// A thing, or the player.
    Thing(Id),
    /// A part of somebody who has fallen.
    Limb(Id, u32),
}
keep!(
    enum Owner {
        Wall(number),
        World,
        Thing(id),
        Limb(id, number),
    }
);

/// A place exactly as the library has it: where and how it is turned.
type Place = ([f64; 3], [f64; 4]);

fn place_of(pose: &Pose) -> Place {
    // The library does not tell 0 from -0 and keeps what it has. A sum with 0 is never -0.
    let origin = pose.translation.to_array().map(|own| own + 0.0);
    (origin, pose.rotation.to_array().map(|own| own + 0.0))
}

fn pose_of((origin, turn): Place) -> Pose {
    Pose {
        rotation: Rotation::from_array(turn),
        translation: origin.into(),
    }
}

/// A body that the simulation moves, or that the logic has moved in the last step.
struct State {
    owner: Owner,
    place: Place,
    /// Where the logic wants it in the next step.
    next: Option<Place>,
    /// Whether the logic has moved it in the last step.
    was_moved: bool,
    is_loose: bool,
    is_solid: bool,
    is_asleep: bool,
    /// For how long it has been still, in seconds.
    still: f64,
    along: DVec3,
    around: DVec3,
    /// Of both speeds. Joints raise it for good.
    damping: [f64; 2],
    weight: f64,
    mass: f64,
    held: u8,
    /// Bits of whom it meets.
    groups: [u32; 2],
}
keep!(struct State {
    owner, place, next, was_moved, is_loose, is_solid, is_asleep, still, along, around, damping, weight,
    mass, held, groups,
});

impl State {
    fn is_moved(&self) -> bool {
        self.was_moved || self.next.is_some()
    }

    /// Whether it moves farther in a step than something that comes to rest.
    fn is_fast(&self) -> bool {
        self.along.length() + self.around.length() * 0.2 * METRE > 0.05 * METRE
    }
}

/// A joint as the library has it.
pub struct Tie {
    ends: [Owner; 2],
    frames: [Place; 2],
    /// Which axes are locked, limited, driven and counted together.
    axes: [u8; 4],
    limits: [[f64; 3]; 6],
    motors: [([f64; 6], bool); 6],
    softness: [f64; 2],
    do_touch: bool,
    is_on: bool,
    forces: [f64; 6],
}
keep!(struct Tie { ends, frames, axes, limits, motors, softness, do_touch, is_on, forces });

/// Whoever touches already, and whether one of them pushes the other.
pub type Met = Vec<([Owner; 2], bool)>;

/// All that belongs to no thing alone.
pub struct Kept {
    states: Vec<State>,
    apart: Vec<[Owner; 2]>,
    met: Met,
    fresh: Vec<Owner>,
    /// The player's weight and the like, as in the last step.
    loads: Vec<(Owner, [[f64; 3]; 2])>,
    player_place: Option<(Body, DVec3)>,
    below_player: Option<Id>,
    driven: BTreeSet<Id>,
    has_changed: bool,
}
keep!(struct Kept {
    states, apart, met, fresh, loads, player_place, below_player, driven,
    has_changed,
});

impl Bodies {
    pub fn kept(&self) -> Kept {
        // What a step leaves behind of these is nothing, and `held` is found anew in each.
        debug_assert!(self.pressed.is_empty() && self.pulled.is_empty());
        let Self {
            world,
            anchor: _,
            player: _,
            player_place,
            apart,
            below_player,
            driven,
            pulled: _,
            held: _,
            faces: _,
            thickness: _,
            fresh,
            before: _,
            pressed: _,
            loads,
            moving,
            moved,
            has_changed,
            known_met,
        } = self;
        let is_kept = |(_, body): &(Handle, &RigidBody)| {
            let shape = body
                .colliders()
                .first()
                .and_then(|own| world.colliders.get(*own));
            let groups = shape.map_or(Group::NONE, |own| own.collision_groups().memberships);
            groups.intersects(THING | DEBRIS | LIMB | PLAYER) || body.is_kinematic()
        };
        let states = world.bodies.iter().filter(is_kept).map(|(handle, body)| {
            let shape = body
                .colliders()
                .first()
                .and_then(|own| world.colliders.get(*own));
            let groups = shape.map(|own| own.collision_groups()).unwrap_or_default();
            let is_loose = body.is_dynamic();
            // Of all others these mean nothing. For the sum see `place_of`.
            let speed = |speed| match is_loose || body.is_kinematic() {
                true => from_library(speed) + DVec3::ZERO,
                false => DVec3::ZERO,
            };
            let mut state = State {
                owner: self.owner_of(handle),
                place: place_of(body.position()),
                next: (moving.contains(&handle.into_raw_parts()))
                    .then(|| place_of(body.next_position())),
                was_moved: moved.contains(&handle.into_raw_parts()),
                is_loose,
                is_solid: body.is_enabled(),
                is_asleep: is_loose && body.is_sleeping(),
                still: 0.0,
                along: speed(body.linvel()),
                around: speed(body.angvel()),
                damping: [body.linear_damping(), body.angular_damping()],
                weight: body.gravity_scale(),
                // All others weigh nothing for the simulation.
                mass: if groups.memberships.intersects(THING | DEBRIS | LIMB) {
                    body.mass()
                } else {
                    0.0
                },
                held: body.locked_axes().bits(),
                groups: [groups.memberships, groups.filter].map(|own| own.bits()),
            };
            if is_loose && !body.is_sleeping() && !state.is_fast() {
                state.still = body.activation().time_since_can_sleep;
            }
            state
        });
        let owner = |(a, b): Number| {
            let shape = ColliderHandle::from_raw_parts(a, b);
            let shape_of = world.colliders.get(shape)?;
            Some(match shape_of.parent() {
                Some(body) => self.owner_of(body),
                None => Owner::Wall(a),
            })
        };
        // The numbers of the library are others after loading, and with them the order.
        let sorted = |mut own: [Owner; 2]| {
            own.sort();
            own
        };
        let apart = apart
            .iter()
            .filter_map(|[a, b]| Some(sorted([owner(*a)?, owner(*b)?])));
        let apart: BTreeSet<_> = apart.collect();
        // Their places in the library are others after loading.
        let mut states: Vec<_> = states.collect();
        states.sort_by_key(|state| state.owner);
        let met = world.narrow_phase.contact_pairs();
        let met = met.filter(|pair| pair.has_any_active_contact());
        let met = met.filter_map(|pair| {
            let [a, b] = pair_of(pair.collider1, pair.collider2);
            let mut points = pair.manifolds().iter().flat_map(|own| &own.points);
            let is_pushed = points.any(|point| point.data.impulse != 0.0);
            Some((sorted([owner(a)?, owner(b)?]), is_pushed))
        });
        // The library changes their order.
        let met: BTreeMap<_, _> = met.collect();
        let fresh = fresh.iter().filter(|body| world.bodies.contains(**body));
        let loads = loads
            .iter()
            .filter(|(body, _)| world.bodies.contains(*body));
        Kept {
            states,
            apart: apart.into_iter().collect(),
            met: match known_met {
                Some(met) => met.clone(),
                None => met.into_iter().collect(),
            },
            fresh: fresh.map(|body| self.owner_of(*body)).collect(),
            loads: loads
                .map(|(body, load)| (self.owner_of(*body), *load))
                .collect(),
            player_place: *player_place,
            below_player: *below_player,
            driven: driven.clone(),
            has_changed: *has_changed,
        }
    }

    pub(super) fn owner_of(&self, body: Handle) -> Owner {
        let own = &self.world.bodies[body];
        let id = own.user_data as Id;
        if body == self.anchor {
            return Owner::World;
        }
        let shape = own
            .colliders()
            .first()
            .and_then(|own| self.world.colliders.get(*own));
        match shape.and_then(limb_of) {
            Some(limb) => Owner::Limb(id, limb.number),
            None => Owner::Thing(id),
        }
    }

    fn owners(&self) -> BTreeMap<Owner, Handle> {
        let all = self.world.bodies.iter().map(|(body, _)| body);
        all.map(|body| (self.owner_of(body), body)).collect()
    }

    /// `None` if it is gone together with one of its ends.
    pub fn tie(&self, joint: JointHandle) -> Option<Tie> {
        let joint = self.world.impulse_joints.get(joint)?;
        let GenericJoint {
            local_frame1,
            local_frame2,
            locked_axes,
            limit_axes,
            motor_axes,
            coupled_axes,
            limits,
            motors,
            softness,
            contacts_enabled,
            enabled,
            user_data: _,
        } = joint.data;
        let motor = |own: JointMotor| {
            let JointMotor {
                target_vel,
                target_pos,
                stiffness,
                damping,
                max_force,
                impulse,
                model,
            } = own;
            let numbers = [
                target_vel, target_pos, stiffness, damping, max_force, impulse,
            ];
            (numbers, model == MotorModel::ForceBased)
        };
        Some(Tie {
            ends: [joint.body1(), joint.body2()].map(|end| self.owner_of(end)),
            frames: [place_of(&local_frame1), place_of(&local_frame2)],
            axes: [locked_axes, limit_axes, motor_axes, coupled_axes].map(|own| own.bits()),
            limits: limits.map(|own| [own.min, own.max, own.impulse]),
            motors: motors.map(motor),
            softness: [softness.natural_frequency, softness.damping_ratio],
            do_touch: contacts_enabled,
            // With an end that is switched off it does nothing, and the library finds that out itself.
            is_on: enabled != JointEnabled::Disabled,
            forces: joint.impulses,
        })
    }

    /// All bodies are there already. Returns the joints in their order.
    pub fn revive(&mut self, kept: Kept, ties: &[Tie]) -> Result<Vec<JointHandle>, String> {
        let Kept {
            states,
            apart,
            met,
            fresh,
            loads,
            player_place,
            below_player,
            driven,
            has_changed,
        } = kept;
        self.known_met = Some(met.clone());
        let known = self.owners();
        let find = |owner: &Owner| known.get(owner).copied().ok_or("a body is missing");

        // It gets its shape here.
        self.place_player(player_place, DVec3::ZERO);
        let mut joints = Vec::new();
        for tie in ties {
            let ends = [find(&tie.ends[0])?, find(&tie.ends[1])?];
            joints.push((self.world).insert_impulse_joint(ends[0], ends[1], tie.data()));
        }
        // One of both can be gone.
        let shapes = |pair: [Owner; 2]| -> Option<[ColliderHandle; 2]> {
            let mut shapes = [None; 2];
            for (shape, owner) in shapes.iter_mut().zip(pair) {
                *shape = match owner {
                    Owner::Wall(number) => {
                        let own = ColliderHandle::from_raw_parts(number, 0);
                        self.world.colliders.get(own).map(|_| own)
                    }
                    _ => self.shape_of(*known.get(&owner)?),
                };
            }
            Some([shapes[0]?, shapes[1]?])
        };
        let apart: Vec<_> = apart.into_iter().filter_map(shapes).collect();
        let met = met.into_iter().filter_map(|(pair, is_pushed)| {
            let [one, other] = shapes(pair)?;
            Some((pair_of(one, other), is_pushed))
        });
        let met: BTreeMap<_, _> = met.collect();
        for [one, other] in apart {
            self.part(one, other);
            self.part(other, one);
        }
        let states: Vec<_> = states
            .into_iter()
            .map(|state| Ok((find(&state.owner)?, state)))
            .collect::<Result<_, &str>>()?;
        for (body, state) in &states {
            self.weigh(*body, state.mass);
            if let Some(own) = self.shape_of(*body) {
                let [memberships, filter] = state.groups.map(Group::from_bits_truncate);
                let groups = InteractionGroups::new(memberships, filter, InteractionTestMode::And);
                self.world.colliders[own].set_collision_groups(groups);
            }
            let own = &mut self.world.bodies[*body];
            let kind = if state.is_loose {
                RigidBodyType::Dynamic
            } else if state.is_moved() {
                // Only so it has a speed on the spot.
                RigidBodyType::KinematicVelocityBased
            } else {
                RigidBodyType::Fixed
            };
            own.set_body_type(kind, true);
            own.set_enabled(state.is_solid);
            own.set_linear_damping(state.damping[0]);
            own.set_angular_damping(state.damping[1]);
            own.set_gravity_scale(state.weight, true);
            own.set_locked_axes(LockedAxes::from_bits_truncate(state.held), true);
        }

        let loads = loads.iter().map(|(owner, load)| Ok((find(owner)?, *load)));
        self.loads = loads.collect::<Result<_, &str>>()?;
        for (body, [force, torque]) in &self.loads {
            let own = &mut self.world.bodies[*body];
            own.add_force((*force).into(), false);
            own.add_torque((*torque).into(), false);
        }
        self.below_player = below_player;
        self.driven = driven;
        // `Rules` say then who is solved.
        let shapes = states.iter().filter_map(|(body, _)| self.shape_of(*body));
        let shapes: Vec<_> = shapes.collect();
        let hooks = shapes
            .iter()
            .map(|own| self.world.colliders[*own].active_hooks());
        let hooks: Vec<_> = hooks.collect();
        for own in &shapes {
            let own = &mut self.world.colliders[*own];
            own.set_active_hooks(own.active_hooks() | ActiveHooks::FILTER_CONTACT_PAIRS);
        }
        for _ in 1..ON_THE_SPOT {
            self.put_back(&states, false);
            self.on_the_spot(&met, true);
        }
        // Whoever is put somewhere or meets somebody is woken by the library in its next step. So it has
        // to look at everything once before that. Then all that touch each other fall asleep together at
        // the end of the step, and a touch wakes all of them too.
        self.put_back(&states, false);
        self.on_the_spot(&met, false);
        self.put_back(&states, true);
        self.on_the_spot(&met, true);
        self.put_back(&states, true);
        for (body, _) in states.iter().filter(|(_, state)| state.is_moved()) {
            let kind = RigidBodyType::KinematicPositionBased;
            self.world.bodies[*body].set_body_type(kind, false);
        }
        self.on_the_spot(&met, false);
        // The library compares where things are at the beginning of two steps, and on the spot nothing
        // moves. So whatever is fast would seem to have been still for the time of the next step.
        let time = self.world.integration_parameters.dt;
        for (body, state) in &states {
            let own = &mut self.world.bodies[*body];
            if state.is_loose && !state.is_asleep {
                own.activation_mut().time_since_can_sleep = match state.is_fast() {
                    true => -time,
                    false => state.still,
                };
            }
        }
        for (own, hooks) in shapes.iter().zip(hooks) {
            self.world.colliders[*own].set_active_hooks(hooks);
        }
        for (body, _) in &self.loads {
            let own = &mut self.world.bodies[*body];
            own.reset_forces(false);
            own.reset_torques(false);
        }
        for (tie, joint) in ties.iter().zip(&joints) {
            if let Some(joint) = self.world.impulse_joints.get_mut(*joint, false) {
                joint.data = tie.data();
                joint.impulses = tie.forces;
            }
        }
        for (body, state) in &states {
            if state.was_moved {
                self.moved.insert(body.into_raw_parts());
            }
            if let Some(next) = state.next {
                self.world.bodies[*body].set_next_kinematic_position(pose_of(next));
                self.moving.insert(body.into_raw_parts());
            }
        }
        self.fresh = fresh.iter().map(find).collect::<Result<_, _>>()?;
        self.has_changed = has_changed;
        Ok(joints)
    }

    /// Everything is where it was, and as fast.
    fn put_back(&mut self, states: &[(Handle, State)], can_sleep: bool) {
        for (body, state) in states {
            let own = &mut self.world.bodies[*body];
            own.set_position(pose_of(state.place), false);
            if state.is_asleep && can_sleep {
                own.sleep();
            } else if state.is_loose {
                own.wake_up(true);
            }
            own.set_linvel(to_library(state.along), false);
            own.set_angvel(to_library(state.around), false);
        }
    }

    /// Finds forces, or only looks who touches whom.
    fn on_the_spot(&mut self, met: &BTreeMap<[Number; 2], bool>, does_step: bool) {
        let rules = Rules {
            apart: &self.apart,
            driven: [&self.driven, &self.pulled],
            held: &self.held,
            below_player: self.below_player,
            on_the_spot: Some(met),
            strikes: Mutex::default(),
        };
        if does_step {
            self.world.step_with_events(&rules, &rules);
        } else {
            self.world.detect_collisions(&rules, &rules);
        }
    }
}

impl Tie {
    fn data(&self) -> GenericJoint {
        let [one, other] = self.frames.map(pose_of);
        let axes = self.axes.map(JointAxesMask::from_bits_truncate);
        let motor = |(numbers, is_force): ([f64; 6], bool)| {
            let [
                target_vel,
                target_pos,
                stiffness,
                damping,
                max_force,
                impulse,
            ] = numbers;
            JointMotor {
                target_vel,
                target_pos,
                stiffness,
                damping,
                max_force,
                impulse,
                model: if is_force {
                    MotorModel::ForceBased
                } else {
                    MotorModel::AccelerationBased
                },
            }
        };
        GenericJoint {
            local_frame1: one,
            local_frame2: other,
            locked_axes: axes[0],
            limit_axes: axes[1],
            motor_axes: axes[2],
            coupled_axes: axes[3],
            limits: (self.limits).map(|[min, max, impulse]| JointLimits { min, max, impulse }),
            motors: self.motors.map(motor),
            softness: SpringCoefficients {
                natural_frequency: self.softness[0],
                damping_ratio: self.softness[1],
            },
            contacts_enabled: self.do_touch,
            enabled: if self.is_on {
                JointEnabled::Enabled
            } else {
                JointEnabled::Disabled
            },
            user_data: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(side: f64) -> Vec<Vec<DVec3>> {
        let corner = |n: usize| [0, 1, 2].map(|axis| if n >> axis & 1 == 1 { side } else { -side });
        vec![(0..8).map(|n| corner(n).into()).collect()]
    }

    /// A floor and some cubes above it.
    fn made(places: &[DVec3]) -> Bodies {
        let mut floor = cube(500.0);
        floor[0].iter_mut().for_each(|corner| corner.z -= 500.0);
        let mut bodies = Bodies::new(&floor);
        let matter = Matter {
            mass: 20.0,
            inertia: 1.0,
            damping: 0.0,
            spin_damping: 0.0,
            friction: 0.8,
            elasticity: 0.25,
            density: 2000.0,
        };
        let loose = Loose {
            is_debris: false,
            is_frozen: false,
            is_asleep: false,
            meets_world: true,
            is_vehicle: false,
        };
        for (id, place) in (1..).zip(places) {
            let place = DAffine3::from_translation(*place);
            let body = bodies.add_loose(id, &cube(8.0), place, &matter, &loose);
            bodies.report_strikes(body);
        }
        bodies
    }

    /// How far the things of both are from each other.
    fn farthest(one: &Bodies, other: &Bodies) -> f64 {
        let [one, other] = [one, other].map(|own| own.kept().states);
        let both = one.iter().zip(&other);
        let ways = both.map(|(a, b)| DVec3::from(a.place.0).distance(b.place.0.into()));
        ways.fold(0.0, f64::max)
    }

    fn loaded(places: &[DVec3], own: &Bodies) -> Bodies {
        let mut new = made(places);
        new.revive(own.kept(), &[]).unwrap();
        new
    }

    /// Small mistakes would add up here: the forces of impacts and of what lies still.
    #[test]
    fn a_thing_falls_and_bounces_the_same_with_a_save_at_every_step() {
        let places = [DVec3::new(0.0, 0.0, 30.0)];
        let [mut plain, mut other] = [made(&places), made(&places)];
        let mut heard = [0, 0];
        for step in 0..200 {
            other = loaded(&places, &other);
            heard[0] += plain.step().len();
            heard[1] += other.step().len();
            let far = farthest(&plain, &other);
            assert!(far < 0.1, "step {step}: {far}");
            // The first impact is not even a little different.
            assert!(step > 25 || far == 0.0, "step {step}: {far}");
        }
        assert!(plain.is_idle() && other.is_idle());
        assert_eq!(heard, [1, 1]);
    }

    /// Which way a thing tips over can change with the smallest difference, so it counts what the next
    /// step does, and for how long whatever lies there stays where it is.
    #[test]
    fn a_heap_goes_on_after_loading() {
        let places = [
            DVec3::new(0.0, 0.0, 12.0),
            DVec3::new(5.0, 0.0, 40.0),
            DVec3::new(0.0, 3.0, 70.0),
        ];
        let mut plain = made(&places);
        for step in 0..200 {
            let mut other = loaded(&places, &plain);
            plain.step();
            other.step();
            let far = farthest(&plain, &other);
            assert!(far < 0.3, "step {step}: {far}");
        }
        assert!(plain.is_idle());
        let mut other = loaded(&places, &plain);
        assert!(other.is_idle());
        // Nothing twitches when all of it wakes up.
        for body in 1..=3 {
            let body = other.owners()[&Owner::Thing(body)];
            other.wake(body);
        }
        (0..100).for_each(|_| drop(other.step()));
        assert!(farthest(&plain, &other) < 0.05 && other.is_idle());
    }
}
