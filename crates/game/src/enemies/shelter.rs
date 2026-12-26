//! Where friends of the player hide when they are badly hurt, and to load. `docs/behaviour/enemies.md`, 15.4.
//!
//! shortcut: `playerbattleline` does not count, here as elsewhere. Read it when somebody hides before the player.

use glam::DVec3;
use headwater_movement::Player;
use headwater_world::keep;

use super::allies::is_grigori;
use super::numbers::*;
use super::police::{Does, Holds, Officer};
use super::{Enemy, Mind};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::object::{Id, Kind, PLAYER};
use crate::signals::steps;

/// Below this share of his health he hides if somebody has shot him within the last second.
const HIDES_BELOW: f64 = 0.5;
const JUST_NOW: f64 = 1.0;
/// So far his way may be, and that of the player there, and so fast he runs.
const WITHIN: f64 = 600.0;
const RUNS_WITH: f64 = 210.0;
/// Not nearer to where another friend is or hides, and not farther from where the player has sent him.
const APART: f64 = 60.0;
const NEAR_POST: f64 = 300.0;
/// The top of his head when he sits.
const HEAD: f64 = 36.0;
/// He comes out after this at the latest, and looks again so often if he has found nothing.
const STAYS_FOR: f64 = 15.0;
const LOOKS_AGAIN: f64 = 1.0;
/// The places of a way lie so far from each other.
const STRIDE: f64 = 8.0;

/// Where he hides now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shelter {
    pub place: DVec3,
    /// He comes out in this step.
    until: u64,
    /// He is only there to load.
    loads: bool,
    /// How many orders the player had given when he set out.
    orders: u32,
}
keep!(struct Shelter { place, until, loads, orders });

impl Officer {
    /// Somebody who shoots has hurt him.
    pub fn feels_shot(&mut self, blow: &Blow, now: u64) {
        self.shots.retain(|(when, _)| now < when + steps(JUST_NOW));
        if blow.kind & (harm::BULLET | harm::PULSE) != 0 {
            self.shots.push((now, blow.amount));
        }
    }

    /// How much that was within the last second.
    fn just_lost(&self, now: u64) -> f64 {
        let shots = self.shots.iter();
        let shots = shots.filter(|(when, _)| now < when + steps(JUST_NOW));
        shots.map(|(_, amount)| amount).sum()
    }
}

impl Game {
    /// Whether nothing keeps a friend where he is.
    fn may_hide(&self, id: Id, enemy: &Enemy, officer: &Officer) -> bool {
        let is_kept = officer.attack.is_some()
            // Those of the last step of a standoff never hide.
            || officer.manner.hides_when_hurt <= 0.0;
        let is_acting = self.is_scripted(id) || self.is_led(id);
        self.is_ally(enemy) && !is_grigori(enemy) && !is_kept && !is_acting
    }

    /// Hides, or goes on with that. Returns whether he is busy with it.
    pub(super) fn shelter(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        run: &'static str,
        player: &Player,
    ) -> bool {
        if officer.shelter.is_some() {
            return self.stay_in_shelter(id, enemy, officer, run, player);
        }
        let full = self.full_health(enemy);
        let health = enemy.health.unwrap_or(full);
        let is_due = officer.just_lost(self.now) > 0.0 && health < full * HIDES_BELOW;
        let can_run = matches!(officer.does, Does::Ready | Does::Loads | Does::Moves);
        if !is_due || !can_run || self.now < officer.seeks_shelter {
            return false;
        }
        officer.seeks_shelter = self.now + steps(LOOKS_AGAIN);
        self.may_hide(id, enemy, officer)
            && self.find_shelter(id, enemy, officer, player, WITHIN, false)
            && self.stay_in_shelter(id, enemy, officer, run, player)
    }

    /// To load he hides only if the way there and back takes no longer than that. Returns whether he does.
    pub(super) fn load_in_shelter(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &Player,
    ) -> bool {
        let Holds::Gun(gun) = officer.holds else {
            return false;
        };
        let loads = crate::seconds(self.length_of(id, gun.loads[0], LOAD_TIME));
        self.may_hide(id, enemy, officer)
            && self.find_shelter(id, enemy, officer, player, loads * RUNS_WITH / 2.0, true)
    }

