//! What hurts a helicopter, what one sees of that, and how it ends; and the bombs that it drops in a flock.
//! `docs/behaviour/helicopter.md`, sections 3.2, 4 and 5.3.

use glam::{DAffine3, DQuat, DVec3};
use headwater_movement::{PLACEHOLDERS, Player, TICK};
use headwater_world::enemies::HELICOPTER_PIECES;
use headwater_world::keep;
use headwater_world::particles::{self, Source};

use super::helicopter::{Chopper, Manner};
use super::leading::BOMBS_WITHIN;
use super::{Enemy, Mind};
use crate::damage::{Blow, harm};
use crate::grenades::Charge;
use crate::object::{Id, Kind};
use crate::people::yaw_of;
use crate::signals::steps;
use crate::weapons::BULLET;
use crate::{Game, seconds};

const ALARM: &str = "NPC_AttackHelicopter.BadlyDamagedAlert";
const FALLS: &str = "NPC_AttackHelicopter.CrashingAlarm1";
const CRASHES: &str = "NPC_AttackHelicopter.Crash";
const FLOCK: &str = "NPC_AttackHelicopter.MegabombAlert";
pub const SOUNDS: [&str; 4] = [ALARM, FALLS, CRASHES, FLOCK];

/// It burns at these points of its model once it has no more than this share of its health, and they are here
/// if the model does not name them.
const BURNS_AT: [(f64, &str); 5] = [
    (0.80, "damage0"),
    (0.65, "damage1"),
    (0.50, "damage2"),
    (0.35, "damage3"),
    (0.20, "damage4"),
];
/// Added to its number for the fire at each of them: other fires have smaller numbers.
const BURNS: u64 = 2 << 32;
/// With the last of them its alarm is heard so often.
const ALARM_EVERY: f64 = 5.0;

/// How something ends that flies: so many seconds later at the latest, on its belly so far below its middle, and with
/// these sounds and pieces.
pub struct Fall {
    pub lasts: f64,
    pub belly: f64,
    pub crashes: &'static str,
    pub pieces: &'static [&'static str],
    /// Whether they burn.
    pub burns: bool,
    /// What its explosion does to the player at most.
    pub harm: f64,
    /// The output for that, if it has one.
    pub tells: &'static str,
}

pub const FALL: Fall = Fall {
    lasts: 3.0,
    belly: 97.0,
    crashes: CRASHES,
    pieces: &HELICOPTER_PIECES,
    burns: true,
    // Like one of its bombs.
    harm: 30.0,
    tells: "",
};
/// It does not come down so near to the player.
const FALLS_BESIDE: f64 = 512.0;
/// Degrees in a second that it turns around itself then. Our own: once in its three seconds and a half more.
const SPINS: f64 = 180.0;
/// How far its explosion reaches.
const CRASH_REACH: f64 = 275.0;
/// How fast its pieces fly apart. Our own: they come down within 300 units.
const PIECES_FLY: f64 = 250.0;
const PIECES_LIE: f64 = 30.0;

/// A flock: so many bombs within so many seconds, after a siren of this length, and no other one so soon.
const FLOCK_COUNT: u32 = 24;
const FLOCK_TIME: f64 = 3.0;
const SIREN: f64 = 3.27;
const FLOCK_EVERY: f64 = 25.0;
/// They fly aside with up to this speed: so they cover wherever a boat can turn until they are down.
const FLOCK_SPREADS: f64 = 370.0;

#[derive(Default)]
pub struct Harm {
    /// How much of its health is left, in hundredths, and who has done that, if the map does not know it yet.
    untold: Option<(f64, Id)>,
    /// From this step on its alarm is heard again.
    alarms: u64,
    /// In which step it has begun to fall.
    pub falls: Option<u64>,
    /// From this step on it can drop a flock, since when it does, and how many are left.
    flocks: u64,
    flock: Option<(u64, u32)>,
}
keep!(struct Harm { untold, alarms, falls, flocks, flock });

