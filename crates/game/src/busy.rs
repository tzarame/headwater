//! People who are busy: they sit, lean, look out of a window. `docs/behaviour/acting.md`, 7.2.
//!
//! What it leaves open is decided here:
//! - `OnNPCStartedBusy` comes when somebody has sat down, and not when they begin to.
//! - Whoever chooses a place takes none that is switched off (`StartHintDisabled`, `DisableHint`), and only those of
//!   the own group, if there is one (`enemies.md`, 2.1). The places of the queues are switched off.
//! - A time of 0 after the name of a place has no end, like in the file.
//! - Whoever makes way for the player comes back and begins again. The map hears nothing of that.
//! - `interrupts` in the file is not described, so only the map disturbs people.

use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::keep;
use headwater_world::objects::WALK;
use headwater_world::occupations::{self, Occupation};

use crate::Game;
use crate::object::{Id, Keys, Kind};
use crate::people::{standing, yaw_of};
use crate::signals::steps;

const HINT: &str = "info_node_hint";
/// Kinds of such places: to be busy, and to leave the map.
const BUSY: i64 = 12;
const EXIT: i64 = 903;

/// Whoever does what is called like this is not on foot.
const LOW: [&str; 5] = ["sit", "lay", "kneel", "crouch", "cower"];

/// `ai_goal_actbusy`.
pub struct Goal {
    actor: String,
    range: f64,
    /// Its people choose places by themselves, one after the other.
    pub is_active: bool,
    busy: Vec<Busy>,
    leaving: Vec<(Id, u64)>,
}
keep!(struct Goal { actor, range, is_active, busy, leaving });

struct Busy {
    person: Id,
    place: Id,
    what: Occupation,
    /// In seconds, 0 for ever. `None` if nobody has said it.
    time: Option<f64>,
    stage: Stage,
    /// The map has heard of it.
    has_started: bool,
}
keep!(struct Busy { person, place, what, time, stage, has_started });

#[derive(Clone, Copy)]
enum Stage {
    Way(u64),
    Turn,
    /// The step in which it ends, like for the others.
    Enters(u64),
    Stays(Option<u64>),
    Leaves(u64),
}
keep!(
    enum Stage {
        Way(step),
        Turn,
        Enters(step),
        Stays(step),
        Leaves(step),
    }
);

/// What a signal says about the place and the way there.
#[derive(Default)]
struct Wish {
    place: Option<Id>,
    is_at_once: bool,
    how: Option<String>,
    time: Option<f64>,
}

impl Goal {
    pub fn new(entity: &Entity) -> Self {
        Self {
            actor: entity.name("actor"),
            range: entity.number("busysearchrange").unwrap_or(f64::INFINITY),
            is_active: entity.is_on("StartActive"),
            busy: Vec::new(),
            leaving: Vec::new(),
        }
    }
}

impl Game {
    pub(crate) fn tell_busy(
        &mut self,
        id: Id,
        goal: &mut Goal,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        let words = parameter.to_ascii_lowercase();
        let mut words = words.split_whitespace().peekable();
        match input {
            "activate" => goal.is_active = true,
            "deactivate" => {
                goal.is_active = false;
                for busy in &mut goal.busy {
                    self.leave_place(busy);
                }
            }
            "forcenpctoactbusy" | "forcethisnpctoactbusy" => {
                // The second one means whoever has set it off, unless it names somebody.
                let who = match words.next() {
                    Some(who) => self.find(who).first().copied(),
                    None => Some(activator),
                };
                let Some(person) = who.filter(|who| self.people.contains(who)) else {
                    return true;
                };
                let mut wish = Wish::default();
                for word in words {
                    if word == "teleport" {
                        wish.is_at_once = true;
                    } else if let Some(how) = word.strip_prefix('$') {
                        wish.how = Some(how.to_owned());
                    } else if let Some(time) = word.parse().ok().filter(|time: &f64| *time >= 0.0) {
                        wish.time = Some(time);
                    } else {
                        wish.place = self.find(word).first().copied();
                    }
                }
                self.keep_somebody_busy(id, goal, person, wish);
            }
            "forcethisnpctoleave" if self.people.contains(&activator) => {
                goal.busy.retain(|busy| busy.person != activator);
                self.send_away(id, &mut goal.leaving, activator);
            }
            _ => return false,
        }
        self.acting.insert(id);
        true
    }

