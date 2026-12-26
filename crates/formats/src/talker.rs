//! `scripts/talker/*.txt`: what somebody says when something happens. `docs/behaviour/talk.md`, section 1.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Deeper files and more words than this are in no game.
const MOST_FILES: usize = 100;
const MOST_WORDS: usize = 1 << 20;
/// In seconds (`defaultdelay`).
const USUAL_DELAY: [f64; 2] = [2.8, 3.2];

/// Names, keys and values are in lower case.
#[derive(Debug, Default)]
pub struct Rules {
    pub rules: Vec<Rule>,
    pub groups: HashMap<String, Rc<Group>>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub name: String,
    pub criteria: Vec<Criterion>,
    /// Names of the groups of answers.
    pub answers: Vec<String>,
    /// It counts only once.
    pub is_once: bool,
    /// `key:value:seconds` for whoever answers.
    pub context: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Criterion {
    pub key: String,
    /// All of them have to be right.
    tests: Vec<Test>,
    weight: f64,
    pub is_required: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Test {
    Is(String),
    IsNot(String),
    /// Smaller or larger than this, and whether the number itself is right too.
    Below(f64, bool),
    Above(f64, bool),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub lines: Vec<Line>,
    /// One after the other, and not by chance.
    pub is_in_order: bool,
    /// The same line can come again before all others have come.
    pub repeats: bool,
    /// When all have come nothing comes any more.
    pub ends: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub what: What,
    pub weight: f64,
    /// It never comes again.
    pub is_once: bool,
    pub is_first: bool,
    /// How long nothing more is said after it, in seconds.
    pub delay: [f64; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Scene(String),
    Group(String),
    /// A sound without a scene, or a text for the authors: the engine has nothing for it.
    Other(String),
}

impl Rules {
    /// Reads a file and all that it includes. `read` gets names from the folder `scripts` on.
    pub fn read(name: &str, mut read: impl FnMut(&str) -> Option<Vec<u8>>) -> Self {
        let mut own = Self::default();
        let mut parts = Parts::default();
        let mut files = vec![name.to_ascii_lowercase()];
        let mut done = HashSet::new();
        while let Some(name) = files.pop() {
            if done.len() >= MOST_FILES || !done.insert(name.clone()) {
                continue;
            }
            let Some(data) = read(&name) else {
                own.warnings.push(format!("{name} is not found"));
                continue;
            };
            let words = split(&String::from_utf8_lossy(&data));
            let mut words = Words {
                left: &words,
                line: 0,
            };
            while let Some(word) = words.next() {
                match word.as_str() {
                    "#include" => files.extend(words.next()),
                    "enumeration" => parts.enumeration(&mut words),
                    "criterion" => {
                        let name = words.next().unwrap_or_default();
                        if let Some(own) = parts.criterion(&mut words) {
                            parts.criteria.insert(name, own);
                        }
                    }
                    "response" => {
                        let name = words.next().unwrap_or_default();
                        own.groups.insert(name, Rc::new(group(&mut words)));
                    }
                    "rule" => parts.rule(&mut words),
                    _ => own.warnings.push(format!(
                        "{name}: {} is unknown",
                        crate::printable(word.as_bytes())
                    )),
                }
            }
        }
        // Criteria can come behind the rules that name them.
        for (mut rule, names) in parts.rules {
            for name in names {
                match parts.criteria.get(&name) {
                    Some(criterion) => rule.criteria.push(criterion.clone()),
                    None => own.warnings.push(format!(
                        "rule {}: there is no criterion {}",
                        crate::printable(rule.name.as_bytes()),
                        crate::printable(name.as_bytes())
                    )),
                }
            }
            own.rules.push(rule);
        }
        own
    }

    /// All lines that these groups can lead to.
    pub fn lines<'a>(&'a self, groups: &'a [String]) -> Vec<&'a Line> {
        let mut todo: Vec<&str> = groups.iter().map(String::as_str).collect();
        let mut done = HashSet::new();
        let mut lines = Vec::new();
        while let Some(name) = todo.pop() {
            if !done.insert(name) {
                continue;
            }
            for line in self.groups.get(name).iter().flat_map(|own| &own.lines) {
                match &line.what {
                    What::Group(name) => todo.push(name),
                    _ => lines.push(line),
                }
            }
        }
        lines
    }
}

impl Line {
    fn new(what: What) -> Self {
        Self {
            what,
            weight: 1.0,
            is_once: false,
            is_first: false,
            delay: [0.0; 2],
        }
    }
}

impl Rule {
    /// How well it fits, 0 if it does not. `value` tells what is known under a key.
    pub fn score<'a>(&self, value: impl Fn(&str) -> Option<&'a str>) -> f64 {
        let mut score = 0.0;
        for own in &self.criteria {
            if own.is_right(value(&own.key)) {
                score += own.weight;
            } else if own.is_required {
                return 0.0;
            }
        }
        score
    }
}

impl Criterion {
    /// Whatever nobody knows is not right.
    pub fn is_right(&self, value: Option<&str>) -> bool {
        let Some(value) = value else {
            return false;
        };
        let number = value.trim().parse::<f64>().ok();
        self.tests.iter().all(|test| match test {
            Test::Is(own) => is_same(own, value, number),
            Test::IsNot(own) => !is_same(own, value, number),
            Test::Below(own, with) => number.is_some_and(|n| n < *own || *with && n == *own),
            Test::Above(own, with) => number.is_some_and(|n| n > *own || *with && n == *own),
        })
    }
}

fn is_same(own: &str, value: &str, number: Option<f64>) -> bool {
    own.eq_ignore_ascii_case(value) || number.is_some() && own.parse().ok() == number
}

/// What rules are made of, while the files are read.
#[derive(Default)]
struct Parts {
    /// By `name::key`.
    numbers: HashMap<String, String>,
    criteria: HashMap<String, Criterion>,
    /// Each with the names of its criteria.
    rules: Vec<(Rule, Vec<String>)>,
}

impl Parts {
    fn enumeration(&mut self, words: &mut Words) {
        let name = words.next().unwrap_or_default();
        if words.next().as_deref() != Some("{") {
            return;
        }
        while let Some(key) = words.next().filter(|key| key != "}") {
            let value = words.next().unwrap_or_default();
            self.numbers.insert(format!("{name}::{key}"), value);
        }
    }

    /// `key value [weight N] [required]` up to the end of the line.
    fn criterion(&self, words: &mut Words) -> Option<Criterion> {
        let key = words.next()?;
        let value = words.on_line().unwrap_or_default();
        let mut own = Criterion {
            key,
            tests: value
                .split(',')
                .filter_map(|part| self.test(part))
                .collect(),
            weight: 1.0,
            is_required: false,
        };
        while let Some(word) = words.on_line() {
            match word.as_str() {
                "required" => own.is_required = true,
                "weight" => own.weight = words.on_line()?.parse().ok()?,
                _ => {}
            }
        }
        Some(own)
    }

    fn test(&self, text: &str) -> Option<Test> {
        let text = text.trim();
        let signs = text.find(|c| !"<>=!".contains(c)).unwrap_or(text.len());
        let (sign, value) = text.split_at(signs);
        let value = value.trim();
        let name = value
            .strip_prefix('[')
            .and_then(|own| own.strip_suffix(']'));
        let value = match name {
            Some(name) => self.numbers.get(name)?,
            None => value,
        };
        let number = || value.parse().ok();
        Some(match sign {
            "" | "=" | "==" => Test::Is(value.to_owned()),
            "!=" | "!" => Test::IsNot(value.to_owned()),
            "<" => Test::Below(number()?, false),
            "<=" => Test::Below(number()?, true),
            ">" => Test::Above(number()?, false),
            ">=" => Test::Above(number()?, true),
            _ => return None,
        })
    }

    fn rule(&mut self, words: &mut Words) {
        let mut rule = Rule {
            name: words.next().unwrap_or_default(),
            criteria: Vec::new(),
            answers: Vec::new(),
            is_once: false,
            context: None,
        };
        let mut names = Vec::new();
        if words.next().as_deref() != Some("{") {
            return;
        }
        while let Some(word) = words.peek().filter(|word| *word != "}") {
            match word {
                "criteria" | "response" | "matchonce" | "applycontext" => {
                    let word = words.next();
                    let mut rest = std::iter::from_fn(|| words.on_line());
                    match word.as_deref() {
                        Some("criteria") => names.extend(rest),
                        Some("response") => rule.answers.extend(rest),
                        Some("matchonce") => rule.is_once = true,
                        _ => rule.context = rest.next(),
                    }
                }
                _ => rule.criteria.extend(self.criterion(words)),
            }
        }
        words.next();
        self.rules.push((rule, names));
    }
}

/// The answers of a group: in braces, or on the line of its name.
fn group(words: &mut Words) -> Group {
    let mut group = Group::default();
    let is_block = words.peek() == Some("{");
    if is_block {
        words.next();
    }
    let mut line = Line::new(What::Other(String::new()));
    // On one line the marks can come before the answer.
    let mut has_begun = false;
    loop {
        let word = if is_block {
            words.next().filter(|word| word != "}")
        } else {
            words.on_line()
        };
        let Some(word) = word else {
            break;
        };
        let mut next = || words.on_line().unwrap_or_default();
        match word.as_str() {
            kind @ ("scene" | "response" | "speak" | "sentence" | "print") => {
                let what = next();
                let what = match kind {
                    "scene" => What::Scene(what),
                    "response" => What::Group(what),
                    _ => What::Other(what),
                };
                if has_begun {
                    group
                        .lines
                        .push(std::mem::replace(&mut line, Line::new(what)));
                } else {
                    line.what = what;
                }
                has_begun = true;
            }
            "permitrepeats" => group.repeats = true,
            "sequential" => group.is_in_order = true,
            "norepeat" => group.ends = true,
            "speakonce" => line.is_once = true,
            "displayfirst" => line.is_first = true,
            "nodelay" => line.delay = [0.0; 2],
            "defaultdelay" => line.delay = USUAL_DELAY,
            "delay" => line.delay = interval(&next()).unwrap_or(USUAL_DELAY),
            "weight" => line.weight = next().parse().unwrap_or(1.0),
            // shortcut: these are not followed, and no answer to the use key or to a push has one.
            "odds" | "respeakdelay" | "soundlevel" => _ = next(),
            _ => {}
        }
    }
    if has_begun {
        group.lines.push(line);
    }
    group
}

/// `from,to`, or one number for both.
fn interval(text: &str) -> Option<[f64; 2]> {
    let (from, to) = text.split_once(',').unwrap_or((text, text));
    let [from, to] = [from, to].map(|text| text.trim().parse::<f64>().ok());
    let is_time = |time: &f64| (0.0..=3600.0).contains(time);
    let [from, to] = [from.filter(is_time)?, to.filter(is_time)?];
    Some([from.min(to), to.max(from)])
}

/// What is left of a file, and the line of the last word.
struct Words<'a> {
    left: &'a [(String, usize)],
    line: usize,
}

impl<'a> Words<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.left.first().map(|(word, _)| word.as_str())
    }

    fn next(&mut self) -> Option<String> {
        let ((word, line), left) = self.left.split_first()?;
        (self.left, self.line) = (left, *line);
        Some(word.clone())
    }

    /// The next one, if it is on the line of the last one. A brace ends a line.
    fn on_line(&mut self) -> Option<String> {
        let (word, line) = self.left.first()?;
        let is_next = *line == self.line && !["{", "}"].contains(&word.as_str());
        if is_next { self.next() } else { None }
    }
}

