//! The dropship: it flies like a helicopter, lands where a signal wants it, lets soldiers out of its container and
//! leaves. Nothing hurts it, but an explosion takes the container. `docs/behaviour/helicopter.md`, 8.1 and 13,
//! and `docs/behaviour/enemies.md`, 14.4.
//!
//! What it leaves open is decided here:
//! - It comes down on whoever stands there. The player can walk out of it, as out of a person.
//! - The gun turns up by 30 degrees and down by 90, as the model has it.
//!
//! shortcut: an APC hangs still where the map has put it below the ship. Let it swing when anybody looks for that.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::enemies::is_container;
use headwater_world::keep;

use super::helicopter::{Chopper, FRAME};
use super::police::Does;
use super::{Enemy, Mind};
use crate::Game;
use crate::kit::number;
use crate::object::{Id, Keys, Kind, number as read};
use crate::people::{shortest, standing, yaw_of};
use crate::signals::steps;

pub const CLASS: &str = "npc_combinedropship";

const ROTORS: &str = "NPC_CombineDropship.RotorLoop";
const NEAR_ROTORS: &str = "NPC_CombineDropship.NearRotorLoop";
const WARNS: &str = "NPC_CombineDropship.DescendingWarningLoop";
const ON_GROUND: &str = "NPC_CombineDropship.OnGroundRotorLoop";
const SHOOTS: &str = "NPC_CombineDropship.FireLoop";
pub const SOUNDS: [&str; 5] = [ROTORS, NEAR_ROTORS, WARNS, ON_GROUND, SHOOTS];
const FLIES: [&str; 2] = [ROTORS, NEAR_ROTORS];
const SINKS: [&str; 3] = [ROTORS, NEAR_ROTORS, WARNS];
const SINKS_AND_SHOOTS: [&str; 4] = [ROTORS, NEAR_ROTORS, WARNS, SHOOTS];
const STANDS: [&str; 1] = [ON_GROUND];
const STANDS_AND_SHOOTS: [&str; 2] = [ON_GROUND, SHOOTS];

/// It comes to a place so far above the ground at this speed, and brakes on the last part of that way.
const COMES_ABOVE: f64 = 250.0;
const COMES_WITH: f64 = 500.0;
const BRAKES_FROM: f64 = 300.0;
const SINKS_WITH: f64 = 200.0;
/// Our own: so near to it, and so exactly turned, it begins to come down.
const IS_THERE: f64 = 4.0;
const IS_TURNED: f64 = 2.0;
/// Where the container hangs in its arms, and how deep below that the soldiers land, if the models do not tell it.
const HANGS: DVec3 = DVec3::new(4.0, 0.0, 23.0);
const LANDS_BELOW: f64 = 56.0;

/// Just before the muzzle of its gun, in its own space.
pub const EYES: DVec3 = DVec3::new(180.0, 64.0, 82.0);

/// How long the door takes, and the pause between two soldiers. The movement of one carries him out in this time.
const OPENS: f64 = 1.13;
const CLOSES: f64 = 1.33;
const ONE_BY_ONE: f64 = 1.0;
const JUMPS_OUT: &str = "dropship_deploy";
const JUMPS_FOR: f64 = 2.67;

/// Its gun: to the sides, up and down, in degrees, and so many shots in a second.
const ASIDE: f64 = 60.0;
const UP: f64 = 30.0;
const DOWN: f64 = 90.0;
const SHOTS: f64 = 8.0;
const SPREAD: f64 = 3.0;
/// Our own: how fast it turns, in degrees in a second, and how exactly it points before it shoots.
const GUN_TURNS: f64 = 120.0;
const POINTS_WITHIN: f64 = 5.0;
const DIALS: [&str; 2] = ["weapon_yaw", "weapon_pitch"];
/// From whoever is farther away than this it is safe, if the map names no `GunRange`: all 28 ships of the game have
/// one, 12 of them this.
const USUAL_RANGE: f64 = 2048.0;

/// Our own: the mines fall from below its body, side by side, and no more than that at once.
const DROPS_FROM: DVec3 = DVec3::new(0.0, 0.0, -100.0);
const MINES_APART: f64 = 64.0;
const MOST_MINES: f64 = 8.0;