    fn stay_in_shelter(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        run: &'static str,
        player: &Player,
    ) -> bool {
        let Some(own) = officer.shelter else {
            return false;
        };
        let full = self.full_health(enemy);
        let is_well = enemy.health.is_none_or(|health| health >= full);
        let has_loaded = !officer.is_loading() && !self.is_empty(officer);
        let feet = self.objects[&id].place.translation;
        let is_done = has_loaded && (is_well || own.loads) || self.now >= own.until;
        // Whoever is left behind follows, and a new order of the player counts at once.
        // shortcut: the straight way to the player counts. Measure the real one when somebody is left behind a wall.
        let is_look = (self.now + u64::from(id)).is_multiple_of(steps(LOOKS_AGAIN));
        let is_left = is_look && feet.distance(player.feet()) > WITHIN;
        let is_called =
            self.orders_of(id) != own.orders || is_left && !self.is_cut_off(id, officer, player);
        if is_done || is_called || !self.may_hide(id, enemy, officer) {
            self.leave_shelter(id, enemy, officer);
            return false;
        }
        self.load_on_the_way(id, officer);
        let is_there = (own.place - feet).truncate().length() < THERE;
        if !is_there {
            self.crouch(id, enemy, false);
            if !self.go(id, enemy, own.place, run, player) && self.now >= enemy.seeks {
                self.leave_shelter(id, enemy, officer);
                return false;
            }
            return true;
        }
        if (self.now + u64::from(id)).is_multiple_of(steps(LOOKS_EVERY)) {
            let foes = self.eyes_against(id, enemy, player);
            if self.is_seen_by(&foes, own.place) {
                officer.shelter = None;
                let finds = self.find_shelter(id, enemy, officer, player, WITHIN, own.loads);
                match &mut officer.shelter {
                    Some(next) if finds => next.until = own.until,
                    _ => {
                        self.leave_shelter(id, enemy, officer);
                        return false;
                    }
                }
                return true;
            }
        }
        self.halt(id);
        self.crouch(id, enemy, true);
        if let Holds::Gun(gun) = officer.holds {
            self.keep_showing(enemy, gun.aim.hides);
        }
        true
    }

    /// Whether he cannot follow: no way leads to the player, or a turret would see him on it.
    fn is_cut_off(&mut self, id: Id, officer: &Officer, player: &Player) -> bool {
        let own = self.objects[&id].place.translation;
        let feet = player.feet();
        let is_far = own.distance(feet) > WITHIN;
        let way = self.way_to(own, feet, Some((id, 0, false)));
        is_far && officer.halts.is_some() || way.is_none()
    }

    fn leave_shelter(&mut self, id: Id, enemy: &mut Enemy, officer: &mut Officer) {
        self.halt(id);
        self.crouch(id, enemy, false);
        officer.shelter = None;
        (officer.does, officer.next, enemy.seeks) = (Does::Ready, self.now, self.now);
    }

    /// The eyes of all whom he, the player or the squad sees, and of those who fight one of them.
    fn eyes_against(&self, id: Id, enemy: &Enemy, player: &Player) -> Vec<DVec3> {
        let own = self.eyes_of(id, enemy);
        let since = self.now.saturating_sub(steps(FORGETS_AFTER));
        let is_known = |foe: Id, eyes: DVec3, other: &Enemy| {
            let fights = other.senses.foe.is_some_and(|foe| {
                let is_ours = foe.id == PLAYER || foe.id == id || self.is_mate(foe.id);
                is_ours && foe.seen >= since
            });
            let is_foe = enemy.senses.foe.is_some_and(|own| own.id == foe);
            fights
                || is_foe
                || [own, player.eyes()]
                    .iter()
                    .any(|from| self.is_visible(*from, eyes))
        };
        // Nobody sees the driver of an APC.
        let drivers = self.objects.iter().filter(|(foe, object)| {
            let is_driver =
                matches!(&object.kind, Kind::Enemy(own) if matches!(own.mind, Mind::Driver(_)));
            is_driver && self.hates(id, enemy, **foe)
        });
        let all = self.foes_of(id, enemy).chain(drivers.map(|(foe, _)| *foe));
        let foes = all.filter_map(|foe| {
            let Kind::Enemy(other) = &self.objects[&foe].kind else {
                return None;
            };
            let eyes = self.eyes_of(foe, other);
            // Others come to him anyway.
            let shoots = matches!(
                &other.mind,
                Mind::Police(_) | Mind::Gunship(_) | Mind::Helicopter(_)
            ) || matches!(
                &other.mind,
                Mind::Strider(_) | Mind::Sniper(_) | Mind::Driver(_)
            );
            (shoots && eyes.distance(own) < SIGHT && is_known(foe, eyes, other)).then_some(eyes)
        });
        foes.collect()
    }

