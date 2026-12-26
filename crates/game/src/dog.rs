//! Dog, who takes things, throws them to the player and catches them.
//! `docs/behaviour/way-eli-town.md`, section 3.
//!
//! The maps wait for his signals. So whatever he is told to take gets into his hand, and is thrown.
//! While a scene or a script leads him he only holds what he has.

use glam::DVec3;
use headwater_movement::{Player, TICK};
use headwater_world::keep;
use headwater_world::objects::{CATCH, FETCH, HOLDING, RUN, THROW, WALK};

use crate::Game;
use crate::decisions::{
    CATCHES_WITHIN, CHEST, DOG_AIMS, DOG_FLIGHT, DOG_HURLS, DOG_REACH, DOG_SPEED, DOG_WAITS,
    FETCHES_WITHIN, THROWS_UNSEEN,
};
use crate::object::{Id, PLAYER, number};
use crate::people::{shortest, yaw_of};
use crate::signals::steps;

pub const DOG: &str = "npc_dog";
/// The point of his hand, and the one for a car.
const HAND: &str = "physgun";
pub const BIG_HAND: &str = "bigphys_attachment";
/// What happens in the movements, in lower case.
const PICKS_UP: &str = "ae_dog_pickup";
const PICKS_UP_BIG: &str = "ae_dog_pickup_noeffect";
const LETS_GO: &str = "ae_dog_throw";

/// What he was told, and how far he is with it.
pub struct Dog {
    /// What he shall take, and the step in which he was told.
    wanted: Option<(Id, u64)>,
    /// He goes on with the same thing: takes it again after each throw, and catches it.
    plays: bool,
    /// He catches what the player throws.
    waits: bool,
    /// To whom he throws.
    partner: Id,
    /// How long a throw takes, in place of 1.
    arc: f64,
    stage: Stage,
}
keep!(struct Dog { wanted, plays, waits, partner, arc, stage });

impl Default for Dog {
    fn default() -> Self {
        Self {
            wanted: None,
            plays: false,
            waits: false,
            partner: PLAYER,
            arc: 1.0,
            stage: Stage::Free,
        }
    }
}

/// With the steps in which it began, or in which he has seen his partner last.
#[derive(Clone, Copy)]
enum Stage {
    Free,
    /// To the thing.
    Goes(u64),
    Takes(u64),
    Catches(Id, u64),
    /// `since` can be later: then he still shows how he takes it.
    Holds {
        thing: Id,
        since: u64,
        seen: u64,
    },
    /// The thing is in his hand until it has left it.
    Throws(Option<Id>, u64),
}
keep!(enum Stage {
    Free, Goes(since), Takes(since), Catches(thing, since), Holds { thing, since, seen },
    Throws(thing, since),
});

fn held_from(thing: Id, since: u64) -> Stage {
    Stage::Holds {
        thing,
        since,
        seen: since,
    }
}

impl Game {
    /// Returns `false` for a signal that is not for him.
    pub(crate) fn tell_dog(&mut self, id: Id, input: &str, parameter: &str) -> bool {
        let name = parameter.trim().to_ascii_lowercase();
        let named = self.find(&name).into_iter().find(|id| self.is_toy(*id));
        let mut dog = self.dogs.remove(&id).unwrap_or_default();
        let is_known = match input {
            "setpickuptarget" => {
                dog.plays = false;
                self.call(id, &mut dog, named);
                true
            }
            "startcatchthrowbehavior" => {
                if named.is_some() {
                    self.call(id, &mut dog, named);
                }
                dog.plays = true;
                true
            }
            "stopcatchthrowbehavior" => {
                self.call(id, &mut dog, None);
                dog.plays = false;
                true
            }
            "startwaitandcatch" | "stopwaitandcatch" => {
                dog.waits = input == "startwaitandcatch";
                true
            }
            "setthrowtarget" => {
                dog.partner = self.find(&name).first().copied().unwrap_or(PLAYER);
                true
            }
            "setthrowarcmodifier" => {
                dog.arc = number(parameter).filter(|own| *own > 0.0).unwrap_or(1.0);
                true
            }
            // The player has it in the hands: one sees that anyway.
            "playerpickupobject" => true,
            _ => false,
        };
        self.dogs.insert(id, dog);
        is_known
    }

    fn is_toy(&self, id: Id) -> bool {
        self.things.contains(&id) && self.objects[&id].body.is_some()
    }

