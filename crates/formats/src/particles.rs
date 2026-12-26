//! Files of particle systems, PCF. Layout: `docs/formats/particles.md`, sections 1 and 2.
//!
//! Only what the file says is here. What the actions mean is decided where they are shown.

use std::rc::Rc;

use crate::record::Record;

/// Longer files are not worth reading: the largest of the game has 262 KB. What is read takes about ten
/// times the memory of the file.
pub const MAX_FILE: u64 = 4 << 20;

const HEADER: &[u8] = b"<!-- dmx encoding binary 2 format pcf 1 -->\n\0";
/// Bytes at the end of the record of an element that tell it from all others.
const OWN_NUMBER: usize = 16;
/// A system with all that live with it. The largest of the game has 21.
const MOST_IN_TREE: usize = 64;

/// The groups of actions of a system, in the order of [`System::actions`].
pub const GROUPS: [&str; 5] = [
    "emitters",
    "initializers",
    "operators",
    "forces",
    "renderers",
];

/// What stands under the names of an element.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values(Vec<(Rc<str>, Value)>);

#[derive(Clone, Debug, PartialEq)]
enum Value {
    /// Whole numbers and yes or no too.
    Number(f32),
    Text(String),
    Color([u8; 4]),
    Vector([f32; 3]),
    Element(i32),
    Elements(Vec<i32>),
}

/// Something that a system does, for example `emit_continuously`.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    /// In lower case.
    pub name: String,
    pub values: Values,
}

#[derive(Clone, Debug, PartialEq)]
pub struct System {
    /// In lower case.
    pub name: String,
    pub values: Values,
    /// Numbers for [`Particles::action`], in groups like [`GROUPS`].
    pub actions: [Vec<usize>; 5],
    /// Numbers of other systems, and how many seconds later they begin.
    children: Vec<(usize, f32)>,
}

/// A file with systems.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Particles {
    pub systems: Vec<System>,
    /// By number of the element.
    actions: Vec<Option<Action>>,
}

impl Values {
    fn get(&self, name: &str) -> Option<&Value> {
        let mut own = self.0.iter();
        let found = own.find(|(known, _)| known.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value)
    }

    /// 0 for what is not there. Never infinite.
    pub fn number(&self, name: &str) -> f32 {
        match self.get(name) {
            Some(Value::Number(number)) => *number,
            _ => 0.0,
        }
    }

    pub fn is_on(&self, name: &str) -> bool {
        self.number(name) != 0.0
    }

    pub fn vector(&self, name: &str) -> [f32; 3] {
        match self.get(name) {
            Some(Value::Vector(vector)) => *vector,
            _ => [0.0; 3],
        }
    }

    /// Red, green, blue and how much it covers.
    pub fn color(&self, name: &str) -> Option<[u8; 4]> {
        match self.get(name) {
            Some(Value::Color(color)) => Some(*color),
            _ => None,
        }
    }

    pub fn text(&self, name: &str) -> &str {
        match self.get(name) {
            Some(Value::Text(text)) => text,
            _ => "",
        }
    }

    fn elements(&self, name: &str) -> &[i32] {
        match self.get(name) {
            Some(Value::Elements(elements)) => elements,
            _ => &[],
        }
    }
}

impl Particles {
    /// Reads a whole file. Any damage refuses it: nothing in it tells where the next thing begins.
    pub fn read(data: &[u8]) -> Result<Self, String> {
        if data.len() as u64 > MAX_FILE {
            return Err(format!("it is larger than {MAX_FILE} bytes"));
        }
        let left = data.strip_prefix(HEADER);
        let mut reader = Reader {
            left: left.ok_or("it holds no particles, the signature is wrong")?,
        };
        let count = usize::from(reader.take(2)?.u16(0));
        // Nothing is reserved for a number that is only promised.
        let mut words: Vec<Rc<str>> = Vec::new();
        for _ in 0..count {
            words.push(reader.text()?.into());
        }
        let word = |number: u16| {
            let word = words.get(usize::from(number));
            word.ok_or_else(|| format!("there is no word {number}"))
        };

        let count = reader.count()?;
        let mut heads = Vec::new();
        for _ in 0..count {
            let kind = word(reader.take(2)?.u16(0))?;
            heads.push((kind.clone(), reader.text()?));
            reader.take(OWN_NUMBER)?;
        }
        let mut elements = Vec::new();
        for _ in 0..count {
            let mut values = Values::default();
            for _ in 0..reader.count()? {
                let head = reader.take(3)?;
                values
                    .0
                    .push((word(head.u16(0))?.clone(), reader.value(head.u8(2))?));
            }
            elements.push(values);
        }
        if !reader.left.is_empty() {
            return Err(format!("{} bytes follow its end", reader.left.len()));
        }
        Self::new(heads, elements)
    }

