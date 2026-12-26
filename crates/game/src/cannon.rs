//! The gun of a boat: `docs/behaviour/vehicles.md`, section 9. A signal puts it there, and the driver aims it
//! with the eyes.

use glam::{DAffine3, DQuat, DVec3, Vec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::decisions::{BULLET_RANGE, TRACE_SPEED};
use headwater_world::keep;
use headwater_world::placement::rotation;
use headwater_world::vehicles::Vehicle;

use crate::boat::wrapped;
use crate::damage::harm;
use crate::decisions::{
    CANNON_LASTS, CANNON_PITCH, CANNON_RATE, CANNON_RESTS, CANNON_SPREAD, CANNON_YAW,
    TRACE_OF_EVERY,
};
use crate::enemies::Noise;
use crate::exits::LOAD;
use crate::kit::number;
use crate::object::{Id, PLAYER};
use crate::signals::steps;
use crate::weapons::BULLET;
use crate::{Event, Game};

/// What is heard when it stops. How it goes on is a matter of the ears.
pub const STOPS: &str = "Airboat.FireGunRevDown";
const HARM: &str = "sk_plr_dmg_airboat";

#[derive(Clone, Copy)]
pub(crate) struct Cannon {
    /// Yaw to the left of the nose and pitch down, in degrees: where the barrel points.
    pub aim: [f64; 2],
    /// Whether it gets as far round as the driver looks.
    is_free: bool,
    pub fires: bool,
    /// For how many seconds it can still fire, and for how many steps it has not.
    pub load: f64,
    rests: u64,
    /// It has run empty, and the key is still held.
    is_spent: bool,
    /// The part of a bullet that is left from the steps before, and the number of all bullets.
    due: f64,
    count: u64,
}
keep!(struct Cannon { aim, is_free, fires, load, rests, is_spent, due, count });

impl Default for Cannon {
    fn default() -> Self {
        Self {
            aim: [0.0; 2],
            is_free: true,
            fires: false,
            load: CANNON_LASTS,
            rests: 0,
            is_spent: false,
            due: 0.0,
            count: 0,
        }
    }
}

impl Cannon {
    /// That of a boat which can have come from another map.
    pub fn with(entity: &Entity) -> Self {
        let load = entity.numbers::<1>(LOAD).map(|[load]| f64::from(load));
        let load = load.filter(|load| (0.0..CANNON_LASTS).contains(load));
        Self {
            load: load.unwrap_or(CANNON_LASTS),
            ..Self::default()
        }
    }

    /// Points it as near to this direction as it gets.
    fn point(&mut self, [yaw, pitch]: [f64; 2]) {
        let [right, left] = CANNON_YAW;
        let far = |edge: f64| wrapped(yaw - edge).abs();
        let turned = match yaw {
            yaw if (right..=left).contains(&yaw) => yaw,
            _ if far(right) < far(left) => right,
            _ => left,
        };
        let [up, down] = CANNON_PITCH;
        let tilted = pitch.clamp(up, down);
        self.is_free = turned == yaw && tilted == pitch;
        self.aim = [turned, tilted];
    }

    /// One step without a shot.
    fn rest(&mut self) {
        self.rests += 1;
        if self.rests > steps(CANNON_RESTS[0]) {
            let more = CANNON_LASTS / CANNON_RESTS[1] * TICK.as_secs_f64();
            self.load = (self.load + more).min(CANNON_LASTS);
        }
    }

    /// How many bullets leave it in this step.
    fn fire(&mut self) -> u64 {
        let time = TICK.as_secs_f64();
        // The first one comes at once.
        self.due += if self.fires { CANNON_RATE * time } else { 1.0 };
        self.rests = 0;
        self.load -= time;
        if self.load <= 0.0 {
            self.load = 0.0;
            self.is_spent = true;
        }
        let count = self.due.floor();
        self.due -= count;
        count as u64
    }
}

/// The end of the barrel, in the space of the boat.
fn muzzle(vehicle: &Vehicle, [yaw, pitch]: [f64; 2]) -> DVec3 {
    // Ahead is y, and x is to the right.
    let turn =
        DQuat::from_rotation_z(yaw.to_radians()) * DQuat::from_rotation_x(-pitch.to_radians());
    vehicle.gun + turn * (vehicle.muzzle - vehicle.gun)
}

/// Where somebody looks, as seen from the boat: yaw to the left of the nose and pitch down.
fn seen_from(place: DAffine3, ahead: DVec3) -> [f64; 2] {
    let own = place
        .inverse()
        .transform_vector3(ahead)
        .normalize_or(DVec3::Y);
    [
        (-own.x).atan2(own.y).to_degrees(),
        -own.z.clamp(-1.0, 1.0).asin().to_degrees(),
    ]
}

impl Game {
    /// What the driver does with the gun in one step. All other weapons are out of reach.
    pub(crate) fn use_cannon(&mut self, player: &Player, look: [f32; 2]) {
        let wants = std::mem::take(&mut self.wants);
        let Some(id) = self.seated_in() else {
            return;
        };
        let is_dead = self.is_dead();
        let object = &self.objects[&id];
        let (place, vehicle) = (object.place, self.vehicles.get(&object.entity).cloned());
        let (Some(boat), Some(vehicle)) = (self.boats.get_mut(&id), vehicle) else {
            return;
        };
        let ahead = (rotation([look[0], look[1], 0.0]) * Vec3::X).as_dvec3();
        if let Some(crane) = &mut boat.crane {
            crane.key[0] = wants.attack && !is_dead;
            return;
        }
        let has_gun = boat.keys()[0];
        let cannon = &mut boat.cannon;
        if !has_gun {
            *cannon = Cannon::default();
            return;
        }
        cannon.point(seen_from(place, ahead));
        cannon.is_spent &= wants.attack;
        let can = cannon.is_free && !cannon.is_spent && cannon.load > 0.0;
        if !wants.attack || !can || is_dead {
            self.stop_cannon(id);
            return;
        }
        let bullets = cannon.fire();
        cannon.fires = true;
        let (first, aim) = (cannon.count, cannon.aim);
        cannon.count += bullets;
        let muzzle = place.transform_point3(muzzle(&vehicle, aim));
        let gun = place.transform_point3(vehicle.gun);
        self.make_noise(Noise::Shot, player.feet());
        for number in first..first + bullets {
            let leaves_trace = number % TRACE_OF_EVERY == 0;
            self.fire_bullet(id, [player.eyes(), ahead], [gun, muzzle], leaves_trace);
        }
    }

    /// The gun of a boat does not fire in this step.
    pub(crate) fn stop_cannon(&mut self, id: Id) {
        let Some(boat) = self.boats.get_mut(&id) else {
            return;
        };
        boat.cannon.rest();
        if std::mem::take(&mut boat.cannon.fires) {
            self.tell(id, Event::Plays(STOPS.to_owned()));
        }
    }

    /// Flies from the end of the barrel to what is in the middle of the screen.
    fn fire_bullet(
        &mut self,
        id: Id,
        [eyes, ahead]: [DVec3; 2],
        [gun, muzzle]: [DVec3; 2],
        leaves_trace: bool,
    ) {
        // The boat itself is not in the way.
        let own = self.objects[&id].mover;
        let own = own.filter(|mover| self.world.is_solid(*mover));
        own.iter().for_each(|n| self.world.set_solid(*n, false));
        let goal = self.trace(BULLET, eyes, ahead * BULLET_RANGE);
        let goal = goal.map_or(eyes + ahead * BULLET_RANGE, |strike| strike.place);
        let way = goal - muzzle;
        // What is nearer than that has to be hit where the barrel points.
        let way = if way.dot(ahead) > 0.0 { way } else { ahead };
        let way = self.scatter(way, CANNON_SPREAD);
        // The barrel can reach through something thin.
        let strike = self.trace(BULLET, gun, muzzle - gun);
        let strike = strike.or_else(|| self.trace(BULLET, muzzle, way));
        own.iter().for_each(|n| self.world.set_solid(*n, true));
        let end = strike.map_or(muzzle + way, |strike| strike.place);
        self.shoot_missiles(muzzle, end);
        if leaves_trace {
            self.traces.push(([muzzle, end], self.now));
        }
        if let Some(strike) = strike {
            let amount = number(&self.arms.skill, HARM);
            let kind = harm::BULLET | harm::BOAT_GUN;
            self.strike(strike, amount, kind, muzzle, PLAYER);
        }
    }

    /// Whether the player sits at a gun, and then whether it gets as far round as the player looks.
    pub fn cannon_is_free(&self) -> Option<bool> {
        let boat = self.boats.get(&self.seated_in()?)?;
        boat.keys()[0].then_some(boat.cannon.is_free)
    }

    /// Where the guns that fire now have the ends of their barrels, and since when that shot is there.
    pub fn cannon_flashes(&self, share: f64) -> impl Iterator<Item = (Vec3, f64)> {
        let fires = self.boats.iter().filter(|(_, boat)| boat.cannon.fires);
        fires.filter_map(move |(id, boat)| {
            let object = &self.objects[id];
            let vehicle = self.vehicles.get(&object.entity)?;
            let place = object.place_at(share);
            let muzzle = place.transform_point3(muzzle(vehicle, boat.cannon.aim));
            // A new picture for every second bullet or so: more of them nobody sees.
            Some((muzzle.as_vec3(), crate::seconds(self.now / 3 * 3)))
        })
    }

    /// The bullets that can be seen: both ends of the way of each, and when it began.
    pub fn traces(&self) -> impl Iterator<Item = ([Vec3; 2], f64)> {
        let traces = self.traces.iter();
        traces.map(|(ends, step)| (ends.map(|end| end.as_vec3()), crate::seconds(*step)))
    }

    /// Those that have got to their ends are not seen any more.
    pub(crate) fn clear_traces(&mut self) {
        let now = self.now;
        self.traces.retain(|([from, to], step)| {
            now < step + steps(from.distance(*to) / f64::from(TRACE_SPEED)) + 2
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_near(found: DVec3, wanted: [f64; 3]) {
        assert!(found.distance(wanted.into()) < 0.01, "{found}");
    }

    /// The files put the gun at (30, 32, 39) and the end of its barrel 35 ahead of that.
    #[test]
    fn the_barrel_turns_with_the_eyes() {
        let vehicle = Vehicle::default();
        let at = |aim| muzzle(&vehicle, aim);
        assert_near(at([0.0, 0.0]), [30.0, 67.0, 39.0]);
        assert_near(at([75.0, 0.0]), [30.0 - 33.81, 32.0 + 9.06, 39.0]);
        assert_near(at([-90.0, 0.0]), [65.0, 32.0, 39.0]);
        assert_near(at([0.0, -60.0]), [30.0, 49.5, 69.31]);
        assert_near(at([-90.0, 10.0]), [30.0 + 34.47, 32.0, 39.0 - 6.08]);
        // What is seen from a turned boat fits to that.
        let place = DAffine3::from_rotation_z(0.7);
        for aim in [[20.0, -30.0], [-160.0, 5.0]] {
            let ahead = place.transform_vector3(at(aim) - vehicle.gun);
            let [yaw, pitch] = seen_from(place, ahead);
            assert!((yaw - aim[0]).abs() < 1e-6 && (pitch - aim[1]).abs() < 1e-6);
        }
    }

    #[test]
    fn it_stops_at_its_edges() {
        let point = |looks| {
            let mut cannon = Cannon::default();
            cannon.point(looks);
            (cannon.aim, cannon.is_free)
        };
        assert_eq!(point([75.0, 10.0]), ([75.0, 10.0], true));
        assert_eq!(point([-165.0, -60.0]), ([-165.0, -60.0], true));
        assert_eq!(point([76.0, 0.0]), ([75.0, 0.0], false));
        assert_eq!(point([130.0, 0.0]), ([75.0, 0.0], false));
        assert_eq!(point([140.0, 0.0]), ([-165.0, 0.0], false));
        assert_eq!(point([-170.0, 0.0]), ([-165.0, 0.0], false));
        assert_eq!(point([0.0, 11.0]), ([0.0, 10.0], false));
        assert_eq!(point([0.0, -61.0]), ([0.0, -60.0], false));
    }

    /// 66 bullets a second for five seconds. After one second it takes five more to be full again.
    #[test]
    fn it_runs_empty_and_rests() {
        let mut cannon = Cannon::default();
        let mut bullets = 0;
        let mut fired = 0;
        while cannon.load > 0.0 {
            bullets += cannon.fire();
            cannon.fires = true;
            fired += 1;
            assert!(fired < 1000);
        }
        assert!((500..=501).contains(&fired), "{fired}");
        assert!((330..=332).contains(&bullets), "{bullets}");
        assert!(cannon.is_spent);
        (0..100).for_each(|_| cannon.rest());
        assert_eq!(cannon.load, 0.0);
        (0..250).for_each(|_| cannon.rest());
        assert!((cannon.load - 2.5).abs() < 0.02, "{}", cannon.load);
        (0..400).for_each(|_| cannon.rest());
        assert_eq!(cannon.load, CANNON_LASTS);
    }
}
