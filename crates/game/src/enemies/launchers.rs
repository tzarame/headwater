//! `npc_launcher`: rockets that the map lets fly, along its path or straight at what it names.
//! `docs/behaviour/enemies.md`, 5.2. A rocket without a path bursts where its target was when it left.

use std::collections::BTreeSet;

use headwater_formats::bsp::Entity;
use headwater_world::enemies::{LAUNCHER, missile_of};
use headwater_world::keep;

use crate::object::{Id, Keys, Kind};
use crate::rockets::{Course, Rocket, flying};
use crate::signals::steps;
use crate::{Event, Game};

pub struct Launcher {
    is_on: bool,
    target: Option<Id>,
    /// Before this step it does not fire again.
    next: u64,
}
keep!(struct Launcher { is_on, target, next });

impl Launcher {
    pub fn new(entity: &Entity) -> Self {
        Self {
            is_on: entity.is_on("starton"),
            target: None,
            next: 0,
        }
    }
}

/// Of the launch and of the flight, as the map names them.
pub fn sounds_of(entity: &Entity) -> impl Iterator<Item = String> {
    let is_one = entity.name("classname") == LAUNCHER;
    let names = ["launchsound", "flysound"].map(|key| entity.text(key));
    names
        .into_iter()
        .filter(move |name| is_one && !name.is_empty())
}

impl Game {
    pub(crate) fn tell_launcher(
        &mut self,
        id: Id,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        let named = self.find(parameter.trim()).first().copied();
        let Some(own) = self.launchers.get_mut(&id) else {
            return false;
        };
        match input {
            "turnon" => own.is_on = true,
            "turnoff" => own.is_on = false,
            // Without a name it is whom somebody else has found.
            "setenemyentity" if parameter.trim().is_empty() => own.target = Some(activator),
            "setenemyentity" => own.target = named,
            "fireonce" => {
                let target = own.target;
                self.fire_rocket(id, target);
            }
            _ => return false,
        }
        true
    }

    /// One step of all of them.
    pub(crate) fn work_launchers(&mut self) {
        for id in self.launchers.keys().copied().collect::<Vec<_>>() {
            let Some(object) = self.objects.get(&id) else {
                self.launchers.remove(&id);
                continue;
            };
            let delay = self.entities[object.entity].number("launchdelay");
            let own = &self.launchers[&id];
            let target = own
                .target
                .filter(|target| self.objects.contains_key(target));
            if !own.is_on || target.is_none() || self.now < own.next {
                continue;
            }
            self.fire_rocket(id, target);
            if let Some(own) = self.launchers.get_mut(&id) {
                own.next = self.now + steps(delay.unwrap_or_default()).max(1);
            }
        }
    }

    fn fire_rocket(&mut self, id: Id, target: Option<Id>) {
        let object = &self.objects[&id];
        let (from, entity) = (
            object.place.translation,
            self.entities[object.entity].clone(),
        );
        let mut points = Vec::new();
        let mut known = BTreeSet::new();
        let mut next = self.find(&entity.name("pathcornername")).first().copied();
        while let Some(point) = next.filter(|point| known.insert(*point)) {
            let own = &self.objects[&point];
            points.push(own.place.translation);
            next = self
                .find(&self.entities[own.entity].name("target"))
                .first()
                .copied();
        }
        if points.is_empty() {
            let target = target.and_then(|target| self.objects.get(&target));
            points.extend(target.map(|own| own.place.translation));
        }
        let Some(first) = points.first() else {
            self.notes.push(format!(
                "{} has nobody to fire at",
                entity.name("targetname")
            ));
            return;
        };
        let place = flying(from, first - from);
        points.reverse();
        let Some(rocket) = self.make_marked(&missile_of(&entity), place) else {
            return;
        };
        self.set_solid(rocket, false);
        let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        let course = Course {
            points,
            speed: number("homingspeed"),
            harm: number("damage"),
            reach: number("damageradius"),
            // Its color follows.
            smokes: entity.text("smoketrail").starts_with('1'),
        };
        if let Some(object) = self.objects.get_mut(&rocket) {
            object.kind = Kind::Rocket(Rocket::of_launcher(id, self.now, course));
        }
        self.acting.insert(rocket);
        for (who, key) in [(id, "launchsound"), (rocket, "flysound")] {
            let name = entity.text(key);
            if name.is_empty() {
                continue;
            }
            let event = if who == id {
                Event::Plays(name)
            } else {
                Event::Hums(name)
            };
            self.tell(who, event);
        }
    }
}