    fn hint(&self, place: Id, kind: i64) -> Option<&Entity> {
        let object = self
            .objects
            .get(&place)
            .filter(|object| object.class == HINT)?;
        let entity = &self.entities[object.entity];
        (entity.whole("hinttype") == kind).then_some(entity)
    }

    /// Places where a person could go by themselves, the nearest first.
    fn free_places(&self, person: Id, kind: i64, range: f64) -> Vec<Id> {
        let own = &self.objects[&person];
        let group = self.entities[own.entity].name("hintgroup");
        let feet = own.place.translation;
        let is_free = |place: &Id| {
            !self
                .persons
                .values()
                .any(|person| person.place == Some(*place))
        };
        let places = self.objects.iter().filter_map(|(place, object)| {
            let hint = self.hint(*place, kind)?;
            let is_own = group.is_empty() || hint.name("group") == group;
            let far = object.place.translation.distance(feet);
            let is_fit = is_own && far <= range && matches!(object.kind, Kind::Hint(true));
            (is_fit && is_free(place)).then_some((far, *place))
        });
        let mut places: Vec<_> = places.collect();
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        places.into_iter().map(|(_, place)| place).collect()
    }

    fn keep_somebody_busy(&mut self, id: Id, goal: &mut Goal, person: Id, wish: Wish) {
        goal.busy.retain(|busy| busy.person != person);
        self.persons.entry(person).or_default().place = None;
        let nearest = || self.free_places(person, BUSY, goal.range).first().copied();
        let Some(place) = wish.place.or_else(nearest) else {
            return;
        };
        let how = self.entities[self.objects[&place].entity].name("hintactivity");
        let (what, is_at_once) = occupations::find(&self.timing.occupations, &how);
        // From now on nobody else leads.
        self.leaders.insert(person, id);
        self.halt(person);
        self.act_like(person, "");
        let there = self.place_for(person, place);
        let stage = if wish.is_at_once || is_at_once {
            self.bring(person, standing(yaw_of(&there), there.translation));
            Stage::Turn
        } else {
            let how = wish.how.as_deref().unwrap_or(WALK);
            Stage::Way(self.send(person, id, there.translation, how, 0.0))
        };
        self.persons.entry(person).or_default().place = Some(place);
        goal.busy.push(Busy {
            person,
            place,
            what,
            time: wish.time,
            stage,
            has_started: false,
        });
    }

    /// Lets somebody go to where people leave the map.
    pub(crate) fn send_away(&mut self, id: Id, leaving: &mut Vec<(Id, u64)>, person: Id) {
        let Some(exit) = self
            .free_places(person, EXIT, f64::INFINITY)
            .first()
            .copied()
        else {
            return;
        };
        self.leaders.insert(person, id);
        self.act_like(person, "");
        let there = self.place_for(person, exit).translation;
        let errand = self.send(person, id, there, WALK, 0.0);
        leaving.retain(|(other, _)| *other != person);
        leaving.push((person, errand));
    }

    pub(crate) fn see_off(&mut self, id: Id, leaving: &mut Vec<(Id, u64)>, player: &Player) {
        for (person, _) in leaving.clone() {
            if self.objects.contains_key(&person)
                && self.still_makes_way(person, player) == Some(false)
            {
                self.send_away(id, leaving, person);
            }
        }
        leaving.retain(|(person, errand)| {
            if self.leaders.get(person) != Some(&id) {
                return false;
            }
            if self.still_makes_way(*person, player).is_some() {
                return true;
            }
            let is_going = self.is_under_way(*person, *errand);
            if !is_going {
                self.fire(id, "OnNPCLeft", "", *person);
                self.remove(*person, false);
            }
            is_going
        });
    }

    /// Whether somebody is on the way to a place to be busy, or to leave the map, or stands there.
    pub(crate) fn is_busy_on_foot(&self, person: Id) -> bool {
        let leader = self.leaders.get(&person);
        let kind = leader
            .and_then(|id| self.objects.get(id))
            .map(|own| &own.kind);
        let Some(Kind::Busy(goal)) = kind else {
            return false;
        };
        let is_low = |busy: &Busy| {
            let stay = busy.what.stay.as_deref().unwrap_or_default();
            LOW.iter().any(|word| stay.contains(word))
        };
        let mut busy = goal.busy.iter().filter(|busy| busy.person == person);
        goal.leaving.iter().any(|(own, _)| *own == person)
            || busy.any(|busy| match busy.stage {
                Stage::Way(_) => true,
                Stage::Turn | Stage::Enters(_) | Stage::Stays(_) => !is_low(busy),
                Stage::Leaves(_) => false,
            })
    }