impl Game {
    /// Whether a blow does anything to it.
    pub(super) fn hurts_chopper(chopper: &Chopper, blow: Blow) -> bool {
        // Everything else only strikes sparks from it.
        blow.kind & harm::BOAT_GUN != 0
            && !chopper.is_indestructible
            && chopper.harm.falls.is_none()
    }

    /// A blow has left it this share of its health. Returns whether it goes down: then the map hears only of that, at
    /// once and not when it is on the ground.
    pub(super) fn feel_chopper(&mut self, id: Id, enemy: &mut Enemy, share: f64, by: Id) -> bool {
        let Mind::Helicopter(chopper) = &mut enemy.mind else {
            return false;
        };
        if share > 0.0 {
            chopper.harm.untold = Some((100.0 * share, by));
            return false;
        }
        chopper.harm.untold = None;
        chopper.harm.falls = Some(self.now);
        self.utter(id, FALLS);
        for output in ["OnShotDown", "OnDeath"] {
            self.fire(id, output, "", by);
        }
        true
    }

    /// The map hears of its health once in a step, however many bullets have hit.
    pub(super) fn tell_of_wounds(&mut self, id: Id, chopper: &mut Chopper) {
        if let Some((left, by)) = chopper.harm.untold.take() {
            self.fire(id, "OnHealthChanged", &left.to_string(), by);
        }
    }