    fn is_seen_by(&self, foes: &[DVec3], place: DVec3) -> bool {
        let head = place + DVec3::Z * HEAD;
        foes.iter().any(|eyes| self.is_visible(*eyes, head))
    }

    /// The node with the shortest way where nobody sees him sit. Returns whether there is one.
    fn find_shelter(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &Player,
        within: f64,
        loads: bool,
    ) -> bool {
        let own = self.objects[&id].place.translation;
        let feet = player.feet();
        let is_cut_off = self.is_cut_off(id, officer, player);
        if own.distance(feet) > WITHIN && !is_cut_off {
            return false;
        }
        let (health, lost) = (
            enemy.health.unwrap_or_else(|| self.full_health(enemy)),
            officer.just_lost(self.now),
        );
        // Whoever would die on his way stays.
        let within = if lost > 0.0 {
            within.min(health / lost * RUNS_WITH)
        } else {
            within
        };
        let foes = self.eyes_against(id, enemy, player);
        let turrets = self.turrets_against(id);
        let friends = self.places_of_friends(id);
        let post = self.post_of(id);
        let foe = enemy.senses.foe;
        let foe_is = foe.map_or(f64::INFINITY, |foe| foe.place.distance(own));
        let mut best: Option<(f64, DVec3)> = None;
        // The nearest first: no way is shorter than the straight one.
        for place in self.places_around(own) {
            let far = place.distance(own);
            if far > within || best.is_some_and(|(length, _)| length <= far) {
                break;
            }
            let is_free = friends.iter().all(|other| other.distance(place) >= APART);
            if !is_free
                || !is_cut_off && place.distance(feet) > WITHIN
                || post.is_some_and(|post| place.distance(post) > NEAR_POST)
                || self.is_held(officer, place, foe_is)
                || self.is_seen_by(&foes, place)
                || self.is_under(&turrets, enemy.breed, place)
            {
                continue;
            }
            let mut length = |from: DVec3| {
                let way = self.way_to(from, place, Some((id, 0, false)));
                way.map_or(f64::INFINITY, |(way, _)| way.len() as f64 * STRIDE)
            };
            let way = length(own);
            let is_better = best.is_none_or(|(length, _)| way < length);
            let is_near = way <= within && is_better && (is_cut_off || length(feet) <= WITHIN);
            if is_near {
                best = Some((way, place));
            }
        }
        let Some((_, place)) = best else {
            return false;
        };
        self.halt(id);
        // He looks for the way at once, and others may shoot meanwhile.
        enemy.seeks = self.now;
        officer.give_turn_away();
        self.load_on_the_way(id, officer);
        officer.does = Does::Ready;
        officer.shelter = Some(Shelter {
            place,
            until: self.now + steps(STAYS_FOR),
            loads,
            orders: self.orders_of(id),
        });
        true
    }

    /// Where other friends are, or hide.
    fn places_of_friends(&self, id: Id) -> Vec<DVec3> {
        let others = self.people.iter().filter(|other| **other != id);
        let places = others.filter_map(|other| {
            let object = &self.objects[other];
            let Kind::Enemy(own) = &object.kind else {
                return None;
            };
            let hides = match &own.mind {
                Mind::Police(officer) => officer.shelter.map(|own| own.place),
                _ => None,
            };
            let is_friend = self.is_ally(own);
            is_friend.then_some([Some(object.place.translation), hides])
        });
        places.flatten().flatten().collect()
    }
}
