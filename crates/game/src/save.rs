//! The state of a map in the middle of a game, for the full part of a save, and the game made from it
//! again. `docs/behaviour/menu-saves.md`, sections 3.4 and 4.
//!
//! What becomes of each field stands below the definition of its type, see
//! [`keep`](headwater_world::keep). Here is only the state of the whole game, and what has to be made
//! anew: bodies in the two worlds of collisions.

use std::collections::BTreeSet;
use std::rc::Rc;

use glam::DAffine3;
use headwater_formats::bsp::Map;
use headwater_formats::crc32;
use headwater_movement::{Pieces, Player};
use headwater_world::arms::Arsenal;
use headwater_world::keep::{Keep, Reader, Shape, Writer};
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;
use headwater_world::vehicles::{CRANE, MAGNET};
use headwater_world::{keep, placement};

use crate::Game;
use crate::bodies::{Kept, NO_CORNERS, Tie};
use crate::limp::Limp;
use crate::object::{Id, Kind, Object, PLAYER};
use crate::people::Person;

/// To be raised only if a field means something else than before and is still called the same.
const MEANING: u32 = 1;
/// More things than this are in no map with their numbers in the world of collisions.
const MOST_MOVERS: usize = 1 << 16;

keep!(state Game {
    kit, next, names, acting, people, targets, ending, leaders, errands, activator, player_eyes,
    player_eyes_before, player_feet, appearing, pushed, barriers, hits, pressed, player_moves, awake, lingers,
    is_crowded, is_busy, stands, leaning, held, wants_throw, now, queue, is_overloaded, globals, told, rules_over, gone,
    random, copies, hands, items, supplied, breath, sprint, burning, fires, bursts, pools, current, pushed_along, jolts,
    quakes, shaken, zoom, focus, credits,
    keeps_low, is_below, noises, corpses, falls_softly, falls_free, searched, damage_filters, exclusions, radios,
    blasts, sparks, wakes, traces, look, was_using, noted, unknown, claws, passing, debris, fiery, thrown, magnets,
    persons, searchlights, dogs, boats, tanks, mans, laser, bombs, rollers, hoppers, apcs, turrets, finders, mortars, canisters, launchers, nests, cameras, beams, squad, sensors, ride, ropes, relations,
} left {
    // From the map and the files. `find_plays` looks there for scenes.
    map, seal, entities, shapes, clips, holds, matter, magnetic, vehicles, sieves, fences, panes, sand, limits, hints, timing, arms, passages,
    // For one step, and empty after it.
    moved, brought, jump, chain, events, clatter, has_new_ladders, wants, struck, blast_reach,
    // For the log.
    warnings, notes, is_traced,
    // The settings of the user have it.
    difficulty,
    // Nobody saves in the moment of leaving, dying or losing, nor before the last wish is granted.
    exit, died, defeat, asks, is_denied, gaze, opens, is_over,
    // Whoever loads a save sees the map at once.
    veil,
    // See `put_objects`.
    world, bodies, objects, owners, pieces, things, joints, hooks, limps,
});

/// How the player meets a thing: its number in the world and what differs from the thing itself.
struct Solid {
    number: usize,
    is_solid: bool,
    holds: Option<[bool; 2]>,
    place: Option<DAffine3>,
    /// `None`: as the map gives it.
    shape: Option<Pieces>,
}
keep!(struct Solid { number, is_solid, holds, place, shape });

/// What the version of the format is computed from.
fn version() -> u32 {
    let mut shape = Shape::default();
    shape.begin::<()>(&MEANING.to_string());
    Player::shape(&mut shape);
    Game::shape_state(&mut shape);
    Object::shape(&mut shape);
    Solid::shape(&mut shape);
    <(Limp, Tie, Kept)>::shape(&mut shape);
    shape.version()
}

