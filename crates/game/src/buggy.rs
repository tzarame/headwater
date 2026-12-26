//! The buggy of the coast on its wheels: `docs/behaviour/vehicles.md`, section 15. How somebody gets in and
//! out, what they see and what it runs over is the same as for the boat, in `boat`.
//!
//! Its wheels are no bodies: four rays feel for the ground, a spring on each carries the car, and all that
//! drives, brakes and steers it are forces where they touch the ground.

use glam::DVec3;
use headwater_movement::{Controls, Player};
use headwater_world::keep;
use headwater_world::vehicles::{DIALS_OF_BUGGY, Vehicle, Wheels};

use crate::Game;
use crate::boat::{Boat, ROLLS_OVER, Wheel, is_turned_over, way_up, wrapped};
use crate::bodies::Handle;
use crate::decisions::{
    AUTOBRAKE, BOAT_IS_CALM, BOAT_SLEEPS_AFTER, BOOST, BRAKES_OF_AXLES, BRAKES_TURN, BRAKING_GRIP,
    GEARS, GEARS_BACK, GRAVITY, GRIP, HEAVIER_ON_GROUND, HOLD_TO_RIGHT, HOPPED_OFF, HOPS,
    HOPS_IN_VAIN, LEANS_BACK, LEANS_FROM, LIES_BELOW, LIFTS_OFF, MOST_SPRING, OF_AXLES, OVER,
    PRESSED_IN, PUSH_OF_BUGGY, RIGHTED_IN, RIGHTED_JUMPING, ROLLS_OUT, SETTLES_BY, SLIDES, SLIPS,
    SPINS_AT_MOST, SPINS_OUT, STARTS_IN_VAIN, STRAINS_BELOW, STRAINS_FOR, SWINGS_OUT,
    TURNS_BOOSTED,
};
use crate::object::{Id, PLAYER};
use crate::signals::steps;
use crate::sounds::Event;

/// The words of the game about the boost, and about all four ways to go.
const TURBO: &str = "Valve_Hint_JeepTurbo";
const MOVEMENT: &str = "Valve_Hint_Movement";
/// Its engine dies under water, and does not start there.
pub(crate) const STALLS: &str = "ATV_stall_in_water";
pub(crate) const COUGHS: &str = "ATV_start_in_water";

/// What a buggy has and a boat has not. Its wheels in the order of [`Wheels`].
#[derive(Clone, Copy, Default)]
pub(crate) struct Rolling {
    /// How far each is pressed in, in units, and how far it is turned, in degrees.
    pressed: [f64; 4],
    turned: [f64; 4],
    /// Its values in the order of [`DIALS_OF_BUGGY`], one step earlier and now.
    dials: [[f64; DIALS_OF_BUGGY.len()]; 2],
    /// For how many steps it has been boosted, and from which step on it can be again.
    boosted: u64,
    rests_until: u64,
    is_boosted: bool,
    /// What its engine does, for the ears.
    speed: f64,
    gas: f64,
    /// How it turns while it is brought back on its wheels, in radians a second, and until which step.
    rights: DVec3,
    rights_until: u64,
    /// The step in which the use key went down on one that lies.
    asked: u64,
    /// For how many steps it has had gas and did not move, with a wheel off the ground.
    strains: u64,
    /// How often it has hopped the same way, 1 or -1, and where it was before the first time.
    hops: u32,
    hops_to: f64,
    hopped_from: DVec3,
    /// Water has killed its engine. It had gas one step earlier, and until this step nobody hears again that it
    /// does not start.
    is_stalled: bool,
    had_gas: bool,
    coughs_until: u64,
}
keep!(struct Rolling {
    pressed, turned, dials, boosted, rests_until, is_boosted, speed, gas, rights, rights_until, asked, strains,
    hops, hops_to, hopped_from, is_stalled, had_gas, coughs_until
});