/// `CrateType` of one that carries soldiers. The others carry things that are not there yet.
const WITH_SOLDIERS: i64 = 1;
/// Bit of `spawnflags`: on the ground it waits for `StopWaitingForDropoff`.
const WAITS: u32 = 32_768;
/// More than it has keys for.
const MOST_SOLDIERS: usize = 6;

/// What it does. All but the first is about its landing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Flies,
    Comes,
    Sinks,
    /// On the ground, until a signal lets it go on.
    Waits,
    /// Until this step the door opens, and closes.
    Opens(u64),
    Closes(u64),
    /// From this step on the next one can leave, or the door closes behind the last one.
    LetsOut(u64),
}
keep!(
    enum Stage {
        Flies,
        Comes,
        Sinks,
        Waits,
        Opens(end),
        Closes(end),
        LetsOut(next),
    }
);

pub struct Dropship {
    pub flight: Chopper,
    stage: Stage,
    container: Option<Id>,
    /// How many are still inside, and how many of them have left.
    inside: usize,
    left: usize,
    waits: bool,
    range: f64,
    /// The gun, a step ago and now: to the left and up.
    aims: [[f64; 2]; 2],
    /// An APC hangs below it.
    has_car: bool,
}
keep!(struct Dropship { flight, stage, container, inside, left, waits, range, aims, has_car });

impl Dropship {
    pub fn new(entity: &Entity) -> Self {
        let has_soldiers = entity.whole("CrateType") == WITH_SOLDIERS;
        let names = (1..=MOST_SOLDIERS).filter(|n| !soldier(entity, *n).is_empty());
        Self {
            flight: Chopper::with_frame(entity, FRAME),
            stage: Stage::Flies,
            container: None,
            inside: if has_soldiers { names.count() } else { 0 },
            left: 0,
            waits: entity.flags() & WAITS != 0,
            range: entity.number("GunRange").unwrap_or(USUAL_RANGE),
            aims: [[0.0; 2]; 2],
            has_car: false,
        }
    }

    /// It is about to land, or on the ground.
    fn is_landing(&self) -> bool {
        !matches!(self.stage, Stage::Flies | Stage::Comes)
    }
}

/// The name of the sample of a soldier, from 1 on.
fn soldier(entity: &Entity, number: usize) -> String {
    match number {
        1 => entity.name("NPCTemplate"),
        _ => entity.name(&format!("NPCTemplate{number}")),
    }
}

impl Game {
    pub(crate) fn is_container(&self, id: Id) -> bool {
        let object = self.objects.get(&id);
        object.is_some_and(|own| is_container(&self.entities[own.entity]))
    }

    /// Whether the map keeps the ship of this container whole: the gate of the roof on `d3_c17_11` waits for its
    /// soldiers (`docs/behaviour/way-city.md`, 3.13).
    pub(crate) fn is_kept_whole(&self, container: Id) -> bool {
        let ship = self.objects[&container].parent.map(|(ship, _)| ship);
        let ship = ship.and_then(|ship| self.objects.get(&ship));
        ship.is_some_and(|ship| self.entities[ship.entity].is_on("invulnerable"))
    }

    /// How the gun of a container is turned.
    pub(crate) fn dials_of_container(
        &self,
        id: Id,
        share: f64,
    ) -> Option<Vec<(&'static str, f64)>> {
        let parent = self.objects.get(&id)?.parent?.0;
        let Kind::Enemy(enemy) = &self.objects.get(&parent)?.kind else {
            return None;
        };
        let Mind::Dropship(ship) = &enemy.mind else {
            return None;
        };
        let [before, now] = ship.aims;
        let turned = |n: usize| before[n] + (now[n] - before[n]) * share;
        Some(vec![(DIALS[0], turned(0)), (DIALS[1], turned(1))])
    }