/// Whether a state is of this version of the engine and of this map.
pub fn fits(map: &Map, data: &[u8]) -> bool {
    let from = &mut Reader { bytes: data };
    let is_it = |own: Result<u32, String>, wanted| own.is_ok_and(|own| own == wanted);
    is_it(u32::take(from), version()) && is_it(u32::take(from), seal(map, map.entities.len()))
}

/// Tells a map with its first `count` entities from all others and from what it was before somebody changed
/// it.
pub fn seal(map: &Map, count: usize) -> u32 {
    let mut own = Writer::default();
    map.name.put(&mut own);
    map.revision.put(&mut own);
    [map.models.len(), map.brushes.len(), map.nodes.len()].put(&mut own);
    let entities = map.entities.iter().take(count);
    for (key, value) in entities.flat_map(|entity| &entity.pairs) {
        key.put(&mut own);
        value.put(&mut own);
    }
    crc32(&own.bytes)
}

/// A place, if any bit of it is another one: 0 and -0 are equal and not the same.
fn other_than(usual: DAffine3, own: DAffine3) -> Option<DAffine3> {
    let [a, b] = [usual, own].map(|place| place.to_cols_array().map(f64::to_bits));
    (a != b).then_some(own)
}

impl Game {
    /// Everything that is needed to go on from here, between two steps. An error tells what is in the
    /// map that nobody can keep yet.
    pub fn save(&self, player: &Player) -> Result<Vec<u8>, String> {
        let mut to = Writer::default();
        self.write(player, &mut to);
        match to.refusal {
            None => Ok(to.bytes),
            Some(what) => Err(format!("{what} cannot be saved")),
        }
    }

    /// The same for a writer with marks, to compare two games.
    pub fn write(&self, player: &Player, to: &mut Writer) {
        if self.exit.is_some() || self.is_over || self.is_helpless() {
            to.refuse("somebody who leaves or is dead");
        }
        if self.gaze.is_some() || self.intro().is_some() || self.is_veiled() {
            to.refuse("a view that the map has taken");
        }
        version().put(to);
        self.seal.put(to);
        player.put(to);
        self.put_state(to);
        self.put_objects(to);
    }

    /// The game in the moment of [`Self::save`], and the player. All that comes from files has to be the
    /// same.
    pub fn restore(
        map: Rc<Map>,
        solids: Solids,
        timing: Timing,
        arms: Rc<Arsenal>,
        data: &[u8],
    ) -> Result<(Self, Player), String> {
        let known = map.entities.len();
        Self::restore_part(map, solids, timing, arms, data, known)
    }

    /// The same in a map that has more entities than the first `known` ones, which are not there yet.
    pub(crate) fn restore_part(
        map: Rc<Map>,
        solids: Solids,
        timing: Timing,
        arms: Rc<Arsenal>,
        data: &[u8],
        known: usize,
    ) -> Result<(Self, Player), String> {
        let seal = seal(&map, known);
        let mut game = Self::empty(map, solids);
        (game.timing, game.arms) = (timing, arms);
        let from = &mut Reader { bytes: data };
        if u32::take(from)? != version() {
            return Err("it is from another version of the engine".to_owned());
        }
        if u32::take(from)? != seal {
            return Err("the map is another one now".to_owned());
        }
        let player = Player::take(from)?;
        game.take_state(from)?;
        game.find_plays()?;
        game.take_objects(from)?;
        if !from.bytes.is_empty() {
            return Err("there is something after its end".to_owned());
        }
        game.check()?;
        Ok((game, player))
    }

    /// Classes of the things that nobody can save yet.
    pub fn unsaved(&self) -> BTreeSet<&str> {
        let is_refused = |object: &&Object| {
            let mut to = Writer::default();
            object.put(&mut to);
            to.refusal.is_some()
        };
        let all = self.objects.values().filter(is_refused);
        all.map(|object| &object.class[..]).collect()
    }

