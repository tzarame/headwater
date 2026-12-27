//! The simulation of loose things, and the only place that knows the physics library. It knows
//! nothing about signals, names and the text of the map. Units, kilograms and seconds.
//! Rules: `docs/behaviour/map-physics.md`, sections 2.7, 3.1, 4.3 and 6.

mod kept;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;

use glam::{DAffine3, DQuat, DVec3};
use headwater_movement::{Body, GAP, TICK};
use headwater_world::limp::Part;
use headwater_world::matter::Matter;
use rapier3d_f64::prelude::*;

use crate::decisions::{
    BEARING, FASTEST, FASTEST_LIMB, FLOATS, GRAVITY, HEAVY_HIT, HIGHEST_EDGE, LIMB_DAMPING,
    LOUDEST_HIT, MOTOR_GRIP, PART_SPEED, PINCH, SETTLE_PACE, SETTLE_STILLNESS, SLOW_IN_WATER,
    SLOWEST_SCRAPE, SOFTEST_HIT, STEEPEST_FLOOR, TOO_DEEP, WATER_DRAG,
};
use crate::object::{Id, PLAYER as PLAYER_ID};

pub use kept::{Kept, Tie};

pub type Handle = RigidBodyHandle;
pub type JointHandle = ImpulseJointHandle;

/// The library is made for metres and has to know how long one is.
const METRE: f64 = 39.370_078_74;

/// Things made of nothing but air would be thrown around by rounding errors. A side in units.
const THINNEST: f64 = 0.5;

/// As stiff as contacts with walls. The library makes joints much harder, and then what hangs on ropes
/// and carries others trembles forever.
const JOINT_SOFTNESS: SpringCoefficients<f64> = SpringCoefficients {
    natural_frequency: 60.0,
    damping_ratio: 5.0,
};

/// See [`parts`]. Of people and enemies there are only the bodies themselves: nothing lies on them for
/// long, and they get new ones whenever somebody appears or crouches.
const MOST_CORNERS: usize = 8;
pub const ALL_CORNERS: usize = usize::MAX;
pub const NO_CORNERS: usize = 0;

/// Nearer than this one body rubs on another.
const TOUCHES: f64 = 0.1;

/// Whoever has moved less than this has not moved.
pub const STILL: f64 = 1e-3;
/// Whoever is in this direction of a thing, or more upwards, stands on it.
pub const STANDS_ON: f64 = 0.7;

const FIXED: Group = Group::GROUP_1;
const THING: Group = Group::GROUP_2;
/// Small things that pass through the player and through each other.
const DEBRIS: Group = Group::GROUP_3;
const PLAYER: Group = Group::GROUP_4;
/// Parts of somebody who has fallen. They pass through all who live and through each other, but for
/// those of the same body that the file names.
const LIMB: Group = Group::GROUP_5;
const PERSON: Group = Group::GROUP_6;
/// What can be driven, and the walls that only stop that.
const VEHICLE: Group = Group::GROUP_7;
/// A bit above the number of its thing marks the body of a limb.
const IS_LIMB: u128 = 1 << 32;

const TURNS: [JointAxis; 3] = [JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ];

/// How a loose thing comes into the map.
pub struct Loose {
    pub is_debris: bool,
    pub is_frozen: bool,
    pub is_asleep: bool,
    /// Whether the map itself stops it.
    pub meets_world: bool,
    /// It slides over everything, and some walls stop it alone.
    pub is_vehicle: bool,
}

/// What a joint leaves free, in a space whose origin and x axis the joint names.
pub enum Link {
    Rigid,
    /// Turns around x. The torque of its friction.
    Hinge(f64),
    /// Holds nothing: there is only the motor of [`Bodies::turn`].
    Free,
    /// Turns around everything, within limits in radians, and friction for each axis.
    Ball {
        limits: Option<[[f64; 2]; 3]>,
        friction: [f64; 3],
    },
    /// Slides along x, between two places if it has limits. The force of its friction.
    Slide {
        limits: Option<[f64; 2]>,
        friction: f64,
    },
    /// No farther than this from the point on the second body.
    Rope {
        other: DVec3,
        length: f64,
    },
    /// Pulls back to this length.
    Spring {
        other: DVec3,
        length: f64,
        stiffness: f64,
        damping: f64,
    },
}

/// A loose thing has run into something.
pub struct Strike {
    /// `None` for the walls of the map.
    pub struck: Option<Id>,
    pub by: Id,
    /// How fast they came together.
    pub speed: f64,
    /// How the thing moved before, and in which direction the other one was.
    pub velocity: DVec3,
    pub towards: DVec3,
    /// On the surface of the other one.
    pub at: Option<DVec3>,
}

/// What is heard of a body that hits something or slides over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// Number of the entity on the other side, `None` for the walls of the map.
    pub other: Option<usize>,
    pub at: DVec3,
    /// From the body to the other side.
    pub towards: DVec3,
    /// How fast they come together there, or slide along each other.
    pub speed: f64,
    /// Of the lighter one.
    pub mass: f64,
}

impl Touch {
    /// How loud a hit is, as a share of the loudest one.
    pub fn loudness(&self) -> f64 {
        let speed = (self.speed - SOFTEST_HIT) / (LOUDEST_HIT - SOFTEST_HIT);
        speed.clamp(0.0, 1.0) * (self.mass / HEAVY_HIT).cbrt().min(1.0)
    }
}

/// The hardest hit and the fastest slide of all touches of a thing in the last step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clatter {
    pub id: Id,
    /// The number of its entity.
    pub entity: usize,
    /// It is somebody who has fallen.
    pub is_fallen: bool,
    pub hit: Option<Touch>,
    pub slide: Option<Touch>,
}

/// How a body moves: along, around, and where its middle is.
type Motion = [DVec3; 3];

fn speed_at([along, around, middle]: Motion, point: DVec3) -> DVec3 {
    along + around.cross(point - middle)
}

pub struct Bodies {
    world: PhysicsWorld,
    /// The world as one end of a joint.
    anchor: Handle,
    player: Handle,
    player_place: Option<(Body, DVec3)>,
    /// Shapes that pass through each other for good, the smaller number first.
    apart: BTreeSet<[Number; 2]>,
    /// Those that a motor turns now. The body of the player does not stop them: the logic does (3.7).
    pub driven: BTreeSet<Id>,
    /// The same for those that an engine pushes in this step, like a cart on its rail.
    pub pulled: BTreeSet<Id>,
    /// Those that the map holds fast for good. Nobody who lives moves them: both would push without end.
    pub held: BTreeSet<Id>,
    /// The faces of those that were in water, in their own space, and their volume.
    faces: HashMap<Handle, (Vec<[DVec3; 3]>, f64)>,
    /// The thinnest extent of each dynamic body's shape, cached for [`Self::needs_ccd`].
    thickness: HashMap<Handle, f64>,
    /// The thing on which the player stands: it carries a weight, and nothing holds it from above.
    pub below_player: Option<Id>,
    /// Those that came loose since the last step.
    fresh: Vec<Handle>,
    /// How everything moved before the last step, but for what stood still.
    before: HashMap<Handle, Motion>,
    /// Those with a force for one step.
    pressed: Vec<Handle>,
    /// The forces and torques of the last step, for [`Self::revive`].
    loads: Vec<(Handle, [[f64; 3]; 2])>,
    /// Bodies that the logic moves in this step, and in the one before.
    moving: BTreeSet<Number>,
    moved: BTreeSet<Number>,
    /// Something is different, so there has to be a step even if everything sleeps.
    has_changed: bool,
    /// Between loading and the next step: what touched each other.
    known_met: Option<kept::Met>,
}

type Number = (u32, u32);

fn pair_of(one: ColliderHandle, other: ColliderHandle) -> [Number; 2] {
    let (one, other) = (one.into_raw_parts(), other.into_raw_parts());
    [one.min(other), one.max(other)]
}

/// Which part of somebody a shape is, and a bit for each other part that it meets.
#[derive(Clone, Copy)]
struct Limb {
    number: u32,
    meets: u64,
}

/// What [`Bodies::add_limb`] has written there. All others have nothing.
fn limb_of(shape: &Collider) -> Option<Limb> {
    let data = shape.user_data;
    let number = (data as u32).checked_sub(1)?;
    Some(Limb {
        number,
        meets: (data >> 64) as u64,
    })
}

struct Rules<'a> {
    apart: &'a BTreeSet<[Number; 2]>,
    driven: [&'a BTreeSet<Id>; 2],
    held: &'a BTreeSet<Id>,
    below_player: Option<Id>,
    /// While everything steps on the spot, see [`Bodies::revive`]: pairs that touch already, and whether
    /// one of both pushes the other. All others meet only in the next real step.
    on_the_spot: Option<&'a BTreeMap<[Number; 2], bool>>,
    strikes: Mutex<Vec<Strike>>,
}

impl PhysicsHooks for Rules<'_> {
    fn filter_contact_pair(&self, pair: &PairFilterContext) -> Option<SolverFlags> {
        let id = |body: Option<Handle>| {
            let body = body.and_then(|body| pair.bodies.get(body));
            body.map_or(Id::MAX, |body| body.user_data as Id)
        };
        let (one, other) = (id(pair.rigid_body1), id(pair.rigid_body2));
        let shape = |shape| pair.colliders.get(shape).map(limb_of);
        if let (Some(Some(a)), Some(Some(b))) = (shape(pair.collider1), shape(pair.collider2)) {
            let do_meet = one == other && a.meets >> b.number & 1 == 1;
            return do_meet.then_some(SolverFlags::COMPUTE_RIGID_IMPULSES);
        }
        let (one, other) = (one.min(other), one.max(other));
        let is_driven = self.driven.iter().any(|own| own.contains(&other));
        let is_below = Some(other) == self.below_player || is_driven;
        let is_free = one == PLAYER_ID && is_below
            || self
                .apart
                .contains(&pair_of(pair.collider1, pair.collider2));
        let flags = match self.on_the_spot {
            None => SolverFlags::COMPUTE_RIGID_IMPULSES,
            Some(met) => match met.get(&pair_of(pair.collider1, pair.collider2))? {
                true => SolverFlags::COMPUTE_RIGID_IMPULSES,
                false => SolverFlags::empty(),
            },
        };
        (!is_free).then_some(flags)
    }

    /// What can be driven gets over low edges: they carry it, whichever way they are turned. Without that
    /// a gap between two plates stops a fast boat.
    fn modify_solver_contacts(&self, contacts: &mut ContactModificationContext) {
        let sides = [contacts.collider1, contacts.collider2];
        let is_person = |own: &ColliderHandle| {
            let own = contacts.colliders.get(*own);
            own.is_some_and(|own| own.collision_groups().memberships.contains(PERSON))
        };
        let bodies = [contacts.rigid_body1, contacts.rigid_body2];
        let is_held = |own: usize| {
            let other = bodies[1 - own].and_then(|body| contacts.bodies.get(body));
            other.is_some_and(|body| self.held.contains(&(body.user_data as Id)))
        };
        if let Some((own, is_held)) =
            (sides.iter().position(is_person)).map(|own| (own, is_held(own)))
            && let Some(contacts) = contacts.rigid_mut()
        {
            // Nothing moves those who live, but they do not hold down what they stand on: a headcrab on a
            // wreck pressed it to the floor with the weight of another one.
            let below = from_library(*contacts.normal) * if own == 0 { 1.0 } else { -1.0 };
            if below.z < -STANDS_ON || is_held {
                contacts.solver_contacts.clear();
            }
        }
        let is_vehicle = |own: &ColliderHandle| {
            let own = contacts.colliders.get(*own);
            // The walls for them alone are no things.
            own.is_some_and(|own| own.collision_groups().memberships.contains(VEHICLE | THING))
        };
        let Some(own) = sides.iter().position(is_vehicle) else {
            return;
        };
        let place = from_pose(contacts.colliders[sides[own]].position());
        let Some(contacts) = contacts.rigid_mut() else {
            return;
        };
        let away = if own == 0 { -1.0 } else { 1.0 };
        let up = place.transform_vector3(DVec3::Z);
        let slope = (from_library(*contacts.normal) * away).dot(up);
        let is_low = |contact: &SolverContact| {
            let point = [contact.anchor1, contact.anchor2][own];
            let point = place.inverse().transform_point3(from_library(point));
            point.z < HIGHEST_EDGE
        };
        if (0.0..STEEPEST_FLOOR.to_radians().cos()).contains(&slope)
            && contacts.solver_contacts.iter().all(is_low)
        {
            *contacts.normal = to_library(up * away);
        }
    }
}

