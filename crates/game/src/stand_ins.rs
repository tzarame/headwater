//! TEMPORARY: what others would do on the way through the first maps, until they do it by themselves.
//! `docs/behaviour/map-logic.md`, 5.3. All of it is here: delete this file and its calls then.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK, between};
use headwater_world::placement;

use crate::Game;
use crate::decisions::SAME_PLACE;
use crate::exits::ARRIVES;
use crate::object::{Id, Keys, Kind};
use crate::signals::{Connection, steps};

/// Whoever comes here without this weapon gets it: the cops on the way who would drop it do not fight
/// yet (`docs/behaviour/enemies.md`, section 9).
const GIFT: (&str, &str) = ("d1_canals_01a", "weapon_pistol");

/// If the barrels that break the grate of a map do not all explode, it opens after so many seconds
/// (5.2): which of them the map lights, and what happens then in any case.
const GRATE: (&str, &str) = ("d1_canals_01a", "sewerbarrels_5");
const OPENS_AFTER: f64 = 40.0;
const OPENS: [[&str; 3]; 2] = [
    ["sewerbarrels_gate_intact", "kill", ""],
    ["sewerbarrels_gate_broken", "enable", ""],
];

/// The gate of the first boat opens so many seconds after the player has sat down, if nobody has opened it by
/// then (`docs/behaviour/vehicles.md`, 1.4). This relay does it, and only once.
const DOCK: (&str, &str) = ("d1_canals_05", "relay_airboat_gateopen");
const DOCK_OPENS_AFTER: f64 = 40.0;

/// Nobody gets out of the pit of a map without the see-saw, and it needs so many of these blocks. They come
/// from the map before through this landmark, but the player can have carried them away there
/// (`docs/behaviour/map-transition.md`, 3).
const BLOCKS: (&str, &str) = ("d1_canals_02", "canals_trans_01a02");
const BLOCK: (&str, &str) = ("prop_physics", "global_newgame_spawner_suit");
const NEEDED: usize = 4;

/// The boat gets over a wall with this plank if barrels below its far end hold it up. Even all of them leave
/// it a bit too low for that jump, so as soon as they have lifted it nearly to where the map draws it, by so
/// many degrees, it goes there, so many degrees in a second, and stays (`docs/behaviour/vehicles.md`, 6.2).
const PLANK: (&str, &str) = ("d1_canals_06", "canals_physbox_teeterbridge01");
const NEARLY: f64 = 3.0;
const GOES_ON: f64 = 3.0;

/// Another one is pulled up by a basket full of heavy things, and nothing pulls over a wheel yet
/// (`phys_pulleyconstraint`): as soon as this lever is thrown it goes up by itself, by so many degrees in so
/// many seconds (`docs/behaviour/vehicles.md`, 6.2).
const RAMP: (&str, &str, &str) = ("d1_canals_11", "ramp", "lever_door1");
const RISES_BY: f64 = 33.0;
const RISES_IN: f64 = 2.0;

/// The way out of a map waits until this counter knows of four dead soldiers. The citizens there kill them,
/// but if it still counts after so many seconds the rest of them dies (`docs/behaviour/way-ravenholm.md`,
/// 2.7): what lets them all in, and who they are.
const DEAD: (&str, &str) = ("d1_town_05", "warehouse_deadcombine_counter");
const DEAD_AFTER: f64 = 120.0;
const LETS_IN: (&str, &str) = ("warehouse_standoff_template", "forcespawn");
const DIE: [&str; 3] = ["warehouse_soldier", "end_soldier_4", "end_soldier_5"];

