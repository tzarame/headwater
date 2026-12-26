//! People make way for the player: `docs/behaviour/talk.md`, section 3.
//!
//! Whoever the map leads stays: in a scene, on a seat, in a queue, on a post. So do enemies, and whoever has
//! no room to go. Those would hold the player for ever, so the player goes through them. Nobody who does not
//! walk is moved: so people cannot end in a wall or without a floor.

use glam::{DVec3, Vec3};
use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_world::keep;
use headwater_world::objects::USUAL_WALK;
use headwater_world::placement::rotation;
use headwater_world::talk::SPEAKERS;

use crate::Game;
use crate::decisions::WALKER;
use crate::object::{Id, Kind};
use crate::signals::steps;

/// Whoever stays is gone through after so many seconds (`openspec/changes/living-map/design.md`).
const PATIENCE: f64 = 1.0;
/// After so many others go aside.
const NOTICES_PUSH: f64 = 0.2;
/// Whoever is this near on the way of the player is in the way, in units.
const NEAR: f64 = 1.0;
/// So much more room than the two bodies need, to the side.
const ROOM: f64 = 4.0;
/// Who cannot go to the side goes so far ahead of the player.
const BACK: f64 = 64.0;
/// They go on with what they did when the player has been farther away than this for so many seconds.
const LEFT_ALONE: f64 = 64.0;
const GOES_ON_AFTER: f64 = 1.0;
/// The steps out of a line that leads through the player, the shorter one first. `off`: from the player to
/// whoever makes them.
fn beside(off: DVec3, line: DVec3) -> [DVec3; 2] {
    let left = line.truncate().perp();
    let off = off.truncate().dot(left);
    // Bodies have corners: across them they are wider.
    let widths = WALKER.width.midpoint(PLACEHOLDERS.width);
    let far = widths * left.abs().element_sum() + ROOM;
    let side = if off < 0.0 { -1.0 } else { 1.0 };
    [side, -side].map(|side| (left * (side * far - off)).extend(0.0))
}

/// Somebody makes way for the player.
pub(crate) struct Aside {
    errand: u64,
    /// The last step in which the player was near.
    near: u64,
}
keep!(struct Aside { errand, near });

impl Game {
    pub(crate) fn let_pass(&mut self, player: &Player, controls: &Controls) {
        self.face_whom_they_let_pass(player);
        let pushed = std::mem::take(&mut self.pushed);
        let [forward, left] = controls.walk;
        let yaw = controls.look[1];
        let way = rotation([0.0, yaw, 0.0]) * Vec3::new(forward, left, 0.0);
        let way = way.as_dvec3().normalize_or_zero() * NEAR;
        if way == DVec3::ZERO || player.is_apart() {
            return;
        }
        for id in self.people.clone() {
            if self.is_furniture(id) {
                continue;
            }
            let object = &self.objects[&id];
            let Some(mover) = object.mover.filter(|_| object.is_solid) else {
                continue;
            };
            let (body, feet) = (player.body(), player.feet());
            if self.world.meet(mover, body, feet, way).is_none() {
                continue;
            }
            let time = pushed.get(&id).map_or(1, |time| time + 1);
            self.pushed.insert(id, time);
            // Nobody goes along with a player who walks out of them.
            let is_shut_in = time > steps(NOTICES_PUSH)
                && self.world.is_solid(mover)
                && self.makes_way(id)
                && !self.is_stepping_aside(id)
                && !self.go_aside(id, mover, feet, way);
            if time > steps(PATIENCE) || is_shut_in {
                self.give_way(id, mover);
            }
        }
    }

    /// The same for everybody who stands where the player comes into the map.
    pub(crate) fn let_out(&mut self, player: &Player) {
        for id in self.people.clone() {
            if let Some(mover) = self.objects[&id].mover
                && self.is_inside(id, player, player.feet())
            {
                self.give_way(id, mover);
            }
        }
    }

