//! A vortigaunt who charges the suit of the player. `docs/behaviour/acting.md`, 7.10.
//!
//! The way out of `d1_canals_01` opens only when that is over. So it always comes to an end: for a
//! full suit, for a player who has gone away, and if somebody else leads the vortigaunt meanwhile.

use glam::{DAffine3, DVec3};
use headwater_movement::Player;
use headwater_world::charging::{
    CHARGER, CHARGES, ENDS, PALMS, STARTS, beam, can_be_asked, chest, glow,
};
use headwater_world::decisions::FULL_ARMOR;
use headwater_world::keep;

use crate::decisions::{CHARGES_WITHIN, CHEST, GIVES_UP_CHARGING, UNITS_EACH_SECOND};
use crate::kit::number;
use crate::object::{Id, PLAYER};
use crate::signals::steps;
use crate::{Event, Game};

const FINISHED: &str = "OnFinishedChargingTarget";
pub(crate) const WARMS_UP: &str = "NPC_Vortigaunt.StartHealLoop";
const BEGINS: &str = "NPC_Vortigaunt.SuitOn";
const FLOWS: &str = "NPC_Vortigaunt.SuitCharge";
pub const SOUNDS: [&str; 3] = [WARMS_UP, BEGINS, FLOWS];

/// What happens in the movements, in lower case.
pub(crate) const GLOWS: &str = "ae_vortigaunt_heal_startglow";
pub(crate) const SOUNDS_UP: &str = "ae_vortigaunt_heal_startsound";
pub(crate) const BEAMS: &str = "ae_vortigaunt_heal_startbeams";

/// From the signal to the end of it all.
pub struct Charging {
    /// The step of the signal.
    since: u64,
    stage: Stage,
    /// Units, those included for which there was no room.
    given: f64,
}
keep!(struct Charging { since, stage, given });

/// With the step in which it began.
#[derive(Clone, Copy)]
enum Stage {
    Turns,
    Starts(u64),
    Goes(u64),
    /// The map knows that it is over.
    Ends(u64),
    /// Somebody else leads them now. Only the time counts.
    Disturbed,
}
keep!(
    enum Stage {
        Turns,
        Starts(step),
        Goes(step),
        Ends(step),
        Disturbed,
    }
);

impl Game {
    /// `ChargeTarget`. Returns `false` for a target that nobody can charge.
    pub(crate) fn charge(&mut self, id: Id, target: &str, activator: Id) -> bool {
        if !self.find_for(target, id, activator).contains(&PLAYER) {
            return false;
        }
        let person = self.persons.entry(id).or_default();
        let before = person.charging.take();
        if before.is_some_and(|own| !matches!(own.stage, Stage::Ends(_))) {
            self.fire(id, FINISHED, "", PLAYER);
        }
        if !self.kit.has_suit {
            self.end_charge(id);
            self.fire(id, FINISHED, "", PLAYER);
            return true;
        }
        self.hang_lights(id);
        self.persons.entry(id).or_default().charging = Some(Charging {
            since: self.now,
            stage: Stage::Turns,
            given: 0.0,
        });
        true
    }

    /// The glow goes into both palms.
    pub(crate) fn hang_lights(&mut self, id: Id) {
        let entity = self.objects[&id].entity;
        for palm in PALMS {
            for glow in self.find(&glow(entity, palm)) {
                self.put(glow, self.objects[&id].place);
                self.attach(glow, id);
                self.hang_on_point(glow, palm);
            }
        }
    }

    /// Whether somebody charges the suit when the player uses them. Whoever is busy does not.
    pub(crate) fn charges_by_key(&self, id: Id) -> bool {
        let object = &self.objects[&id];
        if object.class != CHARGER {
            return false;
        }
        let person = self.persons.get(&id);
        let is_allowed = person.is_some_and(|person| person.charges_by_key)
            || can_be_asked(&self.entities[object.entity]);
        let is_led = person.is_some_and(|own| own.charging.is_some() || own.scene.is_some())
            || self.leaders.contains_key(&id)
            || self.is_scripted(id);
        is_allowed && !is_led
    }

    /// One step of everybody who charges.
    pub(crate) fn charge_suits(&mut self, player: &mut Player) {
        for id in self.people.clone() {
            let person = self.persons.get_mut(&id);
            let Some(mut own) = person.and_then(|person| person.charging.take()) else {
                continue;
            };
            let goes_on = self.go_on_charging(id, &mut own, player);
            if let Some(person) = self.persons.get_mut(&id) {
                person.charging = goes_on.then_some(own);
            }
        }
    }

