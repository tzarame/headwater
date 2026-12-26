//! `scripted_sequence`: somebody goes to a place and shows one movement there.
//! `docs/behaviour/acting.md`, section 4.
//!
//! What it leaves open is decided here:
//! - Whoever does not have to go anywhere (`m_fMoveTo` 0) is not turned either.
//! - People turn to the direction of the script where they stand, as fast as on their way.
//! - A script that does not wait for its people (bit 16) looks for them until they are there. One
//!   that is told to begin and finds nobody begins and ends at once.
//! - A main movement in a circle is shown once. What comes after it is up to `m_iszPostIdle`.
//! - Without a next script and without `m_iszPostIdle` people stand around again.
//! - `m_iszEntry` is not followed: no map of Half-Life 2 has it.

use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::keep;
use headwater_world::objects::{RUN, WALK};

use crate::Game;
use crate::decisions::{LONGEST_WALK, STEP_OF_PEOPLE, WALK_SPEED, WITHIN_REACH};
use crate::object::{Id, Keys, Kind};
use crate::people::{standing, yaw_of};
use crate::signals::steps;

pub struct Script {
    who: String,
    /// So far away people are looked for, `None` everywhere.
    radius: Option<f64>,
    arrival: Arrival,
    /// What the person shows while waiting, then, and after that.
    idle: String,
    movement: String,
    after: String,
    /// The script that takes over then.
    next: String,
    /// Bit 4. Without it the script is gone when it is done.
    can_repeat: bool,
    /// Bit 16, as long as nobody is there: the person comes as soon as both are in the map.
    is_early: bool,
    /// Bit 256: what comes after it never ends.
    after_repeats: bool,
    performance: Option<Performance>,
}
keep!(struct Script {
    who, radius, arrival, idle, movement, after, next, can_repeat, is_early, after_repeats, performance,
});

/// `m_fMoveTo`.
enum Arrival {
    Stays,
    /// By this movement.
    Goes(String),
    Jumps,
    Turns,
}
keep!(
    enum Arrival {
        Stays,
        Goes(name),
        Jumps,
        Turns,
    }
);

/// A script at work.
struct Performance {
    activator: Id,
    /// `None` if nobody has the name.
    person: Option<Id>,
    /// Otherwise the person only waits in the place.
    is_wanted: bool,
    is_idle: bool,
    stage: Stage,
}
keep!(struct Performance { activator, person, is_wanted, is_idle, stage });

#[derive(Clone, Copy)]
enum Stage {
    /// The errand, and the step in which it would end without anybody in the way.
    Way {
        errand: u64,
        arrival: u64,
    },
    Turn,
    Wait,
    /// Its first and its last step.
    Play {
        start: u64,
        end: u64,
    },
    /// Its last step, if it has one.
    After(Option<u64>),
}
keep!(enum Stage { Way { errand, arrival }, Turn, Wait, Play { start, end }, After(step) });

impl Script {
    /// Whether somebody does what it wants. Those who only wait for that, or show what comes after it, can
    /// go on.
    pub fn is_going(&self) -> bool {
        let own = self.performance.as_ref();
        own.is_some_and(|own| own.is_wanted && !matches!(own.stage, Stage::After(_)))
    }

    pub fn new(entity: &Entity) -> Self {
        let flags = entity.flags();
        Self {
            who: entity.name("m_iszEntity"),
            radius: entity.number("m_flRadius").filter(|radius| *radius > 0.0),
            arrival: match entity.whole("m_fMoveTo") {
                1 => Arrival::Goes(WALK.to_owned()),
                2 => Arrival::Goes(RUN.to_owned()),
                3 => Arrival::Goes(entity.name("m_iszCustomMove")),
                4 => Arrival::Jumps,
                5 => Arrival::Turns,
                _ => Arrival::Stays,
            },
            idle: entity.name("m_iszIdle"),
            movement: entity.name("m_iszPlay"),
            after: entity.name("m_iszPostIdle"),
            next: entity.name("m_iszNextScript"),
            can_repeat: flags & 4 != 0,
            is_early: flags & 16 != 0,
            after_repeats: flags & 256 != 0,
            performance: None,
        }
    }

    /// Whether it does something without being told.
    pub fn is_early(&self) -> bool {
        self.is_early
    }

    /// Others with the same name wait for its person.
    fn is_awaited(&self) -> bool {
        let performance = self.performance.as_ref();
        performance
            .is_some_and(|p| p.is_wanted && matches!(p.stage, Stage::Way { .. } | Stage::Turn))
    }
}