    /// Where it burns, for the pictures.
    pub(crate) fn burning_parts(&self) -> impl Iterator<Item = Source<'static>> {
        self.people.iter().flat_map(|id| {
            let object = &self.objects[id];
            let Kind::Enemy(enemy) = &object.kind else {
                return Vec::new();
            };
            if let Mind::Gunship(gunship) = &enemy.mind {
                return self.exhausts_of(*id, gunship);
            }
            let Mind::Helicopter(chopper) = &enemy.mind else {
                return Vec::new();
            };
            if let Some(since) = chopper.harm.falls {
                let last = BURNS_AT[4].1;
                return self.fires_at(*id, [last].into_iter(), (particles::ENGINE, since));
            }
            let share = self.health_of(enemy) / self.full_health(enemy);
            let burns = BURNS_AT.iter().filter(|(least, _)| share <= *least);
            // shortcut: nobody keeps when they began, so after loading they grow again. It takes less than
            // a second.
            let fire = (particles::THING, self.now);
            self.fires_at(*id, burns.map(|(_, name)| *name), fire)
        })
    }

    /// A fire at each of these points of somebody's model, since this step. More points come at the end.
    pub(super) fn fires_at<'a>(
        &self,
        id: Id,
        points: impl Iterator<Item = &'a str>,
        (effect, since): (&'static str, u64),
    ) -> Vec<Source<'static>> {
        let object = &self.objects[&id];
        let body = self.timing.bodies.get(&object.entity);
        let fires = points.zip(1..).filter_map(|(name, number)| {
            let point = body?.point(name, object.place, 0.0, None)?;
            let place = DAffine3::from_translation(point.translation);
            Some(Source {
                id: (BURNS * number) | u64::from(id),
                ..Source::new(effect, place, seconds(since))
            })
        });
        fires.collect()
    }

    /// Its alarm, and the flock of bombs with `StartBullrushBehavior`.
    pub(super) fn warn_of_chopper(
        &mut self,
        id: Id,
        enemy: &Enemy,
        chopper: &mut Chopper,
        prey: Option<DVec3>,
    ) {
        let share = self.health_of(enemy) / self.full_health(enemy);
        if share <= BURNS_AT[4].0 && self.now >= chopper.harm.alarms {
            chopper.harm.alarms = self.now + steps(ALARM_EVERY);
            self.utter(id, ALARM);
        }
        // Our own: only if it is near them then, or they would hear the siren for nothing.
        let later = SIREN + FLOCK_TIME / 2.0;
        let place = self.objects[&id].place.translation + chopper.velocity * later;
        let comes = prey.is_some_and(|prey| (place - prey).truncate().length() < BOMBS_WITHIN);
        let is_hunting = chopper.manner == Manner::Rushes && comes;
        if is_hunting && chopper.harm.flock.is_none() && self.now >= chopper.harm.flocks {
            chopper.harm.flocks = self.now + steps(FLOCK_EVERY);
            chopper.harm.flock = Some((self.now + steps(SIREN), FLOCK_COUNT));
            self.utter(id, FLOCK);
        }
        let Some((next, left)) = chopper.harm.flock.filter(|own| self.now >= own.0) else {
            return;
        };
        let every = steps(FLOCK_TIME / f64::from(FLOCK_COUNT));
        chopper.harm.flock = (left > 1).then_some((next + every, left - 1));
        let turn = self.random() * std::f64::consts::TAU;
        let aside = DVec3::new(turn.cos(), turn.sin(), 0.0) * FLOCK_SPREADS * self.random();
        self.drop_bomb(id, chopper.velocity + aside);
    }

    /// One step of its fall.
    pub(super) fn fall_down(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        chopper: &mut Chopper,
        (fall, since): (&Fall, u64),
        player: &Player,
    ) {
        self.hum(id, enemy, &[]);
        chopper.dials[0] = chopper.dials[1];
        let time = TICK.as_secs_f64();
        let place = self.objects[&id].place;
        chopper.velocity.z -= PLACEHOLDERS.gravity / 2.0 * time;
        let way = (player.feet() - place.translation).truncate();
        let towards = way.normalize_or_zero().extend(0.0);
        let speed = chopper.velocity.dot(towards);
        // As far as it can still get.
        if speed > 0.0 && way.length() - speed * fall.lasts < FALLS_BESIDE {
            chopper.velocity -= towards * speed;
        }
        let step = chopper.velocity * time;
        let there = place.translation + step;
        let below = step + DVec3::NEG_Z * fall.belly;
        let has_met = self.without(id, |game| {
            game.trace(BULLET, place.translation, below).is_some()
        });
        let is_wet = self.water_at(there - DVec3::Z * fall.belly).is_some();
        let is_over = self.now >= since + steps(fall.lasts);
        if has_met || is_wet || is_over {
            self.crash_down(id, fall, player);
            return;
        }
        let yaw = (yaw_of(&place) + SPINS * time).to_radians();
        let turn =
            DQuat::from_rotation_z(yaw) * DQuat::from_rotation_y(chopper.lean[0].to_radians());
        let there = DAffine3::from_rotation_translation(turn, there);
        if !self.shift_past(id, there, player) {
            self.crash_down(id, fall, player);
        }
    }

    pub(super) fn crash_down(&mut self, id: Id, fall: &Fall, player: &Player) {
        let place = self.objects[&id].place;
        if !fall.tells.is_empty() {
            self.fire(id, fall.tells, "", id);
        }
        self.remove(id, false);
        let charge = Charge {
            amount: fall.harm,
            radius: CRASH_REACH,
            by: id,
            without: 0,
            kind: harm::BLAST,
        };
        self.explode(place.translation, charge, fall.crashes, player);
        for piece in self.throw_pieces(fall.pieces, place, PIECES_FLY, PIECES_LIE) {
            if fall.burns {
                self.burn_piece(piece);
            }
        }
    }

    /// What is left of somebody flies apart, up to so fast, and is gone after so many seconds.
    pub(super) fn throw_pieces(
        &mut self,
        models: &[&str],
        place: DAffine3,
        speed: f64,
        time: f64,
    ) -> Vec<Id> {
        let mut pieces = Vec::new();
        for model in models {
            let Some(piece) = self.make_marked(model, place) else {
                continue;
            };
            let turn = self.random() * std::f64::consts::TAU;
            let away = DVec3::new(turn.cos(), turn.sin(), 1.0) * speed * self.random();
            if let Some(body) = self.objects[&piece].body {
                self.bodies.set_velocity(body, away, DVec3::ZERO);
            }
            self.debris.insert(piece, self.now + steps(time));
            pieces.push(piece);
        }
        pieces
    }
}
