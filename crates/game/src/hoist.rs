//! What hangs by a rope on a rail that a signal moves: a car that falls on whoever is below, and that
//! goes up again with whoever stands on it. `docs/behaviour/way-ravenholm.md`, section 4.

use glam::{DAffine3, DVec3};
use headwater_movement::{Body, Player, TICK};
use headwater_world::keep;

use crate::Game;
use crate::damage::{Blow, harm};
use crate::decisions::{CRUSHES, GRAVITY, HOIST_HEIGHT, HOIST_TIME};
use crate::joints::Joint;
use crate::object::{Id, Kind, PLAYER};

pub(crate) const ROPE: &str = "phys_lengthconstraint";

pub struct Hoist {
    load: Id,
    /// Where it stood when the first signal came, and how far above that it is now.
    lowest: DAffine3,
    height: f64,
    /// How fast it falls, in units a second. `None` while it goes up or hangs.
    falls: Option<f64>,
}
keep!(struct Hoist { load, lowest, height, falls });

impl Game {
    /// `SetVelocity` of a rail: above 0 it pulls up what hangs on it, and otherwise it lets that fall. This is
    /// not left to the simulation: the only way on in `d1_town_01` leads over such a car. Returns `false`
    /// if nothing hangs there.
    pub(crate) fn move_rail(&mut self, id: Id, rail: &mut Joint, velocity: f64) -> bool {
        if rail.hoist.is_none() {
            let Some(load) = self.hangs_on(rail) else {
                return false;
            };
            self.with_kind(load, |game, kind| {
                if let Kind::Thing(thing) = kind {
                    game.hold_still(load, thing, true);
                }
            });
            rail.hoist = Some(Hoist {
                load,
                lowest: self.objects[&load].place,
                height: 0.0,
                falls: None,
            });
            self.acting.insert(id);
        }
        if let Some(hoist) = &mut rail.hoist {
            hoist.falls = (velocity <= 0.0).then(|| hoist.falls.unwrap_or_default());
        }
        true
    }

    /// The thing at the other end of the rope that begins at what slides on this rail.
    fn hangs_on(&self, rail: &Joint) -> Option<Id> {
        let ends = |joint: &Joint| {
            joint
                .ends
                .each_ref()
                .map(|name| self.find(name).first().copied())
        };
        let slides = ends(rail).into_iter().flatten().collect::<Vec<_>>();
        self.joints.iter().find_map(|id| {
            let object = &self.objects[id];
            let Kind::Joint(rope) = &object.kind else {
                return None;
            };
            let [Some(one), Some(other)] = ends(rope) else {
                return None;
            };
            let load = match [one, other].map(|end| slides.contains(&end)) {
                [true, false] => other,
                [false, true] => one,
                _ => return None,
            };
            (object.class == ROPE && self.things.contains(&load)).then_some(load)
        })
    }

    pub(crate) fn drive_hoist(&mut self, rail: &mut Joint, player: &mut Player) {
        let Some(hoist) = &mut rail.hoist else {
            return;
        };
        if !self.objects.contains_key(&hoist.load) {
            rail.hoist = None;
            return;
        }
        let time = TICK.as_secs_f64();
        let next = match &mut hoist.falls {
            Some(speed) => {
                *speed += GRAVITY * time;
                (hoist.height - *speed * time).max(0.0)
            }
            None => (hoist.height + HOIST_HEIGHT / HOIST_TIME * time).min(HOIST_HEIGHT),
        };
        if next == hoist.height {
            hoist.falls = hoist.falls.map(|_| 0.0);
            return;
        }
        self.crush(hoist.load, hoist.height - next, player);
        let place = DAffine3::from_translation(DVec3::Z * next) * hoist.lowest;
        if self.push(hoist.load, place, player, true) {
            hoist.height = next;
        }
    }

    /// The player and all living enemies: the feet and the body.
    pub(crate) fn everybody(&self, player: &Player) -> Vec<(Id, DVec3, Body)> {
        let enemies = self.enemies().map(|(id, _, feet, body)| (id, feet, body));
        let own = (PLAYER, player.feet(), player.body());
        let own = (!player.is_flying()).then_some(own);
        enemies.chain(own).collect()
    }

    /// Something heavy comes down by so much, and nobody below it stands that.
    fn crush(&mut self, id: Id, way: f64, player: &Player) {
        let Some(mover) = self.objects[&id].mover.filter(|_| way > 0.0) else {
            return;
        };
        let is_below = |feet, body| self.world.meet(mover, body, feet, DVec3::Z * way).is_some();
        let everybody = self.everybody(player).into_iter();
        let hit = everybody.filter(|(_, feet, body)| is_below(*feet, *body));
        let hit: Vec<_> = hit.map(|(id, ..)| id).collect();
        for hit in hit {
            let blow = Blow {
                amount: CRUSHES,
                // From above: the headcrab is dead too (`enemies.md`, 12.5).
                kind: harm::CRUSH | harm::HEAD,
                from: Some(self.objects[&id].place.translation),
                at: None,
                by: id,
            };
            self.hurt(hit, blow);
        }
    }
}
