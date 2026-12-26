//! Reads the keys of entities.

use headwater_formats::bsp::Entity;

pub fn text(entity: &Entity, key: &str) -> String {
    let text = entity.get(key).unwrap_or_default();
    String::from_utf8_lossy(text).trim().to_owned()
}

pub fn number(entity: &Entity, key: &str) -> Option<f64> {
    parse(&text(entity, key))
}

pub fn parse(text: &str) -> Option<f64> {
    let number: f64 = text.trim().parse().ok()?;
    number.is_finite().then_some(number)
}

pub fn flags(entity: &Entity) -> u32 {
    text(entity, "spawnflags").parse().unwrap_or_default()
}