impl EventHandler for Rules<'_> {
    fn handle_collision_event(
        &self,
        bodies: &RigidBodySet,
        colliders: &ColliderSet,
        event: CollisionEvent,
        pair: Option<&ContactPair>,
    ) {
        let (CollisionEvent::Started(..), Some(pair)) = (event, pair) else {
            return;
        };
        let touch = pair.manifolds().iter().find_map(|manifold| {
            let point = manifold.points.first()?;
            Some((from_library(manifold.data.normal), point))
        });
        let Some((towards, point)) = touch else {
            return;
        };
        let first = colliders.get(pair.collider1);
        let on_first = first.map(|own| from_library(own.position() * point.local_p1));
        // There can be a gap between them that this step closes.
        let on_second = on_first.map(|at| at + towards * point.dist);
        let body = |collider: ColliderHandle| bodies.get(colliders.get(collider)?.parent()?);
        let [one, other] = [pair.collider1, pair.collider2].map(body);
        let is_thing = |body: &&RigidBody| body.is_dynamic() && body.user_data & IS_LIMB == 0;
        let sides = [
            (one, other, towards, on_second),
            (other, one, -towards, on_first),
        ];
        for (thing, met, towards, at) in sides {
            let Some(thing) = thing.filter(is_thing) else {
                continue;
            };
            let speed = |body: &RigidBody| from_library(body.linvel());
            let velocity = speed(thing);
            let strike = Strike {
                struck: met.map(|met| met.user_data as Id),
                by: thing.user_data as Id,
                speed: (velocity - met.map(speed).unwrap_or_default()).dot(towards),
                velocity,
                towards,
                at,
            };
            let mut strikes = self.strikes.lock().expect("nobody panics with it");
            strikes.push(strike);
        }
    }

    fn handle_contact_force_event(
        &self,
        _: Real,
        _: &RigidBodySet,
        _: &ColliderSet,
        _: &ContactPair,
        _: Real,
    ) {
    }

    fn handle_soft_body_tear_event(&self, _: &SoftBodySet, _: &SoftBodyTearEvent) {}
}

fn to_library(vector: DVec3) -> Vector {
    vector.to_array().into()
}

fn from_library(vector: Vector) -> DVec3 {
    vector.to_array().into()
}

fn to_pose(place: DAffine3) -> Pose {
    let (_, turn, origin) = place.to_scale_rotation_translation();
    Pose {
        rotation: Rotation::from_array(turn.normalize().to_array()),
        translation: to_library(origin),
    }
}

fn from_pose(pose: &Pose) -> DAffine3 {
    let turn = DQuat::from_array(pose.rotation.to_array());
    DAffine3::from_rotation_translation(turn, from_library(pose.translation))
}

/// The convex body with these corners. A flat one gets some thickness.
fn hull(corners: &[DVec3]) -> SharedShape {
    let points: Vec<_> = corners.iter().copied().map(to_library).collect();
    if let Some(shape) = SharedShape::convex_hull(&points) {
        return shape;
    }
    let first = corners[0];
    let far = |from: &dyn Fn(&DVec3) -> f64| {
        let farthest = corners.iter().max_by(|a, b| from(a).total_cmp(&from(b)));
        *farthest.unwrap_or(&first)
    };
    let second = far(&|corner| corner.distance(first)) - first;
    let third = far(&|corner| (*corner - first).cross(second).length()) - first;
    let thickness = second.cross(third).normalize_or_zero() * THINNEST;
    let sides =
        [-thickness, thickness].map(|way| corners.iter().map(move |c| to_library(*c + way)));
    let points: Vec<_> = sides.into_iter().flatten().collect();
    SharedShape::convex_hull(&points).unwrap_or_else(|| {
        let min = corners.iter().copied().fold(first, DVec3::min);
        let max = corners.iter().copied().fold(first, DVec3::max);
        let half = ((max - min) / 2.0).max(DVec3::splat(THINNEST));
        let place = Pose::from_translation(to_library(min.midpoint(max)));
        SharedShape::compound(vec![(place, SharedShape::cuboid(half.x, half.y, half.z))])
    })
}

/// Convex parts that touch others like the body with these corners does.
///
/// Where two bodies touch, the library looks at no more than the first four corners of a face, so a
/// barrel would stand on a sliver of its bottom and tremble forever. Faces with more corners get parts
/// with four right below them, inside of the body. `most`: how many corners of a face count; those of
/// small things need not be covered to the last bit.
fn parts(corners: &[DVec3], most: usize) -> Vec<SharedShape> {
    let whole = hull(corners);
    let mut parts = Vec::new();
    if let Some(body) = whole.as_convex_polyhedron() {
        let points = body.points();
        let top = points.iter().fold(Vector::ZERO, |sum, p| sum + *p) / points.len() as f64;
        for face in body.faces() {
            let first = face.first_vertex_or_edge as usize;
            let count = face.num_vertices_or_edges as usize;
            if count <= 4 || most <= 4 {
                continue;
            }
            let around = &body.vertices_adj_to_face()[first..first + count];
            let count = count.min(most);
            let corner = |n: usize| points[around[n * around.len() / count] as usize];
            // Strips from one side to the other.
            for left in 0..(count - 1) / 2 {
                let right = count - 1 - left;
                let strip = [left, left + 1, right - 1, right].map(corner);
                let strip = [&strip[..], &[top]].concat();
                parts.extend(SharedShape::convex_hull(&strip));
            }
        }
    }
    parts.push(whole);
    parts
}

fn shape(pieces: &[Vec<DVec3>], most: usize) -> SharedShape {
    let mut parts: Vec<_> = pieces.iter().flat_map(|piece| parts(piece, most)).collect();
    if parts.len() == 1 {
        return parts.remove(0);
    }
    // A shape made of shapes cannot be a part of another one.
    let parts = parts.into_iter().flat_map(|part| match part.as_compound() {
        Some(compound) => compound.shapes().to_vec(),
        None => vec![(Pose::IDENTITY, part)],
    });
    SharedShape::compound(parts.collect())
}

/// Of even density over all pieces (2.4).
fn mass_of(pieces: &[Vec<DVec3>], matter: &Matter) -> MassProperties {
    let hulls = pieces.iter().map(|piece| hull(piece));
    let even: MassProperties = hulls.map(|hull| hull.mass_properties(1.0)).sum();
    let is_usable = |of: &MassProperties| {
        let inertia = from_library(of.principal_inertia());
        of.mass() > 0.0
            && of.mass().is_finite()
            && inertia.is_finite()
            && inertia.min_element() > 0.0
    };
    let even = Some(even).filter(is_usable).unwrap_or_else(|| {
        let corners = || pieces.iter().flatten().copied();
        let min = corners().reduce(DVec3::min).unwrap_or_default();
        let max = corners().reduce(DVec3::max).unwrap_or_default();
        let half = ((max - min) / 2.0).max(DVec3::splat(THINNEST));
        let mut even = MassProperties::from_cuboid(1.0, to_library(half));
        even.local_com = to_library(min.midpoint(max));
        even
    });
    let scale = matter.mass / even.mass();
    MassProperties::with_principal_inertia_frame(
        even.local_com,
        matter.mass,
        even.principal_inertia() * scale * matter.inertia,
        even.principal_inertia_local_frame,
    )
}

/// The faces of convex bodies with these corners, counter-clockwise from outside. What is flat has none.
fn faces(pieces: &[Vec<DVec3>]) -> Vec<[DVec3; 3]> {
    let hulls = pieces.iter().map(|piece| hull(piece));
    let faces = hulls.filter_map(|hull| {
        let (points, faces) = hull.as_convex_polyhedron()?.to_trimesh();
        let corner = move |n: u32| from_library(points[n as usize]);
        Some(faces.into_iter().map(move |face| face.map(&corner)))
    });
    faces.flatten().collect()
}

/// The volume of what is below a height, its middle, and how deep it reaches.
fn part_below(faces: &[[DVec3; 3]], place: DAffine3, height: f64) -> (f64, DVec3, f64) {
    let faces = faces
        .iter()
        .map(|face| face.map(|corner| place.transform_point3(corner)));
    let heights = faces.clone().flatten().map(|corner| corner.z);
    let height = height.min(heights.clone().fold(f64::MIN, f64::max));
    let depth = height - heights.fold(f64::MAX, f64::min);
    // Pyramids over all faces to a point in the surface: the cut has none.
    let top = place.translation.with_z(height);
    let (mut volume, mut middle) = (0.0, DVec3::ZERO);
    for face in faces {
        let mut below = Vec::with_capacity(4);
        for n in 0..3 {
            let (from, to) = (face[n], face[(n + 1) % 3]);
            if from.z <= height {
                below.push(from);
            }
            if (from.z <= height) != (to.z <= height) {
                below.push(from.lerp(to, (height - from.z) / (to.z - from.z)));
            }
        }
        for n in 2..below.len() {
            let [a, b, c] = [below[0], below[n - 1], below[n]];
            let part = (a - top).dot((b - top).cross(c - top)) / 6.0;
            volume += part;
            middle += (a + b + c + top) / 4.0 * part;
        }
    }
    (volume, middle / volume, depth)
}