    /// As long as the player is inside, `appearing` keeps it so.
    pub(crate) fn give_way(&mut self, id: Id, mover: usize) {
        self.world.set_solid(mover, false);
        self.appearing.insert(id);
    }

    fn makes_way(&self, id: Id) -> bool {
        let object = &self.objects[&id];
        let is_foe = matches!(&object.kind, Kind::Enemy(enemy) if !self.is_ally(enemy));
        let walk = self.pace(id, self.gait_for(id, USUAL_WALK));
        SPEAKERS.contains(&&object.class[..])
            && !is_foe
            && (self.has_time(id) || self.is_busy_on_foot(id))
            && walk.is_some_and(|walk| walk.speed >= 1.0)
            && !self.ignores_push(id)
    }

    pub(crate) fn is_stepping_aside(&self, id: Id) -> bool {
        let aside = self.persons.get(&id).and_then(|own| own.aside.as_ref());
        aside.is_some_and(|own| self.is_under_way(id, own.errand))
    }

    /// Whether somebody who is busy still makes way. `Some(false)` comes once, when they can go on, and
    /// `None` for all others.
    pub(crate) fn still_makes_way(&mut self, id: Id, player: &Player) -> Option<bool> {
        let far = player.feet().distance(self.objects[&id].place.translation);
        let is_near = far < LEFT_ALONE || self.is_stepping_aside(id);
        let now = self.now;
        let person = self.persons.get_mut(&id)?;
        let aside = person.aside.as_mut()?;
        if is_near {
            aside.near = now;
        }
        let is_over = now - aside.near > steps(GOES_ON_AFTER);
        if is_over {
            person.aside = None;
        }
        Some(!is_over)
    }

    /// The corners of a way past the player, who stands where somebody walks, to a place on their way.
    /// `None` if there is no room, or if the player stands where they want to.
    pub(crate) fn way_past(
        &mut self,
        id: Id,
        feet: DVec3,
        ahead: DVec3,
        rest: impl Fn(f64) -> DVec3,
    ) -> Option<[DVec3; 4]> {
        let mover = self.objects[&id].mover?;
        let here = self.objects[&id].place.translation;
        let [side, _] = beside(DVec3::ZERO, ahead);
        let far = (feet - here).truncate().dot(ahead.truncate()) + side.length();
        let back = rest(far);
        if (back - feet).truncate().length() < side.length() - ROOM {
            return None;
        }
        self.world.set_solid(mover, false);
        let ways = beside(here - feet, ahead).map(|aside| [here, here + aside]);
        let mut ways = ways.map(|[a, b]| [a, b, b + ahead * far, back]).into_iter();
        let way = ways.find(|way| way.windows(2).all(|part| self.can_walk(part[0], part[1])));
        self.world.set_solid(mover, true);
        way
    }

    /// Out of the line in which the player walks, to the nearer side if there is room, or ahead. Returns
    /// `false` if there is none.
    fn go_aside(&mut self, id: Id, mover: usize, feet: DVec3, way: DVec3) -> bool {
        let here = self.objects[&id].place.translation;
        let places = beside(here - feet, way).into_iter().chain([way * BACK]);
        // Others are in the way here, but nobody is in the own way.
        self.world.set_solid(mover, false);
        let place_aside = places
            .map(|way| here + way)
            .find(|there| self.can_walk(here, *there));
        self.world.set_solid(mover, true);
        let Some(there) = place_aside else {
            return false;
        };
        let errand = self.send(id, id, there, USUAL_WALK, 0.0);
        let near = self.now;
        self.persons.entry(id).or_default().aside = Some(Aside { errand, near });
        self.excuse(id);
        true
    }

    fn face_whom_they_let_pass(&mut self, player: &Player) {
        for id in self.people.clone() {
            if self.is_stepping_aside(id) {
                self.look_aside(id, player.feet());
            } else if !self.is_busy_on_foot(id)
                && let Some(person) = self.persons.get_mut(&id)
            {
                // Whoever has no place to go back to stays there.
                person.aside = None;
            }
        }
    }
}