    fn new(heads: Vec<(Rc<str>, String)>, elements: Vec<Values>) -> Result<Self, String> {
        let is = |number: usize, kind: &str| heads[number].0.eq_ignore_ascii_case(kind);
        let find = |number: i32, kind: &str| {
            let own = usize::try_from(number).ok().filter(|n| *n < heads.len());
            let own = own.filter(|own| is(*own, kind));
            own.ok_or_else(|| format!("element {number} is no {kind}"))
        };
        const SYSTEM: &str = "DmeParticleSystemDefinition";
        // The number of each element among the systems.
        let mut numbers = vec![0; heads.len()];
        let all: Vec<_> = (0..heads.len()).filter(|own| is(*own, SYSTEM)).collect();
        for (number, own) in all.iter().enumerate() {
            numbers[*own] = number;
        }
        let mut systems = Vec::new();
        for own in all {
            let values = &elements[own];
            let mut actions = [const { Vec::new() }; 5];
            for (group, name) in actions.iter_mut().zip(GROUPS) {
                for number in values.elements(name) {
                    group.push(find(*number, "DmeParticleOperator")?);
                }
            }
            let mut children = Vec::new();
            for number in values.elements("children") {
                let link = &elements[find(*number, "DmeParticleChild")?];
                let Some(Value::Element(child)) = link.get("child") else {
                    return Err(format!("element {number} leads to no system"));
                };
                children.push((numbers[find(*child, SYSTEM)?], link.number("delay")));
            }
            systems.push(System {
                name: heads[own].1.to_ascii_lowercase(),
                values: values.clone(),
                actions,
                children,
            });
        }
        let actions = elements.into_iter().enumerate().map(|(own, values)| {
            is(own, "DmeParticleOperator").then(|| Action {
                name: values.text("functionName").to_ascii_lowercase(),
                values,
            })
        });
        Ok(Self {
            systems,
            actions: actions.collect(),
        })
    }

    pub fn action(&self, number: usize) -> &Action {
        let action = self.actions[number].as_ref();
        action.expect("checked while the file is read")
    }

    /// A system by its name in lower case, and all that live with it: their numbers and when each begins,
    /// in seconds after the first one. Empty if there is none. No system lives in itself.
    pub fn tree(&self, name: &str) -> Vec<(usize, f32)> {
        let mut found = Vec::new();
        if let Some(root) = self.systems.iter().position(|own| own.name == name) {
            self.climb(root, 0.0, &mut Vec::new(), &mut found);
        }
        found
    }

    fn climb(&self, own: usize, delay: f32, above: &mut Vec<usize>, found: &mut Vec<(usize, f32)>) {
        if found.len() == MOST_IN_TREE || above.contains(&own) {
            return;
        }
        found.push((own, delay));
        above.push(own);
        for (child, later) in &self.systems[own].children {
            self.climb(*child, delay + later.max(0.0), above, found);
        }
        above.pop();
    }
}

struct Reader<'a> {
    left: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<Record<'a>, String> {
        let (now, later) = self.left.split_at_checked(count).ok_or("it is cut off")?;
        self.left = later;
        Ok(Record(now))
    }

    /// Of things that take at least one byte each.
    fn count(&mut self) -> Result<usize, String> {
        let count = self.take(4)?.i32(0);
        let known = usize::try_from(count).ok();
        let known = known.filter(|count| *count <= self.left.len());
        known.ok_or_else(|| format!("{count} things do not fit into it"))
    }

    fn text(&mut self) -> Result<String, String> {
        let end = self.left.iter().position(|byte| *byte == 0);
        let text = self.take(end.ok_or("a text has no end")?)?;
        self.take(1)?;
        Ok(String::from_utf8_lossy(text.0).into_owned())
    }

    fn value(&mut self, kind: u8) -> Result<Value, String> {
        let usable = |number: f32| if number.is_finite() { number } else { 0.0 };
        Ok(match kind {
            1 => Value::Element(self.take(4)?.i32(0)),
            2 => Value::Number(self.take(4)?.i32(0) as f32),
            3 => Value::Number(usable(self.take(4)?.f32(0))),
            4 => Value::Number(f32::from(u8::from(self.take(1)?.u8(0) != 0))),
            5 => Value::Text(self.text()?),
            8 => Value::Color(self.take(4)?.bytes(0)),
            10 => Value::Vector(self.take(12)?.vec3(0).map(usable)),
            15 => {
                let count = self.count()?;
                let all = self.take(count.checked_mul(4).ok_or("a list is too long")?)?;
                Value::Elements((0..count).map(|n| all.i32(4 * n)).collect())
            }
            kind => return Err(format!("values of kind {kind} are unknown")),
        })
    }
}
