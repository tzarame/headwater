//! The script that lets numbers shine and fade: `scripts/hudanimations.txt`.
//! `docs/behaviour/hud.md`, section 2.1.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use headwater_formats::keyvalues::is_true;

use crate::scheme::{Place, Scheme};

const MOST_EVENTS: usize = 1024;
const MOST_COMMANDS: usize = 256;
/// Of all that waits or goes on. An event can start itself again and again.
const MOST_AT_WORK: usize = 4096;

/// What a property of a panel is now: a color, the shares and shifts of a place, or one or two
/// numbers.
pub type State = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pace {
    Even,
    /// Slow at first.
    Accel,
    /// Quick at first.
    Deaccel,
}

/// Panels, properties and events in lower case.
#[derive(Clone, Debug, PartialEq)]
enum Command {
    Animate {
        panel: String,
        property: String,
        goal: State,
        pace: Pace,
        length: f64,
    },
    Run(String),
    StopEvent(String),
    /// Of a panel, one property or all.
    Stop(String, Option<String>),
}

#[derive(Default)]
pub struct Script {
    /// Commands with the time after which each begins.
    events: HashMap<String, Vec<(f64, Command)>>,
}

impl Script {
    /// Reads what makes sense. Returns how many lines did not.
    pub fn read(text: &str, scheme: &Scheme) -> (Self, usize) {
        let mut script = Self::default();
        let mut wrong = 0;
        // The event whose commands are read. `None`: one that is left out.
        let mut current: Option<String> = None;
        for line in text.lines() {
            let words = words(line);
            let mut conditions = words.iter().filter(|word| word.starts_with('['));
            let counts = conditions.all(|word| is_true(word));
            let words: Vec<_> = words.iter().filter(|word| !word.starts_with('[')).collect();
            let words: Vec<&str> = words.iter().map(|word| word.as_str()).collect();
            match words[..] {
                [] | ["{" | "}"] => {}
                [first, name, ..] if first.eq_ignore_ascii_case("event") => {
                    let name = name.to_ascii_lowercase();
                    let has_room = script.events.len() < MOST_EVENTS;
                    current = (counts && has_room).then_some(name);
                    if let Some(name) = &current {
                        script.events.insert(name.clone(), Vec::new());
                    }
                }
                _ if !counts => {}
                _ => {
                    let own = current
                        .as_ref()
                        .and_then(|name| script.events.get_mut(name));
                    match (own, command(&words, scheme)) {
                        (Some(own), Some(command)) if own.len() < MOST_COMMANDS => {
                            own.push(command);
                        }
                        // Those of an event that is left out.
                        (None, _) => {}
                        _ => wrong += 1,
                    }
                }
            }
        }
        (script, wrong)
    }
}

/// Words and quoted texts of a line up to a comment.
fn words(line: &str) -> Vec<String> {
    let line = line.split("//").next().unwrap_or_default();
    let mut words = Vec::new();
    for (number, part) in line.split('"').enumerate() {
        if number % 2 == 1 {
            words.push(part.to_owned());
        } else {
            words.extend(part.split_whitespace().map(str::to_owned));
        }
    }
    words
}

fn command(words: &[&str], scheme: &Scheme) -> Option<(f64, Command)> {
    let time = |word: &str| {
        word.parse()
            .ok()
            .filter(|time| (0.0..=3600.0).contains(time))
    };
    let lower = |word: &&str| word.to_ascii_lowercase();
    let (name, rest) = words.split_first()?;
    Some(match (&lower(name)[..], rest) {
        ("animate", [panel, property, goal, pace, .., start, length]) => {
            let property = lower(property);
            let command = Command::Animate {
                goal: state(&property, goal, scheme)?,
                panel: lower(panel),
                property,
                pace: match &lower(pace)[..] {
                    "accel" => Pace::Accel,
                    "deaccel" => Pace::Deaccel,
                    _ => Pace::Even,
                },
                length: time(length)?,
            };
            (time(start)?, command)
        }
        ("runevent", [event, start]) => (time(start)?, Command::Run(lower(event))),
        ("stopevent", [event, start]) => (time(start)?, Command::StopEvent(lower(event))),
        ("stopanimation", [panel, property, start]) => {
            let command = Command::Stop(lower(panel), Some(lower(property)));
            (time(start)?, command)
        }
        ("stoppanelanimations", [panel, start]) => {
            (time(start)?, Command::Stop(lower(panel), None))
        }
        _ => return None,
    })
}

fn state(property: &str, text: &str, scheme: &Scheme) -> Option<State> {
    let mut words = text.split_whitespace();
    match property {
        "position" => {
            let [x, y] = [Place::read(words.next()?)?, Place::read(words.next()?)?];
            Some([x.share, x.shift, y.share, y.shift])
        }
        "size" => {
            let [x, y] = [Place::read(words.next()?)?, Place::read(words.next()?)?];
            Some([x.shift, y.shift, 0.0, 0.0])
        }
        _ => scheme.color(text).or_else(|| {
            let number: f32 = text.trim().parse().ok()?;
            number.is_finite().then_some([number, 0.0, 0.0, 0.0])
        }),
    }
}