    fn put_objects(&self, to: &mut Writer) {
        self.pieces.put(to);
        (self.objects.len() as u32).put(to);
        for (id, object) in &self.objects {
            to.mark(|| format!("#{id} {} {}", object.class, object.name));
            id.put(to);
            object.put(to);
            to.mark(|| "start".to_owned());
            other_than(object.place, object.start).put(to);
            let solid = object.mover.map(|number| {
                let (shape, holds) = self.world.shape(number);
                let own = self.shapes.get(&object.entity).map(|own| &own.pieces);
                let is_own = own.is_some_and(|own| Rc::ptr_eq(own, shape));
                Solid {
                    number,
                    is_solid: self.world.is_solid(number),
                    holds,
                    place: other_than(object.place, self.world.place(number)),
                    shape: (!is_own).then(|| shape.clone()),
                }
            });
            to.mark(|| "world".to_owned());
            solid.put(to);
            let body = object.body.map(|body| self.bodies.is_solid(body));
            to.mark(|| "body".to_owned());
            body.put(to);
        }
        let ties = self.joints.iter().filter_map(|id| {
            let Kind::Joint(joint) = &self.objects[id].kind else {
                return None;
            };
            Some((*id, self.bodies.tie(joint.handle?)?))
        });
        let hooks = self.hooks.iter();
        let ties = ties.chain(hooks.filter_map(|(id, hook)| Some((*id, self.bodies.tie(*hook)?))));
        to.mark(|| "#physics".to_owned());
        ties.collect::<Vec<_>>().put(to);
        self.limps.put(to);
        let ties = self.limps.iter().flat_map(|(id, limp)| {
            let ties = limp.ties(&self.bodies);
            ties.map(|(number, tie)| (*id, number, tie))
        });
        ties.collect::<Vec<_>>().put(to);
        self.bodies.kept().put(to);
    }

    fn take_objects(&mut self, from: &mut Reader) -> Result<(), String> {
        let pieces: usize = Keep::take(from)?;
        for _ in 0..u32::take(from)? {
            let id = Id::take(from)?;
            let mut object = Object::take(from)?;
            let start: Option<_> = from.field("start")?;
            object.start = start.unwrap_or(object.place);
            let text = self
                .entities
                .get(object.entity)
                .ok_or("a thing is not of this map")?;
            object.from_map = placement::exact(text).inverse();
            let own = self.shapes.get(&object.entity);
            let own = own.map(|own| own.pieces.clone());
            let solid: Option<Solid> = from.field("world")?;
            // What the body gets if it is not as the map has it.
            let other = match &solid {
                Some(solid) => solid.shape.clone(),
                None => own.as_ref().map(|_| Pieces::default()),
            };
            if let Some(solid) = solid {
                let shape = solid.shape.or(own).ok_or("a thing has lost its shape")?;
                if solid.number >= MOST_MOVERS || self.owners.insert(solid.number, id).is_some() {
                    return Err("too many things".to_owned());
                }
                if shape.iter().any(Vec::is_empty) {
                    return Err("a thing has a piece without corners".to_owned());
                }
                let place = solid.place.unwrap_or(object.place);
                (self.world).add_as(solid.number, shape, place, solid.is_solid);
                self.world.set_holds(solid.number, solid.holds);
                object.mover = Some(solid.number);
            }
            let body: Option<bool> = from.field("body")?;
            if self.objects.insert(id, object).is_some() {
                return Err("a thing is there twice".to_owned());
            }
            if let Some(is_solid) = body {
                self.add_body(id);
                let place = self.objects[&id].place;
                let corners = self.corners_of(id);
                let object = self.objects.get_mut(&id).expect("it was just made");
                // Without a shape it is only an end for joints.
                let bodies = &mut self.bodies;
                let body = *(object.body)
                    .get_or_insert_with(|| bodies.add_fixed(id, &[], NO_CORNERS, place));
                if let Some(shape) = other {
                    bodies.reshape(body, &shape, corners);
                }
                bodies.set_solid(body, is_solid);
            }
        }
        self.pieces = pieces;
        let ties: Vec<(Id, Tie)> = from.field("joints")?;
        let (ids, mut ties): (Vec<_>, Vec<_>) = ties.into_iter().unzip();
        self.limps = from.field("limps")?;
        for (id, limp) in &mut self.limps {
            let object = self.objects.get(id).ok_or("a body is missing")?;
            let body = self.timing.bodies.get(&object.entity);
            let ragdoll = body.and_then(|body| body.ragdoll.as_ref());
            limp.make_parts(*id, ragdoll.ok_or("a body cannot fall")?, &mut self.bodies)?;
        }
        let bends: Vec<(Id, usize, Tie)> = from.field("bends")?;
        let mut ends = Vec::new();
        for (id, number, tie) in bends {
            ends.push((id, number));
            ties.push(tie);
        }
        let mut handles = self.bodies.revive(from.field("bodies")?, &ties)?;
        for ((id, number), handle) in ends.into_iter().zip(handles.split_off(ids.len())) {
            let limp = self.limps.get_mut(&id).ok_or("a body is missing")?;
            limp.set_joint(number, handle)?;
        }
        for (id, handle) in ids.into_iter().zip(handles) {
            let object = self.objects.get_mut(&id).ok_or("a joint is missing")?;
            if let Kind::Joint(joint) = &mut object.kind {
                joint.handle = Some(handle);
                self.joints.insert(id);
            } else if [CRANE, MAGNET].contains(&&*object.class) {
                self.hooks.insert(id, handle);
            } else {
                return Err("a joint is missing".to_owned());
            }
        }
        Ok(())
    }