    fn go_on_charging(&mut self, id: Id, own: &mut Charging, player: &mut Player) -> bool {
        if let Stage::Ends(since) = own.stage {
            let is_over = self.now >= since + self.duration(id, ENDS);
            if is_over && !self.leaders.contains_key(&id) {
                self.act_like(id, "");
            }
            return !is_over;
        }
        if self.leaders.contains_key(&id) {
            self.end_charge(id);
            own.stage = Stage::Disturbed;
        }
        let is_late = self.now >= own.since + steps(GIVES_UP_CHARGING);
        if let Stage::Disturbed = own.stage {
            if is_late {
                self.fire(id, FINISHED, "", PLAYER);
            }
            return !is_late;
        }
        let place = self.objects[&id].place.translation;
        let way = player.feet() - place;
        let turns = self.turn_farther(id, way.y.atan2(way.x).to_degrees(), player);
        let middle = player.eyes() - DVec3::Z * CHEST;
        for end in self.find(&chest(self.objects[&id].entity)) {
            self.put(end, DAffine3::from_translation(middle));
        }
        let mut is_done = false;
        match own.stage {
            Stage::Turns if !turns => {
                own.stage = Stage::Starts(self.now);
                self.act_like(id, STARTS);
            }
            Stage::Starts(since) => {
                let passed = self.now - since;
                if self.is_moment(id, STARTS, GLOWS, passed) {
                    self.light(id, glow, "showsprite");
                }
                if self.is_moment(id, STARTS, SOUNDS_UP, passed) {
                    self.tell(id, Event::Hums(WARMS_UP.to_owned()));
                }
                if passed >= self.duration(id, STARTS) {
                    own.stage = Stage::Goes(self.now);
                    self.pose_like(id, CHARGES, true);
                }
            }
            Stage::Goes(since) => {
                let passed = self.now - since;
                if self.is_moment(id, CHARGES, BEAMS, passed) {
                    self.light(id, beam, "turnon");
                }
                let is_near = way.length() < CHARGES_WITHIN && !self.is_dead();
                if passed.is_multiple_of(steps(1.0 / UNITS_EACH_SECOND))
                    && is_near
                    && self.is_clear(self.face_of(id), player.eyes())
                {
                    if own.given == 0.0 {
                        self.tell(id, Event::Plays(BEGINS.to_owned()));
                        self.tell(id, Event::Hums(FLOWS.to_owned()));
                    }
                    own.given += 1.0;
                    self.kit.charge(1.0, FULL_ARMOR);
                    let most = number(&self.arms.skill, "sk_vortigaunt_armor_charge");
                    is_done = own.given >= most || self.kit.armor >= FULL_ARMOR;
                }
            }
            _ => {}
        }
        if is_done || is_late {
            self.end_charge(id);
            self.act_like(id, ENDS);
            self.fire(id, FINISHED, "", PLAYER);
            own.stage = Stage::Ends(self.now);
        }
        true
    }

    /// Nothing is seen or heard of it any more.
    pub(crate) fn end_charge(&mut self, id: Id) {
        self.light(id, glow, "hidesprite");
        self.light(id, beam, "turnoff");
        self.tell(id, Event::Quiet(WARMS_UP.to_owned()));
        self.tell(id, Event::Quiet(FLOWS.to_owned()));
    }

    /// Switches what is in both palms.
    pub(crate) fn light(&mut self, id: Id, name: fn(usize, &str) -> String, input: &str) {
        let entity = self.objects[&id].entity;
        for palm in PALMS {
            for light in self.find(&name(entity, palm)) {
                self.tell_air(light, input);
            }
        }
    }

    /// How many steps a movement takes. 0 without it.
    pub(crate) fn duration(&self, id: Id, movement: &str) -> u64 {
        steps(self.pace(id, movement).map_or(0.0, |pace| pace.seconds))
    }

    /// Whether something happens in a movement in the step `passed`, for the first time.
    pub(crate) fn is_moment(&self, id: Id, movement: &str, event: &str, passed: u64) -> bool {
        let Some(pace) = self.pace(id, movement) else {
            return false;
        };
        let found = pace.events.iter().find(|(_, name)| name == event);
        found.is_some_and(|(time, _)| passed == steps(time * pace.seconds))
    }
}