    pub(super) fn tell_dropship(
        &mut self,
        id: Id,
        ship: &mut Dropship,
        input: &str,
        parameter: &str,
    ) -> bool {
        match input {
            "landtakecrate" => {
                let count = read(parameter).unwrap_or_default().max(0.0) as usize;
                ship.inside = ship.inside.min(count);
                if ship.container.is_some() && ship.stage == Stage::Flies {
                    ship.stage = Stage::Comes;
                }
            }
            "stopwaitingfordropoff" => ship.waits = false,
            "setgunrange" => ship.range = read(parameter).unwrap_or(ship.range),
            "dropmines" => {
                let count = read(parameter).unwrap_or(1.0).clamp(0.0, MOST_MINES) as usize;
                let place = self.objects[&id].place;
                for n in 0..count {
                    let aside = MINES_APART * (n as f64 - (count as f64 - 1.0) / 2.0);
                    let from = place.transform_point3(DROPS_FROM + DVec3::Y * aside);
                    self.drop_roller(from, ship.flight.velocity);
                }
            }
            "dropapc" => {
                if let Some(car) = self.car_below(id).filter(|_| ship.has_car) {
                    self.take_off(car);
                    self.let_apc_fall(car);
                }
                ship.has_car = false;
            }
            _ => return self.tell_chopper(id, &mut ship.flight, input, parameter),
        }
        true
    }