/// The words of a text in lower case, with the numbers of their lines. What stands between quotes is one
/// word. Two slashes begin a comment.
fn split(text: &str) -> Vec<(String, usize)> {
    let mut words = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let mut left = line.trim_start();
        while let Some(first) = left.chars().next()
            && !left.starts_with("//")
            && words.len() < MOST_WORDS
        {
            let (word, rest) = match first {
                '"' => left[1..].split_once('"').unwrap_or((&left[1..], "")),
                '{' | '}' => left.split_at(1),
                _ => {
                    let ends = |c: char| c.is_whitespace() || "{}\"".contains(c);
                    let end = left.find(ends).unwrap_or(left.len());
                    left.split_at(left[..end].find("//").unwrap_or(end))
                }
            };
            words.push((word.to_lowercase(), number));
            left = rest.trim_start();
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::{Line, Rules, What};

    const MORE: &str = r#"
        criterion "Late" "seen" "1" required weight 0
        response Short nodelay speakonce scene "a/c.vcd"
        response "Empty"
    "#;

    /// The words are ours, the ways to write are those of the files of the game.
    const ALL: &str = r#"
        // comment "with quotes" {
        enumeration "Mood"
        {
            "Calm" "1"
            "Angry" "3"
        }
        #include "Talker/more.txt"
        criterion "Use" "Concept" "TLK_USE" required
        criterion "IsCalm" "mood" ">=[Mood::Calm],<[Mood::Angry]" // weight 5
        criterion "Heavy" "place" "Train" weight 2 "required"
        response "Long"
        {
            norepeat
            scene "a/A.vcd" delay 1,2.5
            scene "a/b.vcd" weight 3 displayfirst
            response Short defaultdelay
            print "nothing"
        }
        rule First
        {
            criteria  Use IsCalm
                      criteria Late
            response Long Empty
            matchonce
            "health" "!=0" weight 4
            applycontext "Told:1:10"
        }
        rule "Second" { criteria Use Heavy }
        rule Broken { criteria Nobody }
    "#;

    fn rules() -> Rules {
        Rules::read("Talker/All.txt", |name| match name {
            "talker/all.txt" => Some(ALL.into()),
            "talker/more.txt" => Some(MORE.into()),
            _ => None,
        })
    }

    #[test]
    fn rules_are_read_with_all_that_belongs_to_them() {
        let all = rules();
        let [warning] = &all.warnings[..] else {
            panic!("{:?}", all.warnings);
        };
        assert!(warning.contains("broken") && warning.contains("nobody"));
        let first = &all.rules[0];
        assert_eq!((&first.name[..], first.is_once), ("first", true));
        assert_eq!(first.answers, ["long", "empty"]);
        assert_eq!(first.context.as_deref(), Some("told:1:10"));
        let long = &all.groups["long"];
        assert!(long.ends && !long.repeats && !long.is_in_order);
        let scene = |name: &str| Line::new(What::Scene(name.to_owned()));
        let short = Line::new(What::Group("short".to_owned()));
        let lines = [
            Line {
                delay: [1.0, 2.5],
                ..scene("a/a.vcd")
            },
            Line {
                weight: 3.0,
                is_first: true,
                ..scene("a/b.vcd")
            },
            Line {
                delay: [2.8, 3.2],
                ..short
            },
            Line::new(What::Other("nothing".to_owned())),
        ];
        assert_eq!(long.lines, lines);
        assert_eq!(
            all.groups["short"].lines,
            [Line {
                is_once: true,
                ..scene("a/c.vcd")
            }]
        );
        assert!(all.groups["empty"].lines.is_empty());
        let scenes = all.lines(&first.answers).into_iter();
        let scenes = scenes.filter(|line| matches!(line.what, What::Scene(_)));
        assert_eq!(scenes.count(), 3);
    }

    #[test]
    fn the_score_is_the_weight_of_what_is_right() {
        let all = rules();
        let score = |rule: usize, facts: &[(&str, &str)]| {
            let value = |key: &str| {
                facts
                    .iter()
                    .find(|(own, _)| *own == key)
                    .map(|(_, value)| *value)
            };
            all.rules[rule].score(value)
        };
        let base = [("concept", "tlk_use"), ("seen", "1.0")];
        assert_eq!(score(0, &base), 1.0);
        let more = |facts: &[(&'static str, &'static str)]| score(0, &[&base, facts].concat());
        // The mood does not have to be right.
        assert_eq!(more(&[("mood", "2")]), 2.0);
        assert_eq!(more(&[("mood", "3")]), 1.0);
        assert_eq!(more(&[("mood", "1"), ("health", "7")]), 6.0);
        assert_eq!(more(&[("health", "0")]), 1.0);
        // Everything else has to be.
        assert_eq!(score(0, &base[..1]), 0.0);
        assert_eq!(score(0, &[("concept", "TLK_HELLO"), ("seen", "1")]), 0.0);
        assert_eq!(score(1, &[("concept", "TLK_USE"), ("place", "TRAIN")]), 3.0);
        assert_eq!(score(1, &[("concept", "TLK_USE")]), 0.0);
    }
}