/// What the engine of a buggy with a driver does, for the ears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motor {
    /// As a share of the top speed without the boost.
    pub speed: f64,
    /// From -1, back, to 1.
    pub gas: f64,
    pub is_boosted: bool,
}

impl Rolling {
    /// How its parts are turned, `share` of the way from the step before to the last one.
    pub fn dials(&self, share: f64) -> Vec<(&'static str, f64)> {
        let [before, now] = self.dials;
        let names = DIALS_OF_BUGGY.iter().enumerate();
        let dials = names.map(|(n, name)| {
            let way = now[n] - before[n];
            let goes_round = name.ends_with("spin");
            let value = before[n] + if goes_round { wrapped(way) } else { way } * share;
            (*name, if goes_round { wrapped(value) } else { value })
        });
        dials.collect()
    }

    /// Whether the engine is dead in the water, and what is heard of that (15.9). `gas` is that of the driver, if
    /// there is one, and `runs` whether the engine did until now.
    pub(crate) fn stall(
        &mut self,
        gas: Option<f64>,
        is_flooded: bool,
        runs: bool,
        now: u64,
    ) -> Option<&'static str> {
        let Some(gas) = gas.map(|gas| gas != 0.0) else {
            (self.is_stalled, self.had_gas) = (false, false);
            return None;
        };
        let is_asked = !self.is_stalled || gas && !self.had_gas;
        self.had_gas = gas;
        if !is_flooded {
            self.is_stalled &= !gas;
            return None;
        }
        self.is_stalled = true;
        if runs {
            return Some(STALLS);
        }
        let coughs = is_asked && now >= self.coughs_until;
        coughs.then(|| {
            self.coughs_until = now + steps(STARTS_IN_VAIN);
            COUGHS
        })
    }

    pub(crate) fn is_stalled(&self) -> bool {
        self.is_stalled
    }

    /// The key for the boost: it lasts for a while, and then it needs a rest.
    fn boost(&mut self, wants_it: bool, [_, lasts, rests]: [f64; 3], now: u64) {
        let is_over = self.boosted >= steps(lasts);
        if self.is_boosted && (!wants_it || is_over) {
            self.is_boosted = false;
            self.rests_until = now + steps(rests);
        } else if !self.is_boosted && wants_it && now >= self.rests_until {
            self.is_boosted = true;
            self.boosted = 0;
        }
        self.boosted += u64::from(self.is_boosted);
    }
}

/// How hard its engine pushes, in units a second in each second, at this speed ahead.
fn push(speed: f64, gas: f64, is_boosted: bool, top_speed: [f64; 2], boosts_to: f64) -> f64 {
    let [ahead, back] = top_speed;
    if is_boosted && gas > 0.0 {
        return if speed < boosts_to { BOOST } else { 0.0 };
    }
    let share = speed / ahead;
    match gas {
        0.0 => 0.0,
        gas if gas < 0.0 => gas * if -speed < back { GEARS_BACK } else { 0.0 },
        gas => {
            let gear = GEARS.iter().find(|(up_to, _)| share < *up_to);
            gas * gear.map_or(0.0, |(_, push)| *push)
        }
    }
}

/// How well a wheel holds that goes aside with this part of its speed.
fn grip(aside: f64, speed: f64) -> f64 {
    let slips = (aside.abs() / speed.max(BOAT_IS_CALM * 6.0)).min(1.0);
    let [from, to] = SLIPS;
    let share = (slips.asin().to_degrees() - from) / (to - from);
    GRIP + (SLIDES - GRIP) * share.clamp(0.0, 1.0)
}

/// How far the front wheels are turned at most at this speed, in degrees.
fn turns_by(wheels: &Wheels, speed: f64, is_boosted: bool) -> f64 {
    let [slow, fast, boosted] = wheels.turns;
    let [from, to] = wheels.paces;
    if is_boosted {
        return boosted;
    }
    slow + (fast - slow) * ((speed - from) / (to - from)).clamp(0.0, 1.0)
}