    /// Somebody gets up.
    fn leave_place(&mut self, busy: &mut Busy) {
        let seconds = match (&busy.what.leave, busy.stage) {
            (Some(how), Stage::Enters(_) | Stage::Stays(_)) => {
                self.act_like(busy.person, how);
                self.pace(busy.person, how).map_or(0.0, |pace| pace.seconds)
            }
            (_, Stage::Leaves(_)) => return,
            _ => 0.0,
        };
        busy.stage = Stage::Leaves(self.now + steps(seconds));
    }

    pub(crate) fn keep_busy(&mut self, id: Id, goal: &mut Goal, player: &mut Player) {
        self.see_off(id, &mut goal.leaving, player);
        for mut busy in std::mem::take(&mut goal.busy) {
            let person = busy.person;
            // A script, a scene or another signal wants something else.
            let is_led = self.leaders.get(&person) == Some(&id);
            if is_led {
                match self.still_makes_way(person, player) {
                    Some(true) => {
                        goal.busy.push(busy);
                        continue;
                    }
                    Some(false) if self.objects.contains_key(&busy.place) => {
                        let there = self.place_for(person, busy.place).translation;
                        busy.stage = Stage::Way(self.send(person, id, there, WALK, 0.0));
                    }
                    _ => {}
                }
            }
            let is_there = matches!(busy.stage, Stage::Way(_)) || !self.is_going(person);
            if !is_led || !is_there {
                if let Some(person) = self.persons.get_mut(&person)
                    && person.place == Some(busy.place)
                {
                    person.place = None;
                }
                if is_led {
                    self.leaders.remove(&person);
                }
                continue;
            }
            if !self.go_on_being_busy(id, &mut busy, player) {
                self.persons.entry(person).or_default().place = None;
                self.leaders.remove(&person);
                self.act_like(person, "");
                if busy.has_started {
                    self.fire(id, "OnNPCFinishedBusy", "", person);
                }
                continue;
            }
            goal.busy.push(busy);
        }
        // Whoever finds nothing looks again after a while.
        if goal.is_active && self.now.is_multiple_of(steps(1.0)) {
            let is_busy = |who: &Id| {
                let is_led = self.leaders.contains_key(who) || self.is_scripted(*who);
                is_led || goal.busy.iter().any(|busy| busy.person == *who)
            };
            let people = self.find(&goal.actor).into_iter();
            let idle = people.filter(|who| self.people.contains(who) && !is_busy(who));
            for person in idle.collect::<Vec<_>>() {
                let places = self.free_places(person, BUSY, goal.range);
                let number = (self.random() * places.len() as f64) as usize;
                if let Some(place) = places.get(number) {
                    let wish = Wish {
                        place: Some(*place),
                        ..Wish::default()
                    };
                    self.keep_somebody_busy(id, goal, person, wish);
                }
            }
        }
    }

    /// One step. Returns `false` when it is over.
    fn go_on_being_busy(&mut self, id: Id, busy: &mut Busy, player: &mut Player) -> bool {
        let person = busy.person;
        match busy.stage {
            Stage::Way(errand) if self.is_under_way(person, errand) => {}
            Stage::Way(_) => busy.stage = Stage::Turn,
            Stage::Turn => {
                let yaw = self
                    .objects
                    .get(&busy.place)
                    .map(|place| yaw_of(&place.place));
                if yaw.is_some_and(|yaw| self.turn_farther(person, yaw, player)) {
                    return true;
                }
                let enter = busy.what.enter.as_deref().unwrap_or_default();
                let seconds = self.pace(person, enter).map_or(0.0, |pace| pace.seconds);
                self.act_like(person, enter);
                busy.stage = Stage::Enters(self.now + steps(seconds));
            }
            Stage::Enters(end) if self.now < end => {}
            Stage::Enters(_) => {
                let own = self.between(busy.what.seconds);
                let time = busy.time.unwrap_or(own);
                busy.stage = Stage::Stays((time > 0.0).then(|| self.now + steps(time)));
                self.pose_like(person, busy.what.stay.as_deref().unwrap_or_default(), true);
                if !std::mem::replace(&mut busy.has_started, true) {
                    self.fire(id, "OnNPCStartedBusy", "", person);
                }
            }
            Stage::Stays(end) => {
                if end.is_some_and(|end| end <= self.now) {
                    self.leave_place(busy);
                }
            }
            Stage::Leaves(end) => return self.now < end,
        }
        true
    }
}
