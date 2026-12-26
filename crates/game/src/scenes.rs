//! Scenes: when people have to do something. What they do then with their bodies is in `people`.
//! `docs/behaviour/acting.md`, sections 1 and 2, and `docs/behaviour/map-logic.md`, section 6.
//!
//! What it leaves open is decided here and in `decisions`:
//! - A scene that plays or is paused does not begin again before it is complete. One that the game
//!   does not have is complete at once.
//! - Of several scenes that want the same person the one that began last leads. The others keep their
//!   times and signals, and the words, gestures and faces, until somebody else wants to speak.
//! - A pause waits only for people who walk. The three turns and the few words of the game that are
//!   marked too are nearly over when their pause comes, and a turn cannot end while time stands still.

use std::rc::Rc;

use headwater_formats::scenes::Action;
use headwater_movement::TICK;
use headwater_world::keep;
use headwater_world::objects::USUAL_WALK;
use headwater_world::talk::is_answer;
use headwater_world::timing;

use crate::object::{Id, Keys, Kind};
use crate::people::{SELF, is_light};
use crate::signals::steps;
use crate::{Event, Game};

/// `logic_choreographed_scene`.
#[derive(Default)]
pub struct Scene {
    is_on: bool,
    /// It has said that it is complete. More can follow.
    is_complete: bool,
    clock: u64,
    is_paused: bool,
    /// It has been asked to start and waits until its people have finished speaking.
    is_polite: bool,
    /// The first event that has not begun.
    next: usize,
    /// At a pause, and the step in which that ends in any case.
    waits: Option<Option<u64>>,
    /// People on their way whom a pause waits for, and their errands.
    walkers: Vec<(Id, u64)>,
    /// How often each circle was made.
    circles: Vec<(usize, u8)>,
    activator: Id,
}
keep!(struct Scene {
    is_on, is_complete, clock, is_paused, is_polite, next, waits, walkers, circles, activator,
});

impl Scene {
    pub fn is_going(&self) -> bool {
        self.is_on || self.is_polite
    }

    /// Seconds since its start, without the time in which it stood still.
    pub fn time(&self) -> f64 {
        self.clock as f64 * TICK.as_secs_f64()
    }
}

impl Game {
    pub(crate) fn tell_scene(
        &mut self,
        id: Id,
        scene: &mut Scene,
        input: &str,
        activator: Id,
    ) -> bool {
        match input {
            "start" => {
                // Maps ask again and again while it plays. It would never come to its end.
                if scene.is_polite || scene.is_on && !scene.is_complete {
                    return true;
                }
                self.let_go(id, None);
                *scene = Scene {
                    is_polite: true,
                    activator,
                    ..Scene::default()
                };
                self.acting.insert(id);
                self.raise_the_curtain(id, scene);
            }
            "pause" => scene.is_paused = true,
            "resume" => scene.is_paused = false,
            "cancel" => {
                *scene = Scene::default();
                self.let_go(id, None);
            }
            _ => return false,
        }
        true
    }

    /// Begins a scene, unless it has to wait for the words of somebody.
    fn raise_the_curtain(&mut self, id: Id, scene: &mut Scene) {
        let actors = self.actors(id, scene.activator);
        // `busyactor` 1.
        if self.entities[self.objects[&id].entity].whole("busyactor") == 1 {
            let speaks = |who: &Id| {
                let person = self.persons.get(who);
                person.is_some_and(|person| person.speaks_until > self.now)
            };
            if actors.iter().any(speaks) {
                return;
            }
        }
        scene.is_polite = false;
        scene.is_on = true;
        for who in actors {
            self.take_body(who, id);
            self.persons.entry(who).or_default().plays = true;
        }
        self.fire(id, "OnStart", "", scene.activator);
    }

    /// Whether a scene with this name goes on.
    pub fn is_playing(&self, name: &str) -> bool {
        let found = self.find(&name.to_ascii_lowercase()).into_iter();
        let mut kinds = found.map(|id| &self.objects[&id].kind);
        kinds.any(|kind| matches!(kind, Kind::Scene(scene) if scene.is_on || scene.is_polite))
    }