/// What nobody does yet on the way through the prison: `docs/behaviour/way-prison.md`, 2.5, with the numbers
/// of `openspec/changes/prison/design.md`. Whatever sends the first signal on this map also sends the second
/// one, so many seconds later. If somebody has done it by then nothing happens: the relay works only once, and
/// the counter is at its end already.
struct Missing {
    note: &'static str,
    map: &'static str,
    signal: (&'static str, &'static str),
    also: [&'static str; 3],
    after: f64,
}
const MISSING: [Missing; 6] = [
    Missing {
        note: "Т1: the door of the showers falls without the antlion guard",
        map: "d2_prison_03",
        signal: ("showers_guard", "wake"),
        also: ["relay_breakdoor", "trigger", ""],
        after: 5.0,
    },
    Missing {
        note: "Т2: the first four soldiers count as dead",
        map: "d2_prison_03",
        signal: ("soldier_group_1_spawner", "forcespawn"),
        also: ["combine_death_counter", "setvalue", "4"],
        after: 10.0,
    },
    // The fights go by the clock of the map once the turrets stand (3.6 and 3.7). Whoever has not placed them
    // after a minute fights without them.
    Missing {
        note: "Т4: the turrets of the second fight count as placed",
        map: "d2_prison_07",
        signal: ("func_door_room5_lockers", "kill"),
        also: ["math_room5_count_turrets", "setvalue", "3"],
        after: 60.0,
    },
    Missing {
        note: "Т4: the same by the other button",
        map: "d2_prison_07",
        signal: ("func_door_room6_lockers", "kill"),
        also: ["math_room5_count_turrets", "setvalue", "3"],
        after: 60.0,
    },
    Missing {
        note: "Т4: the turrets at the teleport count as placed",
        map: "d2_prison_08",
        signal: ("func_door_lockers", "kill"),
        also: ["math_count_turrets", "setvalue", "2"],
        after: 60.0,
    },
    // This one stays: whoever does not find anything to block the fan with gets on too (3.2.1). The map does
    // the rest when the fan turns slower.
    Missing {
        note: "of the fan: its motor gives up after a minute",
        map: "d2_prison_03",
        signal: ("fan_motor", "turnon"),
        also: ["fan_motor", "turnoff", ""],
        after: 60.0,
    },
];

impl Game {
    /// З1: if a bridge field remained on after restoring the map (way-coast.md, 3.6).
    pub(crate) fn open_bridge(&mut self, landmark: &str) {
        if self.map.name != "d2_coast_07"
            || landmark != "landmark_d2_coast_07-08"
            || self.globals.get("bridge_gate_open") != Some(&true)
        {
            return;
        }
        let mut changed = false;
        for id in self.find("bridge_field_02") {
            if let Kind::Brush(solidity) = self.objects[&id].kind
                && self.objects[&id].is_visible
            {
                self.switch_on(id, solidity, false);
                changed = true;
            }
        }
        if changed {
            self.notes
                .push("temporary stand-in З1: bridge fields disabled".into());
        }
    }

    /// Raises the ramp once its lever is thrown.
    pub(crate) fn raise_ramp(&mut self, player: &mut Player) {
        let (map, name, lever) = RAMP;
        if self.map.name != map {
            return;
        }
        let is_thrown =
            |id: &Id| matches!(&self.objects[id].kind, Kind::Door(door) if door.ajar().is_open);
        if !self.find(lever).iter().any(is_thrown) {
            return;
        }
        for id in self.find(name) {
            let object = &self.objects[&id];
            let step = RISES_BY.to_radians() * TICK.as_secs_f64() / RISES_IN;
            let way = object.place.transform_vector3(DVec3::NEG_X);
            if way.z.asin() + step > RISES_BY.to_radians() {
                continue;
            }
            let place = object.place * DAffine3::from_rotation_y(step);
            self.with_kind(id, |game, kind| {
                if let Kind::Thing(thing) = kind
                    && !thing.is_frozen
                {
                    game.hold_still(id, thing, true);
                    let note = format!("temporary stand-in for the basket: {name} rises");
                    game.notes.push(note);
                }
            });
            self.push(id, place, player, false);
        }
    }

    /// Before anybody sees the map the plank has sunk already.
    pub(crate) fn raise_plank(&mut self, player: &mut Player) {
        let (map, name) = PLANK;
        if self.map.name != map {
            return;
        }
        for id in self.find(name) {
            let object = &self.objects[&id];
            let (place, drawn) = (object.place, object.start);
            let [now, there] = [place, drawn].map(|own| own.to_scale_rotation_translation().1);
            let left = now.angle_between(there).to_degrees();
            let is_held = matches!(&object.kind, Kind::Thing(thing) if thing.is_frozen);
            if place == drawn || !is_held && left > NEARLY {
                continue;
            }
            if !is_held {
                self.with_kind(id, |game, kind| {
                    if let Kind::Thing(thing) = kind {
                        game.hold_still(id, thing, true);
                    }
                });
                let note = format!("the barrels have lifted {name}, and it stays up");
                self.notes.push(note);
            }
            let step = GOES_ON * TICK.as_secs_f64();
            let next = between(place, drawn, (step / left).min(1.0));
            self.push(id, next, player, false);
        }
    }

