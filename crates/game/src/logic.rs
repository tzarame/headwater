//! Things without a body: relays, counters, timers, filters, templates.
//! `docs/behaviour/map-logic.md`, sections 3.1, 3.2, 3.9 and 3.11.

use std::collections::{BTreeMap, BTreeSet};

use headwater_formats::bsp::Entity;
use headwater_world::keep;

use crate::Game;
use crate::exits::ARRIVES;
use crate::object::{Id, Keys, Kind, PLAYER, number};
use crate::signals::steps;

/// Filters can ask each other. If one asks more than this many, they ask in a circle.
const MOST_FILTERS: usize = 256;

pub struct Relay {
    is_on: bool,
    /// Bit 1: removes itself after the first time.
    is_single: bool,
    /// Bit 2: does not wait for its own delayed signals.
    repeats: bool,
}
keep!(struct Relay { is_on, is_single, repeats });

pub struct Counter {
    value: f64,
    min: f64,
    max: f64,
    is_on: bool,
}
keep!(struct Counter { value, min, max, is_on });

/// `math_remap` and `math_colorblend`: a number of this range becomes one of another range, or a color
/// between two. `docs/behaviour/opening.md`, 6.
pub struct Blend {
    range: [f64; 2],
    /// What comes out at both ends: one number, or three for a color.
    ends: [Vec<f64>; 2],
    /// Bit 1: numbers outside of the range are left out.
    is_strict: bool,
    /// Bit 2: nothing beyond the ends comes out.
    is_clamped: bool,
}
keep!(struct Blend { range, ends, is_strict, is_clamped });

pub struct Timer {
    is_on: bool,
    /// Seconds from one time to the next: shortest and longest.
    range: [f64; 2],
    next: u64,
}
keep!(struct Timer { is_on, range, next });

/// `Case01` to `Case16`.
pub struct Case([String; 16]);
keep!(struct Case(cases));

pub struct Compare {
    value: f64,
    other: f64,
}
keep!(struct Compare { value, other });

pub enum Filter {
    Name(String, bool),
    Class(String, bool),
    /// Names of filters, whether one of them is enough, and whether the answer is turned around.
    Several(Vec<String>, bool, bool),
}
keep!(
    enum Filter {
        Name(name, is_negated),
        Class(class, is_negated),
        Several(names, is_any, is_negated),
    }
);

pub struct Lamp {
    pub style: u8,
    pub is_on: bool,
    /// From `a`, dark, to `z`, bright.
    pub pattern: String,
}
keep!(struct Lamp { style, is_on, pattern });

/// Everything that templates hold, and that is not in the map before they are asked for it.
pub fn templates(all: &[Entity]) -> BTreeSet<usize> {
    let is_template = |own: &&Entity| own.name("classname") == "point_template";
    let templates = all.iter().filter(is_template);
    let hold = templates.filter(|own| own.flags() & Template::KEEPS_ORIGINALS == 0);
    hold.flat_map(|own| Template::entities(own, all)).collect()
}

pub struct Template {
    /// Numbers in the map.
    pub entities: Vec<usize>,
    /// Bit 2.
    keeps_names: bool,
}
keep!(struct Template { entities, keeps_names });

impl Template {
    /// The bit that leaves the first things in the map.
    pub const KEEPS_ORIGINALS: u32 = 1;

    pub fn new(entity: &Entity, all: &[Entity]) -> Self {
        Self {
            entities: Self::entities(entity, all),
            keeps_names: entity.flags() & 2 != 0,
        }
    }

    /// Everything that a `point_template` names.
    pub fn entities(entity: &Entity, all: &[Entity]) -> Vec<usize> {
        let names = (1..=16).map(|n| entity.name(&format!("Template{n:02}")));
        let names: Vec<_> = names.filter(|name| !name.is_empty()).collect();
        // What has come from the map before belongs to nobody here, whatever its name is.
        let named = |(_, other): &(usize, &Entity)| {
            names.contains(&other.name("targetname")) && other.get(ARRIVES).is_none()
        };
        let found = all.iter().enumerate().skip(1).filter(named);
        found.map(|(number, _)| number).collect()
    }

