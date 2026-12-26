//! People answer when the player speaks to them, and say something when they make way. `docs/behaviour/talk.md`.
//!
//! What it leaves open is decided here: which lines of a group have come is the same for everybody in the map,
//! and is not taken along to another one.

use std::collections::BTreeMap;

use glam::DAffine3;
use headwater_formats::bsp::Entity;
use headwater_formats::talker::{Line, Rules, What};
use headwater_world::keep;
use headwater_world::talk::{PUSH, SPEAKERS, UNKNOWN, USE, gender, is_answer, spoken_by};

use crate::Game;
use crate::object::{Id, Keys, Kind};
use crate::signals::steps;

/// While somebody answers nobody else does within this distance, in units.
const HEARS: f64 = 500.0;
/// Nobody excuses themselves more often than this, in seconds.
const EXCUSES_EVERY: f64 = 10.0;
/// Groups can name each other this deep.
const DEEPEST: usize = 8;
/// In no map somebody has fought before the player speaks to them.
/// shortcut: fights are not remembered. Wrong for those who are pushed within 25 seconds after one.
const NO_FIGHT_FOR: &str = "1000000";
/// They have no answers.
const POLICE: &str = "npc_metropolice";
/// `NPCState`: 1.1.
const IDLE: &str = "1";
const COMBAT: &str = "3";
const SCRIPTED: &str = "4";
/// Parts of the names of scenes in which the player is called by name.
const NAMES: [&str; 2] = ["doc", "fm"];

/// Which lines of a group have come.
#[derive(Default)]
pub(crate) struct Told {
    /// Since all of them had come the last time.
    round: Vec<usize>,
    /// Those that come only once.
    ever: Vec<usize>,
}
keep!(struct Told { round, ever });

/// `env_speaker`.
pub struct Reminder {
    is_on: bool,
    concept: String,
    /// Seconds from one phrase to the next, from start to start: shortest and longest.
    range: [f64; 2],
    next: u64,
}
keep!(struct Reminder { is_on, concept, range, next });

impl Reminder {
    pub fn new(entity: &Entity) -> Self {
        let time = |key: &str| entity.number(key).unwrap_or(0.0).clamp(0.0, 3600.0);
        let [least, most] = ["delaymin", "delaymax"].map(time);
        Self {
            // Bit 1: silent until it is switched on.
            is_on: entity.flags() & 1 == 0,
            concept: entity.name("concept"),
            range: [least.min(most), most],
            next: 0,
        }
    }
}

/// Everything by which the rules choose.
type Facts = BTreeMap<String, String>;

/// The rules that count for all people, among those of single speakers with the numbers of their texts.
const EVERYBODY: usize = 0;

/// What the map has told about somebody: values by key, and the step in which each is forgotten.
pub(crate) type Contexts = BTreeMap<String, (String, u64)>;

fn flag(is_so: bool) -> String {
    u8::from(is_so).to_string()
}

fn read_contexts(text: &str) -> Contexts {
    let pairs = text.split(',').filter_map(|pair| pair.split_once(':'));
    let pairs =
        pairs.map(|(key, value)| (key.trim().to_owned(), (value.trim().to_owned(), u64::MAX)));
    pairs.collect()
}

impl Game {
    /// Whether the use key does something with this person.
    pub(crate) fn can_be_spoken_to(&self, id: Id) -> bool {
        let object = &self.objects[&id];
        let connections = object.connections.iter();
        let mut outputs = connections.map(|own| &own.output);
        self.people.contains(&id)
            && !self.has_foe(id)
            && (SPEAKERS.contains(&&object.class[..])
                || object.class == POLICE && self.is_innocent()
                || outputs.any(|own| own.eq_ignore_ascii_case("OnPlayerUse")))
    }

    /// `AddContext`, `RemoveContext` and `ClearContext`.
    pub(crate) fn tell_context(&mut self, id: Id, input: &str, parameter: &str) {
        let mut contexts = self.contexts_of(id);
        let parameter = parameter.trim().to_ascii_lowercase();
        match input {
            "addcontext" => contexts.extend(read_contexts(&parameter)),
            "removecontext" => _ = contexts.remove(&parameter),
            _ => contexts.clear(),
        }
        self.persons.entry(id).or_default().contexts = Some(contexts);
    }

    fn contexts_of(&self, id: Id) -> Contexts {
        let own = self.persons.get(&id).and_then(|own| own.contexts.clone());
        own.unwrap_or_else(|| {
            let entity = &self.entities[self.objects[&id].entity];
            read_contexts(&entity.name("responsecontext"))
        })
    }

    /// What is known about everything that speaks.
    fn common_facts(&self, id: Id, what: &str) -> Facts {
        let object = &self.objects[&id];
        let mut facts: Facts = [
            ("concept", what),
            ("classname", &object.class),
            ("name", &object.name),
            ("map", &self.map.name),
        ]
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .into();
        let states = self.globals.iter();
        facts.extend(states.map(|(name, is_on)| (name.clone(), flag(*is_on))));
        let world = read_contexts(&self.entities[0].name("responsecontext"));
        let world = world.into_iter();
        facts.extend(world.map(|(key, (value, _))| (format!("world{key}"), value)));
        facts
    }

