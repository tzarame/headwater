//! The turret on three legs: a thing that falls over, can be carried away and set up again, and that shoots at
//! whom it hates while it stands. `docs/behaviour/helicopter.md`, section 14. Those of the floor, which a lift
//! brings up, and of the ceiling are the same without the legs: section 16.
//!
//! What it leaves open is decided here:
//! - Its barrel turns as fast as the gun of a dropship, and spreads like those of the bunkers.
//! - Bit 128 halves the time after which it gives up.
//! - One that is off, or has no rounds, falls over without shooting.
//! - `OnDeploy` comes whenever it opens, and when it stands again after a fall.
//! - One of the floor points anywhere within its cone: its model has no barrel that turns.
//! - Map signals of the hands name the turret as their activator: maps switch `!activator` on by them.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::enemies::{CEILING_TURRET, FLOOR_TURRET, GROUND_TURRET};
use headwater_world::keep;

use super::{Enemy, breed, crosses};
use crate::damage::{Blow, harm};
use crate::grenades::{Charge, EXPLODES};
use crate::kit::number;
use crate::object::{Id, NOBODY, Object, PLAYER, number as read};
use crate::people::{shortest, standing, yaw_of};
use crate::signals::steps;
use crate::{Event, Game};

const SHOOTS: &str = "NPC_FloorTurret.ShotSounds";
const DEPLOYS: &str = "NPC_FloorTurret.Deploy";
const RETIRES: &str = "NPC_FloorTurret.Retire";
const ALARM: &str = "NPC_FloorTurret.Alarm";
const DIES: &str = "NPC_FloorTurret.Die";
pub const ALERT: &str = "NPC_FloorTurret.Alert";
pub const SOUNDS: [&str; 5] = [SHOOTS, DEPLOYS, RETIRES, ALARM, DIES];

/// How far it sees.
pub const SEES: f64 = 1400.0;
const TURNS: f64 = 120.0;
/// It shoots when it points as near to its aim as this, so many times in a second.
const POINTS_WITHIN: f64 = 5.0;
const SHOTS: f64 = 15.0;
const HARM: f64 = 3.0;
/// A run of 389 units from cover to cover, seen from as far as it sees, costs one large health kit.
const SPREAD: f64 = 2.0;
/// So long it goes on when it sees nobody any more.
const PERSISTS: f64 = 3.0;
/// How long its movements take if the model does not tell.
const MOVES: f64 = 0.33;

/// It falls if it leans farther than this, and shoots wherever it points for so long. Set up again it leans less
/// than this for so long.
const FALLS_FROM: f64 = 45.0;
const SHOOTS_FALLING: f64 = 1.5;
const STANDS_WITHIN: f64 = 15.0;
const STANDS_AFTER: f64 = 0.5;
/// From the hands it gets down to a floor that is no farther below it, unless it is thrown.
const REACHES_FLOOR: f64 = 64.0;
const IS_THROWN: f64 = 100.0;
/// An explosion that is nearer throws it over. Our own: how fast it turns then, twice what it needs to get over its
/// edge, and how fast it flies.
const BLAST_THROWS: f64 = 150.0;
const TOPPLES: f64 = 4.0;
const SLIDES: f64 = 80.0;

/// One of the floor works while it is so much higher than at the start: its lift goes up by 32, and from 27.3 on its
/// eyes are above the floor (`docs/behaviour/helicopter.md`, 16.1).
const IS_RAISED: f64 = 28.0;
/// It tells that nobody is there after so long: somebody has to hide, get a grenade ready and roll it into the pit
/// before the lid shuts. And so much ends it.
const IS_CLEAR: f64 = 4.0;
const HEALTH: f64 = 100.0;

/// Bits of `spawnflags`.
const IS_OFF: u32 = 64;
const GIVES_UP: u32 = 128;
const IS_EMPTY: u32 = 256;
const IS_FRIEND: u32 = 512;

/// On what it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mount {
    Legs,
    Floor,
    Ceiling,
}
keep!(
    enum Mount {
        Legs,
        Floor,
        Ceiling,
    }
);

impl Mount {
    pub fn of(class: &str) -> Option<Self> {
        match class {
            FLOOR_TURRET => Some(Self::Legs),
            GROUND_TURRET => Some(Self::Floor),
            CEILING_TURRET => Some(Self::Ceiling),
            _ => None,
        }
    }

