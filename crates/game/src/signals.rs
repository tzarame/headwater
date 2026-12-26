//! The connections of a map and the queue of signals. `docs/behaviour/map-logic.md`, section 2.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use headwater_movement::TICK;
use headwater_world::keep;
use headwater_world::keep::{Keep, Reader, Shape, Writer};

use crate::Id;
use crate::decisions::MOST_WAITING;

/// `"OnTrigger" "target,Input,parameter,delay,times"` in the text of an entity.
#[derive(Clone)]
pub struct Connection {
    pub output: String,
    pub target: String,
    pub input: String,
    pub parameter: String,
    /// In steps.
    pub delay: u64,
    /// `None` without a limit.
    pub left: Option<u32>,
    /// A signal has given it to the thing (2.7): the text of the map does not have it.
    pub is_added: bool,
}
keep!(struct Connection { output, target, input, parameter, delay, left, is_added });

impl Connection {
    /// `None` for an ordinary key.
    pub fn read(key: &str, value: &str) -> Option<Self> {
        let fields: Vec<_> = value.split(',').collect();
        let [target, input, parameter, delay, times] = fields[..] else {
            return None;
        };
        let delay: f64 = delay.trim().parse().ok()?;
        let times: i64 = times.trim().parse().ok()?;
        (delay >= 0.0).then(|| Self {
            output: key.to_owned(),
            target: target.to_ascii_lowercase(),
            input: input.to_ascii_lowercase(),
            parameter: parameter.to_owned(),
            delay: steps(delay),
            left: (times >= 0).then_some(times.min(u32::MAX.into()) as u32),
            is_added: false,
        })
    }

    /// What `AddOutput` gives to a thing: `OnTrigger target:Input:parameter:delay:times`. The last three can be
    /// missing. `None` if it says something else.
    pub fn from_signal(text: &str) -> Option<Self> {
        let (output, rest) = text.trim().split_once(char::is_whitespace)?;
        let mut fields = rest.trim().split(':');
        let target = fields.next().filter(|name| !name.is_empty())?;
        let input = fields.next().filter(|name| !name.is_empty())?;
        let parameter = fields.next().unwrap_or_default();
        let delay = match fields.next().unwrap_or_default().trim() {
            "" => 0.0,
            own => own
                .parse::<f64>()
                .ok()
                .filter(|own| own.is_finite() && *own >= 0.0)?,
        };
        // Unlike in the text of a map, 0 means without a limit here, and so does everything that is no number.
        let times: Option<u32> = fields.next().and_then(|own| own.trim().parse().ok());
        fields.next().is_none().then(|| Self {
            output: output.to_owned(),
            target: target.to_ascii_lowercase(),
            input: input.to_ascii_lowercase(),
            parameter: parameter.to_owned(),
            delay: steps(delay),
            left: times.filter(|times| *times > 0),
            is_added: true,
        })
    }

    /// The same text again, with the number of times that is left.
    pub fn to_text(&self) -> String {
        let Self {
            output,
            target,
            input,
            parameter,
            ..
        } = self;
        let delay = self.delay as f64 * TICK.as_secs_f64();
        let left = self.left.map_or(-1, i64::from);
        format!("{output} {target}:{input}:{parameter}:{delay}:{left}")
    }
}

/// So many steps never pass. Damaged files ask for more, and there is room to add some of these.
const NEVER: u64 = u64::MAX / 8;

/// Seconds as a number of steps. Any pause takes at least one.
pub fn steps(seconds: f64) -> u64 {
    // Less than a rounding error does not count.
    ((seconds / TICK.as_secs_f64() - 1e-6).ceil() as u64).min(NEVER)
}

#[derive(Clone)]
pub struct Signal {
    pub target: String,
    pub input: String,
    pub parameter: String,
    /// Who started it all.
    pub activator: Id,
    pub sender: Id,
    /// For messages: the sender can be gone when the signal arrives.
    pub sender_entity: usize,
    pub is_delayed: bool,
    /// How many signals came one from another without a delay, shared by all of them.
    pub chain: Rc<Cell<usize>>,
}
keep!(struct Signal { target, input, parameter, activator, sender, sender_entity, is_delayed, chain });

/// Ordered by time, then by the order in which the signals were sent.
#[derive(Default)]
pub struct Queue {
    waiting: BTreeMap<(u64, u64), Signal>,
    sent: u64,
}

/// By hand, because signals can share their count: for each of them the number of the first one that has
/// the same.
impl Keep for Queue {
    fn shape(shape: &mut Shape) {
        shape.begin::<Self>("Queue");
        shape.add(|own: Self| own.waiting);
        shape.add(|own: Self| own.sent);
        Vec::<usize>::shape(shape);
    }

    fn put(&self, to: &mut Writer) {
        let Self { waiting, sent } = self;
        waiting.put(to);
        sent.put(to);
        let mut known = HashMap::new();
        let first = waiting.values().enumerate().map(|(number, signal)| {
            let count = Rc::as_ptr(&signal.chain);
            *known.entry(count).or_insert(number)
        });
        first.collect::<Vec<_>>().put(to);
    }

    fn take(from: &mut Reader) -> Result<Self, String> {
        let mut waiting = BTreeMap::<_, Signal>::take(from)?;
        let sent = u64::take(from)?;
        let first = Vec::<usize>::take(from)?;
        let counts: Vec<_> = waiting.values().map(|own| own.chain.clone()).collect();
        for (signal, first) in waiting.values_mut().zip(&first) {
            let count = counts.get(*first).ok_or("a signal is missing")?;
            signal.chain = count.clone();
        }
        Ok(Self { waiting, sent })
    }
}

impl Queue {
    /// Returns `false` if there are too many already.
    pub fn push(&mut self, time: u64, signal: Signal) -> bool {
        if self.waiting.len() >= MOST_WAITING {
            return false;
        }
        self.sent += 1;
        self.waiting.insert((time, self.sent), signal);
        true
    }

    /// The next signal whose time has come.
    pub fn pop(&mut self, now: u64) -> Option<Signal> {
        let first = self.waiting.first_entry()?;
        (first.key().0 <= now).then(|| first.remove())
    }

    pub fn forget(&mut self, sender: Id) {
        self.waiting.retain(|_, signal| signal.sender != sender);
    }

    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    /// Numbers in the map of whoever has sent them.
    pub fn senders(&self) -> impl Iterator<Item = &usize> {
        self.waiting.values().map(|signal| &signal.sender_entity)
    }
}