    /// The same texts with new names, if things of the template refer to each other and the map does
    /// not forbid it.
    pub fn copies(&self, all: &[Entity], number: u32) -> Option<Vec<Entity>> {
        let own = || self.entities.iter().map(|&number| &all[number]);
        let names: Vec<_> = own().map(|entity| entity.name("targetname")).collect();
        let is_name = |text: &str| names.contains(&text.to_ascii_lowercase());
        // A connection has a name before the first comma, every other key is a name or is not.
        let refers = |(key, value): &(Vec<u8>, Vec<u8>)| {
            let value = String::from_utf8_lossy(value);
            !key.eq_ignore_ascii_case(b"targetname")
                && is_name(value.split(',').next().unwrap_or(""))
        };
        if self.keeps_names || !own().any(|entity| entity.pairs.iter().any(refers)) {
            return None;
        }
        let renamed = |(key, value): &(Vec<u8>, Vec<u8>)| {
            let text = String::from_utf8_lossy(value);
            let (name, rest) = text.split_at(text.find(',').unwrap_or(text.len()));
            let is_class = key.eq_ignore_ascii_case(b"classname");
            let value = if is_name(name) && !is_class {
                format!("{name}&{number:04}{rest}").into_bytes()
            } else {
                value.clone()
            };
            (key.clone(), value)
        };
        let copy = |entity: &Entity| Entity {
            pairs: entity.pairs.iter().map(renamed).collect(),
            model: entity.model,
        };
        Some(own().map(copy).collect())
    }
}

impl Counter {
    fn clamped(&self, value: f64) -> f64 {
        // Both 0: there are no limits.
        if self.min == 0.0 && self.max == 0.0 || self.min > self.max {
            value
        } else {
            value.clamp(self.min, self.max)
        }
    }
}

impl Blend {
    /// What comes out for a number, written like in a map.
    fn mix(&self, value: f64) -> Option<String> {
        let [first, last] = self.range;
        if self.is_strict && !(first.min(last)..=first.max(last)).contains(&value) {
            return None;
        }
        let share = (value - first) / (last - first);
        let share = if self.is_clamped {
            share.clamp(0.0, 1.0)
        } else {
            share
        };
        // A range without a length tells nothing.
        let is_known = share.is_finite();
        let pairs = self.ends[0].iter().zip(&self.ends[1]);
        let mixed = pairs.map(|(a, b)| (a + share * (b - a)).to_string());
        is_known.then(|| mixed.collect::<Vec<_>>().join(" "))
    }
}

