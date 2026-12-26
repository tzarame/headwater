//! `env_headcrabcanister`: it comes down from the sky, opens and lets headcrabs out, or it lies there from the start.
//! `docs/behaviour/enemies.md`, 5.1.
//!
//! What it leaves open is decided here: it stops nobody who stands where it comes down before they are out of it.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::enemies::{CANISTER, crab_in_canister};
use headwater_world::keep;

use super::Mind;
use crate::damage::harm;
use crate::grenades::{Charge, FIREBALL, SHAKES, SOUND};
use crate::kit::number;
use crate::object::{Id, Keys, Kind};
use crate::people::{standing, yaw_of};
use crate::shakes::Shake;
use crate::signals::steps;
use crate::weapons::BULLET;
use crate::{Event, Game};

// Bits of `spawnflags`.
const IS_SILENT: u32 = 1;
const STARTS_SILENTLY: u32 = 2;
const LIES: u32 = 4096;
const IS_EXACT: u32 = 8192;
const WAITS_TO_OPEN: u32 = 16_384;
const WAITS_FOR_CRABS: u32 = 32_768;
const HAS_NO_SMOKE: u32 = 65_536;
const SHAKES_NOTHING: u32 = 131_072;
const VANISHES: u32 = 262_144;

const LAUNCHES: &str = "HeadcrabCanister.LaunchSound";
const COMES: &str = "HeadcrabCanister.IncomingSound";
const LANDS: &str = "HeadcrabCanister.Explosion";
const HISSES: &str = "HeadcrabCanister.AfterLanding";
const OPENS: &str = "HeadcrabCanister.Open";
/// It is heard for so long before it lands.
const COMES_FOR: f64 = 0.99;

/// It opens so long after it has landed, if its movement does not tell it for so long, and lets the first one out so
/// long after that, and then one after another.
const OPENS_AFTER: f64 = 0.5;
const OPENS_FOR: f64 = 1.13;
const LETS_OUT_AFTER: f64 = 0.5;
const LETS_OUT_EVERY: f64 = 0.5;

/// Those that shall not lie exactly at their place have the ground no farther away than this.
const GROUND_WITHIN: f64 = 64.0;
/// The point of the model where headcrabs come out, along its axis.
const MOUTH: &str = "headcrab";
const MOUTH_AT: f64 = 15.84;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Waits,
    /// It lands in this step.
    Flies(u64),
    Closed,
    Opens(u64),
    Open,
}
keep!(
    enum State {
        Waits,
        Flies(end),
        Closed,
        Opens(end),
        Open,
    }
);

pub struct Canister {
    state: State,
    /// Where it lies in the end. `None` before its first step.
    lies_at: Option<DAffine3>,
    /// Below the sky it is so near to that place, or nearer.
    is_seen_from: f64,
    landed: Option<u64>,
    /// It opens by itself in this step.
    opens: Option<u64>,
    /// How many have come out, and in which step the next one does.
    out: u32,
    next: Option<u64>,
    /// Until this step it smokes.
    smokes: Option<u64>,
    hisses: bool,
}
keep!(struct Canister { state, lies_at, is_seen_from, landed, opens, out, next, smokes, hisses });

/// What can be seen of one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanisterStatus {
    pub id: Id,
    pub flies: bool,
    pub is_visible: bool,
    /// In which step it has landed, if it has flown.
    pub landed: Option<u64>,
    pub smokes: bool,
}

impl Canister {
    pub fn new() -> Self {
        Self {
            state: State::Waits,
            lies_at: None,
            is_seen_from: 0.0,
            landed: None,
            opens: None,
            out: 0,
            next: None,
            smokes: None,
            hisses: false,
        }
    }
}

pub fn sounds(class: &str) -> &'static [&'static str] {
    if class == CANISTER {
        &[LAUNCHES, COMES, LANDS, HISSES, OPENS]
    } else {
        &[]
    }
}

