//! `npc_furniture`: doors, crates and rocks that scripts move (`docs/behaviour/way-eli-town.md`, 2.4).
//! They count as people, because the same scripts lead them, but nobody gets past them.
//!
//! What stops others moves at the end of a movement, or back at once if nothing is shown any more.

use headwater_world::timing::Pace;

use crate::Game;
use crate::object::Id;

const FURNITURE: &str = "npc_furniture";

impl Game {
    pub(crate) fn is_furniture(&self, id: Id) -> bool {
        self.objects[&id].class == FURNITURE
    }

    /// It begins to show this movement, or nothing.
    pub(crate) fn move_body(&mut self, id: Id, movement: &str) {
        if self.pace(id, movement).is_some() {
            let end = self.now + self.duration(id, movement);
            self.ending.insert(id, end);
        } else if let Some(shape) = self.shapes.get(&self.objects[&id].entity) {
            self.ending.remove(&id);
            self.reshape(id, shape.pieces.clone());
        }
    }

    /// Some open without their body, like the door of the airlock on `d1_eli_02`. There the map has
    /// walls of its own, so the body stops nobody.
    /// shortcut: a ladder that is only shaken stops nobody either. Ask the map for its walls if that
    /// is ever seen.
    pub(crate) fn clear_furniture(&mut self) {
        let is_fixed = |id: &Id| {
            let entity = self.objects[id].entity;
            let shape = self.shapes.get(&entity);
            let own = shape.map(|shape| shape.pieces.iter().flatten());
            let movements = self.timing.movements.get(&entity);
            let Some((own, movements)) = own.zip(movements) else {
                return false;
            };
            let is_moved = |pace: &Pace| {
                let bodies = pace
                    .bodies
                    .iter()
                    .flat_map(|bodies| bodies.iter().flatten());
                bodies.zip(own.clone()).any(|(a, b)| a.distance(*b) > 0.1)
            };
            !movements.is_empty() && !movements.values().any(is_moved)
        };
        let all = self.people.iter().filter(|id| self.is_furniture(**id));
        let fixed: Vec<_> = all.copied().filter(is_fixed).collect();
        for id in fixed {
            if let Some(object) = self.objects.get_mut(&id) {
                object.has_solid_body = false;
            }
            self.set_solid(id, false);
        }
    }
}