    /// From now on he wants this. He drops everything else.
    fn call(&mut self, id: Id, dog: &mut Dog, wanted: Option<Id>) {
        dog.wanted = wanted.map(|thing| (thing, self.now));
        let held = match dog.stage {
            Stage::Holds { thing, .. } | Stage::Throws(Some(thing), _) => Some(thing),
            _ => None,
        };
        if held.is_some() && held == wanted {
            return;
        }
        if let Some(thing) = held {
            self.take_off(thing);
        }
        self.leave_off(id, dog);
    }

    /// He stands again.
    fn leave_off(&mut self, id: Id, dog: &mut Dog) {
        if !matches!(dog.stage, Stage::Free) && !self.is_led(id) {
            self.halt(id);
            self.act_like(id, "");
        }
        dog.stage = Stage::Free;
    }

    /// One step of every dog.
    pub(crate) fn play_with_dogs(&mut self, player: &mut Player) {
        for id in self.dogs.keys().copied().collect::<Vec<_>>() {
            let Some(mut dog) = self.dogs.remove(&id) else {
                continue;
            };
            if self.objects.contains_key(&id) {
                self.go_on_playing(id, &mut dog, player);
                self.dogs.insert(id, dog);
            }
        }
    }

    fn go_on_playing(&mut self, id: Id, dog: &mut Dog, player: &mut Player) {
        // What he wants or holds can break at any time.
        dog.wanted.take_if(|(thing, _)| !self.is_toy(*thing));
        let gives = |(thing, _)| !self.held.as_ref().is_some_and(|held| held.is(thing));
        let can_get = dog.wanted.is_some_and(gives);
        let gone = match dog.stage {
            Stage::Goes(_) | Stage::Takes(_) => !can_get,
            Stage::Holds { thing, .. }
            | Stage::Catches(thing, _)
            | Stage::Throws(Some(thing), _) => !self.is_toy(thing),
            _ => false,
        };
        if gone {
            self.leave_off(id, dog);
        }
        let own = self.objects[&id].place;
        let is_led = self.is_led(id);
        match dog.stage {
            // On `d1_eli_02` the boxes lie where nobody gets to, and a scene lets him reach for them.
            Stage::Free | Stage::Goes(_)
                if let Some((thing, _)) = dog.wanted
                    && self.shows_moment(id, PICKS_UP) =>
            {
                self.fetch_toy(id, dog, thing, HAND, self.now + 1);
            }
            // The cars of City 17 he takes and throws in one movement (`docs/behaviour/enemies.md`, 22.2).
            Stage::Free | Stage::Goes(_)
                if let Some((thing, _)) = dog.wanted
                    && self.shows_moment(id, PICKS_UP_BIG) =>
            {
                self.fetch_toy(id, dog, thing, BIG_HAND, self.now + 1);
            }
            // If something else follows too early he throws it then. Otherwise it would stay in his hand.
            Stage::Holds { thing, .. }
                if is_led
                    && (self.shows_moment(id, LETS_GO)
                        || self.objects[&thing].point.as_deref() == Some(BIG_HAND)
                            && !self.shows(id, LETS_GO)) =>
            {
                let goal = self.partner_of(dog, player).unwrap_or(own.translation);
                // It flies nearly straight, whatever arc the map wants.
                let seconds = goal.distance(own.translation) / DOG_HURLS;
                self.toss(id, thing, goal, seconds.max(TICK.as_secs_f64()));
                (dog.stage, dog.wanted) = (Stage::Free, None);
                self.fire(id, "OnDogThrow", "", id);
            }
            Stage::Free if is_led => {}
            Stage::Free => {
                if let Some(thing) = self.flies_to(id, dog) {
                    dog.stage = Stage::Catches(thing, self.now);
                    self.act_like(id, CATCH);
                    self.put_into_hand_of(id, thing, HAND);
                    self.fire(id, "OnDogCatch", "", id);
                } else if let Some((thing, _)) = dog.wanted
                    && can_get
                    && !self.is_thrown_by_player(thing)
                {
                    dog.stage = Stage::Goes(self.now);
                }
            }
            Stage::Goes(since) => {
                let (thing, _) = dog.wanted.expect("it was looked at above");
                let way = self.middle_of(&self.objects[&thing]) - own.translation;
                // Whatever is in the way: the map waits for him.
                if self.now >= since + steps(FETCHES_WITHIN) {
                    self.halt(id);
                    self.fetch_toy(id, dog, thing, HAND, self.now + 1);
                } else if way.truncate().length() < DOG_REACH {
                    self.halt(id);
                    let yaw = way.y.atan2(way.x).to_degrees();
                    if !is_led && !self.turn_farther(id, yaw, player) {
                        dog.stage = Stage::Takes(self.now);
                        self.act_like(id, FETCH);
                    }
                } else if !is_led && !self.is_going(id) {
                    let can_run = self.pace(id, RUN).is_some();
                    let gait = if can_run { RUN } else { WALK };
                    let there = own.translation + way.with_z(0.0);
                    self.send(id, id, there, gait, DOG_REACH / 2.0);
                }
            }
            Stage::Takes(since) => {
                let (thing, _) = dog.wanted.expect("it was looked at above");
                if self.is_moment(id, FETCH, PICKS_UP, self.now - since)
                    || !self.lasts(id, FETCH, since)
                {
                    let end = since + self.duration(id, FETCH);
                    self.fetch_toy(id, dog, thing, HAND, end.max(self.now + 1));
                }
            }
            Stage::Catches(thing, since) => {
                if !self.lasts(id, CATCH, since) {
                    dog.stage = held_from(thing, self.now + 1);
                }
            }
            Stage::Holds { thing, .. } if is_led => dog.stage = held_from(thing, self.now + 1),
            Stage::Holds { since, .. } if self.now < since => {}
            Stage::Holds { thing, since, seen } => {
                if self.now == since {
                    self.pose_like(id, HOLDING, true);
                }
                let Some(goal) = self.partner_of(dog, player) else {
                    return;
                };
                let way = goal - own.translation;
                let yaw = way.y.atan2(way.x).to_degrees();
                // A box in front of the chest hides nobody.
                let is_seen = self.is_visible(self.face_of(id), goal + DVec3::Z * CHEST);
                let seen = if is_seen { self.now } else { seen };
                dog.stage = Stage::Holds { thing, since, seen };
                self.turn_farther(id, yaw, player);
                let is_aimed = shortest(yaw - yaw_of(&self.objects[&id].place)).abs() < DOG_AIMS;
                let has_waited = self.now >= since + steps(DOG_WAITS);
                if is_seen && is_aimed && has_waited || self.now >= seen + steps(THROWS_UNSEEN) {
                    dog.stage = Stage::Throws(Some(thing), self.now);
                    self.act_like(id, THROW);
                }
            }
            Stage::Throws(thing, since) => {
                if let Some(thing) = thing
                    && (self.is_moment(id, THROW, LETS_GO, self.now - since)
                        || !self.lasts(id, THROW, since))
                {
                    let goal = self.partner_of(dog, player);
                    self.throw_toy(id, thing, goal.unwrap_or(own.translation), dog.arc);
                    dog.stage = Stage::Throws(None, since);
                    if !dog.plays {
                        dog.wanted = None;
                    }
                    self.fire(id, "OnDogThrow", "", id);
                }
                if !self.lasts(id, THROW, since) {
                    self.leave_off(id, dog);
                }
            }
        }
    }