impl Game {
    /// The engines of all buggies that have a driver.
    pub fn motors(&self) -> impl Iterator<Item = (Id, Motor)> {
        let running = self.boats.iter().filter(|(_, boat)| boat.has_driver());
        running.filter_map(|(id, boat)| {
            let rolling = boat.rolling.as_ref()?;
            let motor = Motor {
                speed: rolling.speed,
                gas: rolling.gas,
                is_boosted: rolling.is_boosted,
            };
            Some((*id, motor))
        })
    }

    pub(crate) fn is_buggy(&self, id: Id) -> bool {
        self.boats
            .get(&id)
            .is_some_and(|boat| boat.rolling.is_some())
    }

    /// The gravity gun: it brings one that lies back on its wheels and pushes one that stands (15.7).
    pub(crate) fn push_buggy(&mut self, id: Id, ahead: DVec3, hit: DVec3) {
        let object = &self.objects[&id];
        let (Some(body), Some(mover)) = (object.body, object.mover) else {
            return;
        };
        let place = self.bodies.place(body);
        let (velocity, spin) = (self.bodies.velocity(body), self.bodies.spin(body));
        if !is_turned_over(place) {
            let away = ahead.with_z(0.0).normalize_or_zero() * PUSH_OF_BUGGY;
            self.bodies.set_velocity(body, velocity + away, spin);
            return;
        }
        if velocity.length() > LIES_BELOW {
            return;
        }
        let jumps = RIGHTED_JUMPING.powi(2) / (2.0 * GRAVITY);
        let has_room = self.has_room_to_stand(mover, place, jumps);
        let up = DVec3::Z * RIGHTED_JUMPING;
        self.bodies.set_velocity(body, velocity + up, spin);
        let until = self.now + steps(RIGHTED_IN);
        if has_room && let Some(rolling) = self.rolling(id) {
            rolling.rights = way_up(place, Some(hit)) / RIGHTED_IN;
            rolling.rights_until = until;
        }
        self.tell(id, Event::Plays(ROLLS_OVER.to_owned()));
    }

    fn rolling(&mut self, id: Id) -> Option<&mut Rolling> {
        self.boats.get_mut(&id)?.rolling.as_mut()
    }

    /// The use key goes down on one in which nobody can sit now.
    pub(crate) fn ask_to_turn(&mut self, id: Id) {
        let now = self.now;
        if let Some(rolling) = self.rolling(id) {
            rolling.asked = now;
        }
    }

    /// The use key is held on it. After a while that does the same as the gravity gun, but only for one that
    /// lies: nobody shall be stuck without the gun.
    pub(crate) fn turn_by_key(&mut self, id: Id, player: &Player) {
        let now = self.now;
        let place = self.objects[&id].place;
        let asked = self.rolling(id).map(|rolling| rolling.asked);
        if is_turned_over(place) && asked.is_some_and(|asked| now == asked + steps(HOLD_TO_RIGHT)) {
            self.push_buggy(id, DVec3::ZERO, player.eyes());
        }
    }