/// Something that is not loose. Which surface it has is not looked at (2.3).
fn wall(shape: SharedShape) -> ColliderBuilder {
    ColliderBuilder::new(shape)
        .friction(0.8)
        .restitution(0.25)
        .collision_groups(InteractionGroups::new(
            FIXED,
            THING | DEBRIS | LIMB,
            InteractionTestMode::And,
        ))
}

/// Somebody who lives.
fn person(shape: SharedShape) -> ColliderBuilder {
    let groups = InteractionGroups::new(PERSON, THING | DEBRIS, InteractionTestMode::And);
    wall(shape)
        .collision_groups(groups)
        .active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS)
}

fn groups(loose: &Loose, meets_player: bool) -> InteractionGroups {
    let mut meets = THING | PERSON;
    let mut own = THING;
    if loose.is_vehicle {
        meets |= VEHICLE;
        own |= VEHICLE;
    }
    if loose.meets_world {
        meets |= FIXED;
    }
    if loose.is_debris {
        InteractionGroups::new(DEBRIS, meets, InteractionTestMode::And)
    } else {
        if meets_player {
            meets |= PLAYER;
        }
        InteractionGroups::new(own, meets | DEBRIS | LIMB, InteractionTestMode::And)
    }
}

impl Bodies {
    /// `pieces` never move. Those with three corners belong to the ground and are seen clockwise
    /// from above.
    pub fn new(pieces: &[Vec<DVec3>]) -> Self {
        let mut world = PhysicsWorld::new();
        world.gravity = Vector::new(0.0, 0.0, -GRAVITY);
        let numbers = &mut world.integration_parameters;
        numbers.dt = TICK.as_secs_f64();
        numbers.length_unit = METRE;
        numbers.normalized_max_corrective_velocity = PART_SPEED / METRE;
        numbers.normalized_max_linear_velocity = FASTEST / METRE;
        // With it a thing that wakes up falls two units through its floor before it is held.
        numbers.contact_recycling = false;
        // With it four contacts are chosen among all in one plane, also those that hang in the air,
        // and wide things on several surfaces rock forever.
        numbers.contact_clustering = false;

        let (ground, solid): (Vec<_>, Vec<_>) = pieces.iter().partition(|piece| piece.len() == 3);
        for part in solid
            .into_iter()
            .flat_map(|piece| parts(piece, ALL_CORNERS))
        {
            world.insert_collider(wall(part), None);
        }
        let corners = ground
            .iter()
            .flat_map(|piece| [piece[0], piece[2], piece[1]]);
        let corners = corners.map(to_library).collect();
        let triangles = (0..ground.len() as u32).map(|n| [3 * n, 3 * n + 1, 3 * n + 2]);
        let flags = TriMeshFlags::FIX_INTERNAL_EDGES;
        let ground = SharedShape::trimesh_with_flags(corners, triangles.collect(), flags);
        // The only possible error is that there is none.
        if let Ok(ground) = ground {
            world.insert_collider(wall(ground), None);
        }

        let anchor = world.insert_body(RigidBodyBuilder::fixed().user_data(Id::MAX.into()));
        // Nothing lifts it, and it does not hold on to anything.
        let player = RigidBodyBuilder::dynamic()
            .gravity_scale(0.0)
            .enabled(false)
            .additional_mass(crate::decisions::PLAYER_MASS);
        let touch = ColliderBuilder::cuboid(1.0, 1.0, 1.0)
            .density(0.0)
            .friction(0.0)
            .friction_combine_rule(CoefficientCombineRule::Min)
            .restitution(0.0)
            .restitution_combine_rule(CoefficientCombineRule::Min)
            .active_hooks(ActiveHooks::FILTER_CONTACT_PAIRS)
            .collision_groups(InteractionGroups::new(
                PLAYER,
                THING,
                InteractionTestMode::And,
            ));
        let (player, _) = world.insert(player, touch);
        Self {
            world,
            anchor,
            player,
            player_place: None,
            apart: BTreeSet::new(),
            driven: BTreeSet::new(),
            pulled: BTreeSet::new(),
            held: BTreeSet::new(),
            faces: HashMap::new(),
            thickness: HashMap::new(),
            below_player: None,
            fresh: Vec::new(),
            before: HashMap::new(),
            pressed: Vec::new(),
            loads: Vec::new(),
            moving: BTreeSet::new(),
            moved: BTreeSet::new(),
            has_changed: false,
            known_met: None,
        }
    }

    /// Something that only the logic of the map moves. Without pieces it is only an end for joints.
    pub fn add_fixed(
        &mut self,
        id: Id,
        pieces: &[Vec<DVec3>],
        most_corners: usize,
        place: DAffine3,
    ) -> Handle {
        self.has_changed = true;
        let body = RigidBodyBuilder::fixed()
            .pose(to_pose(place))
            .user_data(id.into());
        if pieces.is_empty() {
            return self.world.insert_body(body);
        }
        let shape = shape(pieces, most_corners);
        let around = if most_corners == NO_CORNERS {
            person(shape)
        } else {
            wall(shape)
        };
        self.world.insert(body, around).0
    }