    /// How far its barrel gets to the sides, and up and down, in degrees. It sees as far to the sides.
    pub fn turns(self) -> [f64; 2] {
        match self {
            Self::Legs => [60.0, 15.0],
            Self::Floor => [60.0, 60.0],
            Self::Ceiling => [180.0, 90.0],
        }
    }

    /// Its eyes, and so far ahead of them its muzzle.
    fn eyes(self) -> (DVec3, f64) {
        match self {
            Self::Legs => (DVec3::new(9.0, 5.0, 52.0), 15.0),
            Self::Floor => (DVec3::new(16.0, 2.0, -19.0), 8.0),
            Self::Ceiling => (DVec3::new(0.0, 0.0, -65.0), 34.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    /// Closed, it only looks.
    Waits,
    Opens(u64),
    Shoots,
    Closes(u64),
    /// Until this step it shoots on its way to the floor.
    Falls(u64),
    Lies,
}
keep!(
    enum Does {
        Waits,
        Opens(end),
        Shoots,
        Closes(end),
        Falls(end),
        Lies,
    }
);

pub struct Turret {
    mount: Mount,
    /// Its senses are those of all enemies.
    enemy: Enemy,
    does: Does,
    is_on: bool,
    is_empty: bool,
    is_held: bool,
    /// Since when it stands upright.
    upright: u64,
    /// It has seen a foe in this step.
    seen: u64,
    /// To the left and up, in degrees, a step ago and now.
    aims: [[f64; 2]; 2],
    is_firing: bool,
    /// `SelfDestruct`.
    ends: bool,
    /// One of the floor has told that nobody is there.
    is_clear: bool,
    /// A friend of the player has warned of it since it stands.
    is_told: bool,
}
keep!(struct Turret {
    mount, enemy, does, is_on, is_empty, is_held, upright, seen, aims, is_firing, ends, is_clear, is_told,
});

/// How far its lift has brought one up.
fn rise_of(object: &Object) -> f64 {
    object.place.translation.z - object.start.translation.z
}

impl Turret {
    /// `None` for all other classes.
    pub fn new(class: &str, entity: &Entity, place: DAffine3) -> Option<Self> {
        let mount = Mount::of(class)?;
        let enemy = Enemy::new(breed(class)?, entity, place);
        Some(Self {
            mount,
            does: Does::Waits,
            is_on: enemy.flags & IS_OFF == 0,
            is_empty: enemy.flags & IS_EMPTY != 0,
            is_held: false,
            upright: 0,
            seen: 0,
            aims: [[0.0; 2]; 2],
            is_firing: false,
            ends: false,
            is_clear: false,
            is_told: false,
            enemy,
        })
    }

    /// Whether it would shoot at whom it sees.
    fn works(&self, object: &Object) -> bool {
        let is_down = matches!(self.does, Does::Falls(_) | Does::Lies);
        let is_below = self.mount == Mount::Floor && rise_of(object) < IS_RAISED;
        self.is_on && !self.is_held && !is_down && !is_below
    }

    fn persists(&self) -> f64 {
        let is_short = self.enemy.flags & GIVES_UP != 0;
        if is_short { PERSISTS / 2.0 } else { PERSISTS }
    }

    pub fn is_of_floor(&self) -> bool {
        self.mount == Mount::Floor
    }

    pub fn dials(&self, share: f64) -> Vec<(&'static str, f64)> {
        if self.mount == Mount::Floor {
            return Vec::new();
        }
        let [before, now] = self.aims;
        let [left, up] = [0, 1].map(|n| before[n] + shortest(now[n] - before[n]) * share);
        vec![("aim_yaw", left), ("aim_pitch", -up)]
    }
}

impl Game {
    pub(crate) fn tell_turret(&mut self, id: Id, input: &str, parameter: &str) -> bool {
        let Some(turret) = self.turrets.get_mut(&id) else {
            return false;
        };
        match input {
            "enable" | "turnon" => turret.is_on = true,
            "disable" | "turnoff" => turret.is_on = false,
            "toggle" => turret.is_on = !turret.is_on,
            "depleteammo" => turret.is_empty = true,
            "restoreammo" => turret.is_empty = false,
            "selfdestruct" => turret.ends = true,
            "setrelationship" => self.relate(id, parameter),
            "sethealth" if turret.mount == Mount::Floor => {
                turret.enemy.health = read(parameter);
            }
            _ => return false,
        }
        true
    }

    /// Whether anybody has to fear it, and can do something about it.
    pub(super) fn is_turret_up(&self, id: Id) -> bool {
        let is_up = |own: &Turret| own.mount != Mount::Ceiling && own.works(&self.objects[&id]);
        self.turrets.get(&id).is_some_and(is_up)
    }

    /// Those that would shoot at a friend of the player.
    pub(super) fn turrets_against(&self, friend: Id) -> Vec<Id> {
        let works = self.turrets.iter().filter(|(id, own)| {
            let object = self.objects.get(id);
            object.is_some_and(|object| own.works(object))
        });
        let ids = works.map(|(id, _)| *id);
        ids.filter(|id| !self.spares(*id, friend)).collect()
    }

    /// Whether one of these would see somebody who stands there.
    pub(super) fn is_under(&mut self, turrets: &[Id], breed: &super::Breed, feet: DVec3) -> bool {
        let eyes = feet + DVec3::Z * breed.eyes;
        let chest = feet + DVec3::Z * breed.body.height / 2.0;
        turrets.iter().any(|id| {
            let Some(turret) = self.turrets.remove(id) else {
                return false;
            };
            let sees = self.without(*id, |game| game.sees(*id, &turret.enemy, eyes, chest));
            self.turrets.insert(*id, turret);
            sees
        })
    }

    /// Whether somebody has to warn of one of these.
    pub(super) fn tell_of_turrets(&mut self, seen: &[Id]) -> bool {
        let mut is_new = false;
        for id in seen {
            if let Some(turret) = self.turrets.get_mut(id) {
                is_new |= !std::mem::replace(&mut turret.is_told, true);
            }
        }
        is_new
    }

    /// Bullets do nothing to it. An explosion beside it, claws and clubs throw it over.
    pub(crate) fn hurt_turret(&mut self, id: Id, blow: Blow) {
        let Some(from) = blow.from else {
            return;
        };
        match self.turrets.get_mut(&id) {
            Some(turret) if turret.mount == Mount::Floor => {
                // In its hole nothing hurts it. Above, the lid and the wall of its lift are in the way of bullets.
                if rise_of(&self.objects[&id]) >= IS_RAISED {
                    let left = turret.enemy.health.unwrap_or(HEALTH) - blow.amount;
                    turret.enemy.health = Some(left);
                }
                return;
            }
            Some(turret) if turret.mount == Mount::Ceiling => return,
            _ => {}
        }
        let middle = self.middle_of(&self.objects[&id]);
        let is_near = blow.kind & harm::BLAST != 0 && from.distance(middle) < BLAST_THROWS;
        if is_near || blow.kind & (harm::CLUB | harm::CLAWS) != 0 {
            self.topple(id, middle - from);
        }
    }

    fn topple(&mut self, id: Id, way: DVec3) {
        let Some(body) = self.objects[&id].body else {
            return;
        };
        let away = way.with_z(0.0).normalize_or(DVec3::X);
        self.bodies.wake(body);
        self.bodies
            .set_velocity(body, away * SLIDES, DVec3::Z.cross(away) * TOPPLES);
    }

    /// One step of all of them.
    pub(crate) fn work_turrets(&mut self, player: &Player) {
        for id in self.turrets.keys().copied().collect::<Vec<_>>() {
            let Some(mut turret) = self.turrets.remove(&id) else {
                continue;
            };
            if !self.objects.contains_key(&id) {
                continue;
            }
            if turret.ends {
                let place = self.middle_of(&self.objects[&id]);
                self.remove(id, true);
                let charge = Charge {
                    amount: number(&self.arms.skill, "sk_npc_dmg_fraggrenade"),
                    radius: number(&self.arms.skill, "sk_fraggrenade_radius"),
                    by: NOBODY,
                    without: 0,
                    kind: harm::BLAST,
                };
                self.explode(place, charge, EXPLODES, player);
                continue;
            }
            turret.is_told &= turret.works(&self.objects[&id]);
            turret.aims[0] = turret.aims[1];
            let was_firing = std::mem::take(&mut turret.is_firing);
            self.run_turret(id, &mut turret, player);
            if was_firing != turret.is_firing && turret.does == Does::Shoots {
                self.act_like(id, if was_firing { "idlealert" } else { "fire" });
            }
            self.turrets.insert(id, turret);
        }
    }

    fn run_turret(&mut self, id: Id, turret: &mut Turret, player: &Player) {
        let works = match turret.mount {
            Mount::Legs => self.stands_on_legs(id, turret, player),
            Mount::Floor => self.is_raised(id, turret),
            Mount::Ceiling => true,
        };
        if !works {
            return;
        }
        if turret.is_on {
            // Its own body is not in the way.
            self.without(id, |game| game.sense(id, &mut turret.enemy, player));
        } else {
            turret.enemy.senses.foe = None;
        }
        let foe = turret.enemy.senses.foe.filter(|foe| foe.is_seen);
        if foe.is_some() {
            turret.seen = self.now;
        }
        match turret.does {
            Does::Waits if foe.is_some() => {
                turret.does = Does::Opens(self.now + self.length_of(id, "deploy", MOVES));
                self.tell(id, Event::Plays(DEPLOYS.to_owned()));
                self.act_like(id, "deploy");
                self.fire(id, "OnDeploy", "", id);
            }
            Does::Opens(end) if self.now >= end => {
                turret.does = Does::Shoots;
                self.act_like(id, "idlealert");
            }
            Does::Shoots => {
                // Those of the ceiling never close again.
                let is_over = self.now >= turret.seen + steps(turret.persists());
                let is_over = is_over && turret.mount != Mount::Ceiling;
                if !turret.is_on || is_over {
                    turret.does = Does::Closes(self.now + self.length_of(id, "retract", MOVES));
                    turret.aims[1] = [0.0; 2];
                    self.tell(id, Event::Plays(RETIRES.to_owned()));
                    self.act_like(id, "retract");
                    return;
                }
                let prey = foe.map(|foe| {
                    let [min, max] = self.box_around(foe.id, player);
                    min.midpoint(max)
                });
                let place = self.objects[&id].place;
                if let Some(prey) = prey
                    && self.point_turret(&place, turret, prey)
                {
                    self.shoot_turret(id, turret, player);
                }
            }
            Does::Closes(end) if self.now >= end => {
                turret.does = Does::Waits;
                self.act_like(id, "");
            }
            _ => {}
        }
    }

    /// Whether the lift has brought up one of the floor, and nobody has ended it.
    fn is_raised(&mut self, id: Id, turret: &mut Turret) -> bool {
        if turret.does == Does::Lies {
            return false;
        }
        if turret.enemy.health.is_some_and(|left| left <= 0.0) {
            turret.does = Does::Lies;
            self.tell(id, Event::Plays(DIES.to_owned()));
            self.fire(id, "OnDeath", "", id);
            return false;
        }
        if rise_of(&self.objects[&id]) < IS_RAISED || !turret.is_on {
            (turret.upright, turret.is_clear) = (self.now, false);
            (turret.does, turret.enemy.senses.foe) = (Does::Waits, None);
            return false;
        }
        let since = turret.seen.max(turret.upright);
        if self.now >= since + steps(IS_CLEAR) && !std::mem::replace(&mut turret.is_clear, true) {
            self.fire(id, "OnAreaClear", "", id);
        }
        true
    }

    /// Whether one on legs works now: nobody carries it, and it has not fallen over.
    fn stands_on_legs(&mut self, id: Id, turret: &mut Turret, player: &Player) -> bool {
        let is_held = self.held.as_ref().is_some_and(|held| held.is(id));
        if is_held != std::mem::replace(&mut turret.is_held, is_held) {
            if is_held {
                // It works again only if somebody sets it up.
                turret.does = Does::Lies;
                self.act_like(id, "carry_pose");
            } else {
                self.set_turret_down(id, player);
            }
        }
        if is_held {
            (turret.aims[1], turret.upright) = ([0.0; 2], self.now);
            return false;
        }
        let place = self.objects[&id].place;
        let up = place.transform_vector3(DVec3::Z);
        let leans = up.angle_between(DVec3::Z).to_degrees();
        if leans > STANDS_WITHIN {
            turret.upright = self.now;
        }
        if leans > FALLS_FROM && !matches!(turret.does, Does::Falls(_) | Does::Lies) {
            turret.does = Does::Falls(self.now + steps(SHOOTS_FALLING));
            self.tell(id, Event::Plays(ALARM.to_owned()));
            self.act_like(id, "fire");
            self.fire(id, "OnTipped", "", id);
        }
        match turret.does {
            Does::Falls(end) if self.now < end => {
                if turret.is_on {
                    self.shoot_turret(id, turret, player);
                }
                return false;
            }
            Does::Falls(_) => {
                turret.does = Does::Lies;
                self.tell(id, Event::Plays(DIES.to_owned()));
                self.act_like(id, "retract");
                return false;
            }
            Does::Lies if self.now >= turret.upright + steps(STANDS_AFTER) => {
                turret.does = Does::Waits;
                self.act_like(id, "");
                self.fire(id, "OnDeploy", "", id);
            }
            Does::Lies => return false,
            _ => {}
        }
        if turret.is_on {
            self.step_on_turret(id, player);
        }
        true
    }

    /// It stands on the floor again, if that is near and nobody has thrown it.
    fn set_turret_down(&mut self, id: Id, player: &Player) {
        let object = &self.objects[&id];
        let (Some(body), Some(mover)) = (object.body, object.mover) else {
            return;
        };
        let speed = (self.bodies.velocity(body) - player.velocity()).length();
        let place = object.place;
        let [min, max] = self.world.bounds(mover);
        let from = min.midpoint(max);
        let floor = self.without(id, |game| game.floor_at(from));
        let floor = floor.filter(|floor| (0.0..REACHES_FLOOR).contains(&(min.z - floor.z)));
        if let Some(floor) = floor.filter(|_| speed < IS_THROWN) {
            let there = place.translation.with_z(floor.z);
            self.put(id, standing(yaw_of(&place), there));
            self.bodies.set_velocity(body, DVec3::ZERO, DVec3::ZERO);
        }
    }

    /// Whoever jumps on it throws it over.
    fn step_on_turret(&mut self, id: Id, player: &Player) {
        let mover = self.objects[&id].mover;
        if mover.is_some() && player.stands_on(&self.world) == mover {
            let way = self.middle_of(&self.objects[&id]) - player.feet();
            self.topple(id, way);
        }
    }

    /// Turns the barrel towards a place. Returns whether it points there, or as near as it gets.
    fn point_turret(&self, place: &DAffine3, turret: &mut Turret, prey: DVec3) -> bool {
        let (eyes, _) = turret.mount.eyes();
        let way = prey - place.transform_point3(eyes);
        let way = place.inverse().transform_vector3(way);
        let left = way.y.atan2(way.x).to_degrees();
        let up = way.z.atan2(way.truncate().length()).to_degrees();
        let limits = turret.mount.turns();
        let most = TURNS * TICK.as_secs_f64();
        let mut is_there = true;
        for ((aim, wanted), limit) in turret.aims[1].iter_mut().zip([left, up]).zip(limits) {
            let off = shortest(wanted.clamp(-limit, limit) - *aim);
            *aim = shortest(*aim + off.clamp(-most, most));
            is_there &= off.abs() <= POINTS_WITHIN + most;
        }
        is_there
    }

    /// A bullet where its barrel points, if it is time for one.
    fn shoot_turret(&mut self, id: Id, turret: &mut Turret, player: &Player) {
        if turret.is_empty {
            return;
        }
        let place = self.objects[&id].place;
        let [left, up] = turret.aims[1].map(f64::to_radians);
        let ahead = DVec3::new(left.cos() * up.cos(), left.sin() * up.cos(), up.sin());
        let ahead = place.transform_vector3(ahead);
        let (eyes, barrel) = turret.mount.eyes();
        let muzzle = place.transform_point3(eyes) + ahead * barrel;
        // It never shoots at a player whom it likes.
        let own = self.box_around(PLAYER, player);
        let is_friend = !self.hates(id, &turret.enemy, PLAYER);
        if is_friend && crosses(own, muzzle, ahead * SEES).is_some() {
            return;
        }
        turret.is_firing = true;
        let shots = |step: u64| (crate::seconds(step) * SHOTS) as u64;
        if shots(self.now) == shots(self.now - 1) {
            return;
        }
        self.tell(id, Event::Plays(SHOOTS.to_owned()));
        let now = crate::seconds(self.now);
        if let Some(object) = self.objects.get_mut(&id) {
            object.told.shot = Some(now);
        }
        let way = self.scatter(ahead, SPREAD);
        self.fly_bullet(id, &turret.enemy, [muzzle, way], HARM, player);
    }

    /// Bit 512: one of the player from the start.
    pub(crate) fn befriend_turret(&mut self, id: Id) {
        let is_friend = |own: &Turret| own.enemy.flags & IS_FRIEND != 0;
        if self.turrets.get(&id).is_some_and(is_friend) {
            self.relate(id, "!player D_LI 99");
        }
    }
}
