//! Text with the entities of the map. `docs/formats/bsp-v20.md`, section 15.

use crate::printable;
use crate::warnings::Warnings;

const MAX_TEXT: usize = 16 << 20;

#[derive(Clone, Debug, Default)]
pub struct Entity {
    /// In the order of the file, repeated keys included. Text can be in any encoding.
    pub pairs: Vec<(Vec<u8>, Vec<u8>)>,
    /// The model of the map that belongs to the entity: `*N` in the text. Never 0, the world.
    pub model: Option<usize>,
}

impl Entity {
    /// The first value with this key.
    pub fn get(&self, key: &str) -> Option<&[u8]> {
        let is_wanted = |name: &[u8]| name.eq_ignore_ascii_case(key.as_bytes());
        let (_, value) = self.pairs.iter().find(|(name, _)| is_wanted(name))?;
        Some(value)
    }

    /// `classname`, never empty.
    pub fn class(&self) -> &[u8] {
        self.get("classname").unwrap_or_default()
    }

    /// Exactly `N` finite numbers, for example a position.
    pub fn numbers<const N: usize>(&self, key: &str) -> Option<[f32; N]> {
        let mut words = std::str::from_utf8(self.get(key)?).ok()?.split_whitespace();
        let mut numbers = [0.0; N];
        for number in &mut numbers {
            *number = words.next()?.parse().ok().filter(|n: &f32| n.is_finite())?;
        }
        words.next().is_none().then_some(numbers)
    }
}

/// Entities with a class. A damaged text is an error, a damaged entity is not.
pub fn read(text: &[u8], models: usize, warnings: &mut Warnings) -> Result<Vec<Entity>, String> {
    if text.len() > MAX_TEXT {
        return Err(format!("the text of entities has {} bytes", text.len()));
    }
    let mut parser = Parser { text, position: 0 };
    let mut entities = Vec::new();
    let mut number = 0;
    while let Some(mut entity) = parser
        .entity()
        .map_err(|reason| format!("entity {number}, byte {}: {reason}", parser.position))?
    {
        if entity.class().is_empty() {
            warnings.add("skipped entities without a class", || number.to_string());
        } else {
            entity.model = read_model(&entity, models).unwrap_or_else(|value| {
                warnings.add("entities without their model", || {
                    format!("{number}: {}", printable(&value))
                });
                None
            });
            entities.push(entity);
        }
        number += 1;
    }
    // Reading stops at a zero byte.
    if text[parser.position..].iter().any(|&byte| byte != 0) {
        warnings.add("unused data after the entities", || {
            format!("from byte {}", parser.position)
        });
    }
    if entities
        .first()
        .is_none_or(|first| first.class() != b"worldspawn")
    {
        warnings.add("the first entity is not worldspawn", || {
            entities
                .first()
                .map_or("there are none".to_owned(), |first| {
                    printable(first.class())
                })
        });
    }
    Ok(entities)
}

/// An error is a reference to a model that does not exist.
fn read_model(entity: &Entity, models: usize) -> Result<Option<usize>, Vec<u8>> {
    let Some(value) = entity.get("model") else {
        return Ok(None);
    };
    // Anything else is the file of a model.
    let Some(number) = value.strip_prefix(b"*") else {
        return Ok(None);
    };
    std::str::from_utf8(number)
        .ok()
        .and_then(|number| number.parse().ok())
        .filter(|number| (1..models).contains(number))
        .map(Some)
        .ok_or_else(|| value.to_owned())
}

struct Parser<'a> {
    text: &'a [u8],
    position: usize,
}

impl Parser<'_> {
    /// The next entity, or `None` at the end of the text.
    fn entity(&mut self) -> Result<Option<Entity>, String> {
        match self.peek() {
            None | Some(0) => return Ok(None),
            Some(b'{') => self.position += 1,
            Some(_) => return Err("`{` is missing".to_owned()),
        }
        let mut entity = Entity::default();
        loop {
            if self.peek() == Some(b'}') {
                self.position += 1;
                return Ok(Some(entity));
            }
            let key = self.quoted("a key or `}`")?;
            let value = self.quoted("a value")?;
            entity.pairs.push((key, value));
        }
    }

    fn quoted(&mut self, what: &str) -> Result<Vec<u8>, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("{what} is missing"));
        }
        let rest = &self.text[self.position + 1..];
        let length = rest
            .iter()
            .position(|&byte| byte == b'"')
            .ok_or("a quote is not closed")?;
        self.position += length + 2;
        Ok(rest[..length].to_owned())
    }

    /// Skips white space.
    fn peek(&mut self) -> Option<u8> {
        while self.text.get(self.position)?.is_ascii_whitespace() {
            self.position += 1;
        }
        Some(self.text[self.position])
    }
}
