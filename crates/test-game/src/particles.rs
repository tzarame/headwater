//! Writes files of particles. Layout: `docs/formats/particles.md`, section 1.

/// A file with systems. Tests may change any part of it.
#[derive(Clone, Default)]
pub struct ParticleFile {
    pub systems: Vec<SystemFile>,
}

#[derive(Clone, Default)]
pub struct SystemFile {
    pub name: String,
    pub values: Vec<(&'static str, Told)>,
    pub actions: Vec<ActionFile>,
    /// Numbers of other systems in the file, and how much later each begins.
    pub children: Vec<(usize, f32)>,
}

/// Name of the list, name of the action and what it is told.
pub type ActionFile = (&'static str, &'static str, Vec<(&'static str, Told)>);

#[derive(Clone, Debug)]
pub enum Told {
    Whole(i32),
    Number(f32),
    Yes(bool),
    Text(String),
    Color([u8; 4]),
    Vector([f32; 3]),
    Element(i32),
    Elements(Vec<i32>),
}

/// The words that elements and values are called by, each once.
#[derive(Default)]
struct Words(Vec<String>);

impl Words {
    fn number(&mut self, word: &str) -> [u8; 2] {
        let known = self.0.iter().position(|own| own == word);
        let number = known.unwrap_or_else(|| {
            self.0.push(word.to_owned());
            self.0.len() - 1
        });
        (number as u16).to_le_bytes()
    }
}

/// Kind, name and values.
type Element = (&'static str, String, Vec<(&'static str, Told)>);

impl ParticleFile {
    pub fn encode(&self) -> Vec<u8> {
        const LISTS: [&str; 6] = [
            "renderers",
            "operators",
            "initializers",
            "emitters",
            "forces",
            "constraints",
        ];
        // The root comes first and the systems behind it, so their numbers are known.
        let count = self.systems.len() as i32;
        let all = Told::Elements((1..=count).collect());
        let mut elements: Vec<Element> = vec![(
            "DmElement",
            "untitled".to_owned(),
            vec![("particleSystemDefinitions", all)],
        )];
        for system in &self.systems {
            let kind = "DmeParticleSystemDefinition";
            elements.push((kind, system.name.clone(), system.values.clone()));
        }
        for (number, system) in self.systems.iter().enumerate() {
            for list in LISTS {
                let mut own = Vec::new();
                for (_, name, values) in system.actions.iter().filter(|action| action.0 == list) {
                    own.push(elements.len() as i32);
                    let mut values = values.clone();
                    values.push(("functionName", Told::Text((*name).to_owned())));
                    elements.push(("DmeParticleOperator", (*name).to_owned(), values));
                }
                elements[number + 1].2.push((list, Told::Elements(own)));
            }
            let mut own = Vec::new();
            for (child, delay) in &system.children {
                own.push(elements.len() as i32);
                let values = vec![
                    ("child", Told::Element(*child as i32 + 1)),
                    ("delay", Told::Number(*delay)),
                ];
                elements.push(("DmeParticleChild", "child".to_owned(), values));
            }
            elements[number + 1]
                .2
                .push(("children", Told::Elements(own)));
        }

        let mut words = Words::default();
        let (mut heads, mut bodies) = (Vec::new(), Vec::new());
        for (number, (kind, name, values)) in elements.iter().enumerate() {
            heads.extend(words.number(kind));
            heads.extend(name.as_bytes());
            heads.push(0);
            heads.extend([number as u8; 16]);
            bodies.extend((values.len() as i32).to_le_bytes());
            for (name, value) in values {
                bodies.extend(words.number(name));
                value.add_to(&mut bodies);
            }
        }
        let mut file = b"<!-- dmx encoding binary 2 format pcf 1 -->\n\0".to_vec();
        file.extend((words.0.len() as u16).to_le_bytes());
        for word in &words.0 {
            file.extend(word.as_bytes());
            file.push(0);
        }
        file.extend((elements.len() as i32).to_le_bytes());
        [file, heads, bodies].concat()
    }
}

impl Told {
    fn add_to(&self, file: &mut Vec<u8>) {
        match self {
            Self::Element(number) => {
                file.push(1);
                file.extend(number.to_le_bytes());
            }
            Self::Whole(number) => {
                file.push(2);
                file.extend(number.to_le_bytes());
            }
            Self::Number(number) => {
                file.push(3);
                file.extend(number.to_le_bytes());
            }
            Self::Yes(is_so) => file.extend([4, u8::from(*is_so)]),
            Self::Text(text) => {
                file.push(5);
                file.extend(text.as_bytes());
                file.push(0);
            }
            Self::Color(color) => {
                file.push(8);
                file.extend(color);
            }
            Self::Vector(vector) => {
                file.push(10);
                file.extend(vector.iter().flat_map(|value| value.to_le_bytes()));
            }
            Self::Elements(numbers) => {
                file.push(15);
                file.extend((numbers.len() as i32).to_le_bytes());
                file.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
            }
        }
    }
}

/// The material of [`flame`], as the file names it.
pub const FLAME: &str = "particle\\lantern\\flame.vmt";

/// Ten flames in a second, of which each lives for two seconds and rises.
pub fn flame(name: &str) -> SystemFile {
    use Told::{Color, Number, Text, Vector, Whole};
    SystemFile {
        name: name.to_owned(),
        values: vec![
            ("material", Text(FLAME.to_owned())),
            ("max_particles", Whole(100)),
            ("radius", Number(5.0)),
            ("color", Color([255, 128, 0, 255])),
        ],
        actions: vec![
            (
                "emitters",
                "emit_continuously",
                vec![("emission_rate", Number(10.0))],
            ),
            (
                "initializers",
                "Lifetime Random",
                vec![("lifetime_min", Number(2.0)), ("lifetime_max", Number(2.0))],
            ),
            (
                "initializers",
                "Radius Random",
                vec![("radius_min", Number(8.0)), ("radius_max", Number(8.0))],
            ),
            (
                "operators",
                "Movement Basic",
                vec![("gravity", Vector([0.0, 0.0, 10.0]))],
            ),
            ("operators", "Lifespan Decay", Vec::new()),
            ("renderers", "render_animated_sprites", Vec::new()),
        ],
        children: Vec::new(),
    }
}