    /// Whether everything that is named is there. A file can be good and still say anything.
    fn check(&self) -> Result<(), String> {
        let sets = [
            &self.acting,
            &self.people,
            &self.barriers,
            &self.items,
            &self.fires,
        ];
        let sets = sets
            .into_iter()
            .chain([&self.pools, &self.appearing])
            .flatten();
        let names = self.names.iter().map(|(_, id)| id);
        let others = self.ending.keys().chain(self.leaders.keys());
        let mut named = sets.chain(names).chain(others).chain([&PLAYER]);
        if !named.all(|id| self.objects.contains_key(id)) || !self.has_boats() {
            return Err("it names things that are not there".to_owned());
        }
        if !self.panes().all(|(_, pane, _)| pane.is_sound()) {
            return Err("a pane is damaged".to_owned());
        }
        let is_of_map = |number: &usize| *number < self.entities.len();
        if !self.queue.senders().all(is_of_map) {
            return Err("a signal comes from outside of the map".to_owned());
        }
        if !self.hands.fit(&self.arms) {
            return Err("the hands hold a weapon that is not there".to_owned());
        }
        let is_whole =
            |object: &Object| !matches!(&object.kind, Kind::Queue(own) if !own.is_whole());
        if !self.persons.values().all(Person::is_whole) || !self.objects.values().all(is_whole) {
            return Err("somebody is on a way that is none".to_owned());
        }
        for (id, object) in &self.objects {
            if let Kind::Template(own) = &object.kind
                && !own.entities.iter().all(is_of_map)
            {
                return Err("a template names what is not in the map".to_owned());
            }
            let children: BTreeSet<_> = object.children.iter().collect();
            if children.len() != object.children.len() {
                return Err("a thing hangs on another one twice".to_owned());
            }
            let is_child = |child: &Id| {
                let parent = self.objects.get(child).and_then(|child| child.parent);
                parent.is_some_and(|(parent, _)| parent == *id)
            };
            let has_child = |(parent, _): (Id, _)| {
                let parent = self.objects.get(&parent);
                parent.is_some_and(|parent| parent.children.contains(id))
            };
            let mut above = object.parent;
            // No way up is longer than there are things.
            let ends = self.objects.keys().any(|_| {
                above = above.and_then(|(id, _)| self.objects.get(&id)?.parent);
                above.is_none()
            });
            if !ends
                || !object.children.iter().all(is_child)
                || !object.parent.is_none_or(has_child)
            {
                return Err("things hang on each other in a circle".to_owned());
            }
        }
        Ok(())
    }
}