impl Game {
    pub(crate) fn tell_script(
        &mut self,
        id: Id,
        script: &mut Script,
        input: &str,
        activator: Id,
    ) -> bool {
        let is_wanted = match input {
            "beginsequence" => true,
            "movetoposition" => false,
            "cancelsequence" => {
                script.performance = None;
                script.is_early = false;
                self.release(id);
                return true;
            }
            _ => return false,
        };
        match &mut script.performance {
            Some(performance) if !matches!(performance.stage, Stage::After(_)) => {
                performance.is_wanted |= is_wanted;
            }
            _ => {
                script.performance = Some(self.take_the_lead(id, script, activator, is_wanted));
                self.acting.insert(id);
            }
        }
        true
    }

    /// The nearest one with a name to a thing, within a radius if there is one. That counts on the
    /// floor: `d1_trainstation_01` has a thing 38 units above it that finds somebody 58 away with 68.
    pub(crate) fn nearest(&self, id: Id, who: &str, radius: Option<f64>) -> Option<Id> {
        let there = self.objects[&id].place.translation;
        let distance = |who: &Id| self.objects[who].place.translation.distance(there);
        let is_within = |who: &Id, most: f64| {
            let way = self.objects[who].place.translation - there;
            way.truncate().length() <= most && way.z.abs() <= most
        };
        let found = self.find(who).into_iter();
        let found = found.filter(|who| self.is_figure(*who));
        let found = found.filter(|who| radius.is_none_or(|most| is_within(who, most)));
        found.min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }

    fn take_the_lead(
        &mut self,
        id: Id,
        script: &mut Script,
        activator: Id,
        is_wanted: bool,
    ) -> Performance {
        script.is_early = false;
        let person = self.nearest(id, &script.who, script.radius);
        let mut performance = Performance {
            activator,
            person,
            is_wanted,
            is_idle: false,
            stage: Stage::Wait,
        };
        let Some(person) = person else {
            return performance;
        };
        // From now on this script alone moves the person. Another one only keeps its times.
        self.leaders.insert(person, id);
        self.halt(person);
        match &script.arrival {
            Arrival::Stays => {}
            Arrival::Turns => performance.stage = Stage::Turn,
            Arrival::Jumps => {
                let place = self.place_for(person, id);
                self.bring(person, place);
            }
            Arrival::Goes(movement) => {
                let from = self.objects[&person].place.translation;
                let to = self.place_for(person, id).translation;
                let speed = self.pace(person, movement).map(|pace| pace.speed);
                let speed = speed.filter(|speed| *speed >= 1.0).unwrap_or(WALK_SPEED);
                let seconds = (from.distance(to) / speed).min(LONGEST_WALK);
                performance.stage = Stage::Way {
                    errand: self.send(person, id, to, movement, 0.0),
                    arrival: self.now + steps(seconds),
                };
            }
        }
        performance
    }

    pub(crate) fn perform(&mut self, id: Id, script: &mut Script, player: &mut Player) {
        if script.is_early {
            if self.nearest(id, &script.who, script.radius).is_none() {
                return;
            }
            script.performance = Some(self.take_the_lead(id, script, id, false));
        }
        let Some(mut performance) = script.performance.take() else {
            self.acting.remove(&id);
            return;
        };
        let activator = performance.activator;
        let is_led = |person: &Id| self.leaders.get(person) == Some(&id);
        let led = performance.person.filter(is_led);
        if let Stage::Way { errand, arrival } = performance.stage {
            let is_under_way = match led {
                Some(person) => self.is_under_way(person, errand),
                // Somebody else leads now: only the time counts.
                None => self.now < arrival,
            };
            if !is_under_way {
                performance.stage = Stage::Turn;
            }
        }
        if let Stage::Turn = performance.stage {
            let is_done = led.is_none_or(|person| self.turn_to(person, id, script, player));
            if is_done {
                performance.stage = Stage::Wait;
            }
        }
        if let Stage::Wait = performance.stage {
            if performance.is_wanted && self.are_all_there(id) {
                self.fire(id, "OnBeginSequence", "", activator);
                let pace = performance.person;
                let pace = pace.and_then(|person| self.pace(person, &script.movement));
                let seconds = pace.map_or(0.0, |pace| pace.seconds);
                if script.movement.is_empty() {
                    // It only brings somebody.
                    self.end_script(id, script, performance, led);
                    return;
                }
                if let Some(person) = led {
                    self.stop_sequences(person);
                    self.act_like(person, &script.movement);
                }
                performance.stage = Stage::Play {
                    start: self.now,
                    end: self.now.saturating_add(steps(seconds).max(1)),
                };
            } else if let Some(person) = led
                && !std::mem::replace(&mut performance.is_idle, true)
                && !script.idle.is_empty()
            {
                self.act_like(person, &script.idle);
            }
        } else if let Stage::Play { start, end } = performance.stage {
            self.fire_events(id, script, &performance, start);
            if end <= self.now {
                self.end_script(id, script, performance, led);
                return;
            }
        } else if let Stage::After(end) = performance.stage
            && (led.is_none() || end.is_some_and(|end| end <= self.now))
        {
            if let Some(person) = led {
                // The last frame stays until somebody wants something else.
                self.leaders.remove(&person);
            }
            self.leave_script(id, script);
            return;
        }
        script.performance = Some(performance);
    }