    pub(crate) fn drive_buggy(
        &mut self,
        id: Id,
        boat: &mut Boat,
        (vehicle, wheels): (&Vehicle, &Wheels),
        wheel: Option<Wheel>,
        controls: &Controls,
    ) {
        let object = &self.objects[&id];
        let body = object.body.filter(|body| self.bodies.is_loose(*body));
        let time = self.bodies.pace();
        let mut rolling = boat.rolling.unwrap_or_default();
        let is_ridden = wheel.is_some();
        let wheel = wheel.unwrap_or_default();
        boat.has_gas = wheel.gas != 0.0;
        let wants_boost = is_ridden && controls.is_fast && wheel.gas > 0.0;
        rolling.boost(wants_boost, wheels.boost, self.now);

        let speed = body.map_or(0.0, |body| {
            let nose = self.bodies.place(body).transform_vector3(DVec3::Y);
            self.bodies.velocity(body).dot(nose)
        });
        steer(
            boat,
            vehicle,
            wheels,
            &wheel,
            speed.abs(),
            rolling.is_boosted,
            time,
        );
        let angle = boat.rudder.signum()
            * boat.rudder.abs().powf(wheels.bend)
            * turns_by(wheels, speed.abs(), rolling.is_boosted);
        if let Some(body) = body {
            if wheel.gas != 0.0 {
                self.bodies.wake(body);
            }
            if !self.bodies.is_asleep(body) {
                let brakes = !is_ridden;
                let hops = controls.is_fast && !self.hangs_on_magnet(id);
                self.roll(
                    boat,
                    &mut rolling,
                    (vehicle, wheels),
                    &wheel,
                    (angle, brakes, hops),
                    body,
                );
            }
        }
        rolling.show([0.0; 2], boat.rudder, speed.abs() / wheels.boost[0], wheels);
        boat.rolling = Some(rolling);
    }