    pub fn add_loose(
        &mut self,
        id: Id,
        pieces: &[Vec<DVec3>],
        place: DAffine3,
        matter: &Matter,
        loose: &Loose,
    ) -> Handle {
        self.has_changed = true;
        let shape = shape(pieces, MOST_CORNERS);
        let body = if loose.is_frozen {
            RigidBodyBuilder::fixed()
        } else {
            RigidBodyBuilder::dynamic().sleeping(loose.is_asleep)
        };
        let body = body
            .pose(to_pose(place))
            .user_data(id.into())
            .linear_damping(matter.damping)
            .angular_damping(matter.spin_damping)
            .ccd_enabled(loose.is_vehicle)
            .additional_mass_properties(mass_of(pieces, matter));
        let mut around = ColliderBuilder::new(shape)
            .density(0.0)
            .friction(matter.friction)
            .restitution(matter.elasticity)
            .collision_groups(groups(loose, true));
        if loose.is_vehicle {
            let least = CoefficientCombineRule::Min;
            around = around.friction_combine_rule(least);
            around = around.restitution_combine_rule(least);
            around = around.active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS);
        }
        let (body, _) = self.world.insert(body, around);
        // Its mass can be asked for before the next step.
        self.world.bodies[body].recompute_mass_properties_from_colliders(&self.world.colliders);
        if !loose.is_frozen {
            self.fresh.push(body);
        }
        body
    }

    /// A part of somebody who falls.
    pub fn add_limb(&mut self, id: Id, number: usize, part: &Part, place: DAffine3) -> Handle {
        self.has_changed = true;
        let body = RigidBodyBuilder::dynamic()
            .pose(to_pose(place))
            .user_data(IS_LIMB | u128::from(id))
            .linear_damping(part.matter.damping)
            .angular_damping(part.matter.spin_damping)
            .additional_mass_properties(mass_of(&part.pieces, &part.matter));
        // Nothing stands on them for long.
        let around = ColliderBuilder::new(shape(&part.pieces, NO_CORNERS))
            .density(0.0)
            .friction(part.matter.friction)
            .restitution(part.matter.elasticity)
            .user_data(u128::from(part.meets) << 64 | (number as u128 + 1))
            .active_hooks(ActiveHooks::FILTER_CONTACT_PAIRS)
            .collision_groups(InteractionGroups::new(
                LIMB,
                FIXED | THING | LIMB,
                InteractionTestMode::And,
            ));
        let (body, _) = self.world.insert(body, around);
        // Its mass is asked for before the next step.
        self.world.bodies[body].recompute_mass_properties_from_colliders(&self.world.colliders);
        body
    }

    /// Joins two limbs where the second one begins. It turns around its own axes, within limits in
    /// radians that count from the turn `rest` in the space of the first one.
    pub fn join_limbs(
        &mut self,
        ends: [Handle; 2],
        rest: DQuat,
        limits: [[f64; 2]; 3],
    ) -> JointHandle {
        let mut joint = GenericJoint::new(JointAxesMask::LOCKED_SPHERICAL_AXES);
        joint.set_contacts_enabled(false);
        joint.softness = JOINT_SOFTNESS;
        let [parent, child] = ends.map(|end| self.place(end));
        let at = (parent.inverse() * child).translation;
        joint.set_local_frame1(to_pose(DAffine3::from_rotation_translation(rest, at)));
        joint.set_local_frame2(Pose::IDENTITY);
        for (axis, limits) in TURNS.iter().zip(limits) {
            joint.set_limits(*axis, limits);
        }
        self.world.insert_impulse_joint(ends[0], ends[1], joint)
    }

    /// Holds a point of a body where it is now. It can turn around that.
    pub fn pin(&mut self, body: Handle, at: DVec3) -> JointHandle {
        let mut joint = GenericJoint::new(JointAxesMask::LOCKED_SPHERICAL_AXES);
        joint.softness = JOINT_SOFTNESS;
        let at = DAffine3::from_translation(at);
        joint.set_local_frame1(to_pose(at));
        joint.set_local_frame2(to_pose(self.place(body).inverse() * at));
        (self.world).insert_impulse_joint(self.anchor, body, joint)
    }

    /// After each step of a limb that moves: it never gets too fast, water carries it, and what the logic
    /// moves goes through it when it is stuck.
    pub fn follow_limb(&mut self, limb: Handle, is_wet: bool) {
        let body = &mut self.world.bodies[limb];
        let speed = from_library(body.linvel());
        if speed.length() > FASTEST_LIMB {
            body.set_linvel(to_library(speed.clamp_length_max(FASTEST_LIMB)), false);
        }
        let weight = if is_wet { -FLOATS } else { 1.0 };
        if body.gravity_scale() != weight {
            body.set_gravity_scale(weight, false);
            let damping = if is_wet { SLOW_IN_WATER } else { LIMB_DAMPING };
            body.set_linear_damping(damping);
        }
        let Some(own) = self.shape_of(limb) else {
            return;
        };
        for (other, depth) in self.walls_around(own) {
            let parent = self.world.colliders.get(other).and_then(Collider::parent);
            let is_moved = parent.is_some_and(|parent| self.world.bodies[parent].is_kinematic());
            if is_moved && depth > PINCH {
                self.part(own, other);
            }
        }
    }

    /// Changes the limits of such a joint, and how fast it loses its speed: the share in a second.
    pub fn bend(&mut self, joint: JointHandle, limits: [[f64; 2]; 3], calms: f64) {
        let Some(joint) = self.world.impulse_joints.get_mut(joint, false) else {
            return;
        };
        for (axis, limits) in TURNS.iter().zip(limits) {
            joint.data.set_limits(*axis, limits);
            joint.data.set_motor_velocity(*axis, 0.0, calms);
        }
    }

    /// Gives something that is not loose other pieces, if it has any.
    pub fn reshape(&mut self, body: Handle, pieces: &[Vec<DVec3>], most_corners: usize) {
        self.wake_neighbours(body);
        if let Some(own) = self.shape_of(body) {
            let own = &mut self.world.colliders[own];
            own.set_enabled(!pieces.is_empty());
            if !pieces.is_empty() {
                own.set_shape(shape(pieces, most_corners));
            }
        }
        self.thickness.remove(&body);
        self.has_changed = true;
    }

    pub fn remove(&mut self, body: Handle) {
        self.wake_neighbours(body);
        let tied = self.world.impulse_joints.attached_joints(body);
        let tied: Vec<_> = tied.flat_map(|(one, other, ..)| [one, other]).collect();
        tied.into_iter().for_each(|end| self.wake(end));
        if let Some(own) = self.shape_of(body) {
            self.apart
                .retain(|pair| !pair.contains(&own.into_raw_parts()));
        }
        self.world.remove_body(body);
        self.faces.remove(&body);
        self.thickness.remove(&body);
        self.has_changed = true;
    }

    /// Loose things near a body notice that it changes, but the dead do not notice each other.
    fn wake_neighbours(&mut self, body: Handle) {
        let is_limb = |body: Handle| self.world.bodies[body].user_data & IS_LIMB != 0;
        let own = is_limb(body);
        let near = self.near(body).into_iter().map(|(other, ..)| other);
        let near: Vec<_> = near.filter(|other| !(own && is_limb(*other))).collect();
        for other in near {
            self.world.wake_up(other, true);
        }
    }

    /// The library would do this in the next step, and a save between the two could not know of it.
    fn wake_all(&mut self, body: Handle) {
        self.wake_neighbours(body);
        self.wake(body);
    }

    /// Loose things that a body touches or is about to touch, with their contacts and whether these
    /// are told as seen by the body, and not by the thing.
    fn near(&self, body: Handle) -> Vec<(Handle, &ContactPair, bool)> {
        let own = self.shape_of(body);
        let reach = self.world.integration_parameters.prediction_distance();
        let bounds = own.map(|own| self.world.colliders[own].compute_aabb().loosened(reach));
        let near = self.pairs(own).filter_map(move |(other, pair, is_own)| {
            let other = self.world.colliders.get(other)?;
            // The library knows of more pairs, from where they have been before.
            let is_near = bounds.is_some_and(|own| own.intersects(&other.compute_aabb()));
            is_near.then_some((other.parent()?, pair, is_own))
        });
        let near = near.filter(|(other, ..)| self.is_loose(*other) && *other != self.player);
        let mut near: Vec<_> = near.collect();
        near.sort_by_key(|(other, ..)| self.owner_of(*other));
        near
    }

    /// The same for all shapes around one.
    fn pairs(
        &self,
        own: Option<ColliderHandle>,
    ) -> impl Iterator<Item = (ColliderHandle, &ContactPair, bool)> {
        own.into_iter().flat_map(|own| {
            let pairs = self.world.narrow_phase.contact_pairs_with(own);
            pairs.map(move |pair| match pair.collider1 == own {
                true => (pair.collider2, pair, true),
                false => (pair.collider1, pair, false),
            })
        })
    }

    /// The highest friction of all that a body touches, `None` if that is nothing.
    pub fn rubs(&self, body: Handle) -> Option<f64> {
        let touching = self.pairs(self.shape_of(body)).filter(|(_, pair, _)| {
            let manifolds = pair.manifolds().iter();
            let mut points = manifolds.flat_map(|manifold| &manifold.points);
            points.any(|point| point.dist < TOUCHES)
        });
        let others = touching.filter_map(|(other, ..)| self.world.colliders.get(other));
        others.map(Collider::friction).max_by(f64::total_cmp)
    }

    fn shape_of(&self, body: Handle) -> Option<ColliderHandle> {
        self.world.bodies.get(body)?.colliders().first().copied()
    }

    /// Whether the simulation moves it, and not the logic of the map.
    pub fn is_loose(&self, body: Handle) -> bool {
        let body = self.world.bodies.get(body);
        body.is_some_and(|body| body.is_dynamic())
    }

    pub fn is_solid(&self, body: Handle) -> bool {
        let body = self.world.bodies.get(body);
        body.is_some_and(|body| body.is_enabled())
    }

    /// Whether others meet it. A loose thing that is not there does not fall either.
    pub fn set_solid(&mut self, body: Handle, is_solid: bool) {
        if self.is_solid(body) != is_solid {
            self.world.bodies[body].set_enabled(is_solid);
            self.wake_all(body);
            self.has_changed = true;
        }
    }

    /// Whether a thing stops the player and the other way round. The hands carry it otherwise.
    pub fn set_groups(&mut self, body: Handle, loose: &Loose, meets_player: bool) {
        let groups = groups(loose, meets_player);
        if let Some(own) = self.shape_of(body)
            && self.world.colliders[own].collision_groups() != groups
        {
            self.world.colliders[own].set_collision_groups(groups);
            self.wake_all(body);
        }
    }

    /// Nothing but what can be driven meets this wall.
    pub fn stop_only_vehicles(&mut self, body: Handle) {
        if let Some(own) = self.shape_of(body) {
            let groups = InteractionGroups::new(VEHICLE, VEHICLE, InteractionTestMode::And);
            self.world.colliders[own].set_collision_groups(groups);
        }
    }

    /// Moves the centre of the mass of a loose thing to this point of its own space.
    pub fn set_middle(&mut self, body: Handle, middle: DVec3) {
        let body = &mut self.world.bodies[body];
        // It may be new, and then it has no mass before the next step.
        body.recompute_mass_properties_from_colliders(&self.world.colliders);
        let mut own = body.mass_properties().local_mprops;
        own.local_com = to_library(middle);
        body.set_additional_mass_properties(own, true);
        // Its shapes weigh nothing.
        body.recompute_mass_properties_from_colliders(&self.world.colliders);
    }

    /// Where a way first meets something that stops this body, and not the player or anybody else.
    pub fn first_on_way(&self, body: Handle, from: DVec3, way: DVec3) -> Option<DVec3> {
        let own = &self.world.colliders[self.shape_of(body)?];
        let filter = QueryFilter::default()
            .groups(own.collision_groups())
            .exclude_rigid_body(body);
        let ray = Ray::new(to_library(from), to_library(way));
        let (_, share) = self.world.cast_ray(&ray, 1.0, true, filter)?;
        Some(from + way * share)
    }

    /// Seconds that a step takes now, see [`Self::set_hurry`].
    pub fn pace(&self) -> f64 {
        self.world.integration_parameters.dt
    }

    /// These two pass through each other from now on.
    pub fn keep_apart(&mut self, bodies: [Handle; 2]) {
        if let [Some(one), Some(other)] = bodies.map(|body| self.shape_of(body)) {
            self.part(one, other);
        }
    }

    fn part(&mut self, one: ColliderHandle, other: ColliderHandle) {
        self.apart.insert(pair_of(one, other));
        let own = &mut self.world.colliders[one];
        own.set_active_hooks(own.active_hooks() | ActiveHooks::FILTER_CONTACT_PAIRS);
    }

    /// From now on [`Self::step`] tells what this body and others run into.
    pub fn report_strikes(&mut self, body: Handle) {
        if let Some(own) = self.shape_of(body) {
            let own = &mut self.world.colliders[own];
            own.set_active_events(ActiveEvents::COLLISION_EVENTS);
        }
    }

    /// Whom a body has pressed in the last step, and with what force. Whoever has fallen does not count.
    pub fn presses(&self, body: Handle) -> BTreeMap<Id, DVec3> {
        let mut all = BTreeMap::new();
        for (shape, pair, is_first) in self.pairs(self.shape_of(body)) {
            let other = self.world.colliders.get(shape).and_then(Collider::parent);
            let Some(other) = other.filter(|other| !self.is_limb(*other)) else {
                continue;
            };
            for manifold in pair.manifolds() {
                let away = from_library(manifold.data.normal) * if is_first { 1.0 } else { -1.0 };
                let impulses = manifold.points.iter().map(|point| point.data.impulse);
                let force = impulses.sum::<f64>() / self.pace();
                *all.entry(self.id(other)).or_insert(DVec3::ZERO) += away * force;
            }
        }
        all
    }

    /// Whom and what a body touches, and in which direction they are.
    pub fn leans_on(&self, body: Handle) -> BTreeMap<Id, DVec3> {
        let mut all = BTreeMap::new();
        for (shape, pair, is_first) in self.pairs(self.shape_of(body)) {
            let other = self.world.colliders.get(shape).and_then(Collider::parent);
            let Some(other) = other.filter(|other| !self.is_limb(*other)) else {
                continue;
            };
            if pair.has_any_active_contact() {
                let normals = pair.manifolds().iter().map(|own| own.data.normal);
                let away = normals.map(from_library).sum::<DVec3>();
                let away = if is_first { away } else { -away };
                all.insert(self.id(other), away.normalize_or_zero());
            }
        }
        all
    }

    /// Whether a body touches anything at all.
    pub fn is_free(&self, body: Handle) -> bool {
        let mut all = self.pairs(self.shape_of(body));
        !all.any(|(_, pair, _)| pair.has_any_active_contact())
    }

    /// Loose things that touch a body.
    pub fn touching(&self, body: Handle) -> Vec<Id> {
        let near = self.near(body).into_iter();
        let touching = near.filter(|(_, pair, _)| pair.has_any_active_contact());
        let touching = touching.filter(|(other, ..)| !self.is_limb(*other));
        touching.map(|(other, ..)| self.id(other)).collect()
    }

    fn is_limb(&self, body: Handle) -> bool {
        self.world.bodies[body].user_data & IS_LIMB != 0
    }

    fn id(&self, body: Handle) -> Id {
        self.world.bodies[body].user_data as Id
    }

    /// Lets a thing go or holds it where it is.
    pub fn set_frozen(&mut self, body: Handle, is_frozen: bool) {
        if self.is_loose(body) != is_frozen {
            return;
        }
        self.has_changed = true;
        self.wake_neighbours(body);
        let kind = if is_frozen {
            RigidBodyType::Fixed
        } else {
            self.fresh.push(body);
            RigidBodyType::Dynamic
        };
        self.moving.remove(&body.into_raw_parts());
        self.moved.remove(&body.into_raw_parts());
        let body = &mut self.world.bodies[body];
        body.set_linvel(Vector::ZERO, false);
        body.set_angvel(Vector::ZERO, false);
        body.set_body_type(kind, true);
    }

    pub fn wake(&mut self, body: Handle) {
        self.world.wake_up(body, true);
    }

    /// Stops a loose thing, which sleeps from now on. If something is awake in its island, which is what the
    /// library puts to sleep as a whole, one of them would fall through the floor, so it sleeps when all do.
    pub fn sleep(&mut self, body: Handle) {
        if !self.is_loose(body) {
            return;
        }
        let island = |body| {
            let islands = &self.world.islands;
            islands.persistent_island_of(&self.world.bodies, body)
        };
        // The library knows no islands before the first step after loading.
        let is_mate = |other| island(other).is_some_and(|own| island(body) == Some(own));
        let near = self.near(body);
        let is_near = |other| near.iter().any(|(near, ..)| *near == other);
        let has_company = self.world.islands.active_bodies().any(|other| {
            other != body && !self.is_asleep(other) && (is_mate(other) || is_near(other))
        });
        let body = &mut self.world.bodies[body];
        body.set_linvel(Vector::ZERO, false);
        body.set_angvel(Vector::ZERO, false);
        if has_company {
            let activation = body.activation_mut();
            activation.time_since_can_sleep = activation.time_until_sleep;
        } else {
            body.sleep();
        }
        self.has_changed = true;
    }

    pub fn is_asleep(&self, body: Handle) -> bool {
        self.world.bodies.get(body).is_none_or(|b| b.is_sleeping())
    }

    pub fn place(&self, body: Handle) -> DAffine3 {
        from_pose(self.world.bodies[body].position())
    }

    /// Puts a body somewhere at once. A loose one is at rest there.
    pub fn put(&mut self, body: Handle, place: DAffine3) {
        self.wake_neighbours(body);
        let is_loose = self.is_loose(body);
        let body = &mut self.world.bodies[body];
        body.set_position(to_pose(place), is_loose);
        if is_loose {
            body.set_linvel(Vector::ZERO, true);
            body.set_angvel(Vector::ZERO, true);
        }
        self.has_changed = true;
    }

    /// Nothing moves a body any more, and it is in nobody's way.
    pub fn switch_off(&mut self, body: Handle) {
        self.sleep(body);
        self.world.bodies[body].set_enabled(false);
    }

    /// The logic moves a body to a place during the next step, and takes along what lies on it.
    pub fn move_to(&mut self, body: Handle, place: DAffine3) {
        if !self.is_solid(body) {
            // A step does not move what nobody meets.
            self.world.bodies[body].set_position(to_pose(place), false);
            return;
        }
        if self.world.bodies[body].is_fixed() {
            self.world.bodies[body].set_body_type(RigidBodyType::KinematicPositionBased, true);
            self.wake_neighbours(body);
        }
        let is_person = self.shape_of(body).is_some_and(|own| {
            let groups = self.world.colliders[own].collision_groups();
            groups.memberships.contains(PERSON)
        });
        if is_person {
            // They push things as fast as they walk. But they turn and climb within one step, and with a weight
            // without end that would ram whatever they stand on into the floor.
            let old = self.place(body).translation;
            let way = place.translation - old;
            let mut from = place;
            if way.z.abs() <= way.truncate().length() {
                from.translation = old.with_z(place.translation.z);
            }
            self.world.bodies[body].set_position(to_pose(from), true);
        }
        let mut next = to_pose(place);
        // The same turn can be written with either sign, and from 90 degrees on it comes with the other one. The
        // library would go all the way round between both within this step, and throw off whatever is there.
        if next
            .rotation
            .dot(self.world.bodies[body].position().rotation)
            < 0.0
        {
            next.rotation = -next.rotation;
        }
        self.world.bodies[body].set_next_kinematic_position(next);
        self.moving.insert(body.into_raw_parts());
    }

    /// Puts the body that stands for the player there, `None` if nothing is near that could notice.
    /// What it touches sleeps as long as the player does not move.
    pub fn place_player(&mut self, place: Option<(Body, DVec3)>, velocity: DVec3) {
        let is_same = match (place, self.player_place) {
            (Some((size, feet)), Some((old_size, old_feet))) => {
                size == old_size && feet.distance(old_feet) < STILL
            }
            (place, old) => place == old,
        };
        if is_same && velocity == DVec3::ZERO {
            return;
        }
        let own = self.shape_of(self.player).expect("the player has one");
        let old = std::mem::replace(&mut self.player_place, place);
        let body = &mut self.world.bodies[self.player];
        if body.is_enabled() != place.is_some() {
            body.set_enabled(place.is_some());
            self.has_changed = true;
        }
        let Some((size, feet)) = place else {
            return;
        };
        let half = DVec3::new(size.width, size.width, size.height) / 2.0;
        body.set_translation(to_library(feet + DVec3::Z * half.z), true);
        body.set_linvel(to_library(velocity), true);
        // Nothing moves a player who stands.
        let mut held = LockedAxes::ROTATION_LOCKED | LockedAxes::TRANSLATION_LOCKED_Z;
        if velocity == DVec3::ZERO {
            held |= LockedAxes::TRANSLATION_LOCKED;
        }
        if body.locked_axes() != held {
            body.set_locked_axes(held, true);
        }
        if old.is_none_or(|(old, _)| old != size) {
            // It keeps the distance that the player keeps from everything.
            let half = half + GAP;
            self.world.colliders[own].set_shape(SharedShape::cuboid(half.x, half.y, half.z));
        }
    }

    /// How fast the body that stands for the player goes on after what it met.
    pub fn player_velocity(&self) -> DVec3 {
        self.velocity(self.player)
    }

    pub fn mass(&self, body: Handle) -> f64 {
        self.world.bodies[body].mass()
    }

    pub fn velocity(&self, body: Handle) -> DVec3 {
        from_library(self.world.bodies[body].linvel())
    }

    /// From now on it is so heavy, in kilograms, and as hard to turn as belongs to that.
    pub fn weigh(&mut self, body: Handle, mass: f64) {
        let share = mass / self.mass(body);
        if share.is_finite() && share > 0.0 && share != 1.0 {
            let body = &mut self.world.bodies[body];
            let mut own = body.mass_properties().local_mprops;
            own.inv_mass /= share;
            own.inv_principal_inertia /= share;
            body.set_additional_mass_properties(own, true);
            // Its shapes weigh nothing.
            body.recompute_mass_properties_from_colliders(&self.world.colliders);
        }
    }

    /// How it turns, in radians a second.
    pub fn spin(&self, body: Handle) -> DVec3 {
        from_library(self.world.bodies[body].angvel())
    }

    /// Of the part of a body that is at this point now.
    pub fn velocity_at(&self, body: Handle, point: DVec3) -> DVec3 {
        let point = to_library(point);
        from_library(self.world.bodies[body].velocity_at_point(point))
    }

    pub fn middle(&self, body: Handle) -> DVec3 {
        from_library(self.world.bodies[body].center_of_mass())
    }

    /// Changes both speeds of a loose thing. The second is in radians per second.
    pub fn set_velocity(&mut self, body: Handle, along: DVec3, around: DVec3) {
        let body = &mut self.world.bodies[body];
        body.set_linvel(to_library(along), true);
        body.set_angvel(to_library(around), true);
        self.has_changed = true;
    }

    /// Something presses on a point of a body for the time of one step.
    pub fn press(&mut self, body: Handle, force: DVec3, point: DVec3) {
        let own = &mut self.world.bodies[body];
        own.add_force_at_point(to_library(force), to_library(point), false);
        self.pressed.push(body);
    }

    /// Water up to this height carries a body for the time of one step, and slows it down (2.9). `share`: its
    /// lift if the body is below the surface as a whole, in times its own weight. `pieces` is the shape of the
    /// body, always the same.
    pub fn float(&mut self, body: Handle, pieces: &[Vec<DVec3>], surface: f64, share: f64) {
        let (faces, whole) = self.faces.entry(body).or_insert_with(|| {
            let faces = faces(pieces);
            let (whole, ..) = part_below(&faces, DAffine3::IDENTITY, f64::MAX);
            (faces, whole)
        });
        let place = from_pose(self.world.bodies[body].position());
        let (volume, middle, depth) = part_below(faces, place, surface);
        if volume <= 0.0 {
            return;
        }
        let part = volume / *whole;
        let share = share * part;
        let time = self.world.integration_parameters.dt;
        let mass = self.mass(body);
        let speed = self.velocity_at(body, middle);
        // The water before it has to give way: that keeps light things from leaping out of it.
        let drag = WATER_DRAG * part + speed.length() / (2.0 * depth) * share;
        // The lift changes during the step too, and light things would jump without that.
        let change = GRAVITY * share / depth * time;
        let slows = |drag: f64| drag / (1.0 + drag * time);
        let slowed = DVec3::new(slows(drag), slows(drag), slows(drag + change));
        let force = DVec3::Z * GRAVITY * share - speed * slowed;
        self.press(body, force * mass, middle);
        let own = &mut self.world.bodies[body];
        own.set_angvel(own.angvel() * (1.0 - slows(drag + change) * time), false);
    }

    /// Changes the speed of a loose thing at once, as a blow at this point does. `push`: kilograms
    /// times units in a second.
    pub fn strike(&mut self, body: Handle, push: DVec3, point: DVec3) {
        self.wake(body);
        let own = &mut self.world.bodies[body];
        own.apply_impulse_at_point(to_library(push), to_library(point), true);
    }

    /// Whether nothing would happen in a step.
    pub fn is_idle(&self) -> bool {
        let is_calm = self.world.islands.num_active_bodies() == 0;
        is_calm && !self.has_changed && self.moving.is_empty() && self.moved.is_empty()
    }

    /// While nobody looks, a step takes the time of [`SETTLE_PACE`] ticks and things fall asleep sooner.
    pub fn set_hurry(&mut self, is_in_hurry: bool) {
        let (pace, stillness) = if is_in_hurry {
            (SETTLE_PACE, SETTLE_STILLNESS)
        } else {
            (1, RigidBodyActivation::default_time_until_sleep())
        };
        self.world.integration_parameters.dt = TICK.as_secs_f64() * pace as f64;
        for (_, body) in self.world.bodies.iter_mut() {
            body.activation_mut().time_until_sleep = stillness;
        }
    }

    /// Goes on for the time of one [`TICK`]. Returns who ran into those that want to know it.
    pub fn step(&mut self) -> Vec<Strike> {
        let needs_ccd = self.needs_ccd();
        self.has_changed = false;
        self.known_met = None;
        let awake = self.world.islands.active_bodies();
        self.before = awake.map(|body| (body, self.motion(body))).collect();
        // Who is not moved any more stands still and lets others sleep.
        let moving = std::mem::take(&mut self.moving);
        for parts in std::mem::replace(&mut self.moved, moving.clone()) {
            let body = Handle::from_raw_parts(parts.0, parts.1);
            if !moving.contains(&parts)
                && let Some(body) = self.world.bodies.get_mut(body)
            {
                body.set_body_type(RigidBodyType::Fixed, false);
            }
        }
        self.world.integration_parameters.max_ccd_substeps = usize::from(needs_ccd);
        let rules = Rules {
            apart: &self.apart,
            driven: [&self.driven, &self.pulled],
            held: &self.held,
            below_player: self.below_player,
            on_the_spot: None,
            strikes: Mutex::default(),
        };
        self.world.step_with_events(&rules, &rules);
        self.world.integration_parameters.max_ccd_substeps = 1;
        self.loads.clear();
        for handle in std::mem::take(&mut self.pressed) {
            if let Some(body) = self.world.bodies.get_mut(handle) {
                let load = [body.user_force(), body.user_torque()].map(|own| own.to_array());
                self.loads.push((handle, load));
                body.reset_forces(false);
                body.reset_torques(false);
            }
        }
        let mut strikes = rules.strikes.into_inner().expect("nobody panics with it");
        strikes.sort_by_key(|strike| (strike.by, strike.struck));
        self.hold_sunken();
        strikes
    }

    fn motion(&self, body: Handle) -> Motion {
        let body = &self.world.bodies[body];
        [body.linvel(), body.angvel(), body.center_of_mass()].map(from_library)
    }

    /// What is heard of the last step (`docs/behaviour/sound.md`, 6.6), in the order of the numbers. The
    /// parts of somebody who has fallen are one thing, and the player makes no sound. `entity_of` tells the
    /// entity of a thing.
    pub fn clatter(&self, entity_of: impl Fn(Id) -> Option<usize>) -> Vec<Clatter> {
        let mut all: BTreeMap<Id, Clatter> = BTreeMap::new();
        for body in self.world.islands.active_bodies() {
            if body == self.player || !self.is_loose(body) {
                continue;
            }
            let id = self.id(body);
            let Some(entity) = entity_of(id) else {
                continue;
            };
            for [hit, slide] in self.touches_of(body, &entity_of) {
                let none = Clatter {
                    id,
                    entity,
                    is_fallen: self.is_limb(body),
                    hit: None,
                    slide: None,
                };
                let own = all.entry(id).or_insert(none);
                for (most, touch, least) in [
                    (&mut own.hit, hit, SOFTEST_HIT),
                    (&mut own.slide, slide, SLOWEST_SCRAPE),
                ] {
                    let least = most.map_or(least, |most| most.speed);
                    if touch.speed > least {
                        *most = Some(touch);
                    }
                }
            }
        }
        all.into_values()
            .filter(|own| own.hit.is_some() || own.slide.is_some())
            .collect()
    }

    /// For each point where a body touches another one: how they have met there, and how they slide.
    fn touches_of(
        &self,
        body: Handle,
        entity_of: &impl Fn(Id) -> Option<usize>,
    ) -> impl Iterator<Item = [Touch; 2]> {
        let own = self.shape_of(body);
        let motions = [self.before.get(&body).copied(), Some(self.motion(body))];
        let time = self.pace();
        self.pairs(own).flat_map(move |(shape, pair, is_first)| {
            let collider = self.world.colliders.get(shape);
            let other = collider.and_then(|collider| collider.parent());
            let is_player = other == Some(self.player);
            let other_id = other.map(|other| self.id(other));
            let is_own = other_id == Some(self.id(body));
            let entity = other_id.and_then(entity_of);
            let mass = other.filter(|other| self.is_loose(*other));
            let mass = mass.map_or(f64::INFINITY, |other| self.mass(other));
            // What the logic moves has the speed of the way that it is on.
            let now = other.map(|other| self.motion(other));
            let known = other.and_then(|other| self.before.get(&other).copied());
            let known = known.or(now.filter(|_| other.is_some_and(|other| !self.is_loose(other))));
            let place = own.map(|own| from_pose(self.world.colliders[own].position()));
            let manifolds = pair
                .manifolds()
                .iter()
                .filter(move |_| !is_player && !is_own);
            manifolds.flat_map(move |manifold| {
                let normal = from_library(manifold.data.normal);
                let towards = if is_first { normal } else { -normal };
                manifold.points.iter().filter_map(move |point| {
                    let at = if is_first {
                        point.local_p1
                    } else {
                        point.local_p2
                    };
                    let at = place?.transform_point3(from_library(at));
                    let relative = |own: Option<Motion>, other: Option<Motion>| {
                        let [own, other] = [own, other]
                            .map(|motion| motion.map_or(DVec3::ZERO, |own| speed_at(own, at)));
                        own - other
                    };
                    let met = relative(motions[0], known).dot(towards);
                    let slides = relative(motions[1], now).reject_from_normalized(towards);
                    let touch = Touch {
                        other: entity,
                        at,
                        towards,
                        speed: 0.0,
                        mass: self.mass(body).min(mass),
                    };
                    // The step closes a gap that is smaller than their way.
                    let hit = if point.dist < met * time { met } else { 0.0 };
                    let slide = if point.dist < TOUCHES {
                        slides.length()
                    } else {
                        0.0
                    };
                    Some([hit, slide].map(|speed| Touch { speed, ..touch }))
                })
            })
        })
    }

    /// Whether any active dynamic body can move far enough in this step that continuous collision
    /// detection matters. Without this check, the library sweeps every thin shape turned slowly by a
    /// motor (such as the stirrer of `d1_canals_03`) against all surrounding world brushes on every step.
    /// What counts as fast follows the condition of the library itself, rapier3d (Apache-2.0).
    fn needs_ccd(&mut self) -> bool {
        // Newly added or changed bodies may not be in the active islands yet.
        if self.has_changed {
            return true;
        }
        let dt = self.world.integration_parameters.dt;
        let gravity = self.world.gravity;
        let world = &self.world;
        for handle in world.islands.active_bodies() {
            let body = &world.bodies[handle];
            if !body.is_dynamic() {
                continue;
            }
            let id = body.user_data as Id;
            if body.is_ccd_enabled() || body.user_data & IS_LIMB != 0 || !self.driven.contains(&id)
            {
                return true;
            }
            let Some(&own) = body.colliders().first() else {
                continue;
            };
            let collider = &world.colliders[own];
            // Without `ccd_enabled`, the library only sweeps against fixed geometry.
            if !collider.collision_groups().filter.contains(FIXED) {
                continue;
            }
            let thickness = *self
                .thickness
                .entry(handle)
                .or_insert_with(|| collider.shape().ccd_thickness());
            let mprops = body.mass_properties();
            let extent = mprops.max_extent();
            let force =
                body.user_force() + gravity * mprops.effective_mass() * body.gravity_scale();
            let next_lin = body.linvel() + (force * mprops.effective_inv_mass) * dt;
            let next_ang =
                body.angvel() + (mprops.effective_world_inv_inertia * body.user_torque()) * dt;
            let now = body.linvel().length() + body.angvel().length() * extent;
            let next = next_lin.length() + next_ang.length() * extent;
            // A body turned by a motor cannot tunnel through a surface unless it moves more than its own
            // thickness in one step.
            if now.max(next) * dt > thickness {
                return true;
            }
        }
        false
    }

    /// Things that come loose deep inside of something wait there for somebody to touch them (4.3).
    /// Those on joints pass through what they are in: an axle in its bearing cannot get out of it.
    fn hold_sunken(&mut self) {
        for body in std::mem::take(&mut self.fresh) {
            let Some(own) = self.shape_of(body).filter(|_| self.is_loose(body)) else {
                continue;
            };
            let walls = self.walls_around(own);
            if self.is_tied(body) {
                for (other, _) in walls.into_iter().filter(|(_, depth)| *depth > BEARING) {
                    self.part(own, other);
                }
            } else if walls.iter().any(|(_, depth)| *depth > TOO_DEEP) {
                self.sleep(body);
            }
        }
    }

    /// Shapes that are not loose and that a shape reaches into, with the depth.
    fn walls_around(&self, own: ColliderHandle) -> Vec<(ColliderHandle, f64)> {
        let walls = self.pairs(Some(own)).filter_map(|(other, pair, _)| {
            let parent = self.world.colliders.get(other)?.parent();
            let points = pair
                .manifolds()
                .iter()
                .flat_map(|manifold| &manifold.points);
            let depth = points.map(|point| -point.dist).fold(0.0, f64::max);
            let is_wall = !parent.is_some_and(|parent| self.is_loose(parent));
            is_wall.then_some((other, depth))
        });
        walls.collect()
    }

    /// Where the loose things are that moved in the last step, without limbs.
    pub fn awake(&self) -> Vec<(Id, Handle)> {
        let bodies = self.world.islands.active_bodies();
        let bodies = bodies.filter(|body| *body != self.player);
        let bodies = bodies.map(|handle| (handle, &self.world.bodies[handle]));
        let bodies = bodies
            .filter(|(_, body)| body.is_dynamic() && body.user_data & IS_LIMB == 0)
            .map(|(handle, body)| (body.user_data as Id, handle));
        // The order of the library is another one after loading a save.
        let mut bodies: Vec<_> = bodies.collect();
        bodies.sort_unstable_by_key(|(id, _)| *id);
        bodies
    }

    /// A loose thing that a body has pressed deeper than this into itself, if the body goes on
    /// towards it on the way to its next place.
    pub fn pinched(&self, body: Handle, next: DAffine3, limit: f64) -> Option<Id> {
        let change = next * self.place(body).inverse();
        // Nobody waits for the dead.
        let mut near = self
            .near(body)
            .into_iter()
            .filter(|(other, ..)| !self.is_limb(*other));
        near.find_map(|(other, pair, is_own)| {
            let middle = self.middle(other);
            let way = change.transform_point3(middle) - middle;
            let is_pressed = pair.manifolds().iter().any(|manifold| {
                let away = from_library(manifold.data.normal) * if is_own { 1.0 } else { -1.0 };
                manifold.points.iter().any(|point| point.dist < -limit) && way.dot(away) > 0.0
            });
            is_pressed.then(|| self.id(other))
        })
    }

    // Joints.

    /// Ties two bodies together as they are now. `None` stands for the world. `at` tells the space
    /// of the joint.
    pub fn join(
        &mut self,
        ends: [Option<Handle>; 2],
        at: DAffine3,
        link: &Link,
        do_touch: bool,
    ) -> JointHandle {
        let ends = ends.map(|end| end.unwrap_or(self.anchor));
        let axes = match link {
            Link::Rigid => JointAxesMask::LOCKED_FIXED_AXES,
            Link::Hinge(_) => JointAxesMask::LOCKED_REVOLUTE_AXES,
            Link::Ball { .. } => JointAxesMask::LOCKED_SPHERICAL_AXES,
            Link::Slide { .. } => JointAxesMask::LOCKED_PRISMATIC_AXES,
            Link::Free | Link::Rope { .. } | Link::Spring { .. } => JointAxesMask::empty(),
        };
        let mut joint = GenericJoint::new(axes);
        joint.set_contacts_enabled(do_touch);
        joint.softness = JOINT_SOFTNESS;
        let own = |end: Handle, place: DAffine3| to_pose(self.place(end).inverse() * place);
        joint.set_local_frame1(own(ends[0], at));
        joint.set_local_frame2(own(ends[1], at));
        // It holds until the force is larger, like friction does.
        let mut rub = |axis: JointAxis, force: f64| {
            if force > 0.0 {
                joint.set_motor_velocity(axis, 0.0, 1e12);
                joint.set_motor_model(axis, MotorModel::ForceBased);
                joint.set_motor_max_force(axis, force);
            }
        };
        match link {
            Link::Rigid | Link::Free => {}
            Link::Hinge(friction) => rub(JointAxis::AngX, *friction),
            Link::Ball { limits, friction } => {
                TURNS
                    .iter()
                    .zip(friction)
                    .for_each(|(axis, f)| rub(*axis, *f));
                for (axis, limits) in TURNS.iter().zip(limits.iter().flatten()) {
                    joint.set_limits(*axis, *limits);
                }
            }
            Link::Slide { limits, friction } => {
                rub(JointAxis::LinX, *friction);
                if let Some(limits) = limits {
                    joint.set_limits(JointAxis::LinX, *limits);
                }
            }
            Link::Rope { other, length } => {
                joint.coupled_axes = JointAxesMask::LIN_AXES;
                joint.set_local_frame2(own(ends[1], DAffine3::from_translation(*other)));
                joint.set_limits(JointAxis::LinX, [0.0, *length]);
            }
            Link::Spring {
                other,
                length,
                stiffness,
                damping,
            } => {
                joint.coupled_axes = JointAxesMask::LIN_AXES;
                joint.set_local_frame2(own(ends[1], DAffine3::from_translation(*other)));
                joint.set_motor_position(JointAxis::LinX, *length, *stiffness, *damping);
                joint.set_motor_model(JointAxis::LinX, MotorModel::ForceBased);
            }
        }
        self.has_changed = true;
        self.fresh.extend(ends);
        ends.into_iter().for_each(|end| self.wake(end));
        self.world.insert_impulse_joint(ends[0], ends[1], joint)
    }

    pub fn is_tied(&self, body: Handle) -> bool {
        let joints = &self.world.impulse_joints;
        joints.attached_joints(body).next().is_some()
    }

    /// The loose thing that a joint ties to something that no force moves, so that nothing is left free.
    pub fn holds_fast(&self, joint: JointHandle) -> Option<Id> {
        let joint = self.world.impulse_joints.get(joint)?;
        let is_rigid = joint.data.locked_axes == JointAxesMask::LOCKED_FIXED_AXES;
        let mut ends = [joint.body1(), joint.body2()];
        ends.sort_by_key(|end| self.is_loose(*end));
        let holds = is_rigid && !self.is_loose(ends[0]) && self.is_loose(ends[1]);
        holds.then(|| self.id(ends[1]))
    }

    /// Force and torque that a joint holds now, `None` if it is gone together with one of its ends.
    pub fn load(&self, joint: JointHandle) -> Option<[f64; 2]> {
        let impulses = self.world.impulse_joints.get(joint)?.impulses;
        let length = |part: &[f64]| part.iter().map(|v| v * v).sum::<f64>().sqrt();
        let time = TICK.as_secs_f64();
        Some([length(&impulses[..3]) / time, length(&impulses[3..]) / time])
    }

    /// How far the two places of a joint are from each other.
    pub fn stretch(&self, joint: JointHandle) -> Option<f64> {
        let joint = self.world.impulse_joints.get(joint)?;
        let end = |body: Handle, frame: &Pose| {
            from_library(
                self.world.bodies[body]
                    .position()
                    .transform_point(frame.translation),
            )
        };
        let one = end(joint.body1(), &joint.data.local_frame1);
        Some(one.distance(end(joint.body2(), &joint.data.local_frame2)))
    }

    /// Ties two things together where they are, and what stops them now stops them later, too. Things that the map
    /// ties go through what they are sunk into at first: something heavy that comes down on a thing presses it into
    /// its floor as well, and it would fall through that when it is free again.
    ///
    /// The first one passes for good through what is tied to the second one. It can have pressed itself into that, and
    /// then the joints and the contact would push against each other without end: all three get faster and faster.
    pub fn seize(&mut self, [one, other]: [Handle; 2]) -> JointHandle {
        let ties = self.world.impulse_joints.attached_joints(other);
        let tied = ties.map(|(a, b, ..)| if a == other { b } else { a });
        let tied: Vec<_> = tied.filter(|own| self.is_loose(*own)).collect();
        tied.into_iter().for_each(|own| self.keep_apart([one, own]));
        let fresh = self.fresh.clone();
        let at = self.place(one);
        let joint = self.join([Some(one), Some(other)], at, &Link::Rigid, false);
        self.fresh = fresh;
        joint
    }

    /// Moves the end of a rope on its first body to `at`, in the space of that, and changes its length. `winds`: so
    /// fast it is pulled in, and with so much force at most. The library corrects a rope that has become too short
    /// far too slowly for that.
    pub fn hang(&mut self, rope: JointHandle, at: DVec3, length: f64, winds: Option<[f64; 2]>) {
        let Some(own) = self.world.impulse_joints.get(rope) else {
            return;
        };
        let at = to_library(at);
        let is_same = own.data.local_frame1.translation == at
            && own.data.limits[0].max == length
            && own.data.motor_axes.is_empty();
        if is_same && winds.is_none() {
            return;
        }
        let load = own.body2();
        if let Some(own) = self.world.impulse_joints.get_mut(rope, true) {
            own.data.local_frame1.translation = at;
            own.data.set_limits(JointAxis::LinX, [0.0, length]);
            own.data.motor_axes = JointAxesMask::empty();
            if let Some([speed, force]) = winds {
                own.data.set_motor_velocity(JointAxis::LinX, -speed, 1e12);
                own.data
                    .set_motor_model(JointAxis::LinX, MotorModel::ForceBased);
                own.data.set_motor_max_force(JointAxis::LinX, force);
            }
        }
        // The library alone does it only in the next step, and there is none while everything sleeps.
        self.wake(load);
    }

    /// Lets a spring pull or hang loose.
    pub fn let_pull(&mut self, joint: JointHandle, does_pull: bool) {
        if let Some(joint) = self.world.impulse_joints.get_mut(joint, false)
            && joint.data.is_enabled() != does_pull
        {
            joint.data.set_enabled(does_pull);
        }
    }

    /// A motor turns the first body of a joint around x, in radians per second. `None`: it is off.
    pub fn turn(&mut self, joint: JointHandle, speed: Option<f64>) {
        let Some(joint) = self.world.impulse_joints.get_mut(joint, false) else {
            return;
        };
        let body = joint.body1();
        let id = self.world.bodies[body].user_data as Id;
        if let Some(speed) = speed {
            // The library counts how the second body turns against the first.
            joint
                .data
                .set_motor_velocity(JointAxis::AngX, -speed, MOTOR_GRIP);
            self.driven.insert(id);
            self.world.wake_up(body, true);
        } else {
            joint.data.motor_axes = JointAxesMask::empty();
            self.driven.remove(&id);
        }
    }

    pub fn unjoin(&mut self, joint: JointHandle) {
        if let Some(own) = self.world.impulse_joints.get(joint) {
            let ends = [own.body1(), own.body2()];
            self.world.remove_impulse_joint(joint);
            ends.into_iter().for_each(|end| self.wake(end));
        }
        self.has_changed = true;
    }

    /// Things on joints lose some speed and spin all the time, unless the map names numbers of its own for them.
    pub fn slow_down(&mut self, body: Handle, damping: f64, [speed, spin]: [bool; 2]) {
        let body = &mut self.world.bodies[body];
        if !speed {
            body.set_linear_damping(body.linear_damping().max(damping));
        }
        if !spin {
            body.set_angular_damping(body.angular_damping().max(damping));
        }
    }

    /// What a thing loses without a joint.
    pub fn set_damping(&mut self, body: Handle, matter: &Matter) {
        let body = &mut self.world.bodies[body];
        body.set_linear_damping(matter.damping);
        body.set_angular_damping(matter.spin_damping);
    }

    /// Things that the library has switched off because their numbers became impossible.
    pub fn failed(&self) -> Vec<Id> {
        let bodies = self.world.quarantine().bodies().iter();
        let bodies = bodies.filter_map(|body| self.world.bodies.get(*body));
        bodies.map(|body| body.user_data as Id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A prism with so many corners below and above.
    fn prism(corners: usize, radius: f64, [low, high]: [f64; 2]) -> Vec<DVec3> {
        let around = (0..corners).map(|n| std::f64::consts::TAU * n as f64 / corners as f64);
        let ring = around.map(|angle| glam::DVec2::from_angle(angle) * radius);
        ring.flat_map(|p| [p.extend(low), p.extend(high)]).collect()
    }

    const MATTER: Matter = Matter {
        mass: 30.0,
        inertia: 1.0,
        damping: 0.0,
        spin_damping: 0.0,
        friction: 0.8,
        elasticity: 0.25,
        density: 2000.0,
    };
    const LOOSE: Loose = Loose {
        is_debris: false,
        is_frozen: false,
        is_asleep: false,
        meets_world: true,
        is_vehicle: false,
    };

    /// The library sees only four corners of a face, see [`parts`].
    #[test]
    fn barrels_stand_still_on_a_floor_with_many_corners() {
        let mut bodies = Bodies::new(&[prism(7, 400.0, [-16.0, 0.0])]);
        let barrel = [prism(16, 14.0, [-22.0, 22.0])];
        let barrels = [[90.0, 30.0], [90.0, 58.5], [-70.0, 0.0]].map(|[x, y]| {
            [23.0, 68.0].map(|z| {
                let place = DAffine3::from_translation(DVec3::new(x, y, z));
                bodies.add_loose(1, &barrel, place, &MATTER, &LOOSE)
            })
        });
        for _ in 0..200 {
            bodies.step();
        }
        assert!(bodies.is_idle());
        for body in barrels.into_iter().flatten() {
            let up = bodies.place(body).transform_vector3(DVec3::Z);
            assert!(up.z > 0.999, "{up}");
        }
    }

    fn block([x, y]: [f64; 2], [low, high]: [f64; 2]) -> Vec<DVec3> {
        let sides = [-1.0, 1.0].map(|a| [-1.0, 1.0].map(|b| [a * x, b * y]));
        let sides = sides.as_flattened().iter();
        let corners = sides.flat_map(|[x, y]| [low, high].map(|z| DVec3::new(*x, *y, z)));
        corners.collect()
    }

    /// A crab that only sits there. When the buggy lifted the wreck a bit, the crab held it down as hard as a
    /// second wreck would.
    #[test]
    fn somebody_on_a_thing_does_not_hold_it_down() {
        let rises = |has_crab: bool| {
            let mut bodies = Bodies::new(&[block([400.0, 400.0], [-16.0, 0.0])]);
            let matter = Matter {
                mass: 500.0,
                ..MATTER
            };
            let at = |z: f64| DAffine3::from_translation(DVec3::Z * z);
            let wreck = [block([90.0, 40.0], [-18.0, 18.0])];
            let wreck = bodies.add_loose(1, &wreck, at(18.0), &matter, &LOOSE);
            if has_crab {
                let crab = [block([8.0, 6.0], [0.0, 14.0])];
                bodies.add_fixed(2, &crab, NO_CORNERS, at(36.0));
            }
            bodies.set_velocity(wreck, DVec3::Z * 100.0, DVec3::ZERO);
            let heights = (0..30).map(|_| {
                bodies.step();
                bodies.place(wreck).translation.z - 18.0
            });
            heights.fold(0.0, f64::max)
        };
        let [with, without] = [true, false].map(rises);
        assert!(without > 5.0, "{without}");
        assert!((with - without).abs() < 0.5, "{with} {without}");
    }

    /// A crab that turns on a wreck of 500 kg and gets down from it within one step, as in the tunnel of
    /// `d2_coast_09`. The wreck was rammed into the floor and threw a buggy away.
    #[test]
    fn somebody_who_gets_down_from_a_thing_does_not_hit_it() {
        let mut bodies = Bodies::new(&[block([400.0, 400.0], [-16.0, 0.0])]);
        let matter = Matter {
            mass: 500.0,
            ..MATTER
        };
        let wreck = [block([90.0, 40.0], [-18.0, 18.0])];
        let place = DAffine3::from_translation(DVec3::Z * 18.0);
        let wreck = bodies.add_loose(1, &wreck, place, &matter, &LOOSE);
        let at = |x: f64, z: f64, turn: f64| {
            let turn = glam::DQuat::from_rotation_z(turn);
            DAffine3::from_rotation_translation(turn, DVec3::new(x, 0.0, z))
        };
        let crab = [block([8.0, 6.0], [0.0, 14.0])];
        let crab = bodies.add_fixed(2, &crab, NO_CORNERS, at(80.0, 36.0, 0.0));
        let mut fastest = 0.0_f64;
        for step in 0..60 {
            let turn = f64::from(step) * 0.05;
            let is_down = step > 30;
            let next = if is_down {
                at(88.0, 0.0, turn)
            } else {
                at(80.0, 36.0, turn)
            };
            bodies.move_to(crab, next);
            bodies.step();
            fastest = fastest.max(bodies.velocity(wreck).length());
        }
        assert!(fastest <= PART_SPEED * 1.5, "{fastest}");
        // It is still in the way.
        assert!(bodies.place(wreck).translation.x < -1.0);
    }

    /// Around 90 degrees the numbers of a turn change their sign. Whatever is tied to something that turns, or is
    /// pushed by it, notices nothing of that.
    #[test]
    fn nothing_is_thrown_off_by_what_turns() {
        let block = |low: [f64; 3], high: [f64; 3]| {
            let corner =
                |n: usize| DVec3::from_array([0, 1, 2].map(|a| [low, high][n >> a & 1][a]));
            (0..8).map(corner).collect::<Vec<_>>()
        };
        let floor = block([-400.0, -400.0, -16.0], [400.0, 400.0, 0.0]);
        let turned = |angle: f64| DAffine3::from_rotation_z(angle.to_radians());
        let fastest = |way: f64, is_tied: bool| {
            let mut bodies = Bodies::new(std::slice::from_ref(&floor));
            // A door that goes round and round.
            let door = [block([0.0, -4.0, 1.0], [150.0, 4.0, 90.0])];
            let door = bodies.add_fixed(1, &door, ALL_CORNERS, turned(0.0));
            let place = DAffine3::from_translation(DVec3::new(100.0, way * 14.0, 8.0));
            let thing = [block([-8.0; 3], [8.0; 3])];
            let thing = bodies.add_loose(2, &thing, place, &MATTER, &LOOSE);
            if is_tied {
                bodies.join([Some(door), Some(thing)], place, &Link::Rigid, false);
            }
            let mut fastest = 0.0_f64;
            for step in 0..1500 {
                bodies.move_to(door, turned(way * 0.25 * f64::from(step)));
                bodies.step();
                fastest = fastest.max(bodies.velocity(thing).length());
            }
            fastest
        };
        for way in [-1.0, 1.0] {
            // 25 degrees in a second, about 100 from the axis.
            let speeds = [true, false].map(|is_tied| fastest(way, is_tied));
            assert!(
                speeds.iter().all(|own| (40.0..90.0).contains(own)),
                "{way}: {speeds:?}"
            );
        }
    }

    /// Two blocks next to each other on a floor, one of which is always pushed. The one that shall sleep
    /// fell through the floor. In the air a single one stays where it is.
    #[test]
    fn what_shall_sleep_beside_something_awake_stays_on_the_floor() {
        let floor = [-200.0, 200.0]
            .map(|x| [-200.0, 200.0].map(|y| [-16.0, 0.0].map(|z| DVec3::new(x, y, z))));
        let floor = floor.as_flattened().as_flattened().to_vec();
        let mut bodies = Bodies::new(&[floor]);
        let block = [prism(4, 12.0, [-8.0, 8.0])];
        let mut add = |place: DVec3| {
            let place = DAffine3::from_translation(place);
            bodies.add_loose(1, &block, place, &MATTER, &LOOSE)
        };
        let [first, second, above] = [
            DVec3::Z * 8.0,
            DVec3::new(0.0, 0.0, 24.0),
            DVec3::new(100.0, 0.0, 90.0),
        ]
        .map(&mut add);
        bodies.sleep(above);
        for step in 0..300 {
            if step == 50 {
                bodies.sleep(first);
            }
            if step < 250 {
                bodies.set_velocity(
                    second,
                    DVec3::X * if step % 20 < 10 { 9.0 } else { -9.0 },
                    DVec3::ZERO,
                );
            }
            bodies.step();
            let height = bodies.place(first).translation.z;
            assert!((height - 8.0).abs() < 0.5, "{step}: {height}");
            let height = bodies.place(above).translation.z;
            assert!((height - 90.0).abs() < 0.1, "{step}: {height}");
        }
    }

    #[test]
    fn bodies_without_a_volume_can_have_a_weight() {
        let flat = vec![
            DVec3::ZERO,
            DVec3::X * 20.0,
            DVec3::Y * 20.0,
            DVec3::new(20.0, 20.0, 0.0),
        ];
        let line = [0.0, 20.0, 30.0, 50.0].map(|x| DVec3::X * x).to_vec();
        let point = vec![DVec3::ONE; 4];
        for corners in [flat, line, point] {
            let mass = mass_of(std::slice::from_ref(&corners), &MATTER);
            let inertia = from_library(mass.principal_inertia());
            assert!((mass.mass() - 30.0).abs() < 1e-9 && inertia.is_finite());
            assert!(inertia.min_element() > 0.0, "{inertia}");
        }
    }

    /// A wide, thin paddle turned slowly by a motor moves less than its own thickness per step, so it
    /// needs no continuous sweep; a fast body and a vehicle still get one.
    #[test]
    fn slow_motor_skips_ccd_while_fast_body_keeps_it() {
        let box_of = |[x, y, z]: [f64; 3]| {
            [-x, x]
                .into_iter()
                .flat_map(|x| [-y, y].into_iter().map(move |y| (x, y)))
                .flat_map(|(x, y)| [-z, z].into_iter().map(move |z| DVec3::new(x, y, z)))
                .collect::<Vec<_>>()
        };
        let wall = box_of([2.0, 200.0, 200.0])
            .into_iter()
            .map(|p| p + DVec3::new(500.0, 0.0, 0.0))
            .collect();
        let mut bodies = Bodies::new(&[wall]);
        let blade = [box_of([220.0, 2.0, 10.0])];
        let paddle = bodies.add_loose(1, &blade, DAffine3::IDENTITY, &MATTER, &LOOSE);
        let at = DAffine3::from_rotation_y(std::f64::consts::FRAC_PI_2);
        let joint = bodies.join([Some(paddle), None], at, &Link::Hinge(0.0), true);
        bodies.turn(joint, Some(30.0_f64.to_radians()));
        for _ in 0..20 {
            bodies.turn(joint, Some(30.0_f64.to_radians()));
            bodies.step();
        }
        // Tip moves ~1.15 units/step (> half of thickness 2.0, < thickness 2.0): no CCD needed.
        assert!(!bodies.needs_ccd());

        // A fast loose box still gets CCD and stops before passing through the thin wall at x = 500.
        let bullet = [box_of([4.0, 4.0, 4.0])];
        let fast = bodies.add_loose(
            2,
            &bullet,
            DAffine3::from_translation(DVec3::new(300.0, 0.0, 0.0)),
            &MATTER,
            &LOOSE,
        );
        bodies.set_velocity(fast, DVec3::X * 2000.0, DVec3::ZERO);
        assert!(bodies.needs_ccd());
        bodies.step();
        // Still needs CCD on the next step after `has_changed` is cleared.
        assert!(bodies.needs_ccd());
        for _ in 0..20 {
            bodies.step();
        }
        assert!(bodies.place(fast).translation.x < 500.0);

        // A vehicle always enables CCD while active, even at rest.
        bodies.remove(fast);
        let car = Loose {
            is_vehicle: true,
            ..LOOSE
        };
        let vehicle = bodies.add_loose(3, &bullet, DAffine3::IDENTITY, &MATTER, &car);
        bodies.step();
        bodies.wake(vehicle);
        assert!(bodies.needs_ccd());
    }

    /// The car of `d2_coast_01`, the weight that the map ties to it, and the magnet of the crane, which has pressed
    /// itself into that. Nobody touches them, and they began to turn all the same, without end.
    #[test]
    fn what_is_seized_does_not_drive_itself() {
        let mut bodies = Bodies::new(&[]);
        let at = |height: f64| DAffine3::from_translation(DVec3::Z * height);
        let mut add = |[x, y, z]: [f64; 3], height: f64, mass: f64| {
            let shape = [block([x, y], [-z, z])];
            let matter = Matter { mass, ..MATTER };
            bodies.add_loose(1, &shape, at(height), &matter, &LOOSE)
        };
        let car = add([30.0, 80.0, 20.0], 0.0, 1000.0);
        let weight = add([25.0, 25.0, 20.0], 40.0, 300.0);
        let magnet = add([56.0, 59.0, 78.0], 134.0, 1000.0);
        bodies.join([Some(weight), Some(car)], at(40.0), &Link::Rigid, false);
        bodies.seize([magnet, car]);
        for _ in 0..500 {
            bodies.step();
        }
        let spin = bodies.spin(car).length();
        assert!(spin < 0.01, "{spin}");
    }

    /// The examples of the description.
    #[test]
    fn fast_and_heavy_things_are_loud() {
        // From this height, in units, with a gravity of 600.
        let volume = |height: f64, mass| {
            Touch {
                other: None,
                at: DVec3::ZERO,
                towards: DVec3::NEG_Z,
                speed: (2.0 * 600.0 * height).sqrt(),
                mass,
            }
            .loudness()
        };
        for (height, mass, expected) in [
            (1.0, 50.0, 0.0),
            (8.0, 50.0, 0.16),
            (32.0, 50.0, 0.43),
            (134.0, 10.0, 1.0),
            (134.0, 1.0, 0.46),
            (1000.0, f64::INFINITY, 1.0),
        ] {
            let own = volume(height, mass);
            assert!((own - expected).abs() < 0.01, "{height} {mass}: {own}");
        }
    }
}