    /// Everybody whom a scene wants anything of and who is there.
    fn actors(&self, id: Id, activator: Id) -> Vec<Id> {
        let Some(play) = self.timing.scenes.get(&self.objects[&id].entity) else {
            return Vec::new();
        };
        let mut actors = Vec::new();
        for (number, name) in play.actors.iter().enumerate() {
            let has_a_role = play.events.iter().any(|event| event.actor == Some(number));
            let who = self.find_by(name, id, activator).filter(|_| has_a_role);
            actors.extend(who.filter(|who| self.people.contains(who)));
        }
        actors
    }

    /// `docs/behaviour/acting.md`, 2.1.
    pub(crate) fn find_in_scene(&self, name: &str, scene: Id) -> Option<Id> {
        // The part with the activator is taken out of its place while the scene plays.
        self.find_by(name, scene, self.activator)
    }

    fn find_by(&self, name: &str, scene: Id, activator: Id) -> Option<Id> {
        // Such a scene is a face that somebody wears. A map can only mean whoever set it off.
        let name = if name == SELF { "!activator" } else { name };
        let text = &self.entities[self.objects.get(&scene)?.entity];
        let number = name.strip_prefix("!target");
        let found = match number.filter(|number| matches!(number.parse(), Ok(1..=8))) {
            // Whoever answers is the one who was asked.
            Some(_) if is_answer(text) => "!activator".to_owned(),
            Some(_) => text.name(&name[1..]),
            None => name.to_owned(),
        };
        self.find_for(&found, scene, activator).first().copied()
    }

    pub(crate) fn play(&mut self, id: Id, scene: &mut Scene) {
        if scene.is_polite {
            self.raise_the_curtain(id, scene);
        }
        if !scene.is_on {
            if !scene.is_polite {
                self.acting.remove(&id);
                if is_answer(&self.entities[self.objects[&id].entity]) {
                    self.remove(id, false);
                }
            }
            return;
        }
        if scene.is_paused {
            return;
        }
        let Some(play) = self.timing.scenes.get(&self.objects[&id].entity).cloned() else {
            // Nobody knows it, so nobody shall wait for it.
            scene.is_on = false;
            self.fire(id, "OnCompletion", "", scene.activator);
            return;
        };
        if let Some(end) = scene.waits {
            scene
                .walkers
                .retain(|(who, errand)| self.is_under_way(*who, *errand));
            let goes_on = match end {
                Some(end) => end <= self.now,
                None => scene.walkers.is_empty(),
            };
            if !goes_on {
                return;
            }
            scene.waits = None;
        }
        // That of the man who walks up and down on `d1_trainstation_01` leads back to its start for ever.
        let goes_round = !is_answer(&self.entities[self.objects[&id].entity]);
        scene.clock += 1;
        self.activator = scene.activator;
        while let Some(event) = play.events.get(scene.next)
            && steps(event.start) <= scene.clock
        {
            let number = scene.next;
            scene.next += 1;
            let time = scene.time() - event.start;
            match &event.action {
                Action::Signal(n) => {
                    self.fire(id, &format!("OnTrigger{n}"), "", scene.activator);
                }
                Action::End if !scene.is_complete => {
                    scene.is_complete = true;
                    self.fire(id, "OnCompletion", "", scene.activator);
                }
                Action::Pause(wait) => {
                    scene
                        .walkers
                        .retain(|(who, errand)| self.is_under_way(*who, *errand));
                    if wait.is_some() || !scene.walkers.is_empty() {
                        scene.waits = Some(wait.map(|wait| self.now + steps(wait)));
                        // What comes at the same time comes after it.
                        break;
                    }
                }
                Action::Loop { to, times } if *to < event.start && goes_round => {
                    let made = scene.circles.iter().position(|(own, _)| *own == number);
                    let made = made.unwrap_or_else(|| {
                        scene.circles.push((number, 0));
                        scene.circles.len() - 1
                    });
                    let made = &mut scene.circles[made].1;
                    if times.is_none_or(|times| *made < times) {
                        *made = made.saturating_add(1);
                        scene.clock = steps(*to);
                        scene.next = play.events.partition_point(|event| event.start < *to);
                        self.rejoin(id, scene, &play);
                        // One circle in a step is enough, however short it is.
                        break;
                    }
                }
                Action::Other(_) | Action::End | Action::Loop { .. } => {}
                _ => self.act_out(id, scene, &play, number, time),
            }
        }
        let is_last = scene.next == play.events.len() && scene.waits.is_none();
        if is_last && !scene.is_complete && steps(play.length) <= scene.clock {
            scene.is_complete = true;
            self.fire(id, "OnCompletion", "", scene.activator);
        }
        let ends = play.events.iter().filter_map(|event| event.end);
        let end = ends.fold(play.length, f64::max);
        if is_last && scene.is_complete && steps(end) < scene.clock {
            scene.is_on = false;
            for person in self.persons.values_mut() {
                person.scene.take_if(|scene| *scene == id);
            }
        }
    }