    /// Whether the people of all scripts with this name are in their places.
    fn are_all_there(&self, id: Id) -> bool {
        let name = &self.objects[&id].name;
        let others = if name.is_empty() {
            Vec::new()
        } else {
            self.find(name)
        };
        others.into_iter().all(|other| {
            other == id
                || !matches!(&self.objects[&other].kind, Kind::Script(script) if script.is_awaited())
        })
    }

    /// Turns somebody a little farther to where a script looks. Returns whether that is done.
    fn turn_to(&mut self, person: Id, id: Id, script: &Script, player: &mut Player) -> bool {
        let there = self.place_for(person, id);
        let own = self.objects[&person].place;
        // Whoever rides on something is far away by now.
        let is_near = own.translation.distance(there.translation) <= WITHIN_REACH + STEP_OF_PEOPLE;
        let feet = match script.arrival {
            Arrival::Goes(_) if is_near => there.translation,
            _ => own.translation,
        };
        self.stop_facing(person);
        if self.turn_farther(person, yaw_of(&there), player) {
            return false;
        }
        self.bring(person, standing(yaw_of(&there), feet));
        true
    }

    /// `OnScriptEvent01` and so on, from the movement itself.
    fn fire_events(&mut self, id: Id, script: &Script, performance: &Performance, start: u64) {
        let pace = performance.person;
        let pace = pace.and_then(|person| self.pace(person, &script.movement));
        let Some(pace) = pace.filter(|pace| pace.seconds > 0.0) else {
            return;
        };
        let step = self.now - start;
        let share = |step: u64| step as f64 * TICK.as_secs_f64() / pace.seconds;
        let before = if step <= 1 { -1.0 } else { share(step - 1) };
        let now = share(step);
        let due = pace.signals.iter();
        let due = due.filter(|(time, _)| *time > before && *time <= now);
        for number in due.map(|(_, number)| *number).collect::<Vec<_>>() {
            let output = format!("OnScriptEvent{number:02}");
            self.fire(id, &output, "", performance.activator);
        }
    }

    /// The main movement is over.
    fn end_script(
        &mut self,
        id: Id,
        script: &mut Script,
        mut performance: Performance,
        led: Option<Id>,
    ) {
        self.fire(id, "OnEndSequence", "", performance.activator);
        let is_script = |id: &Id| matches!(self.objects[id].kind, Kind::Script(_));
        let has_next = !script.next.is_empty() && self.find(&script.next).iter().any(is_script);
        if has_next {
            // The person stays as they are until that one says something else.
            self.leaders.retain(|_, leader| *leader != id);
            self.signal_by(&script.next, "beginsequence", performance.activator);
        } else if let Some(person) = led {
            let pace = self.pace(person, &script.after);
            let seconds = pace.map(|pace| (pace.seconds, pace.loops));
            if let Some((seconds, loops)) = seconds {
                let repeats = loops || script.after_repeats;
                self.pose_like(person, &script.after, repeats);
                let end = self.now + steps(seconds);
                performance.stage = Stage::After((!repeats).then_some(end));
                script.performance = Some(performance);
                return;
            }
            self.leaders.remove(&person);
            self.act_like(person, "");
        }
        self.leave_script(id, script);
    }

    fn leave_script(&mut self, id: Id, script: &Script) {
        if !script.can_repeat {
            self.remove(id, false);
        }
    }

    /// Those whom a script has led so far stand around again.
    pub(crate) fn release(&mut self, script: Id) {
        self.let_go(script, None);
        let led = self.leaders.extract_if(.., |_, leader| *leader == script);
        for (id, _) in led.collect::<Vec<_>>() {
            if !self.things.contains(&id) {
                self.act_like(id, "");
                continue;
            }
            self.with_kind(id, |game, kind| {
                if let Kind::Thing(thing) = kind {
                    game.hold_still(id, thing, false);
                }
            });
        }
    }
}
