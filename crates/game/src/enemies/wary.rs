//! Friends leave turrets that no bullet stops to the player, and wait where none of them sees them.
//! `docs/behaviour/enemies.md`, 15.4.

use glam::DVec3;

use super::police::{Does, Officer};
use super::{ARMED_BARNEY, ARMED_CITIZEN, Enemy};
use crate::{Game, Id};

const BARNEY: &str = "npc_barney.ba_turret";
/// About one, and about several.
const CITIZEN: [&str; 2] = ["npc_citizen.turret", "npc_citizen.turrets"];
/// He stops so long before the place where one would see him: that is a whole person.
const STOPS_BEFORE: f64 = 32.0;
/// Of a way he looks at every third step of 8 units, which is less than a person is wide.
const EVERY: usize = 3;
/// He runs to the one of the nearest places to which the way is the shortest.
const LOOKS_AT: usize = 8;

pub fn sounds(class: &str) -> &'static [&'static str] {
    match class {
        ARMED_BARNEY => &[BARNEY],
        ARMED_CITIZEN => &CITIZEN,
        _ => &[],
    }
}

impl Game {
    /// Runs out of the sight of a turret, or finds out how far he may go. Returns whether he sets out.
    pub(super) fn shun_turrets(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
    ) -> bool {
        officer.halts = None;
        // What the map wants of him is more important.
        if !self.is_ally(enemy) || officer.attack.is_some() || officer.leads() {
            return false;
        }
        let turrets = self.turrets_against(id);
        if turrets.is_empty() {
            return false;
        }
        let own = self.objects[&id].place.translation;
        let mut seen_by = turrets.clone();
        seen_by.retain(|turret| self.is_under(&[*turret], enemy.breed, own));
        if seen_by.is_empty() {
            officer.halts = self.last_unseen(id, enemy, officer, &turrets);
            return false;
        }
        if self.tell_of_turrets(&seen_by)
            && let [one, others @ ..] = sounds(enemy.breed.class)
        {
            let several = others.first().filter(|_| seen_by.len() > 1);
            self.utter(id, several.unwrap_or(one));
        }
        if officer.does == Does::Moves && !self.is_under(&turrets, enemy.breed, officer.place) {
            return false;
        }
        let mut places = self.places_around(own);
        places.retain(|place| {
            !self.is_under(&turrets, enemy.breed, *place) && !self.is_taken(id, *place)
        });
        places.truncate(LOOKS_AT);
        let ways = places.into_iter().filter_map(|place| {
            let (way, _) = self.way_to(own, place, Some((id, 0, false)))?;
            Some((way.len(), place))
        });
        let Some((_, place)) = ways.min_by_key(|(length, _)| *length) else {
            return false;
        };
        self.crouch(id, enemy, false);
        self.set_out(id, enemy, officer, place, Does::Moves);
        officer.halts = Some(place);
        true
    }

    /// The last place on his way to whom he follows, if a turret would see him farther on.
    fn last_unseen(
        &mut self,
        id: Id,
        enemy: &Enemy,
        officer: &Officer,
        turrets: &[Id],
    ) -> Option<DVec3> {
        let own = self.objects[&id].place.translation;
        let goal = self.goal_in_squad(id).or_else(|| {
            let order = officer.order?;
            let is_there = self.objects.contains_key(&order.goal);
            is_there.then(|| self.place_of_goal(&order, self.player_feet))
        })?;
        let (way, _) = self.way_to(own, goal, Some((id, 0, false)))?;
        let mut before = Vec::new();
        for place in way.into_iter().step_by(EVERY) {
            if self.is_under(turrets, enemy.breed, place) {
                before.retain(|last: &DVec3| last.distance(place) >= STOPS_BEFORE);
                return Some(before.pop().unwrap_or(own));
            }
            before.push(place);
        }
        None
    }
}
