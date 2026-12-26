//! `env_beam` with a `TouchType`: it feels who goes through it. `docs/behaviour/helicopter.md`, 16.2.

use std::collections::BTreeSet;

use headwater_formats::bsp::Entity;
use headwater_movement::Player;

use crate::Game;
use crate::enemies::crosses;
use crate::object::{Id, Keys, PLAYER};

pub const BEAM: &str = "env_beam";

/// `TouchType`: whom it feels, the player and all others.
fn feels(entity: &Entity) -> [bool; 2] {
    match entity.whole("TouchType") {
        1 => [true, false],
        2 => [false, true],
        3 => [true, true],
        _ => [false; 2],
    }
}

pub fn feels_anybody(entity: &Entity) -> bool {
    feels(entity).contains(&true)
}

impl Game {
    /// One step of all beams that feel somebody. Each tells of everybody once, until they have left it.
    pub(crate) fn feel_beams(&mut self, player: &Player) {
        for id in self.beams.keys().copied().collect::<Vec<_>>() {
            let Some(object) = self.objects.get(&id) else {
                self.beams.remove(&id);
                continue;
            };
            let inside = if object.is_visible {
                self.who_is_in_beam(id, player)
            } else {
                BTreeSet::new()
            };
            let before = self.beams.insert(id, inside.clone()).unwrap_or_default();
            for who in inside.difference(&before) {
                self.fire(id, "OnTouchedByEntity", "", *who);
            }
        }
    }

    fn who_is_in_beam(&self, id: Id, player: &Player) -> BTreeSet<Id> {
        let entity = &self.entities[self.objects[&id].entity];
        let end = |key: &str| {
            let point = self.find(&entity.name(key)).first().copied()?;
            Some(self.objects[&point].place.translation)
        };
        let (Some(from), Some(to)) = (end("LightningStart"), end("LightningEnd")) else {
            return BTreeSet::new();
        };
        let [player_too, others_too] = feels(entity);
        let is_there = player_too && !player.is_flying() && !self.is_dead();
        let others = self.people.iter().copied().filter(|_| others_too);
        let all = others.chain(is_there.then_some(PLAYER));
        let filter = entity.name("filtername");
        let is_inside = |who: &Id| {
            crosses(self.box_around(*who, player), from, to - from).is_some()
                && self.passes(&filter, *who)
        };
        all.filter(is_inside).collect()
    }
}