impl Game {
    /// All that are there, for whoever draws them.
    pub fn canisters(&self) -> impl Iterator<Item = CanisterStatus> + '_ {
        self.canisters.iter().filter_map(|(id, own)| {
            Some(CanisterStatus {
                id: *id,
                flies: matches!(own.state, State::Flies(_)),
                is_visible: self.objects.get(id)?.is_visible,
                landed: own.landed,
                smokes: own.smokes.is_some(),
            })
        })
    }

    pub(crate) fn tell_canister(&mut self, id: Id, input: &str) -> bool {
        let Some(mut own) = self.canisters.remove(&id) else {
            return false;
        };
        let entity = self.entities[self.objects[&id].entity].clone();
        let is_known = match input {
            "firecanister" => {
                if own.state == State::Waits && entity.flags() & LIES == 0 {
                    self.launch_canister(id, &mut own, &entity);
                }
                true
            }
            "opencanister" => {
                if own.state == State::Closed {
                    self.open_canister(id, &mut own);
                }
                true
            }
            "spawnheadcrabs" => {
                if own.state == State::Open && own.out == 0 && own.next.is_none() {
                    own.next = Some(self.now);
                }
                true
            }
            "stopsmoke" => {
                own.smokes = None;
                true
            }
            _ => false,
        };
        self.canisters.insert(id, own);
        is_known
    }

    /// One step of all of them.
    pub(crate) fn work_canisters(&mut self, player: &Player) {
        for id in self.canisters.keys().copied().collect::<Vec<_>>() {
            let Some(mut own) = self.canisters.remove(&id) else {
                continue;
            };
            let Some(object) = self.objects.get(&id) else {
                continue;
            };
            let entity = self.entities[object.entity].clone();
            if own.lies_at.is_none() {
                self.settle_canister(id, &mut own, &entity);
            }
            if let State::Flies(lands) = own.state {
                if self.now < lands {
                    self.fly_canister(id, &own, &entity, lands);
                } else if !self.land_canister(id, &mut own, &entity, player) {
                    continue;
                }
            }
            if own.opens.take_if(|at| self.now >= *at).is_some() && own.state == State::Closed {
                self.open_canister(id, &mut own);
            }
            if let State::Opens(end) = own.state
                && self.now >= end
            {
                own.state = State::Open;
                self.act_like(id, "idle_open");
                self.fire(id, "OnOpened", "", id);
                if own.landed.is_some() && entity.flags() & WAITS_FOR_CRABS == 0 {
                    own.next = Some(self.now + steps(LETS_OUT_AFTER));
                }
            }
            if own.next.take_if(|at| self.now >= *at).is_some()
                && let Some(class) = crab_in_canister(&entity)
            {
                self.let_crab_out(id, class, own.out);
                own.out += 1;
                if i64::from(own.out) < entity.whole("headcrabcount") {
                    own.next = Some(self.now + steps(LETS_OUT_EVERY));
                }
            }
            own.smokes.take_if(|until| self.now >= *until);
            if own.hisses != own.smokes.is_some() {
                own.hisses = !own.hisses;
                let name = HISSES.to_owned();
                self.tell(
                    id,
                    if own.hisses {
                        Event::Hums(name)
                    } else {
                        Event::Quiet(name)
                    },
                );
            }
            self.canisters.insert(id, own);
        }
    }

    /// In its first step: those of the ground lie down, and nobody sees the others.
    fn settle_canister(&mut self, id: Id, own: &mut Canister, entity: &Entity) {
        let mut place = self.objects[&id].place;
        let ahead = place.transform_vector3(DVec3::X);
        if entity.flags() & IS_EXACT == 0 {
            let above = place.translation + ahead * GROUND_WITHIN;
            let ground = self.without(id, |game| {
                game.trace(BULLET, above, -ahead * 3.0 * GROUND_WITHIN)
            });
            place.translation = ground.map_or(place.translation, |hit| hit.place);
        }
        own.lies_at = Some(place);
        if entity.flags() & LIES == 0 {
            self.set_hidden(id, true);
            return;
        }
        self.put(id, place);
        let is_closed = entity.flags() & WAITS_TO_OPEN != 0;
        own.state = if is_closed {
            State::Closed
        } else {
            State::Open
        };
        self.act_like(
            id,
            if is_closed {
                "idle_closed"
            } else {
                "idle_open"
            },
        );
        own.smokes = self.smokes_until(entity);
    }

    fn smokes_until(&self, entity: &Entity) -> Option<u64> {
        let lifetime = entity.number("smokelifetime").unwrap_or_default();
        let smokes = entity.flags() & HAS_NO_SMOKE == 0 && lifetime != 0.0;
        // Below 0 that goes on until the map ends it.
        smokes.then(|| {
            if lifetime < 0.0 {
                u64::MAX
            } else {
                self.now + steps(lifetime)
            }
        })
    }

    fn launch_canister(&mut self, id: Id, own: &mut Canister, entity: &Entity) {
        let place = own.lies_at.unwrap_or(self.objects[&id].place);
        let flies = entity.number("flighttime").unwrap_or_default().max(0.0);
        own.state = State::Flies(self.now + steps(flies));
        // Beyond the sky nobody sees it.
        let speed = entity.number("flightspeed").unwrap_or_default().max(0.0);
        let ahead = place.transform_vector3(DVec3::X);
        let mouth = place.translation + ahead * MOUTH_AT;
        let sky = self.without(id, |game| game.trace(BULLET, mouth, ahead * speed * flies));
        own.is_seen_from = sky.map_or(f64::INFINITY, |hit| hit.place.distance(place.translation));
        self.act_like(id, "idle_closed");
        if entity.flags() & STARTS_SILENTLY == 0 {
            self.tell(id, Event::Plays(LAUNCHES.to_owned()));
        }
        self.fire(id, "OnLaunched", "", id);
    }

    fn fly_canister(&mut self, id: Id, own: &Canister, entity: &Entity, lands: u64) {
        let Some(mut place) = own.lies_at else {
            return;
        };
        let left = crate::seconds(lands - self.now);
        let flies = steps(entity.number("flighttime").unwrap_or_default());
        if lands - self.now == steps(COMES_FOR).min(flies.saturating_sub(1)) {
            self.tell(id, Event::Plays(COMES.to_owned()));
        }
        let far = left * entity.number("flightspeed").unwrap_or_default();
        place.translation += place.transform_vector3(DVec3::X) * far;
        self.put(id, place);
        if let Some(object) = self.objects.get_mut(&id) {
            object.is_visible = far < own.is_seen_from;
        }
    }

    /// Returns whether it is still there then.
    fn land_canister(
        &mut self,
        id: Id,
        own: &mut Canister,
        entity: &Entity,
        player: &Player,
    ) -> bool {
        let place = own.lies_at.unwrap_or(self.objects[&id].place);
        self.put(id, place);
        (own.state, own.landed) = (State::Closed, Some(self.now));
        let has = |bit: u32| entity.flags() & bit != 0;
        if !has(IS_SILENT) {
            self.tell(id, Event::Plays(LANDS.to_owned()));
        }
        let mouth = place.transform_point3(DVec3::X * MOUTH_AT);
        if !has(SHAKES_NOTHING) {
            let radius = number(&self.arms.skill, "sk_fraggrenade_radius");
            self.shake(None, mouth, Shake::of_blast(radius));
        }
        let harm = |key: &str| entity.number(key).unwrap_or_default();
        if harm("damage") > 0.0 && harm("damageradius") > 0.0 {
            let charge = Charge {
                amount: harm("damage"),
                radius: harm("damageradius"),
                by: id,
                without: FIREBALL | SHAKES | SOUND,
                kind: harm::BLAST,
            };
            self.explode(mouth, charge, LANDS, player);
        }
        self.fire(id, "OnImpacted", "", id);
        if has(VANISHES) {
            self.remove(id, false);
            return false;
        }
        self.set_hidden(id, false);
        // It may have been seen already.
        self.set_solid(id, true);
        own.smokes = self.smokes_until(entity);
        own.opens = (!has(WAITS_TO_OPEN)).then(|| self.now + steps(OPENS_AFTER));
        true
    }

    fn open_canister(&mut self, id: Id, own: &mut Canister) {
        own.opens = None;
        own.state = State::Opens(self.now + self.length_of(id, "open", OPENS_FOR));
        self.act_like(id, "open");
        self.tell(id, Event::Plays(OPENS.to_owned()));
    }

    fn let_crab_out(&mut self, id: Id, class: &'static str, number: u32) {
        let object = &self.objects[&id];
        let body = self.timing.bodies.get(&object.entity);
        let mouth = body.and_then(|body| body.point(MOUTH, object.place, 0.0, None));
        let usual = object.place * DAffine3::from_translation(DVec3::X * MOUTH_AT);
        let mouth = mouth.unwrap_or(usual);
        let Some(crab) = self.make(class, mouth) else {
            return;
        };
        self.with_kind(crab, |game, kind| {
            if let Kind::Enemy(enemy) = kind
                && let Mind::Headcrab(own) = &mut enemy.mind
            {
                let movement = own.crawl_out(id, number, mouth, game.now);
                game.show_anew(enemy, movement);
            }
        });
        // It is in nobody's way before it is out.
        self.set_solid(crab, false);
    }

    /// One step of its way out of a canister. At the end of that it stands upright, and this is where the way led.
    pub(super) fn crawl_on(
        &mut self,
        id: Id,
        movement: &'static str,
        from: DAffine3,
        since: u64,
    ) -> Option<DVec3> {
        let pace = self.pace(id, movement).filter(|pace| pace.seconds > 0.0);
        let share = pace.map_or(1.0, |pace| crate::seconds(self.now - since) / pace.seconds);
        let ends = pace
            .and_then(|pace| pace.path.last())
            .map_or(0.0, |leg| leg.until);
        let along = |share: f64| from * pace.map_or(DAffine3::IDENTITY, |pace| pace.along(share));
        let place = along(share.min(ends));
        if share < ends {
            self.put(id, place);
            return None;
        }
        // The rest of the movement goes on in the air.
        let legs = pace.map_or(0, |pace| pace.path.len());
        let before = pace
            .filter(|_| legs > 1)
            .map_or(0.0, |pace| pace.path[legs - 2].until);
        let way = place.translation - along(before).translation;
        self.put(id, standing(yaw_of(&place), place.translation));
        self.set_solid(id, true);
        Some(way.with_z(0.0).normalize_or_zero())
    }
}
