//! What happens to things that can be heard. What it sounds like only `headwater_sound` knows.

use std::collections::BTreeSet;

use glam::{DAffine3, DVec3};
use headwater_movement::TICK;
use headwater_world::charging::CHARGER;
use headwater_world::enemies::fighter;
use headwater_world::pieces;
use headwater_world::radio::Said;

use crate::damage::Blow;
use crate::dust::Dust;
use crate::object::{Id, Keys, Kind, Object};
use crate::water::Splash;
use crate::weapons::Strike;
use crate::{
    Game, asks, balls, beating, boat, bolts, charging, crane, crowd, dangers, decisions, enemies,
    extracting, fire, gravity_gun, grenades, items, rockets, sprint, suit, traps, water, weapons,
};

/// Classes that do nothing but sound, and the signals they understand.
const SPEAKERS: [(&str, &[&str]); 2] = [
    (
        "ambient_generic",
        &[
            "playsound",
            "stopsound",
            "togglesound",
            "volume",
            "pitch",
            "fadeout",
        ],
    ),
    ("env_soundscape", &["enable", "disable", "toggleenabled"]),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// It came into the map after the start.
    Made,
    /// A signal for something that does nothing but sound. The input is in lower case.
    Told {
        input: String,
        parameter: String,
    },
    /// A door sets out to open or to close.
    Opens,
    Closes,
    /// It has arrived there.
    Opened,
    Closed,
    /// Someone presses a button that is not locked.
    Pressed,
    /// Someone tries to use something that is locked.
    Refused,
    /// A signal has unlocked it.
    Unlocked,
    /// Somebody begins to say something.
    Speaks {
        /// Name of the sound.
        sound: String,
        /// A loudness or a level in decibels in place of that of the sound. Often empty.
        volume: String,
        /// The name under which the text is found.
        caption: String,
        seconds: f64,
    },
    /// The same for a soldier with his radio.
    Radios {
        /// Which sentences this one belongs to.
        group: String,
        words: Vec<Said>,
        caption: String,
        seconds: f64,
    },
    /// Whoever speaks stops in the middle.
    Hushes,
    /// A movement makes this sound.
    Sounds {
        sound: String,
    },
    /// A sound with this name is heard from it.
    Plays(String),
    /// This one goes on until `Quiet` ends it.
    Hums(String),
    Quiet(String),
    /// A blow or a bullet has met something.
    Struck(Strike),
    /// Something has fallen into water, or a bullet has.
    Splashed(Splash),
    /// An `env_spark` gives off sparks once, along the Z axis of this place: so many times as many as
    /// the least one, with tails so many times as long, and with a flash of light or not.
    Sparks {
        place: DAffine3,
        magnitude: f32,
        length: f32,
        shines: bool,
    },
    /// These particles fly out of something once.
    Sprays {
        effect: &'static str,
        place: DVec3,
    },
    /// Dust flies up.
    Dusts(Dust),
    /// Something has exploded here, above this floor.
    Exploded {
        place: DVec3,
        floor: Option<Strike>,
        sound: Option<&'static str>,
    },
    /// Something of this entity has broken in this place.
    Broke {
        entity: usize,
        place: DVec3,
    },
    /// Something has harmed the player.
    Hurt(Blow),
    /// The text of this name lies over the picture for some seconds.
    Titled(String),
    /// The words of this name tell for a while which key does something.
    Hinted(String),
    /// A flash has blinded the player for a moment.
    Dazzled,
    /// The player has taken a thing of this class, and so much of it.
    Took {
        class: String,
        /// The kind of the rounds if it was only good for those, as a weapon is that the player has already.
        ammo: Option<String>,
        amount: u32,
    },
}

/// Where a thing is and how it has moved in the last step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whereabouts {
    /// Number of the entity in the map.
    pub entity: usize,
    /// Lowest and highest corner of the box around it. Both are the same for a thing without a body.
    pub bounds: [DVec3; 2],
    /// Units and degrees per second.
    pub speed: f64,
    pub turning: f64,
}

impl Game {
    /// What happened in the last step.
    pub fn events(&self) -> &[(Id, Event)] {
        &self.events
    }

    pub(crate) fn tell(&mut self, id: Id, event: Event) {
        // The rest of a step that never ends is not worth hearing.
        if self.events.len() < decisions::MOST_DELIVERIES {
            self.events.push((id, event));
        }
    }