    /// After a circle: what goes on at this time and has ended already goes on again.
    fn rejoin(&mut self, id: Id, scene: &Scene, play: &Rc<timing::Scene>) {
        self.take_back(id, scene.next);
        let time = scene.time();
        for (number, event) in play.events[..scene.next].iter().enumerate() {
            let lasts = event.end.is_some_and(|end| end > time);
            let is_shown = matches!(
                event.action,
                Action::Look(_)
                    | Action::Face(_)
                    | Action::Sequence(_)
                    | Action::Gesture { .. }
                    | Action::Grimace(_)
            );
            if lasts && is_shown && !self.is_cued(id, number) {
                self.act_out(id, &mut Scene::default(), play, number, time - event.start);
            }
        }
    }

    /// Lets somebody do what an event says. Nobody is waited for who is not there.
    fn act_out(
        &mut self,
        id: Id,
        scene: &mut Scene,
        play: &Rc<timing::Scene>,
        number: usize,
        time: f64,
    ) {
        let event = &play.events[number];
        let Some(actor) = event.actor.map(|actor| &play.actors[actor]) else {
            return;
        };
        let found = self.find_in_scene(actor, id);
        let Some(who) = found.filter(|who| self.people.contains(who)) else {
            if actor != SELF {
                self.note_once(id, &format!("wants {actor}, who is not there"));
            }
            return;
        };
        let leader = self.persons.entry(who).or_default().scene;
        if leader.is_some_and(|other| other != id) && !is_light(&event.action) {
            // A later scene leads.
            return;
        }
        // A moment is nothing for a body.
        let lasts = event.end.is_some_and(|end| end > event.start);
        match &event.action {
            Action::Walk { to, how, distance } => {
                let Some(goal) = self.goal_of(to, who, id) else {
                    return;
                };
                let how = if how.is_empty() { USUAL_WALK } else { how };
                let place = if goal == crate::PLAYER {
                    self.player_feet
                } else {
                    self.place_for(who, goal).translation
                };
                self.leaders.remove(&who);
                let errand = self.send(who, id, place, how, *distance);
                if event.holds {
                    scene.walkers.push((who, errand));
                }
            }
            Action::Speak {
                sound,
                volume,
                caption,
            } => {
                let seconds = event.end.map_or(0.0, |end| end - event.start);
                let person = self.persons.entry(who).or_default();
                let before = person.speaks_in.replace(id).filter(|before| *before != id);
                if before.is_some() && std::mem::take(&mut person.speaks_until) > self.now {
                    self.tell(who, Event::Hushes);
                }
                let person = self.persons.entry(who).or_default();
                person.speaks_until = person.speaks_until.max(self.now + steps(seconds));
                person.words = Some((sound.clone(), self.now, seconds));
                let words = Event::Speaks {
                    sound: sound.clone(),
                    volume: volume.clone(),
                    caption: caption.clone(),
                    seconds,
                };
                self.tell(who, words);
            }
            // On `d3_c17_07` a script has Alyx taken away, in step with her kidnapper. The scene asks for the
            // same a little later.
            Action::Sequence(name) if self.is_showing(who, name) => {}
            Action::Sequence(name) | Action::Gesture { name, .. } if lasts => {
                // Many events are left empty by their authors.
                if self.pace(who, name).is_some() {
                    self.cue(who, id, play, number, time);
                } else if !name.is_empty() && !name.starts_with("null") {
                    self.note_once(
                        id,
                        &format!("asks {actor} for {name}, which the model lacks"),
                    );
                }
            }
            Action::Look(_) | Action::Face(_) | Action::Grimace(_) | Action::Blink if lasts => {
                self.cue(who, id, play, number, time);
            }
            _ => {}
        }
    }

    /// Writes down what went wrong with something, once for each reason.
    pub(crate) fn note_once(&mut self, id: Id, reason: &str) {
        let note = format!("{} {reason}", self.label(self.objects[&id].entity));
        if self.noted.insert(note.clone()) {
            self.notes.push(note);
        }
    }
}