    /// One step of it.
    pub(super) fn fly_dropship(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        ship: &mut Dropship,
        player: &Player,
    ) {
        ship.aims[0] = ship.aims[1];
        if enemy.shows.is_empty() {
            self.load_container(id, enemy, ship);
            self.take_first_route(id, &mut ship.flight);
            if let Some(car) = self.car_below(id) {
                ship.has_car = self.attach(car, id);
            }
        }
        if ship
            .container
            .is_some_and(|own| !self.objects.contains_key(&own))
        {
            self.lose_container(id, enemy, ship);
        }
        if !ship.flight.is_awake {
            return;
        }
        match ship.stage {
            Stage::Flies => {
                self.follow_route(id, &mut ship.flight, None);
                self.move_chopper(id, enemy, &mut ship.flight, (None, player));
            }
            _ => self.land_dropship(id, ship),
        }
        self.let_player_out_of(id, ship, player);
        let is_shooting = ship.is_landing() && self.defend_door(id, enemy, ship, player);
        let sounds: &'static [&'static str] = match (ship.stage, is_shooting) {
            _ if ship.flight.is_silent => &[],
            (Stage::Flies | Stage::Comes, _) => &FLIES,
            (Stage::Sinks, false) => &SINKS,
            (Stage::Sinks, true) => &SINKS_AND_SHOOTS,
            (_, false) => &STANDS,
            (_, true) => &STANDS_AND_SHOOTS,
        };
        self.hum(id, enemy, sounds);
    }

    /// The APC that the map hangs below this one.
    fn car_below(&self, id: Id) -> Option<Id> {
        let name = self.entities[self.objects[&id].entity].name("apcvehiclename");
        let car = self
            .find(&name)
            .first()
            .copied()
            .filter(|_| !name.is_empty());
        car.filter(|car| self.apcs.contains_key(car))
    }

    // The container.

    /// It takes its container into its arms, if it has one.
    fn load_container(&mut self, id: Id, enemy: &mut Enemy, ship: &mut Dropship) {
        let has_one = self.entities[self.objects[&id].entity].whole("CrateType") == WITH_SOLDIERS;
        let place = self.objects[&id].place;
        let entities = self.entities.clone();
        let number = entities.iter().position(is_container).filter(|_| has_one);
        self.show_anew(enemy, if has_one { "cargo_idle" } else { "idle" });
        let Some(number) = number else {
            return;
        };
        let body = self.timing.bodies.get(&self.objects[&id].entity);
        let point = body.and_then(|body| body.point("cargo_anim", DAffine3::IDENTITY, 0.0, None));
        // shortcut: it does not follow the small movements of the arms. Hang it on the point when that is seen.
        let hangs = point.map_or(HANGS, |point| point.translation);
        let there = place * DAffine3::from_translation(hangs);
        let container = self.create(number, &entities[number], there);
        self.sort_out(&[container]);
        self.attach(container, id);
        ship.container = Some(container);
    }

    /// Something has blown it up. Then all who were still inside count as dead for the map.
    fn lose_container(&mut self, id: Id, enemy: &mut Enemy, ship: &mut Dropship) {
        ship.container = None;
        self.show_anew(enemy, "idle");
        let inside = std::mem::take(&mut ship.inside);
        if inside > 0 {
            self.fire(id, "OnCrateShotDownBeforeDropoff", &inside.to_string(), id);
        } else if ship.is_landing() {
            self.fire(id, "OnFinishedDropoff", "", id);
        }
        ship.stage = Stage::Flies;
    }

    /// A point of the container, or this place in its space if the model has none of that name.
    fn point_of_container(&self, container: Id, name: &str, usual: DVec3) -> DAffine3 {
        let object = &self.objects[&container];
        let body = self.timing.bodies.get(&object.entity);
        let point = body.and_then(|body| body.point(name, object.place, 0.0, None));
        point.unwrap_or(object.place * DAffine3::from_translation(usual))
    }

    // The landing.

    fn land_dropship(&mut self, id: Id, ship: &mut Dropship) {
        let own = &self.entities[self.objects[&id].entity];
        let target = self.find(&own.name("LandTarget")).first().copied();
        let (Some(target), Some(container)) = (target, ship.container) else {
            ship.stage = Stage::Flies;
            return;
        };
        let target = self.objects[&target].place;
        let hangs =
            self.objects[&container].place.translation - self.objects[&id].place.translation;
        let ground = target.translation + DVec3::Z * (LANDS_BELOW - hangs.z);
        match ship.stage {
            Stage::Flies => {}
            Stage::Comes => {
                let goal = ground + DVec3::Z * COMES_ABOVE;
                if self.glide(id, ship, goal, yaw_of(&target)) {
                    ship.stage = Stage::Sinks;
                }
            }
            Stage::Sinks => {
                let mut place = self.objects[&id].place;
                let left = place.translation.z - ground.z;
                let step = (SINKS_WITH * TICK.as_secs_f64()).min(left.max(0.0));
                ship.flight.velocity = DVec3::NEG_Z * step / TICK.as_secs_f64();
                place.translation.z -= step;
                self.shift(id, place);
                if left <= step {
                    ship.flight.velocity = DVec3::ZERO;
                    ship.stage = Stage::Waits;
                }
            }
            Stage::Waits if ship.waits => {}
            Stage::Waits => {
                self.act_like(container, "open");
                ship.stage = Stage::Opens(self.now + self.length_of(container, "open", OPENS));
            }
            Stage::Opens(end) if self.now >= end => ship.stage = Stage::LetsOut(self.now),
            Stage::LetsOut(next) if self.now >= next => {
                if ship.inside > 0 {
                    if self.let_soldier_out(id, ship, container) {
                        ship.inside -= 1;
                        ship.left += 1;
                    }
                    // The last one has to be out before it closes.
                    let pause = if ship.inside > 0 {
                        ONE_BY_ONE
                    } else {
                        JUMPS_FOR
                    };
                    ship.stage = Stage::LetsOut(self.now + steps(pause));
                } else {
                    self.act_like(container, "close");
                    let time = self.length_of(container, "close", CLOSES);
                    ship.stage = Stage::Closes(self.now + time);
                }
            }
            Stage::Closes(end) if self.now >= end => {
                ship.stage = Stage::Flies;
                self.fire(id, "OnFinishedDropoff", "", id);
            }
            Stage::Opens(_) | Stage::LetsOut(_) | Stage::Closes(_) => {}
        }
    }

    /// Flies straight to a place and turns there. Returns whether that is done.
    fn glide(&mut self, id: Id, ship: &mut Dropship, goal: DVec3, yaw: f64) -> bool {
        let time = TICK.as_secs_f64();
        let place = self.objects[&id].place;
        let way = goal - place.translation;
        let far = way.length();
        let brakes = COMES_WITH * COMES_WITH / (2.0 * BRAKES_FROM);
        let speed = COMES_WITH.min((2.0 * brakes * far).sqrt());
        let flight = &mut ship.flight;
        let change = way.normalize_or_zero() * speed - flight.velocity;
        flight.velocity += change.clamp_length_max(FRAME.gains * time);
        let before = yaw_of(&place);
        let looks = if far > BRAKES_FROM {
            way.truncate().to_angle().to_degrees()
        } else {
            yaw
        };
        let most = FRAME.turns * time;
        let turned = before + shortest(looks - before).clamp(-most, most);
        if far < IS_THERE && shortest(yaw - turned).abs() < IS_TURNED {
            flight.velocity = DVec3::ZERO;
            self.shift(id, standing(yaw, goal));
            return true;
        }
        // It does not swing past the place at the end.
        let step = (flight.velocity * time).clamp_length_max(far);
        self.shift(id, standing(turned, place.translation + step));
        false
    }

    /// One soldier jumps out. Returns `false` if there are too many people already.
    fn let_soldier_out(&mut self, id: Id, ship: &Dropship, container: Id) -> bool {
        let entities = self.entities.clone();
        let own = &entities[self.objects[&id].entity];
        let number = ship.left + 1;
        let name = soldier(own, number);
        let Some(sample) = entities
            .iter()
            .position(|own| own.name("targetname") == name)
        else {
            // The map counts him all the same.
            self.note_once(id, &format!("has no soldier {name}"));
            return true;
        };
        let door =
            self.point_of_container(container, "deploy_start", DVec3::new(-30.0, 0.0, -37.0));
        let place = standing(yaw_of(&self.objects[&id].place), door.translation);
        let Some(soldier) = self.copy_of(sample, place) else {
            return false;
        };
        let dustoff = self
            .find(&own.name(&format!("Dustoff{number}")))
            .first()
            .copied();
        let dustoff = dustoff.map(|point| self.objects[&point].place.translation);
        self.with_kind(soldier, |game, kind| {
            let Kind::Enemy(enemy) = kind else {
                return;
            };
            game.show_anew(enemy, JUMPS_OUT);
            let end = game.now + game.length_of(soldier, JUMPS_OUT, JUMPS_FOR);
            if let Mind::Police(officer) = &mut enemy.mind {
                (officer.does, officer.ends) = (Does::Leaps, end);
            }
            if let Some(dustoff) = dustoff {
                enemy.senses.follow(dustoff, end);
            }
        });
        true
    }

    /// It does not care who stands where it comes down.
    fn let_player_out_of(&mut self, id: Id, ship: &Dropship, player: &Player) {
        if player.is_apart() {
            return;
        }
        for id in [Some(id), ship.container].into_iter().flatten() {
            if let Some(mover) = self.objects.get(&id).and_then(|own| own.mover)
                && self.world.is_solid(mover)
                && (self.world)
                    .meet(mover, player.body(), player.feet(), DVec3::ZERO)
                    .is_some()
            {
                self.give_way(id, mover);
            }
        }
    }

    // The gun.

    /// The gun of the container keeps everybody away from the door. Returns whether it shoots.
    fn defend_door(&mut self, id: Id, enemy: &Enemy, ship: &mut Dropship, player: &Player) -> bool {
        let Some(container) = ship.container else {
            return false;
        };
        let gun = self.point_of_container(container, "gun_base", DVec3::new(125.0, 64.0, 59.0));
        let foe = enemy.senses.foe.filter(|foe| foe.is_seen);
        let prey = foe.map(|foe| {
            let [min, max] = self.box_around(foe.id, player);
            min.midpoint(max)
        });
        let prey = prey.filter(|prey| prey.distance(gun.translation) < ship.range);
        let own = self.objects[&container].place;
        let wanted = prey.map(|prey| {
            let way = own.inverse().transform_vector3(prey - gun.translation);
            let up = way.z.atan2(way.truncate().length());
            [way.y.atan2(way.x), up].map(f64::to_degrees)
        });
        let most = GUN_TURNS * TICK.as_secs_f64();
        let limits = [[-ASIDE, ASIDE], [-DOWN, UP]];
        for ((aim, wanted), [least, last]) in ship.aims[1]
            .iter_mut()
            .zip(wanted.unwrap_or_default())
            .zip(limits)
        {
            *aim += (wanted.clamp(least, last) - *aim).clamp(-most, most);
        }
        let Some((prey, wanted)) = prey.zip(wanted) else {
            return false;
        };
        let is_off = |n: usize| (wanted[n] - ship.aims[1][n]).abs() > POINTS_WITHIN;
        if is_off(0) || is_off(1) {
            return false;
        }
        let way = prey - gun.translation;
        let muzzle = gun.translation + way.normalize_or_zero() * 46.0;
        if !self.without(container, |game| game.is_clear_for_bullets(muzzle, prey)) {
            return false;
        }
        let shots = |step: u64| (crate::seconds(step) * SHOTS) as u64;
        if shots(self.now) > shots(self.now - 1) {
            let now = crate::seconds(self.now);
            if let Some(object) = self.objects.get_mut(&container) {
                object.told.shot = Some(now);
            }
            let amount = number(&self.arms.skill, "sk_npc_dmg_dropship");
            let way = self.scatter(way, SPREAD);
            self.without(container, |game| {
                game.fly_bullet(id, enemy, [muzzle, way], amount, player);
            });
        }
        true
    }
}
