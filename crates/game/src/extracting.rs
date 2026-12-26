//! A vortigaunt gets bait out of the body of the antlion guard. `docs/behaviour/enemies.md`, 13.6.
//!
//! The way on leads only past the gate that opens for whoever has it. So it always comes to an end, and a
//! player who does not take the bait gets it all the same after a while.

use glam::{DAffine3, DVec3};
use headwater_movement::Player;
use headwater_world::charging::{CHARGES, ENDS, STARTS, beam, chest, glow};
use headwater_world::keep;
use headwater_world::objects::RUN;

use crate::charging::{BEAMS, GLOWS, SOUNDS_UP, WARMS_UP};
use crate::object::{Id, PLAYER};
use crate::signals::steps;
use crate::{Event, Game};

const FINISHED: &str = "OnFinishedExtractingBugbait";
const BAIT: &str = "weapon_bugbait";
/// What he says, with the seconds that it takes.
type Line = (&'static str, f64);
const BEGINS: Line = ("coast.vort_extract01", 9.76);
/// OUR CHOICE: how long this one is.
const GIVES: Line = ("coast.vort_podsforyou01", 3.0);
const REMINDS: Line = ("coast.vort_podnag", 4.07);
/// When he begins to lead, and by turns while the player stays behind.
pub const LEADS: Line = ("npc_vortigaunt.fmmustfollow", 1.52);
pub const CALLS: [Line; 2] = [
    ("npc_vortigaunt.yesforward", 1.34),
    ("npc_vortigaunt.followfm", 0.97),
];
pub const SOUNDS: [&str; 6] = [
    BEGINS.0, GIVES.0, REMINDS.0, LEADS.0, CALLS[0].0, CALLS[1].0,
];

/// So many rounds of the movement, so far from the body the bait lies, and so high above the floor is the
/// middle of the body.
const ROUNDS: u64 = 4;
const BESIDE: f64 = 60.0;
const MIDDLE: f64 = 40.0;
/// Seconds between two reminders, and until the player has it in any case.
const REMINDS_EVERY: f64 = 20.0;
const GIVES_AFTER: f64 = 180.0;
/// OUR CHOICE: he begins after so many seconds at the latest, if somebody is in the way of his turn.
const TURNS_FOR: f64 = 3.0;

/// From farther away he comes to the body first, and stops so near to it.
const COMES_FROM: f64 = 256.0;
const COMES_TO: f64 = 128.0;

pub struct Extracting {
    body: Id,
    /// With the step in which it began.
    stage: Stage,
    since: u64,
}
keep!(struct Extracting { body, stage, since });

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Comes,
    Turns,
    Starts,
    Goes,
    /// The bait lies there until the player has it.
    Waits,
}
keep!(
    enum Stage {
        Comes,
        Turns,
        Starts,
        Goes,
        Waits,
    }
);

impl Extracting {
    pub fn is_at_it(&self) -> bool {
        self.stage != Stage::Waits
    }
}

impl Game {
    /// `ExtractBugbait`. Returns `false` if there is no such body.
    pub(crate) fn extract(&mut self, id: Id, body: &str) -> bool {
        let Some(body) = self.find(body).first().copied() else {
            return false;
        };
        self.halt(id);
        self.hang_lights(id);
        let there = self.objects[&body].place.translation;
        let is_far = there.distance(self.objects[&id].place.translation) > COMES_FROM;
        if is_far {
            self.send(id, id, there, RUN, COMES_TO);
        } else {
            self.say_line(id, BEGINS);
        }
        self.persons.entry(id).or_default().extracting = Some(Extracting {
            body,
            stage: if is_far { Stage::Comes } else { Stage::Turns },
            since: self.now,
        });
        true
    }

    pub(crate) fn say_line(&mut self, id: Id, (sound, seconds): Line) {
        let person = self.persons.entry(id).or_default();
        person.speaks_until = self.now + steps(seconds);
        person.words = Some((sound.to_owned(), self.now, seconds));
        let words = Event::Speaks {
            sound: sound.to_owned(),
            volume: String::new(),
            caption: sound.to_owned(),
            seconds,
        };
        self.tell(id, words);
    }

    /// One step of everybody who does it.
    pub(crate) fn extract_bait(&mut self, player: &mut Player) {
        for id in self.people.clone() {
            let person = self.persons.get_mut(&id);
            let Some(mut own) = person.and_then(|person| person.extracting.take()) else {
                continue;
            };
            let goes_on = self.go_on_extracting(id, &mut own, player);
            if let Some(person) = self.persons.get_mut(&id) {
                person.extracting = goes_on.then_some(own);
            }
        }
    }

    fn go_on_extracting(&mut self, id: Id, own: &mut Extracting, player: &mut Player) -> bool {
        let passed = self.now - own.since;
        if own.stage == Stage::Waits {
            if self.kit.weapons.contains_key(BAIT) {
                return false;
            }
            if passed >= steps(GIVES_AFTER) {
                self.take_weapon(BAIT);
                return false;
            }
            if passed > 0 && passed.is_multiple_of(steps(REMINDS_EVERY)) {
                self.say_line(id, REMINDS);
            }
            return true;
        }
        let place = self.objects[&id].place.translation;
        // Without a body it goes on where that was.
        let body = self.objects.get(&own.body);
        let body = body.map_or(place, |body| body.place.translation);
        let way = body - place;
        let now = self.now;
        let next = |own: &mut Extracting, stage| (own.stage, own.since) = (stage, now);
        match own.stage {
            Stage::Comes => {
                if !self.is_going(id) {
                    self.say_line(id, BEGINS);
                    next(own, Stage::Turns);
                }
            }
            Stage::Turns => {
                let turns = self.turn_farther(id, way.y.atan2(way.x).to_degrees(), player);
                if !turns || passed >= steps(TURNS_FOR) {
                    next(own, Stage::Starts);
                    self.act_like(id, STARTS);
                }
            }
            Stage::Starts => {
                if self.is_moment(id, STARTS, GLOWS, passed) {
                    self.light(id, glow, "showsprite");
                }
                if self.is_moment(id, STARTS, SOUNDS_UP, passed) {
                    self.tell(id, Event::Hums(WARMS_UP.to_owned()));
                }
                if passed >= self.duration(id, STARTS) {
                    let middle = DAffine3::from_translation(body + DVec3::Z * MIDDLE);
                    for end in self.find(&chest(self.objects[&id].entity)) {
                        self.put(end, middle);
                    }
                    next(own, Stage::Goes);
                    self.pose_like(id, CHARGES, true);
                }
            }
            Stage::Goes => {
                if self.is_moment(id, CHARGES, BEAMS, passed) {
                    self.light(id, beam, "turnon");
                }
                if passed >= ROUNDS * self.duration(id, CHARGES) {
                    self.end_charge(id);
                    self.act_like(id, ENDS);
                    let there = body - way.with_z(0.0).normalize_or(DVec3::X) * BESIDE;
                    let there = self.floor_at(there + DVec3::Z * MIDDLE).unwrap_or(place);
                    let there = DAffine3::from_translation(there + DVec3::Z * 4.0);
                    if self.make(BAIT, there).is_none() {
                        self.take_weapon(BAIT);
                    }
                    self.say_line(id, GIVES);
                    self.fire(id, FINISHED, "", PLAYER);
                    next(own, Stage::Waits);
                }
            }
            Stage::Waits => {}
        }
        true
    }
}