/// A command that has not begun, or an animation that goes on.
struct Work {
    /// The event that it belongs to.
    event: String,
    /// When the event began.
    since: f64,
    start: f64,
    command: Command,
    /// Where an animation started from.
    from: Option<State>,
}

/// Runs the script.
#[derive(Default)]
pub struct Animator {
    pub script: Rc<Script>,
    now: f64,
    work: Vec<Work>,
    /// By panel and property, for all that the script has ever changed.
    states: HashMap<(String, String), State>,
}

impl Animator {
    pub fn new(script: impl Into<Rc<Script>>) -> Self {
        Self {
            script: script.into(),
            ..Self::default()
        }
    }

    /// Forgets everything that has happened.
    pub fn reset(&mut self) {
        self.work.clear();
        self.states.clear();
    }

    /// Starts an event by its name in any case. One that the script does not have does nothing.
    pub fn run(&mut self, event: &str) {
        let event = event.to_ascii_lowercase();
        self.start(&event, self.now);
        self.settle();
    }

    fn start(&mut self, event: &str, now: f64) {
        let script = self.script.clone();
        let Some(commands) = script.events.get(event) else {
            return;
        };
        if self.work.len() + commands.len() > MOST_AT_WORK {
            return;
        }
        self.work
            .extend(commands.iter().map(|(after, command)| Work {
                event: event.to_owned(),
                since: now,
                start: now + after,
                command: command.clone(),
                from: None,
            }));
    }

    /// What a property is until the script changes it.
    pub fn set(&mut self, panel: &str, property: &str, state: State) {
        let key = (panel.to_ascii_lowercase(), property.to_ascii_lowercase());
        self.states.insert(key, state);
    }

    /// `None` if nobody has ever told it.
    pub fn state(&self, panel: &str, property: &str) -> Option<State> {
        let key = (panel.to_ascii_lowercase(), property.to_ascii_lowercase());
        self.states.get(&key).copied()
    }

    /// Whether nothing goes on or waits.
    pub fn is_idle(&self) -> bool {
        self.work.is_empty()
    }

    /// Lets so many seconds pass.
    pub fn tick(&mut self, seconds: f64) {
        self.now += seconds;
        self.settle();
    }

    /// Does everything whose time has come. Whoever starts itself waits for the next step.
    fn settle(&mut self) {
        let mut begun = HashSet::new();
        // Commands can bring others that begin at once. Each event does so once.
        let mut place = 0;
        while place < self.work.len() {
            let work = &self.work[place];
            let is_animation = matches!(work.command, Command::Animate { .. });
            let is_repeated = matches!(&work.command, Command::Run(name) if begun.contains(name));
            if is_animation || work.start > self.now || is_repeated {
                place += 1;
                continue;
            }
            let Work {
                event,
                command,
                since,
                ..
            } = self.work.remove(place);
            match command {
                Command::Run(name) => {
                    self.start(&name, self.now);
                    begun.insert(name);
                }
                Command::StopEvent(name) => self.work.retain(|work| {
                    let runs = matches!(&work.command, Command::Run(own) if *own == name);
                    // An event that stops its own older self goes on.
                    let is_new = work.event == event && work.from.is_none();
                    is_new || !(work.event == name || runs)
                }),
                Command::Stop(panel, property) => self.work.retain(|work| {
                    let Command::Animate {
                        panel: own,
                        property: what,
                        ..
                    } = &work.command
                    else {
                        return true;
                    };
                    let is_meant =
                        *own == panel && property.as_ref().is_none_or(|wanted| wanted == what);
                    // What the same event has brought before is over, too.
                    !is_meant || work.event == event && work.since == since
                }),
                Command::Animate { .. } => unreachable!("those stay"),
            }
            place = 0;
        }
        self.animate();
    }

    fn animate(&mut self) {
        // The latest of those that have begun leads, in the order in which they began.
        let mut order: Vec<usize> = (0..self.work.len()).collect();
        order.retain(|number| self.work[*number].start <= self.now);
        order.sort_by(|a, b| self.work[*a].start.total_cmp(&self.work[*b].start));
        let mut done = HashSet::new();
        let mut leaders: HashMap<(String, String), usize> = HashMap::new();
        for number in order {
            let work = &self.work[number];
            let Command::Animate {
                panel,
                property,
                goal,
                pace,
                length,
            } = &work.command
            else {
                continue;
            };
            let key = (panel.clone(), property.clone());
            let (goal, pace, length) = (*goal, *pace, *length);
            if let Some(before) = leaders.insert(key.clone(), number) {
                done.insert(before);
            }
            let work = &mut self.work[number];
            let now = self.states.get(&key).copied();
            let from = *work.from.get_or_insert(now.unwrap_or(goal));
            let share = if length > 0.0 {
                ((self.now - work.start) / length).min(1.0) as f32
            } else {
                1.0
            };
            let bent = match pace {
                Pace::Even => share,
                Pace::Accel => share * share,
                Pace::Deaccel => 1.0 - (1.0 - share) * (1.0 - share),
            };
            let state = std::array::from_fn(|n| from[n] + (goal[n] - from[n]) * bent);
            self.states.insert(key, state);
            if share >= 1.0 {
                done.insert(number);
            }
        }
        let mut number = 0;
        self.work.retain(|_| {
            number += 1;
            !done.contains(&(number - 1))
        });
    }
}