    /// Puts as many blocks there as should have come along through this landmark and have not.
    pub(crate) fn bring_blocks(&mut self, landmark: &str) {
        if (&self.map.name[..], landmark) != BLOCKS {
            return;
        }
        let is_it =
            |own: &Entity| (&own.name("classname")[..], &own.name("targetname")[..]) == BLOCK;
        let there = |own: &Entity| placement::exact(own).translation;
        let entities = self.entities.clone();
        let (come, own): (Vec<_>, Vec<_>) =
            (entities.iter().enumerate()).partition(|(_, own)| own.get(ARRIVES).is_some());
        let own: Vec<_> = own.into_iter().filter(|(_, own)| is_it(own)).collect();
        // Those of the map before have no name.
        let model = own.first().map(|(_, own)| own.name("model"));
        let come = come
            .into_iter()
            .filter(|(_, own)| Some(own.name("model")) == model);
        let come: Vec<_> = come.collect();
        let is_taken = |place: DVec3| {
            let mut come = come.iter();
            come.any(|(_, other)| there(other).distance(place) < SAME_PLACE)
        };
        let free = own.into_iter().filter(|(_, own)| !is_taken(there(own)));
        let missing: Vec<_> = free.take(NEEDED.saturating_sub(come.len())).collect();
        let made: Vec<_> = missing
            .into_iter()
            .map(|(number, own)| self.create(number, own, placement::exact(own)))
            .collect();
        if !made.is_empty() {
            let note = format!("{} blocks for the see-saw did not come along", made.len());
            self.notes.push(note);
        }
        self.settle(&made);
    }

    /// Gives the player what others would have left behind.
    pub(crate) fn help_out(&mut self) {
        self.open_the_grate();
        self.open_the_dock();
        self.end_the_standoff();
        let map = self.map.clone();
        for own in MISSING.iter().filter(|own| own.map == map.name) {
            if self.also_send(own.signal, &[own.also], own.after) {
                self.notes.push(format!("temporary stand-in {}", own.note));
            }
        }
        let (map, class) = GIFT;
        if self.map.name == map && self.kit.has_suit && self.take_missing(class) {
            self.notes.push(format!(
                "temporary stand-in for the first cops: {class} is given"
            ));
        }
    }

    fn open_the_grate(&mut self) {
        let (map, barrel) = GRATE;
        if self.map.name == map {
            self.also_send((barrel, "ignite"), &OPENS, OPENS_AFTER);
        }
    }

    /// Whatever sends the signal to this target also sends the others, each a target, an input and its
    /// parameter, so many seconds later. Returns whether anything does.
    fn also_send(&mut self, signal: (&str, &str), others: &[[&str; 3]], after: f64) -> bool {
        let is_it = |own: &&Connection| (&own.target[..], &own.input[..]) == signal;
        let mut is_found = false;
        for object in self.objects.values_mut() {
            let Some(first) = object.connections.iter().find(is_it).cloned() else {
                continue;
            };
            is_found = true;
            let others = others.iter().map(|[target, input, parameter]| Connection {
                target: (*target).to_owned(),
                input: (*input).to_owned(),
                parameter: (*parameter).to_owned(),
                delay: steps(after),
                ..first.clone()
            });
            object.connections.extend(others);
        }
        is_found
    }

    fn open_the_dock(&mut self) {
        if self.map.name != DOCK.0 {
            return;
        }
        let once = Connection::read("OnTrigger", &format!("{},Disable,,0,1", DOCK.1));
        for id in self.find(DOCK.1) {
            if let Some(object) = self.objects.get_mut(&id) {
                object.connections.extend(once.clone());
            }
        }
    }

    /// What a new boat sends besides what the map wants.
    pub(crate) fn asks_for_the_dock(&self) -> Option<Connection> {
        let asks = format!("{},Trigger,,{DOCK_OPENS_AFTER},1", DOCK.1);
        Connection::read("PlayerOn", &asks).filter(|_| self.map.name == DOCK.0)
    }

    /// The counter is asked for its number then. If it has got to its end it is gone, and does not answer.
    fn end_the_standoff(&mut self) {
        let (map, counter) = DEAD;
        if self.map.name != map {
            return;
        }
        let lets_in = |own: &&Connection| (&own.target[..], &own.input[..]) == LETS_IN;
        let Some(first) = self
            .objects
            .values()
            .find_map(|own| own.connections.iter().find(lets_in).cloned())
        else {
            return;
        };
        for object in self.objects.values_mut() {
            if object.connections.iter().any(|own| lets_in(&own)) {
                object.connections.push(Connection {
                    target: counter.to_owned(),
                    input: "getvalue".to_owned(),
                    delay: steps(DEAD_AFTER),
                    ..first.clone()
                });
            }
            if object.name == counter {
                object.connections.extend(DIE.map(|name| Connection {
                    output: "OnGetValue".to_owned(),
                    target: name.to_owned(),
                    input: "sethealth".to_owned(),
                    parameter: "0".to_owned(),
                    delay: 0,
                    ..first.clone()
                }));
            }
        }
    }

    fn take_missing(&mut self, class: &str) -> bool {
        !self.kit.weapons.contains_key(class) && self.take_weapon(class) > 0
    }
}