    /// All forces on a buggy that is awake, for one step.
    fn roll(
        &mut self,
        boat: &mut Boat,
        rolling: &mut Rolling,
        (vehicle, wheels): (&Vehicle, &Wheels),
        wheel: &Wheel,
        (angle, is_parked, hops): (f64, bool, bool),
        body: Handle,
    ) {
        let time = self.bodies.pace();
        let place = self.bodies.place(body);
        let [right, nose, up] =
            [DVec3::X, DVec3::Y, DVec3::Z].map(|way| place.transform_vector3(way));
        let mass = self.bodies.mass(body);
        let quarter = mass / 4.0;
        let weight = GRAVITY * (1.0 + HEAVIER_ON_GROUND);
        // The spring that is pressed in so far by the weight on the ground, and what stops it nearly at once.
        let spring = weight / PRESSED_IN;
        let damper = SETTLES_BY * spring.sqrt();

        let was_near = rolling.pressed.iter().any(|h| *h > 0.0);
        let mut loads = [0.0; 4];
        let mut touches = [None; 4];
        for n in 0..4 {
            let (travel, radius) = (wheels.travels[n], wheels.radii[n]);
            let top = place.transform_point3(wheels.places[n] + DVec3::Z * travel);
            let floor = self.bodies.first_on_way(body, top, -up * (travel + radius));
            rolling.pressed[n] = 0.0;
            let Some(floor) = floor else {
                continue;
            };
            let pressed = (travel + radius - floor.distance(top)).clamp(0.0, travel);
            let sinks = -self.bodies.velocity_at(body, floor).dot(up);
            let force = quarter * (spring * pressed + damper * sinks);
            loads[n] = force.clamp(0.0, MOST_SPRING * quarter * GRAVITY);
            rolling.pressed[n] = pressed;
            touches[n] = Some(floor);
            self.bodies.press(body, up * loads[n], floor);
        }
        let near = touches.iter().flatten().count();
        let mut velocity = self.bodies.velocity(body);
        let mut spin = self.bodies.spin(body);
        if near > 0 {
            // It presses itself to the ground, so it stays there on bumps, and jumps are not shorter.
            let more = mass * GRAVITY * HEAVIER_ON_GROUND * near as f64 / 4.0;
            self.bodies
                .press(body, -up * more, self.bodies.middle(body));
        }

        let speed = velocity.dot(nose);
        let limit = if rolling.is_boosted {
            wheels.boost[0]
        } else {
            vehicle.top_speed[0]
        };
        // Whoever rolls ahead and wants back brakes first, and the same the other way.
        let brakes = is_parked || wheel.gas * speed < 0.0 && speed.abs() > BOAT_IS_CALM;
        let engine = if brakes || is_turned_over(place) {
            0.0
        } else {
            push(
                speed,
                wheel.gas,
                rolling.is_boosted,
                vehicle.top_speed,
                wheels.boost[0],
            )
        };
        let gravity = DVec3::NEG_Z * GRAVITY;
        let all = loads.iter().sum::<f64>().max(1e-9);
        for n in 0..4 {
            let Some(touch) = touches[n] else {
                continue;
            };
            let is_front = n < 2;
            let turn = if is_front { angle.to_radians() } else { 0.0 };
            let ahead = nose * turn.cos() + right * turn.sin();
            let aside = ahead.cross(up);
            let own = self.bodies.velocity_at(body, touch);
            let share = mass * loads[n] / all;
            // What would stop it in this step: half of it at a time, or it would shake.
            let stops = |way: DVec3| -share * (own.dot(way) / time / 2.0 + gravity.dot(way));
            let is_locked = wheel.brakes && !is_front;
            let rolls = own.dot(ahead);
            let along = if is_locked {
                stops(ahead)
            } else if brakes {
                let most = mass * GRAVITY * BRAKING_GRIP * BRAKES_OF_AXLES[n / 2] / 2.0;
                stops(ahead).clamp(-most, most)
            } else if engine != 0.0 {
                mass * engine * OF_AXLES[n / 2] / 2.0
            } else {
                let slows = if speed.abs() > limit * OVER {
                    AUTOBRAKE
                } else {
                    1.0
                };
                let most = share * ROLLS_OUT * slows;
                -(share * rolls / time / 2.0).clamp(-most, most)
            };
            let across = stops(aside);
            // Its grip is that of its ordinary weight.
            let carries = loads[n] / (1.0 + HEAVIER_ON_GROUND);
            let rubs = if is_locked {
                BRAKING_GRIP
            } else {
                grip(own.dot(aside), own.length())
            };
            let holds = carries * rubs;
            let force = (ahead * along + aside * across).clamp_length_max(holds);
            self.bodies.press(body, force, touch);
            let radius = wheels.radii[n];
            if !is_locked {
                let turned = (rolls * time / radius).to_degrees();
                rolling.turned[n] = wrapped(rolling.turned[n] + turned);
            }
        }
        if wheel.brakes && boat.rudder != 0.0 && (touches[2].is_some() || touches[3].is_some()) {
            // The tail swings out.
            let tail = place.transform_point3((wheels.places[2] + wheels.places[3]) / 2.0);
            let share = (speed.abs() / wheels.paces[0]).min(1.0);
            let force = -right * boat.rudder * mass * SWINGS_OUT * share;
            self.bodies.press(body, force, tail);
        }

        let is_held = wheel.gas != 0.0 && velocity.length() < STRAINS_BELOW && near < 4;
        rolling.strains = if is_held && !is_turned_over(place) {
            rolling.strains + 1
        } else {
            0
        };
        let is_stuck = rolling.strains >= steps(STRAINS_FOR);
        if is_stuck && hops {
            let way = wheel.gas.signum();
            let ahead = nose.with_z(0.0).normalize_or_zero() * way;
            velocity += (DVec3::Z + ahead) * HOPS;
            rolling.strains = 0;
            let from = place.translation;
            if rolling.hops_to != way || rolling.hopped_from.distance(from) > HOPPED_OFF {
                (rolling.hops, rolling.hops_to, rolling.hopped_from) = (0, way, from);
            }
            if rolling.hops == HOPS_IN_VAIN {
                self.tell(PLAYER, Event::Hinted(MOVEMENT.to_owned()));
            }
            rolling.hops += 1;
        } else if rolling.strains == steps(STRAINS_FOR) {
            self.tell(PLAYER, Event::Hinted(TURBO.to_owned()));
        }
        let is_slow = velocity.length() < LIES_BELOW;
        boat.lies = if is_turned_over(place) && is_slow {
            boat.lies + 1
        } else {
            0
        };
        if self.now < rolling.rights_until {
            spin = rolling.rights;
        } else if near == 0 {
            // In the air it does not topple over.
            let turns = up * spin.dot(up);
            spin = turns + (spin - turns) * (-SPINS_OUT * time).exp();
            if was_near && rolling.is_boosted {
                velocity += DVec3::Z * LIFTS_OFF;
            }
        } else if (0.0..LEANS_FROM.to_radians().cos()).contains(&up.z) {
            let leans = nose * up.cross(DVec3::Z).dot(nose).signum();
            spin += leans * LEANS_BACK * time;
        }
        spin = spin.clamp_length_max(SPINS_AT_MOST.to_radians());

        let is_calm = velocity.length() < BOAT_IS_CALM && wheel.gas == 0.0 && wheel.turn == 0.0;
        boat.calm = if is_calm && near > 0 {
            boat.calm + 1
        } else {
            0
        };
        if boat.calm as f64 * time >= BOAT_SLEEPS_AFTER && is_parked {
            boat.calm = 0;
            self.bodies.sleep(body);
        } else {
            self.bodies.set_velocity(body, velocity, spin);
        }
    }
}