impl Game {
    pub(crate) fn logic_of(&mut self, class: &str, entity: &Entity) -> Kind {
        let flags = entity.flags();
        let number = |key: &str| entity.number(key).unwrap_or_default();
        let starts_on = !entity.is_on("StartDisabled");
        // The words of the editor mean no.
        let is_negated = entity.text("Negated").trim() == "1";
        match class {
            "logic_auto" => Kind::Auto,
            "logic_relay" => Kind::Relay(Relay {
                is_on: starts_on,
                is_single: flags & 1 != 0,
                repeats: flags & 2 != 0,
            }),
            "math_counter" => {
                let mut counter = Counter {
                    value: 0.0,
                    min: number("min"),
                    max: number("max"),
                    is_on: starts_on,
                };
                counter.value = counter.clamped(number("startvalue"));
                Kind::Counter(counter)
            }
            "math_remap" => Kind::Blend(Blend {
                range: ["in1", "in2"].map(number),
                ends: ["out1", "out2"].map(|key| vec![number(key)]),
                is_strict: flags & 1 != 0,
                is_clamped: flags & 2 != 0,
            }),
            "math_colorblend" => {
                let color = |key: &str| {
                    let color = entity.numbers::<3>(key).unwrap_or_default();
                    color.map(f64::from).into()
                };
                Kind::Blend(Blend {
                    range: ["inmin", "inmax"].map(number),
                    ends: ["colormin", "colormax"].map(color),
                    is_strict: flags & 1 != 0,
                    is_clamped: false,
                })
            }
            "logic_timer" => {
                let range = if entity.is_on("UseRandomTime") {
                    [number("LowerRandomBound"), number("UpperRandomBound")]
                } else {
                    [number("RefireTime"); 2]
                };
                let mut timer = Timer {
                    is_on: starts_on,
                    range,
                    next: 0,
                };
                self.wind_up(&mut timer);
                Kind::Timer(timer)
            }
            "logic_case" => Kind::Case(Case(std::array::from_fn(|n| {
                entity.text(&format!("Case{:02}", n + 1))
            }))),
            "logic_compare" => Kind::Compare(Compare {
                value: number("InitialValue"),
                other: number("CompareValue"),
            }),
            "logic_branch" => Kind::Branch(entity.is_on("InitialValue")),
            "info_node_hint" => Kind::Hint(!entity.is_on("StartHintDisabled")),
            "env_global" => {
                let state = entity.name("globalstate");
                if flags & 1 != 0 {
                    let is_on = entity.whole("initialstate") == 1;
                    self.globals.entry(state.clone()).or_insert(is_on);
                }
                Kind::Global(state)
            }
            "filter_activator_name" => {
                Kind::Filter(Filter::Name(entity.name("filtername"), is_negated))
            }
            "filter_activator_class" => {
                Kind::Filter(Filter::Class(entity.name("filterclass"), is_negated))
            }
            "filter_multi" => {
                let names = entity.pairs.iter().filter_map(|(key, value)| {
                    let number = key.to_ascii_lowercase();
                    let number = number.strip_prefix(b"filter")?;
                    let is_filter = !number.is_empty() && number.iter().all(u8::is_ascii_digit);
                    is_filter.then(|| String::from_utf8_lossy(value).to_ascii_lowercase())
                });
                let names = names.filter(|name| !name.is_empty()).collect();
                let is_any = entity.whole("filtertype") == 1;
                Kind::Filter(Filter::Several(names, is_any, is_negated))
            }
            "light" | "light_spot" if !entity.text("targetname").is_empty() => Kind::Lamp(Lamp {
                style: entity.whole("style") as u8,
                is_on: flags & 1 == 0,
                pattern: entity.text("pattern"),
            }),
            _ => Kind::Other,
        }
    }

    /// Tells every `logic_auto` how the map began. `news` comes first: what it creates can be meant by
    /// `OnMapSpawn`, as the gun of the boat of `d1_canals_13` (section 4).
    pub(crate) fn start_map(&mut self, made: &[Id], news: Option<&str>) {
        let entities = self.entities.clone();
        let text = |game: &Self, id: Id| &entities[game.objects[&id].entity];
        let hears = |id: &Id| {
            let state = text(self, *id).name("globalstate");
            let is_right = state.is_empty() || self.globals.get(&state) == Some(&true);
            is_right && matches!(self.objects[id].kind, Kind::Auto)
        };
        let all: Vec<_> = made.iter().copied().filter(hears).collect();
        for output in news.into_iter().chain(["OnMapSpawn"]) {
            all.iter().for_each(|id| self.fire(*id, output, "", PLAYER));
        }
        for id in all {
            if text(self, id).flags() & 1 != 0 {
                self.remove(id, false);
            }
        }
    }