    fn lasts(&self, id: Id, movement: &str, since: u64) -> bool {
        self.now < since + self.duration(id, movement)
    }

    /// The chest of whoever he throws to. `None` if nobody is there.
    fn partner_of(&self, dog: &Dog, player: &Player) -> Option<DVec3> {
        if dog.partner == PLAYER {
            return Some(player.eyes() - DVec3::Z * CHEST);
        }
        self.objects
            .get(&dog.partner)
            .map(|own| self.middle_of(own))
    }

    /// Something that the player has thrown and that comes by near enough.
    fn flies_to(&self, id: Id, dog: &Dog) -> Option<Id> {
        let wanted = dog.wanted.map(|(thing, _)| thing).filter(|_| dog.plays);
        let chest = self.face_of(id) - DVec3::Z * CHEST;
        let comes = |thing: &&Id| {
            let is_near = || self.middle_of(&self.objects[thing]).distance(chest) < CATCHES_WITHIN;
            self.is_toy(**thing) && self.is_thrown_by_player(**thing) && is_near()
        };
        let all = self.thrown.keys();
        let mut all = all.filter(|thing| dog.waits || wanted == Some(**thing));
        all.find(comes).copied()
    }

    fn fetch_toy(&mut self, id: Id, dog: &mut Dog, thing: Id, hand: &str, since: u64) {
        self.put_into_hand_of(id, thing, hand);
        self.fire(id, "OnDogPickup", "", id);
        dog.stage = held_from(thing, since);
    }

    /// In an arc that ends at the goal.
    fn throw_toy(&mut self, id: Id, thing: Id, goal: DVec3, arc: f64) {
        let [least, most] = DOG_FLIGHT;
        let way = goal - self.objects[&id].place.translation;
        let seconds = (way.length() / DOG_SPEED).clamp(least, most) * arc;
        self.toss(id, thing, goal, seconds);
    }
}