/// Moves the wheels in front to where the driver wants them (15.5).
fn steer(
    boat: &mut Boat,
    vehicle: &Vehicle,
    wheels: &Wheels,
    wheel: &Wheel,
    speed: f64,
    is_boosted: bool,
    time: f64,
) {
    let [slow, fast, _] = vehicle.steering;
    let [from, to] = wheels.paces;
    let rate = slow + (fast - slow) * ((speed - from) / (to - from)).clamp(0.0, 1.0);
    let goes_back = wheel.turn == 0.0;
    let times = match () {
        () if is_boosted => TURNS_BOOSTED,
        () if !goes_back && wheel.brakes => BRAKES_TURN,
        () if goes_back && wheel.gas != 0.0 => 2.0,
        () => 1.0,
    };
    let most = rate * times * time;
    boat.rudder += (wheel.turn - boat.rudder).clamp(-most, most);
}

impl Rolling {
    /// What the model shows of all this.
    fn show(&mut self, [yaw, pitch]: [f64; 2], rudder: f64, speed: f64, wheels: &Wheels) {
        let mut now = [0.0; DIALS_OF_BUGGY.len()];
        now[..4].copy_from_slice(&[yaw, pitch, rudder, speed.min(1.0)]);
        for n in 0..4 {
            // At 1 the wheel hangs down.
            now[4 + n] = 1.0 - self.pressed[n] / wheels.travels[n];
            now[8 + n] = self.turned[n];
        }
        self.dials = [self.dials[1], now];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table "Вода" (15.9).
    #[test]
    fn an_engine_that_water_has_killed_starts_above_it_with_gas() {
        let (gas, none) = (Some(1.0), Some(0.0));
        let mut own = Rolling::default();
        assert_eq!(own.stall(gas, false, true, 0), None);
        assert!(!own.is_stalled());
        assert_eq!(own.stall(gas, true, true, 1), Some(STALLS));
        // Above the water again, but the driver gives no gas yet.
        assert_eq!(own.stall(none, false, false, 2), None);
        assert!(own.is_stalled());
        assert_eq!(own.stall(gas, false, false, 3), None);
        assert!(!own.is_stalled());
        // Whoever gets in under water hears that it does not start, and with each press of the key, but only
        // after the last time is over.
        let mut own = Rolling::default();
        assert_eq!(own.stall(none, true, false, 0), Some(COUGHS));
        assert_eq!(own.stall(gas, true, false, 50), None);
        assert_eq!(own.stall(gas, true, false, 200), None);
        assert_eq!(own.stall(none, true, false, 201), None);
        assert_eq!(own.stall(gas, true, false, 202), Some(COUGHS));
        assert!(own.is_stalled());
        // Whoever gets out and in again on dry land drives at once.
        assert_eq!(own.stall(None, true, false, 300), None);
        assert_eq!(own.stall(none, false, false, 301), None);
        assert!(!own.is_stalled());
    }
}
