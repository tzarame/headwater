//! How policemen and soldiers use a gun on a stand. `docs/behaviour/helicopter.md`, section 7.
//!
//! What it leaves open is decided here:
//! - With both hands on such a gun they need none of their own, so they put it away and draw it anew when they leave.
//! - Nobody goes to a gun that does not turn to the foe whom he sees: on d1_canals_01a the player comes from behind.

use glam::DVec3;
use headwater_movement::{Player, TICK};

use super::police::{Does, Officer};
use super::{Enemy, Mind};
use crate::Game;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::{seconds, signals::steps};

/// From so far away somebody comes to a gun. The farthest one of the maps stands 349 from his, and those of the next
/// tower begin at 755.
const COMES_FROM: f64 = 512.0;
/// A burst, the pause after it, the shots in a second and how many degrees they leave their aim: a run of 389 units
/// from cover to cover, seen from 1400, costs more than a small health kit and less than a large one.
const BURST: f64 = 1.5;
const PAUSE: f64 = 1.0;
const SHOTS: f64 = 8.0;
const SPREAD: f64 = 2.0;

impl Game {
    /// The one with this name, or else the nearest one of the enemies with a gun, who has nothing else to do.
    pub(crate) fn somebody_for_tank(&self, tank: Id, whom: &str, place: DVec3) -> Option<Id> {
        let is_busy = |id: Id| {
            let mut tanks = self.tanks.values();
            tanks.any(|tank| tank.gunner.is_some_and(|own| own.0 == id)) || self.is_led(id)
        };
        let far = |id: &Id| {
            let object = &self.objects[id];
            let Kind::Enemy(enemy) = &object.kind else {
                return None;
            };
            let is_one = matches!(enemy.mind, Mind::Police(_)) && object.is_visible;
            let far = object.place.translation.distance(place);
            let is_near = far < COMES_FROM && !self.is_ally(enemy);
            let foe = enemy.senses.foe.filter(|foe| foe.is_seen);
            let is_of_use = foe.is_none_or(|foe| self.is_before_tank(tank, foe.place));
            let is_right = is_one && (is_near || !whom.is_empty()) && is_of_use;
            (is_right && !is_busy(*id)).then_some((far, *id))
        };
        let nearest = |found: &mut dyn Iterator<Item = &Id>| {
            let found = found.filter_map(far);
            found.min_by(|a, b| a.0.total_cmp(&b.0)).map(|own| own.1)
        };
        if whom.is_empty() {
            nearest(&mut self.people.iter())
        } else {
            nearest(&mut self.find(whom).iter())
        }
    }

    /// Goes to his gun and shoots with it. Returns whether he has any.
    pub(super) fn man_gun(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        run: &'static str,
        player: &mut Player,
    ) -> bool {
        let is_his = |tank: &crate::tanks::Tank| tank.gunner.filter(|own| own.0 == id);
        let mut tanks = self.tanks.iter();
        let found = tanks.find_map(|(tank, own)| Some((*tank, is_his(own)?.1)));
        let Some((tank, since)) = found else {
            if officer.does == Does::Mans {
                officer.does = Does::Ready;
                officer.is_drawn = false;
            }
            return false;
        };
        let place = self
            .stand_of_tank(tank)
            .unwrap_or(self.objects[&id].place.translation);
        if since.is_none() {
            if officer.does != Does::Mans {
                self.crouch(id, enemy, false);
                self.set_out(id, enemy, officer, place, Does::Mans);
            }
            match self.gets_there(id, enemy, officer, run, player) {
                None => {}
                Some(true) => {
                    self.empty_hands(id, true);
                    self.keep_showing(enemy, "");
                    self.man_tank(tank, id);
                }
                Some(false) => {
                    self.free_tank(tank);
                    officer.does = Does::Ready;
                }
            }
            return true;
        }
        officer.does = Does::Mans;
        self.shoot_from_stand(id, enemy, tank, player);
        true
    }

    fn shoot_from_stand(&mut self, id: Id, enemy: &Enemy, tank: Id, player: &mut Player) {
        let foe = enemy.senses.foe;
        let foe = foe.map(|foe| (foe.id, foe.is_seen, foe.seen, foe.place));
        let Some(goal) = self.goal_of_tank(tank, foe, player) else {
            return;
        };
        self.face(id, goal, player);
        if let Some((shot, amount)) = self.shot_of_tank(tank, id, foe, goal, player) {
            self.without_tank(tank, |game| {
                game.fly_bullet(id, enemy, shot, amount, player);
            });
        }
    }