    /// The same about somebody to whom this happens.
    fn facts(&self, id: Id, what: &str) -> Facts {
        let feet = self.objects[&id].place.translation;
        let person = self.persons.get(&id);
        let leader = self.leaders.get(&id).and_then(|own| self.objects.get(own));
        let is_led = leader.is_some_and(|own| matches!(own.kind, Kind::Script(_)))
            || person.is_some_and(|own| own.scene.is_some());
        let state = if self.is_scripted(id) || is_led {
            SCRIPTED
        } else if self.has_foe(id) {
            COMBAT
        } else {
            IDLE
        };
        let sees = self.world.is_open(self.face_of(id), self.player_eyes);
        let mut facts = self.common_facts(id, what);
        let own = [
            ("npcstate", state.to_owned()),
            (
                "distancetoplayer",
                feet.distance(self.player_feet).to_string(),
            ),
            ("seeplayer", flag(sees)),
            ("seenbyplayer", flag(self.is_seen(feet, self.look))),
            ("timesincecombat", NO_FIGHT_FOR.to_owned()),
            ("playerhealth", self.kit.health.to_string()),
        ];
        facts.extend(own.map(|(key, value)| (key.to_owned(), value)));
        let own = self.contexts_of(id).into_iter();
        let own = own.filter(|(_, (_, until))| *until > self.now);
        facts.extend(own.map(|(key, (value, _))| (key, value)));
        facts
    }

    /// The rules that fit best. Of several those that let somebody say anything.
    fn best_rules(&self, rules: &Rules, whose: usize, facts: &Facts) -> Vec<usize> {
        let score = |number: usize| {
            let is_over = self.rules_over.contains(&(whose, number));
            let value = |key: &str| facts.get(key).map(String::as_str);
            if is_over {
                0.0
            } else {
                rules.rules[number].score(value)
            }
        };
        let mut best = (0.0, Vec::new());
        for number in 0..rules.rules.len() {
            let score = score(number);
            if score > best.0 {
                best = (score, Vec::new());
            }
            if score == best.0 && score > 0.0 {
                best.1.push(number);
            }
        }
        let says = |number: &usize| !rules.lines(&rules.rules[*number].answers).is_empty();
        if best.1.iter().any(says) {
            best.1.retain(says);
        }
        best.1
    }

    /// Whether the rules want somebody to stay silent when the player pushes them. They do not make way
    /// either.
    pub(crate) fn ignores_push(&self, id: Id) -> bool {
        let rules = self.timing.talk.clone();
        let best = self.best_rules(&rules, EVERYBODY, &self.facts(id, PUSH));
        let silent = |number: &usize| rules.lines(&rules.rules[*number].answers).is_empty();
        !best.is_empty() && best.iter().all(silent)
    }

    /// Somebody who makes way for the player says so.
    pub(crate) fn excuse(&mut self, id: Id) {
        let person = self.persons.entry(id).or_default();
        if person.excused_until <= self.now {
            person.excused_until = self.now + steps(EXCUSES_EVERY);
            self.answer(id, PUSH);
        }
    }

    /// The use key on somebody.
    pub(crate) fn speak_to(&mut self, id: Id) {
        if self.objects[&id].class == POLICE {
            self.persons.entry(id).or_default().is_annoyed = true;
        } else if !self.ask_of_squad(id) {
            self.answer(id, USE);
        }
    }

    fn answer(&mut self, id: Id, what: &str) {
        let now = self.now;
        let feet = self.objects[&id].place.translation;
        let speaks = |who: &Id| {
            let own = self.persons.get(who);
            own.is_some_and(|own| own.answers_until > now || *who == id && own.speaks_until > now)
        };
        let hears = |who: &&Id| self.objects[*who].place.translation.distance(feet) < HEARS;
        if self.people.iter().filter(hears).any(speaks) {
            return;
        }
        let rules = self.timing.talk.clone();
        let knows = self.globals.get(UNKNOWN) != Some(&true);
        let fits = |line: &Line| match &line.what {
            What::Scene(scene) if what == PUSH && !knows => {
                let file = scene.rsplit('/').next().unwrap_or_default();
                !NAMES.iter().any(|name| file.contains(name))
            }
            _ => true,
        };
        let facts = self.facts(id, what);
        let Some((rule, line)) = self.choose_line(&rules, EVERYBODY, &facts, &fits) else {
            return;
        };
        let gender = gender(&self.entities[self.objects[&id].entity]);
        let Some(length) = self.play_answer(&line, gender, id) else {
            return;
        };
        let [least, most] = line.delay;
        let silent = length + least + (most - least) * self.random();
        self.persons.entry(id).or_default().answers_until = now + steps(silent);
        let context = rules.rules[rule].context.as_ref();
        if let Some((pair, seconds)) = context.and_then(|own| own.rsplit_once(':')) {
            let mut contexts = self.contexts_of(id);
            let until = now + steps(seconds.trim().parse().unwrap_or(0.0));
            let new = read_contexts(pair).into_iter();
            contexts.extend(new.map(|(key, (value, _))| (key, (value, until))));
            self.persons.entry(id).or_default().contexts = Some(contexts);
        }
    }

