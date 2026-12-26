//! Lifting, carrying, putting down and throwing things, with the hands and with the gravity gun.
//! `docs/behaviour/map-physics.md`, section 5.1, and `docs/behaviour/weapons.md`, 4.6.

use glam::{DQuat, DVec3, DVec4};
use headwater_movement::{Player, TICK};
use headwater_world::decisions::PICKUP_REACH;
use headwater_world::keep;
use headwater_world::placement::rotation;

use crate::Game;
use crate::decisions::{
    GRAVITY, GUN_DISTANCE, GUN_LOSES_AFTER, HEAVIEST_LIFTED, HOLD_DISTANCE, HOLD_FORCE, HOLD_SPEED,
    LONGEST_ARM, PASSES_FOR, THROW_SPEED,
};
use crate::object::{Id, Kind, PLAYER};
use crate::signals::steps;
use crate::things::Thing;

/// Share of the missing way and turn that a held thing makes in one step.
const PULL: f64 = 0.25;
/// So long, in seconds, a thing may take to get into the hands.
const LIFT_TIME: f64 = 0.5;
/// Nobody holds anything farther away, whatever a save says.
const FARTHEST: f64 = 200.0;
/// The middle of a turret is so far ahead of the eyes.
const TURRET_AHEAD: f64 = 48.0;

/// How something is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    Hands,
    Gun,
}
keep!(
    enum Grip {
        Hands,
        Gun,
    }
);

/// What the player has in the hands.
#[derive(Clone)]
pub struct Held {
    id: Id,
    grip: Grip,
    /// Kilograms, and half of its height. The gun lets it weigh less meanwhile.
    mass: f64,
    half: f64,
    /// How it is turned, seen by the player.
    turn: DQuat,
    /// From the eyes to its middle.
    distance: f64,
    /// Until this step it may be out of reach: it is on its way to the hands, or the player has just
    /// turned around.
    arrives: u64,
    /// It does not stop the player when it is let go either.
    is_debris: bool,
}
keep!(struct Held { id, grip, mass, half, turn, distance, arrives, is_debris });

impl Held {
    pub fn is(&self, id: Id) -> bool {
        self.id == id
    }

    pub fn id(&self) -> Id {
        self.id
    }

    pub fn is_by_gun(&self) -> bool {
        self.grip == Grip::Gun
    }

    /// After so many seconds out of reach it is let go.
    fn patience(&self) -> f64 {
        match self.grip {
            Grip::Hands => LIFT_TIME,
            Grip::Gun => GUN_LOSES_AFTER,
        }
    }

    /// What a save has to keep of it: how it is turned, its distance, and 1 if it is debris.
    pub fn numbers(&self) -> [f64; 6] {
        let [x, y, z, w] = self.turn.to_array();
        [
            x,
            y,
            z,
            w,
            self.distance,
            f64::from(u8::from(self.is_debris)),
        ]
    }

    /// The same from a save, for `Game::take_over`.
    pub fn of([x, y, z, w, distance, is_debris]: [f64; 6]) -> Self {
        Self {
            id: PLAYER,
            // What the gun holds stays behind.
            grip: Grip::Hands,
            mass: 0.0,
            half: 0.0,
            turn: DVec4::new(x, y, z, w)
                .try_normalize()
                .map_or(DQuat::IDENTITY, DQuat::from_vec4),
            distance: distance.clamp(0.0, FARTHEST),
            arrives: 0,
            is_debris: is_debris != 0.0,
        }
    }
}

fn turn_of(yaw: f32) -> DQuat {
    DQuat::from_rotation_z(f64::from(yaw).to_radians())
}

pub(crate) fn ahead([pitch, yaw]: [f32; 2]) -> DVec3 {
    (rotation([pitch, yaw, 0.0]) * glam::Vec3::X).as_dvec3()
}

impl Game {
    pub fn is_holding(&self) -> bool {
        self.held.is_some()
    }

    /// Throws what the hands hold, in the next step.
    pub(crate) fn throw(&mut self) {
        self.wants_throw = true;
    }

    pub(crate) fn grab(&mut self, id: Id, thing: &Thing, look: [f32; 2], grip: Grip) {
        let object = &self.objects[&id];
        let (Some(body), Some(mover)) = (object.body, object.mover) else {
            return;
        };
        let [min, max] = self.world.bounds(mover);
        // Half of what it takes away of the way ahead.
        let half = ((max - min) / 2.0 * ahead([0.0, look[1]]).abs()).element_sum();
        let handling = self.arms.handling.get(&object.entity).copied();
        let handling = handling.unwrap_or_default();
        let is_turret = self.turrets.contains_key(&id);
        let turn = match handling.carried {
            // It stands upright and points ahead.
            _ if is_turret => glam::Mat3::IDENTITY,
            Some(angles) => rotation(angles),
            // It flies flat.
            None if handling.spins && grip == Grip::Gun => glam::Mat3::IDENTITY,
            None => {
                let own = DQuat::from_affine3(&object.place);
                glam::Mat3::from_quat((turn_of(look[1]).inverse() * own).as_quat())
            }
        };
        let mass = self.bodies.mass(body);
        let distance = match grip {
            Grip::Hands => HOLD_DISTANCE,
            // The player touches what can be taken, and has it if there is any need for it.
            Grip::Gun if self.items.contains(&id) => PICKUP_REACH,
            Grip::Gun => GUN_DISTANCE,
        };
        self.bodies.weigh(body, mass.min(HEAVIEST_LIFTED));
        self.held = Some(Held {
            id,
            grip,
            mass,
            half: (max.z - min.z) / 2.0,
            turn: DQuat::from_mat3(&turn.as_dmat3()),
            distance: if is_turret {
                TURRET_AHEAD
            } else {
                distance + half
            },
            arrives: self.now + steps(LIFT_TIME),
            is_debris: thing.is_debris(),
        });
        self.thrown.remove(&id);
        self.passing.remove(&id);
        // Nobody is pushed around by what the own hands hold.
        self.set_solid(id, false);
        self.bodies.set_groups(body, &thing.loose(), false);
        self.bodies.wake(body);
        self.tell_of_hands(id, "OnPhysGunPickup");
    }