    pub(crate) fn tell_logic(
        &mut self,
        id: Id,
        kind: &mut Kind,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        match kind {
            Kind::Relay(relay) => match input {
                "trigger" => {
                    if relay.is_on && (relay.repeats || self.objects[&id].pending == 0) {
                        self.fire(id, "OnTrigger", "", activator);
                        if relay.is_single {
                            self.remove(id, false);
                        }
                    }
                }
                "cancelpending" => {
                    self.queue.forget(id);
                    if let Some(object) = self.objects.get_mut(&id) {
                        object.pending = 0;
                    }
                }
                _ => return switch(&mut relay.is_on, input),
            },
            Kind::Counter(counter) => return self.count(id, counter, input, parameter, activator),
            Kind::Blend(blend) if input == "invalue" => {
                if let Some(mixed) = number(parameter).and_then(|value| blend.mix(value)) {
                    let is_color = blend.ends[0].len() > 1;
                    let output = if is_color { "OutColor" } else { "OutValue" };
                    self.fire(id, output, &mixed, activator);
                }
            }
            Kind::Timer(timer) => match input {
                "firetimer" => self.fire(id, "OnTimer", "", id),
                "resettimer" => self.wind_up(timer),
                "refiretime" => {
                    if let Some(seconds) = number(parameter) {
                        timer.range = [seconds; 2];
                        self.wind_up(timer);
                    }
                }
                _ => {
                    let is_known = switch(&mut timer.is_on, input);
                    if is_known {
                        self.wind_up(timer);
                    }
                    return is_known;
                }
            },
            Kind::Case(Case(cases)) => match input {
                "invalue" => {
                    let is_equal = |case: &String| !case.is_empty() && case == parameter;
                    match cases.iter().position(is_equal) {
                        Some(n) => self.fire(id, &case_output(n), parameter, activator),
                        None => self.fire(id, "OnDefault", parameter, activator),
                    }
                }
                "pickrandom" => {
                    let connections = &self.objects[&id].connections;
                    let is_used = |n: &usize| {
                        let name = case_output(*n);
                        connections
                            .iter()
                            .any(|c| c.output.eq_ignore_ascii_case(&name))
                    };
                    let used: Vec<_> = (0..16).filter(is_used).collect();
                    let pick = (self.random() * used.len() as f64) as usize;
                    if let Some(n) = used.get(pick) {
                        self.fire(id, &case_output(*n), "", activator);
                    }
                }
                _ => return false,
            },
            Kind::Compare(compare) => {
                match input {
                    "setvalue" | "setvaluecompare" => {
                        compare.value = number(parameter).unwrap_or_default();
                    }
                    "setcomparevalue" => compare.other = number(parameter).unwrap_or_default(),
                    "compare" => {}
                    _ => return false,
                }
                if input.ends_with("ecompare") || input == "compare" {
                    let Compare { value, other } = *compare;
                    for (is_true, output) in [
                        (value == other, "OnEqualTo"),
                        (value != other, "OnNotEqualTo"),
                        (value < other, "OnLessThan"),
                        (value > other, "OnGreaterThan"),
                    ] {
                        if is_true {
                            self.fire(id, output, &value.to_string(), activator);
                        }
                    }
                }
            }
            Kind::Branch(is_on) => {
                match input {
                    "setvalue" | "setvaluetest" => {
                        *is_on = number(parameter).is_some_and(|number| number != 0.0);
                    }
                    "toggle" | "toggletest" => *is_on = !*is_on,
                    "test" => {}
                    _ => return false,
                }
                if input.ends_with("test") {
                    let output = if *is_on { "OnTrue" } else { "OnFalse" };
                    self.fire(id, output, "", activator);
                }
            }
            Kind::Global(state) => match input {
                "turnon" => {
                    self.globals.insert(state.clone(), true);
                }
                "turnoff" => {
                    self.globals.insert(state.clone(), false);
                }
                "toggle" => {
                    let is_on = self.globals.entry(state.clone()).or_default();
                    *is_on = !*is_on;
                }
                "remove" => {
                    self.globals.remove(state);
                }
                _ => return false,
            },
            Kind::Lamp(lamp) => match input {
                "turnon" => lamp.is_on = true,
                "turnoff" => lamp.is_on = false,
                "toggle" => lamp.is_on = !lamp.is_on,
                "setpattern" => {
                    lamp.pattern = parameter.to_owned();
                    lamp.is_on = true;
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    fn count(
        &mut self,
        id: Id,
        counter: &mut Counter,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        let given = number(parameter);
        let value = match (input, given) {
            ("enable" | "disable" | "toggle", _) => return switch(&mut counter.is_on, input),
            ("getvalue", _) => {
                let value = counter.value.to_string();
                self.fire(id, "OnGetValue", &value, activator);
                return true;
            }
            ("add", Some(given)) => counter.value + given,
            ("subtract", Some(given)) => counter.value - given,
            ("multiply", Some(given)) => counter.value * given,
            ("divide", Some(given)) if given != 0.0 => counter.value / given,
            ("setvalue" | "setvaluenofire", Some(given)) => given,
            ("sethitmax", Some(given)) => {
                counter.max = given;
                counter.value
            }
            ("sethitmin", Some(given)) => {
                counter.min = given;
                counter.value
            }
            ("add" | "subtract" | "multiply" | "divide", _) => return true,
            ("setvalue" | "setvaluenofire" | "sethitmax" | "sethitmin", None) => return true,
            _ => return false,
        };
        if !counter.is_on || !value.is_finite() {
            return true;
        }
        let value = counter.clamped(value);
        let before = std::mem::replace(&mut counter.value, value);
        if value == before || input == "setvaluenofire" {
            return true;
        }
        self.fire(id, "OutValue", &value.to_string(), activator);
        // Only on the way to a limit: whoever stays there is not told again.
        let has_limits = counter.min != 0.0 || counter.max != 0.0;
        if has_limits && value >= counter.max {
            self.fire(id, "OnHitMax", "", activator);
        }
        if has_limits && value <= counter.min {
            self.fire(id, "OnHitMin", "", activator);
        }
        true
    }

    fn wind_up(&mut self, timer: &mut Timer) {
        let [shortest, longest] = timer.range;
        let seconds = shortest + (longest - shortest).max(0.0) * self.random();
        timer.next = self.now.saturating_add(steps(seconds.max(0.0)).max(1));
    }

    pub(crate) fn run_timer(&mut self, id: Id, timer: &mut Timer) {
        if timer.is_on && timer.next <= self.now {
            self.fire(id, "OnTimer", "", id);
            self.wind_up(timer);
        }
    }

    /// Whether a filter lets a thing through. Without a filter everything passes.
    pub(crate) fn passes(&self, filter: &str, who: Id) -> bool {
        self.passes_within(filter, who, &mut { MOST_FILTERS })
    }

    /// `left`: how many can still be asked, all together.
    fn passes_within(&self, filter: &str, who: Id, left: &mut usize) -> bool {
        if filter.is_empty() {
            return true;
        }
        let found = self.find(filter);
        let filters = found.iter().filter_map(|id| match &self.objects[id].kind {
            Kind::Filter(filter) => Some(filter),
            _ => None,
        });
        let Some(filter) = filters.into_iter().next() else {
            return true;
        };
        let Some(who_is) = self.objects.get(&who) else {
            return false;
        };
        let (answer, is_negated) = match filter {
            Filter::Name(name, is_negated) => {
                let is_same = match (name.as_str(), name.strip_suffix('*')) {
                    ("!player", _) => who == PLAYER,
                    (_, Some(start)) => who_is.name.starts_with(start),
                    _ => who_is.name == *name,
                };
                (is_same, is_negated)
            }
            Filter::Class(class, is_negated) => {
                // The great mortar hurts with its shells, which are no things of their own here.
                let is_mortar = who_is.class == crate::mortar::CLASS && class == "mortarshell";
                (who_is.class == *class || is_mortar, is_negated)
            }
            Filter::Several(names, is_any, is_negated) => {
                if *left == 0 {
                    return false;
                }
                *left -= 1;
                let mut answers = names.iter().map(|name| self.passes_within(name, who, left));
                let answer = if *is_any {
                    answers.any(|answer| answer)
                } else {
                    answers.all(|answer| answer)
                };
                (answer, is_negated)
            }
        };
        answer != *is_negated
    }

    /// For each style of light that lamps can change whether it is on, and its pattern. Lamps can
    /// share a style: then one that is on is enough.
    pub fn lamps(&self) -> BTreeMap<u8, (bool, &str)> {
        let mut styles = BTreeMap::new();
        for object in self.objects.values() {
            if let Kind::Lamp(lamp) = &object.kind {
                let known = styles.entry(lamp.style).or_insert((false, ""));
                if !known.0 {
                    *known = (lamp.is_on, lamp.pattern.as_str());
                }
            }
        }
        styles
    }
}

fn case_output(number: usize) -> String {
    format!("OnCase{:02}", number + 1)
}

/// The inputs that switch things on and off. Returns `false` for others.
pub fn switch(is_on: &mut bool, input: &str) -> bool {
    *is_on = match input {
        "enable" => true,
        "disable" => false,
        "toggle" => !*is_on,
        _ => return false,
    };
    true
}