    /// Names of all sounds that things for the player and fighting can ask for in this map.
    pub fn sound_names(&self) -> Vec<String> {
        let of_joints = self.entities.iter().map(|entity| entity.text("breaksound"));
        let of_joints = of_joints.filter(|name| !name.is_empty());
        if self.arms.weapons.is_empty() {
            return of_joints.collect();
        }
        let of_player = weapons::SOUNDS.iter().chain(&dangers::SOUNDS);
        let of_player = of_player.chain(&grenades::SOUNDS).chain(&beating::SOUNDS);
        let of_player = of_player.chain([&crowd::SHOVES]);
        let of_player = of_player.chain(&water::SOUNDS).chain(&fire::SOUNDS);
        let of_player = of_player.chain(&gravity_gun::SOUNDS).chain(&asks::SOUNDS);
        let of_player = of_player.chain(&sprint::SOUNDS);
        let of_player = of_player.chain(&balls::SOUNDS).chain(&bolts::SOUNDS);
        let of_player = of_player
            .chain(&rockets::SOUNDS)
            .chain(&weapons::rpg::SOUNDS);
        let has = |wheels: bool| {
            let mut all = self.vehicles.values();
            all.any(|own| own.wheels.is_some() == wheels && own.boom.is_none())
        };
        let of_player = of_player.chain(boat::SOUNDS.iter().filter(|_| has(false)));
        let of_player = of_player.chain(boat::SOUNDS_OF_BUGGY.iter().filter(|_| has(true)));
        let has_crane = self.vehicles.values().any(|own| own.boom.is_some());
        let of_player = of_player.chain(crane::SOUNDS.iter().filter(|_| has_crane));
        let has_any = !self.vehicles.is_empty();
        let of_player = of_player.chain(suit::BOAT_SOUNDS.iter().filter(|_| has_any));
        let of_player = of_player.chain(&suit::SOUNDS);
        let all = &self.arms.weapons;
        let of_hands = all.iter().flat_map(|weapon| &weapon.movements);
        let of_hands = of_hands.flat_map(|movement| &movement.events);
        let of_hands = of_hands.filter(|(_, name, _)| name == weapons::PLAYS);
        let of_weapons = all.iter().flat_map(|w| w.script.sounds.iter());
        // Others have their own.
        let of_weapons = of_weapons.filter(|(what, _)| !what.ends_with("_npc"));
        let of_items = self.entities.iter().map(|entity| entity.name("classname"));
        let of_items = of_items.flat_map(|class| items::sounds(&class));
        let classes = self.entities.iter().map(|entity| entity.name("classname"));
        let classes: BTreeSet<_> = classes.collect();
        let fighters = self.entities.iter().map(fighter);
        let fighters: BTreeSet<_> = fighters.collect();
        let of_enemies = fighters.iter().flat_map(|class| enemies::sounds(class));
        let charges = classes.contains(CHARGER);
        let of_chargers = charging::SOUNDS.into_iter().chain(extracting::SOUNDS);
        let sparks = classes.contains(traps::SPARK);
        let of_enemies = of_enemies.chain(traps::SOUNDS.into_iter().filter(|_| sparks));
        let of_enemies = of_enemies.chain(of_chargers.filter(|_| charges));
        let mut names: Vec<_> = of_player.chain(of_items).map(|n| (*n).to_owned()).collect();
        names.extend(of_weapons.map(|(_, name)| name.clone()));
        names.extend(of_hands.map(|(.., text)| text.clone()));
        names.extend(of_joints);
        names.extend(self.entities.iter().flat_map(enemies::sounds_of));
        let of_brushes = self.entities.iter().filter_map(pieces::brush_sounds);
        let of_brushes: BTreeSet<_> = of_brushes.flatten().collect();
        names.extend(of_brushes.into_iter().map(str::to_owned));
        names.extend(of_enemies.map(str::to_owned));
        names
    }

    /// All things that are in the map now, the player included.
    pub fn things(&self) -> impl Iterator<Item = (Id, usize)> {
        self.objects.iter().map(|(id, object)| (*id, object.entity))
    }

    /// `None` if the thing is not there any more.
    pub fn whereabouts(&self, id: Id) -> Option<Whereabouts> {
        let object = self.objects.get(&id)?;
        let Object { place, before, .. } = object;
        let turn = |place: &glam::DAffine3| place.to_scale_rotation_translation().1;
        let has_moved = place != before;
        let angle = if has_moved {
            turn(place).angle_between(turn(before)).to_degrees()
        } else {
            0.0
        };
        Some(Whereabouts {
            entity: object.entity,
            bounds: self.box_of(id),
            speed: place.translation.distance(before.translation) / TICK.as_secs_f64(),
            turning: angle / TICK.as_secs_f64(),
        })
    }

    /// Everything with a body or a volume in [`Game::world`]: its number there and that of its entity.
    pub fn solid_entities(&self) -> Vec<(usize, usize)> {
        let objects = self.objects.values();
        objects
            .filter_map(|own| Some((own.mover?, own.entity)))
            .collect()
    }

    /// The number of the entity that a movable part of the collision world belongs to.
    pub fn entity_of(&self, mover: usize) -> Option<usize> {
        Some(self.objects[&self.of_mover(mover)?].entity)
    }
}

/// `None` for classes that do more than sound.
pub fn speaker(class: &str) -> Option<Kind> {
    let found = SPEAKERS.iter().find(|(known, _)| *known == class)?;
    Some(Kind::Speaker(found.1))
}
