//! Changes of a map for a trial, from the command line.

use headwater_formats::bsp::Map;

/// `#NUMBER.KEY=VALUE`: this thing has this value and no other one with the same key.
pub fn change(map: &mut Map, rest: &[String]) {
    for change in rest.iter().filter_map(|text| text.strip_prefix('#')) {
        let (number, pair) = change.split_once('.').expect("#NUMBER.KEY=VALUE");
        let (key, value) = pair.split_once('=').expect("#NUMBER.KEY=VALUE");
        let pairs = &mut map.entities[number.parse::<usize>().unwrap()].pairs;
        pairs.retain(|(other, _)| !other.eq_ignore_ascii_case(key.as_bytes()));
        pairs.push((key.into(), value.into()));
    }
}