    /// One with nobody behind it shoots at whom a signal has named.
    pub(crate) fn run_tank(&mut self, tank: Id, player: &Player) {
        let Some(own) = self.tanks.get(&tank).and_then(|own| own.target.as_ref()) else {
            return;
        };
        let (who, is_set, mut place, mut seen) = (own.who, own.is_set, own.place, own.seen);
        let is_there = who == PLAYER && !self.is_dead() || self.objects.contains_key(&who);
        if is_set && is_there {
            (place, seen) = (self.feet_of(who, player), self.now);
        }
        let own = self.tanks.get_mut(&tank).expect("see above");
        if !is_there {
            own.target = None;
            return;
        }
        if let Some(target) = &mut own.target {
            (target.place, target.seen) = (place, seen);
        }
        let foe = Some((who, is_set, seen, place));
        let Some(goal) = self.goal_of_tank(tank, foe, player) else {
            return;
        };
        let Some((shot, amount)) = self.shot_of_tank(tank, tank, foe, goal, player) else {
            return;
        };
        let object = &self.objects[&tank];
        let entity = self.entities[object.entity].clone();
        let Some(breed) = super::breed(super::FINDER) else {
            return;
        };
        let shooter = Enemy::new(breed, &entity, object.place);
        self.without_tank(tank, |game| {
            game.fly_bullet(tank, &shooter, shot, amount, player)
        });
    }

    /// Where it points: at the middle of a foe, or at where he was for a while. `None` if he is too far away.
    fn goal_of_tank(
        &mut self,
        tank: Id,
        foe: Option<(Id, bool, u64, DVec3)>,
        player: &Player,
    ) -> Option<DVec3> {
        let text = &self.entities[self.objects[&tank].entity];
        let key = |name: &str| text.number(name).unwrap_or_default().max(0.0);
        let most = self.tanks[&tank].reaches.unwrap_or(key("maxRange"));
        let (least, persists) = (key("minRange"), key("persistence"));
        let stand = self.objects[&tank].place.translation;
        let foe = foe.filter(|(_, is_seen, seen, _)| *is_seen || self.now < seen + steps(persists));
        let goal = foe.map(|(who, is_seen, _, place)| {
            if is_seen {
                let [min, max] = self.box_around(who, player);
                min.midpoint(max)
            } else {
                place + DVec3::Z * player.body().height / 2.0
            }
        });
        let goal = goal.filter(|goal| (least..=most).contains(&goal.distance(stand)));
        if goal.is_none()
            && let Some(own) = self.tanks.get_mut(&tank)
        {
            own.aims_since = None;
        }
        goal
    }

    /// The next bullet of a burst of `by`, if it points there: from where, which way, and what it takes.
    fn shot_of_tank(
        &mut self,
        tank: Id,
        by: Id,
        foe: Option<(Id, bool, u64, DVec3)>,
        goal: DVec3,
        player: &Player,
    ) -> Option<([DVec3; 2], f64)> {
        let (who, is_seen, ..) = foe?;
        if !self.turn_tank(tank, goal, player) {
            return None;
        }
        let text = &self.entities[self.objects[&tank].entity];
        let key = |name: &str| text.number(name).unwrap_or_default().max(0.0);
        let [locks, spares, to_player] = [
            "playerlocktimebeforefire",
            "ignoregraceupto",
            "bullet_damage_vs_player",
        ]
        .map(key);
        let far = goal.distance(self.objects[&tank].place.translation);
        let muzzle = self.muzzle_of_tank(tank);
        let now = self.now;
        let own = self.tanks.get_mut(&tank)?;
        let since = *own.aims_since.get_or_insert(now);
        let waits = if who == PLAYER && far > spares {
            locks
        } else {
            0.0
        };
        let passed = seconds(now - since) - waits;
        let now = seconds(now);
        if passed < 0.0 || passed % (BURST + PAUSE) >= BURST || now < own.next {
            return None;
        }
        let is_open = self.without_tank(tank, |game| game.is_clear_for_bullets(muzzle, goal));
        if is_seen && !is_open {
            return None;
        }
        let own = self.tanks.get_mut(&tank)?;
        own.next = own.next.max(now - TICK.as_secs_f64()) + 1.0 / SHOTS;
        let amount = if who == PLAYER { to_player } else { own.amount };
        self.tank_fires(tank, by);
        let way = self.scatter(goal - muzzle, SPREAD);
        Some(([muzzle, way], amount))
    }
}
