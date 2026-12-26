//! What hangs on something else, and what people have in their hands.
//! `docs/behaviour/map-logic.md`, 3.14, and `docs/behaviour/acting.md`, 7.7.
//!
//! What they leave open is decided here:
//! - Only what hangs on a point of a model stops nobody meanwhile. The doors of a train hang on it too,
//!   and one has to stand on others.
//! - What somebody holds is a thing of its own that is never seen: the picture of the person shows it.
//!   So signals find it, and it goes when the person goes.

use glam::DAffine3;
use headwater_world::objects::{LOADS, USUAL_WALK, WALK};

use crate::Game;
use crate::decisions::MOST_OBJECTS;
use crate::object::{Id, Kind, Object};

impl Game {
    /// The signals `SetParent`, `SetParentAttachment` and `ClearParent`. Whatever cannot be done
    /// changes nothing.
    pub(crate) fn hang_by_signal(&mut self, id: Id, input: &str, parameter: &str, activator: Id) {
        let parameter = parameter.trim().to_ascii_lowercase();
        let has_done = match input {
            "setparentattachment" => self.hang_on_point(id, &parameter),
            // The people in the train of `d1_trainstation_01` have to walk out of it after that.
            "setparent" if !parameter.is_empty() => {
                let parent = self.find_for(&parameter, id, activator).first().copied();
                parent.is_some_and(|parent| self.attach(id, parent))
            }
            _ => {
                self.take_off(id);
                true
            }
        };
        if !has_done {
            self.note_once(id, &format!("cannot hang on {parameter}"));
        }
    }

    pub(crate) fn hang_on_point(&mut self, id: Id, point: &str) -> bool {
        let Some((parent, _)) = self.objects[&id].parent else {
            return false;
        };
        let there = &self.objects[&parent];
        let body = self.timing.bodies.get(&there.entity);
        if body.is_some_and(|body| !body.has_point(point)) {
            return false;
        }
        let place = there.place;
        self.set_solid(id, false);
        self.meet_things(id, false);
        if let Some(object) = self.objects.get_mut(&id) {
            object.parent = Some((parent, DAffine3::IDENTITY));
            object.point = Some(point.to_owned());
        }
        self.put(id, place);
        true
    }

    /// It stays where it is seen now.
    pub(crate) fn take_off(&mut self, id: Id) {
        let was_on_point = self.objects[&id].point.is_some();
        let place = self.seen_at(id);
        self.detach(id);
        if was_on_point {
            self.put(id, place);
            self.meet_things(id, true);
            let object = &self.objects[&id];
            match object.kind {
                Kind::Brush(solidity) => self.switch_on(id, solidity, object.is_visible),
                _ => self.set_solid(id, self.stops_somebody(id)),
            }
        }
    }

    /// Whether other loose things notice this one, if it has a weight itself.
    pub(crate) fn meet_things(&mut self, id: Id, does_meet: bool) {
        let body = self.objects[&id].body;
        if let Some(body) = body.filter(|_| self.things.contains(&id)) {
            self.bodies.set_solid(body, does_meet);
        }
    }

    /// Where a thing is seen: its own place, or the point of the parent on which it hangs.
    pub(crate) fn seen_at(&self, id: Id) -> DAffine3 {
        let object = &self.objects[&id];
        let on_point = object.parent.zip(object.point.as_deref());
        let there = on_point.and_then(|((parent, _), point)| self.point_on(parent, point));
        there.unwrap_or(object.place)
    }

    /// Where a point of the model of a thing is, if it has one with this name.
    pub(crate) fn point_on(&self, id: Id, point: &str) -> Option<DAffine3> {
        let holder = &self.objects[&id];
        let body = self.timing.bodies.get(&holder.entity)?;
        let seconds = self.time(1.0) - crate::seconds(holder.born);
        let stance = self.stance(id, 1.0);
        body.point(point, self.seen_at(id), seconds, stance.as_ref())
    }

    // Hands.

    /// The thing in the hand of somebody.
    pub(crate) fn held_by(&self, person: Id) -> Option<Id> {
        let mut all = self.objects.get(&person)?.children.iter().copied();
        all.find(|id| matches!(self.objects[id].kind, Kind::InHand))
    }

    /// `GiveWeapon`. It takes the place of what is there.
    pub(crate) fn give(&mut self, person: Id, class: &str) {
        self.arm(person, class);
        let body = self.timing.bodies.get(&self.objects[&person].entity);
        let is_known = body.is_some_and(|body| body.holds.iter().any(|own| own == class));
        if is_known && self.objects.len() < MOST_OBJECTS {
            self.put_into_hand(person, class);
        } else {
            self.note_once(person, &format!("gets no {class} into the hand"));
        }
    }

    pub(crate) fn put_into_hand(&mut self, person: Id, class: &str) {
        if let Some(before) = self.held_by(person) {
            self.remove(before, false);
        }
        let holder = &self.objects[&person];
        // Without this name a map cannot take it away again.
        let name = match &holder.name[..] {
            "" => String::new(),
            name => format!("{name}_weapon"),
        };
        let thing = Object {
            class: class.to_owned(),
            name,
            is_visible: false,
            born: self.now,
            ..Object::new(holder.entity, holder.place, Kind::InHand)
        };
        let id = self.next;
        self.next += 1;
        if !thing.name.is_empty() {
            self.names.insert((thing.name.clone(), id));
        }
        self.objects.insert(id, thing);
        self.attach(id, person);
    }

    /// How somebody walks and stands with a load in the hand. `None` without one.
    fn burden(&self, person: Id) -> Option<(&'static str, &'static str)> {
        let class = &self.objects[&self.held_by(person)?].class;
        let load = LOADS.iter().find(|(own, ..)| own == class);
        load.map(|(_, walk, idle)| (*walk, *idle))
    }

    /// The walk that somebody shows who is asked for one.
    pub(crate) fn gait_for<'a>(&self, person: Id, movement: &'a str) -> &'a str {
        let load = self.burden(person).map(|(walk, _)| walk);
        let load = load.filter(|walk| self.pace(person, walk).is_some());
        match load {
            Some(walk) if [WALK, USUAL_WALK].contains(&movement) => walk,
            _ => movement,
        }
    }

    /// How somebody stands, if that is not the usual way.
    pub(crate) fn load_idle(&self, person: Id) -> Option<&'static str> {
        let idle = self.burden(person)?.1;
        self.pace(person, idle).map(|_| idle)
    }
}