    /// Goes on holding what came along from another map.
    pub(crate) fn take_over(&mut self, entity: usize, held: &Held) {
        let mut objects = self.objects.iter();
        let found = objects.find(|(id, o)| o.entity == entity && self.things.contains(id));
        let Some((&id, _)) = found else {
            return;
        };
        // It has fallen while the map was opened.
        self.put(id, self.objects[&id].start);
        let object = &self.objects[&id];
        if let (Kind::Thing(thing), Some(body)) = (&object.kind, object.body) {
            self.bodies.set_groups(body, &thing.loose(), false);
            self.bodies.wake(body);
            self.set_solid(id, false);
            self.held = Some(Held {
                id,
                arrives: self.now + steps(LIFT_TIME),
                ..held.clone()
            });
        }
    }

    /// Opens the hands if they hold this.
    pub(crate) fn let_go_of(&mut self, id: Id) {
        if self.held.as_ref().is_some_and(|held| held.is(id)) {
            self.open_hands();
        }
    }

    pub(crate) fn open_hands(&mut self) {
        let Some(held) = self.held.take() else {
            return;
        };
        let Held { id, is_debris, .. } = held;
        if let Some(body) = self.objects.get(&id).and_then(|object| object.body) {
            self.bodies.weigh(body, held.mass);
        }
        if held.is_by_gun() {
            self.quieten_gun();
        }
        self.wants_throw = false;
        self.set_solid(id, !is_debris);
        self.let_fly(id, PLAYER, false);
        self.tell_of_hands(id, "OnPhysGunDrop");
    }

    /// Turrets tell it by themselves: maps switch `!activator` on by that (`docs/behaviour/helicopter.md`, 14.1).
    fn tell_of_hands(&mut self, id: Id, signal: &str) {
        let is_turret = self.turrets.contains_key(&id);
        self.fire(id, signal, "", if is_turret { id } else { PLAYER });
    }

    /// Pulls the thing in the hands to its place in front of the eyes.
    pub(crate) fn hold(&mut self, player: &Player, look: [f32; 2]) {
        let Some(held) = &mut self.held else {
            return;
        };
        let body = self.objects.get(&held.id).and_then(|object| object.body);
        let Some(body) = body.filter(|body| self.bodies.is_loose(*body)) else {
            self.open_hands();
            return;
        };
        let time = TICK.as_secs_f64();
        let own = player.velocity();
        if std::mem::take(&mut self.wants_throw) {
            let speed = match held.grip {
                Grip::Hands => THROW_SPEED,
                Grip::Gun => Self::gun_speed(held.mass),
            };
            let (id, by_gun) = (held.id, held.is_by_gun());
            let passes = by_gun && !held.is_debris;
            let spin = self.spin_of(id).unwrap_or_default();
            self.bodies
                .set_velocity(body, own + ahead(look) * speed, spin);
            self.open_hands();
            self.let_fly(id, PLAYER, true);
            if !by_gun {
                self.note_hand(id);
            }
            if passes {
                // It does not come back at the player at once.
                self.set_solid(id, false);
                self.passing.insert(id, self.now + steps(PASSES_FOR));
            }
            return;
        }
        let mut place = player.eyes() + ahead(look) * held.distance;
        if held.is_by_gun() {
            // Large things would be in the floor.
            place.z = place.z.max(player.feet().z + held.half + 1.0);
        }
        let missing = place - self.bodies.middle(body);
        if missing.length() <= LONGEST_ARM {
            held.arrives = self.now + steps(held.patience());
        } else if self.now >= held.arrives {
            // It is caught somewhere, or the player went on without it.
            self.open_hands();
            return;
        }
        let wanted = (missing * PULL / time).clamp_length_max(HOLD_SPEED) + own;
        let now = self.bodies.velocity(body) + DVec3::NEG_Z * GRAVITY * time;
        let most = HOLD_FORCE / self.bodies.mass(body) * time;
        // The gravity of the next step is held too.
        let change = (wanted - now).clamp_length_max(most);
        let along = self.bodies.velocity(body) + change;

        let wanted = turn_of(look[1]) * held.turn;
        let turn = wanted * DQuat::from_affine3(&self.bodies.place(body)).inverse();
        let turn = if turn.w < 0.0 { -turn } else { turn };
        let around = turn.to_scaled_axis() * PULL / time;
        self.bodies.set_velocity(body, along, around);
    }
}