    /// The number of the rule that counts now, and the line that it leads to.
    fn choose_line(
        &mut self,
        rules: &Rules,
        whose: usize,
        facts: &Facts,
        fits: &dyn Fn(&Line) -> bool,
    ) -> Option<(usize, Line)> {
        let best = self.best_rules(rules, whose, facts);
        let number = *best.get((self.random() * best.len() as f64) as usize)?;
        let rule = &rules.rules[number];
        if rule.is_once {
            self.rules_over.insert((whose, number));
        }
        let answers = &rule.answers;
        let group = answers.get((self.random() * answers.len() as f64) as usize)?;
        Some((number, self.next_line(rules, group, fits, 0)?))
    }

    /// Begins the scene of an answer. Returns how long it takes.
    fn play_answer(&mut self, line: &Line, gender: &str, activator: Id) -> Option<f64> {
        let What::Scene(scene) = &line.what else {
            return None;
        };
        let scene = spoken_by(scene, gender);
        let entities = self.entities.clone();
        let is_it = |own: &Entity| is_answer(own) && own.get("SceneFile") == Some(scene.as_bytes());
        let Some(number) = entities.iter().position(is_it) else {
            self.note_once(
                activator,
                &format!("would play {scene}, which was not loaded"),
            );
            return None;
        };
        let play = self.create(number, &entities[number], DAffine3::IDENTITY);
        self.with_kind(play, |game, kind| {
            if let Kind::Scene(own) = kind {
                game.tell_scene(play, own, "start", activator);
            }
        });
        Some(
            self.timing
                .scenes
                .get(&number)
                .map_or(0.0, |own| own.length),
        )
    }

    // `env_speaker`: reminders. Their scenes name those who speak.

    pub(crate) fn tell_reminder(&mut self, reminder: &mut Reminder, input: &str) -> bool {
        let was_on = reminder.is_on;
        reminder.is_on = match input {
            "turnon" => true,
            "turnoff" => false,
            "toggle" => !was_on,
            _ => return false,
        };
        if reminder.is_on && !was_on {
            reminder.next = self.now;
        }
        true
    }

    pub(crate) fn remind(&mut self, id: Id, reminder: &mut Reminder) {
        if !reminder.is_on || self.now < reminder.next {
            return;
        }
        let [least, most] = reminder.range;
        reminder.next = self.now + steps(least + (most - least) * self.random()).max(1);
        let entity = self.objects[&id].entity;
        let Some(rules) = self.timing.speakers.get(&entity).cloned() else {
            return;
        };
        let mut facts = self.common_facts(id, &reminder.concept);
        let own = read_contexts(&self.entities[entity].name("responsecontext"));
        facts.extend(own.into_iter().map(|(key, (value, _))| (key, value)));
        if let Some((_, line)) = self.choose_line(&rules, entity, &facts, &|_| true) {
            self.play_answer(&line, "", id);
        }
    }

    /// The line of a group that comes next (1.3).
    fn next_line(
        &mut self,
        rules: &Rules,
        name: &str,
        fits: &dyn Fn(&Line) -> bool,
        depth: usize,
    ) -> Option<Line> {
        let group = rules.groups.get(name).filter(|_| depth < DEEPEST)?.clone();
        let mut told = self.told.remove(name).unwrap_or_default();
        let open = |told: &Told| -> Vec<usize> {
            let lines = group.lines.iter().enumerate();
            let lines = lines.filter(|(number, line)| {
                let has_come = told.round.contains(number) || told.ever.contains(number);
                !has_come && fits(line)
            });
            lines.map(|(number, _)| number).collect()
        };
        let mut left = open(&told);
        if left.is_empty() && !group.ends {
            told.round.clear();
            left = open(&told);
        }
        let first = left.iter().find(|number| group.lines[**number].is_first);
        let next = match first.or(left.first()) {
            Some(next) if first.is_some() || group.is_in_order => Some(*next),
            _ => {
                let weight = |number: &usize| group.lines[*number].weight.max(0.0);
                let mut chance = self.random() * left.iter().map(weight).sum::<f64>();
                let mut chosen = left.iter().copied().filter(|number| {
                    chance -= weight(number);
                    chance < 0.0
                });
                chosen.next()
            }
        };
        if let Some(next) = next {
            if !group.repeats {
                told.round.push(next);
            }
            if group.lines[next].is_once {
                told.ever.push(next);
            }
        }
        self.told.insert(name.to_owned(), told);
        let line = &group.lines[next?];
        match &line.what {
            What::Group(other) => {
                let own = self.next_line(rules, other, fits, depth + 1)?;
                // The pause after the reference counts, if it has one.
                let delay = if line.delay == [0.0; 2] {
                    own.delay
                } else {
                    line.delay
                };
                Some(Line { delay, ..own })
            }
            _ => Some(line.clone()),
        }
    }
}
