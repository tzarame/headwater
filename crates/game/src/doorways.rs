//! People open doors that nobody has locked, and doors wait for whoever is in them.
//! `docs/behaviour/acting.md`, 5.4.
//!
//! What it leaves open or what is simpler here:
//! - A door that meets something while it opens goes back, and is opened again to the same side.
//! - Ways lead through locked doors, too: scenes unlock them while people are on their way.
//! - shortcut: nobody reaches for the handle. Let people play `Open_door_away` when they follow or lead
//!   the player, that is only for the eyes.

use glam::{DVec2, DVec3};
use headwater_movement::Body;

use crate::Game;
use crate::decisions::{DOORWAY, HANDLE_TIME, OPENS_BEFORE, STEP_OF_PEOPLE, WALKER};
use crate::doors::Door;
use crate::object::{Id, Kind};

/// Whoever knows what a door is. Everybody else stands in front of it, or strikes it.
const HAVE_HANDS: [&str; 13] = [
    "generic_actor",
    "npc_alyx",
    "npc_barney",
    "npc_breen",
    "npc_citizen",
    "npc_combine_s",
    "npc_eli",
    "npc_gman",
    "npc_kleiner",
    "npc_metropolice",
    "npc_monk",
    "npc_mossman",
    "npc_vortigaunt",
];
/// The way ahead is looked at in pieces of this length, in units.
const PIECE: f64 = 16.0;

impl Game {
    /// Opens the doors on a way that somebody walks with this speed, so early that nobody has to stop.
    /// `at` tells where one is so many units farther.
    pub(crate) fn open_doors(&mut self, who: Id, speed: f64, at: impl Fn(f64) -> DVec3) {
        let own = &self.objects[&who];
        if !HAVE_HANDS.contains(&&own.class[..]) {
            return;
        }
        let feet = own.place.translation;
        let is_ahead = |id: &Id| {
            let object = self.objects.get(id)?;
            let Kind::Door(door) = &object.kind else {
                return None;
            };
            let mover = object.mover.filter(|_| door.waits_for_people(self.now))?;
            let reach = speed * (HANDLE_TIME + door.seconds()) + OPENS_BEFORE;
            let [min, max] = self.world.bounds(mover);
            let is_far = feet.distance(feet.clamp(min, max)) > reach + WALKER.width;
            let body = Body {
                width: WALKER.width / 2.0,
                height: WALKER.height - STEP_OF_PEOPLE,
            };
            let step = DVec3::Z * STEP_OF_PEOPLE;
            let pieces = (reach / PIECE).ceil() as usize;
            let place = |n: usize| at((n as f64 * PIECE).min(reach)) + step;
            let meets = |n: usize| {
                let way = place(n + 1) - place(n);
                self.world.meet(mover, body, place(n), way).is_some()
            };
            (!is_far && (0..pieces).any(meets)).then_some(*id)
        };
        let ahead: Vec<_> = self.acting.iter().filter_map(is_ahead).collect();
        for id in ahead {
            self.with_kind(id, |game, kind| {
                if let Kind::Door(door) = kind {
                    door.asked = Some(game.now);
                    game.open(id, door, Some(feet), who);
                    game.open_other_leaf(id, feet, who);
                }
            });
        }
    }

    /// Whether somebody is in the arc of a door that turns, or near to its opening.
    pub(crate) fn is_doorway_used(&self, id: Id, door: &Door) -> bool {
        let place = self.objects[&id].place;
        let Some([closed, now]) = door.leaf(place) else {
            return false;
        };
        let is_in = |feet: DVec3| {
            let height = feet.z - place.translation.z;
            let from = (feet - place.translation).truncate();
            let along = from.dot(closed) / closed.length_squared().max(1.0);
            let near = closed * along.clamp(0.0, 1.0);
            let turn = |leaf: DVec2| leaf.angle_to(from).to_degrees();
            let arc = closed.angle_to(now).to_degrees();
            let is_between = turn(closed) * arc.signum() > 0.0 && turn(closed).abs() < arc.abs();
            height.abs() < WALKER.height
                && (from.distance(near) < DOORWAY || is_between && from.length() < closed.length())
        };
        let mut people = self.people.iter().filter(|id| !self.is_furniture(**id));
        is_in(self.player_feet)
            || people
                .any(|id| self.objects[id].is_solid && is_in(self.objects[id].place.translation))
    }

    /// The other leaf of a double door has the same name.
    pub(crate) fn open_other_leaf(&mut self, id: Id, from: DVec3, activator: Id) {
        let own = &self.objects[&id];
        if own.class != "prop_door_rotating" || own.name.is_empty() {
            return;
        }
        for other in self.find(&own.name.clone()) {
            if other != id && self.objects[&other].class == "prop_door_rotating" {
                self.with_kind(other, |game, kind| {
                    if let Kind::Door(door) = kind {
                        door.asked = Some(game.now);
                        game.open(other, door, Some(from), activator);
                    }
                });
            }
        }
    }
}
