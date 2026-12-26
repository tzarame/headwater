//! What a small save keeps of somebody who came into a map from another one: enough to begin the map
//! again in the same place with the same things. `docs/behaviour/menu-saves.md`, 3.4.
//!
//! Everybody and everything that came along is kept as a map would write it, where it was in the
//! moment of coming in.

use std::collections::{BTreeMap, BTreeSet};

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::{Entity, Map};
use headwater_movement::{PLACEHOLDERS, Player};

use crate::doors::Ajar;
use crate::exits::{Luggage, landmark};
use crate::hands::Held;
use crate::kit::Kit;

/// How far outside of a map a place of a save may be, in units.
const MARGIN: f64 = 4096.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entrance {
    /// The place that both maps share.
    pub landmark: String,
    /// The feet, from the landmark.
    pub place: DVec3,
    pub velocity: DVec3,
    pub is_crouched: bool,
    pub kit: Kit,
    /// States of `env_global`.
    pub globals: BTreeMap<String, bool>,
    /// By `globalname`, like the next.
    pub doors: BTreeMap<String, Ajar>,
    pub gone: BTreeSet<String>,
    pub switched: BTreeMap<String, bool>,
    /// Loose things that both maps have, by `globalname`: see `Luggage`.
    pub places: BTreeMap<String, (DAffine3, bool)>,
    /// Keys and values of people and things that came along.
    pub company: Vec<Vec<(String, String)>>,
    /// The number of the one in the hands, and [`Held::numbers`].
    pub held: Option<(usize, [f64; 6])>,
}

impl Entrance {
    /// `player` is as in the moment of leaving the map before.
    pub fn new(luggage: &Luggage, player: &Player) -> Self {
        Self {
            landmark: luggage.landmark.clone(),
            place: player.feet() - luggage.from,
            velocity: player.velocity(),
            is_crouched: player.is_crouched(),
            kit: luggage.kit.clone(),
            globals: luggage.globals.clone(),
            doors: luggage.doors.clone(),
            gone: luggage.gone.clone(),
            switched: luggage.switched.clone(),
            places: luggage.places.clone(),
            company: luggage.texts.iter().map(words).collect(),
            held: (luggage.held.as_ref()).map(|(number, held)| (*number, held.numbers())),
        }
    }

    /// What `Game::arrive` needs to repeat it in the map, which was just opened: whoever came along is
    /// in it then. An error if the map is not the one that it was.
    pub fn repeat(&self, map: &mut Map) -> Result<(Luggage, Player), String> {
        let shift = landmark(map, &self.landmark)?;
        let feet = self.place + shift;
        let bounds = map.models.first().map(|model| [model.mins, model.maxs]);
        let [min, max] = bounds
            .unwrap_or_default()
            .map(|corner| DVec3::from(corner.map(f64::from)));
        let is_near = feet.cmpge(min - MARGIN).all() && feet.cmple(max + MARGIN).all();
        if !is_near || !self.velocity.is_finite() {
            return Err(format!("the player is not in the map {}", map.name));
        }
        let player = Player::on_the_way(PLACEHOLDERS, self.place, self.velocity, self.is_crouched);
        let luggage = Luggage {
            landmark: self.landmark.clone(),
            from: DVec3::ZERO,
            shift,
            globals: self.globals.clone(),
            doors: self.doors.clone(),
            gone: self.gone.clone(),
            switched: self.switched.clone(),
            crossed: Vec::new(),
            veil: None,
            places: self.places.clone(),
            texts: self.company.iter().map(|words| text(words)).collect(),
            held: self.held.map(|(number, held)| (number, Held::of(held))),
            kit: self.kit.clone(),
        };
        luggage.unpack(map);
        Ok((luggage, player))
    }
}

fn words(text: &Entity) -> Vec<(String, String)> {
    let word = |word: &[u8]| String::from_utf8_lossy(word).into_owned();
    let pairs = text.pairs.iter();
    pairs.map(|(key, value)| (word(key), word(value))).collect()
}

fn text(words: &[(String, String)]) -> Entity {
    let pairs = words.iter();
    let pairs = pairs.map(|(key, value)| (key.clone().into(), value.clone().into()));
    Entity {
        pairs: pairs.collect(),
        model: None,
    }
}
