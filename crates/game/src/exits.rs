//! The way from one map to the next. `docs/behaviour/map-transition.md`.
//!
//! What crosses (section 3):
//! - the player with health, suit, weapons and ammunition, and the states of `env_global`;
//! - of things that both maps know by the same `globalname` whether a door is open or locked, whether a
//!   trigger or a brush is switched on, where a loose thing is, and whether the thing is still there;
//! - people, and loose things with a model, that are inside of a `trigger_transition` with the name of
//!   the landmark, also the thing in the hands. Nobody crosses whose name somebody in the next map has;
//! - where there is no such volume, loose things and doors with a model that are seen from the landmark,
//!   and whoever leads or follows somebody there;
//! - without such a volume too, people whom the next map waits for;
//! - the boat in which the player sits, always, and one that is not far (`docs/behaviour/vehicles.md`, 1.2).
//!
//! They become texts of the next map, so that it loads what they need, and what else is to be known of
//! them stands there under keys that no map has. Others stay behind, and the hands are empty then.
//!
//! shortcut: people begin anew there, but for their health, until a map needs more of them.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::{Entity, Map};
use headwater_movement::{Body, PLACEHOLDERS, Player};
use headwater_world::enemies::{IS_SAMPLE, is_sample};
use headwater_world::items::PATTERN;
use headwater_world::keep;
use headwater_world::objects::is_person;
use headwater_world::placement;
use headwater_world::sky::leaf_at;
use headwater_world::solid::Solids;

use crate::Game;
use crate::decisions::{BOATS_CROSS_WITHIN, CROSSES_WITHIN, SAME_PLACE};
use crate::doors::Ajar;
use crate::enemies::SQUAD;
use crate::hands::Held;
use crate::kit::Kit;
use crate::logic::{switch, templates};
use crate::object::{Id, Keys, Kind, Object};
use crate::veil::Veil;

/// The player leaves the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Exit {
    /// Name of the next map, in lower case.
    pub map: String,
    /// Name of the place that both maps share.
    pub landmark: String,
}
keep!(struct Exit { map, landmark });

/// `trigger_changelevel`.
pub struct Way {
    exit: Exit,
    is_on: bool,
    /// Without bit 2. Otherwise only a signal opens the way.
    by_touch: bool,
    /// Bit 4: closed for whoever did not come from another map.
    leads_back: bool,
    /// Whoever arrives inside, or could not leave, has to step out first.
    is_armed: bool,
}
keep!(struct Way { exit, is_on, by_touch, leads_back, is_armed });

impl Way {
    pub fn new(entity: &Entity) -> Self {
        let flags = entity.flags();
        Self {
            exit: Exit {
                map: entity.name("map"),
                landmark: entity.name("landmark"),
            },
            is_on: !entity.is_on("StartDisabled"),
            by_touch: flags & 2 == 0,
            leads_back: flags & 4 != 0,
            is_armed: true,
        }
    }
}

/// What goes along with the player into the next map.
pub struct Luggage {
    /// The name of the place that both maps share, and where it is in the old one.
    pub(crate) landmark: String,
    pub(crate) from: DVec3,
    /// From a place in the old map to the same place in the next one.
    pub(crate) shift: DVec3,
    pub(crate) globals: BTreeMap<String, bool>,
    /// By `globalname`.
    pub(crate) doors: BTreeMap<String, Ajar>,
    pub(crate) gone: BTreeSet<String>,
    /// Whether triggers and brushes are switched on.
    pub(crate) switched: BTreeMap<String, bool>,
    /// Loose things by `globalname`: where they are in the next map, and whether something holds them.
    pub(crate) places: BTreeMap<String, (DAffine3, bool)>,
    /// Texts of everybody and everything that comes along, as they are in the next map.
    pub(crate) texts: Vec<Entity>,
    /// What the hands hold, and its number among `texts`.
    pub(crate) held: Option<(usize, Held)>,
    pub(crate) kit: Kit,
    /// Who and what of the old map has gone along.
    pub(crate) crossed: Vec<Id>,
    /// What still lies over the picture.
    pub(crate) veil: Option<Veil>,
}

/// Keys of what has come along. How fast it goes and turns: six numbers.
pub(crate) const ARRIVES: &str = "headwater_arrives";
/// The number of the same thing in the next map, whose place it takes.
const INSTEAD: &str = "headwater_instead";
/// The three numbers of an [`Ajar`].
const AJAR: &str = "headwater_ajar";
const HEALTH: &str = "headwater_health";
/// A connection that a signal has given to it, once for each of them.
pub(crate) const ADDED: &str = "headwater_added";
/// For how many seconds the gun of a boat can still fire.
pub(crate) const LOAD: &str = "headwater_load";
/// The player sits in it, and so much of its tilt is in the view.
const RIDDEN: &str = "headwater_ridden";

impl Luggage {
    /// Puts whoever comes along into the map, which was just opened: `Game::pack` has done it once.
    pub fn unpack(&self, map: &mut Map) {
        add_company(map, &self.texts);
    }

    /// How many entities that adds.
    pub fn count(&self) -> usize {
        self.texts.len()
    }
}

/// Puts whoever has come along into a map, which was just opened, by the texts that they have there.
pub fn add_company(map: &mut Map, texts: &[Entity]) {
    for text in texts {
        let other = usize::try_from(text.whole(INSTEAD)).ok();
        let other = other.and_then(|number| map.entities.get_mut(number));
        // A save can say anything.
        if let Some(other) = other.filter(|other| is_same(other, text)) {
            other.pairs = vec![("classname".into(), "info_null".into())];
        }
    }
    map.entities.extend(texts.iter().cloned());
}

/// Whether two things look the same.
fn is_same(one: &Entity, other: &Entity) -> bool {
    let model = |own: &Entity| own.name("model");
    one.model.is_none()
        && one.name("classname") == other.name("classname")
        && !model(one).is_empty()
        && model(one) == model(other)
}

pub fn landmark(map: &Map, name: &str) -> Result<DVec3, String> {
    let is_it = |entity: &&Entity| {
        entity.name("classname") == "info_landmark" && entity.name("targetname") == name
    };
    let found = map.entities.iter().find(is_it);
    let place = found.map(|entity| placement::exact(entity).translation);
    place.ok_or_else(|| format!("the map {} has no landmark {name}", map.name))
}

const DOOR: &str = "prop_door_rotating";
/// Bit of `spawnflags` of a prop that something holds.
const FROZEN: u32 = 8;
const POINT: Body = Body {
    width: 0.1,
    height: 0.1,
};

/// Puts the connections that signals have given to a thing into its text, in their order.
fn take_added(text: &mut Entity, object: &Object) {
    text.pairs.retain(|(key, _)| **key != *ADDED.as_bytes());
    let added = object.connections.iter().filter(|own| own.is_added);
    let pairs = added.map(|own| (ADDED.into(), own.to_text().into()));
    text.pairs.extend(pairs);
}

/// `None` if nobody has hurt him, or he feels nothing.
fn health_of(object: &Object) -> Option<f64> {
    match &object.kind {
        Kind::Enemy(enemy) => enemy.health,
        _ => None,
    }
}

/// `None` inside of walls and outside of the map.
fn cluster_at(map: &Map, place: DVec3) -> Option<usize> {
    map.leaves.get(leaf_at(map, place.as_vec3()))?.cluster
}

impl Game {
    /// What to take into the next map. The texts of things that cross are added to that one. Changes
    /// nothing here: if there is a reason not to go, the player stays.
    pub fn pack(&self, exit: &Exit, next: &mut Map) -> Result<Luggage, String> {
        self.packed(exit, next, false)
    }

    /// The same for a map where the player has been before: who is there now is not what its text says.
    pub fn pack_again(&self, exit: &Exit, next: &mut Map) -> Result<Luggage, String> {
        self.packed(exit, next, true)
    }

    fn packed(&self, exit: &Exit, next: &mut Map, is_known: bool) -> Result<Luggage, String> {
        let from = landmark(&self.map, &exit.landmark)?;
        let shift = landmark(next, &exit.landmark)? - from;
        let doors = self.objects.values().filter_map(|object| {
            let Kind::Door(door) = &object.kind else {
                return None;
            };
            let name = self.entities[object.entity].name("globalname");
            (!name.is_empty()).then(|| (name, door.ajar()))
        });
        let switched = self.objects.values().filter_map(|object| {
            let is_on = match &object.kind {
                Kind::Trigger(trigger) => trigger.is_on(),
                Kind::Brush(_) => object.is_visible,
                _ => return None,
            };
            let name = self.entities[object.entity].name("globalname");
            (!name.is_empty()).then_some((name, is_on))
        });
        let shifted = |object: &Object| DAffine3::from_translation(shift) * object.place;
        let places = self.things.iter().filter_map(|id| {
            let object = &self.objects[id];
            let Kind::Thing(thing) = &object.kind else {
                return None;
            };
            let name = self.entities[object.entity].name("globalname");
            (!name.is_empty()).then(|| (name, (shifted(object), thing.is_frozen)))
        });
        let (mut texts, mut held, mut crossed) = (Vec::new(), None, Vec::new());
        let absent = templates(&next.entities);
        // Where the player has been before they have been as well.
        let awaited = if is_known {
            Vec::new()
        } else {
            self.awaited(&exit.landmark, next, &absent, [from, shift])
        };
        let mut taken = BTreeSet::new();
        for id in self.crossing(&exit.landmark, from) {
            if awaited.iter().any(|(own, _)| *own == id) {
                continue;
            }
            let object = &self.objects[&id];
            let own = &self.entities[object.entity];
            let is_ridden = self.ridden() == Some(id);
            let middle = self.middle_of(object) + shift;
            if cluster_at(next, middle).is_none() && !is_ridden {
                continue;
            }
            let others = next.entities.iter().enumerate();
            let mut others = others.filter(|(number, _)| !absent.contains(number));
            let global = own.name("globalname");
            // Those of the squad are many with the same names.
            let is_person = self.people.contains(&id) && !self.is_mate(id);
            // Of what both maps know by a name only its state goes over.
            let is_there = others.clone().any(|(_, other)| {
                !global.is_empty() && other.name("globalname") == global
                    || is_person
                        && !is_known
                        && !object.name.is_empty()
                        && !is_sample(other)
                        && other.name("targetname") == object.name
            });
            if is_there {
                continue;
            }
            // The next map can have the same thing where this one was: then that moves.
            let was = object.start.translation + shift;
            // Unless the player has been there: its text no longer tells where it is.
            let twin = others.find(|(number, other)| {
                let far = placement::exact(other).translation.distance(was);
                !is_person
                    && !is_known
                    && is_same(other, own)
                    && far < SAME_PLACE
                    && !taken.contains(number)
            });
            taken.extend(twin.map(|(number, _)| number));
            let held_now = self.held.as_ref().filter(|held| !held.is_by_gun());
            if let Some(own) = held_now.filter(|held| held.is(id)) {
                held = Some((texts.len(), own.clone()));
            }
            texts.push(self.text_of(id, shift, twin));
            crossed.push(id);
        }
        for (id, text) in awaited {
            texts.push(text);
            crossed.push(id);
        }
        for (id, place) in self.squad.gathered() {
            if !crossed.contains(&id) && self.people.contains(&id) {
                let way = place - self.objects[&id].place.translation;
                texts.push(self.text_of(id, shift + way, None));
                crossed.push(id);
            }
        }
        let luggage = Luggage {
            landmark: exit.landmark.clone(),
            from,
            shift,
            places: places.collect(),
            texts,
            held,
            globals: self.globals.clone(),
            doors: doors.collect(),
            gone: self.gone.clone(),
            switched: switched.collect(),
            crossed,
            veil: self.veil.map(|veil| veil.carried(self.now)),
            kit: self.kit.clone(),
        };
        luggage.unpack(next);
        Ok(luggage)
    }

    /// People whom the next map holds only in a template for whoever begins there, and to whom it sends
    /// signals all the same, as Father Grigori on `d1_town_02a`. Where no volume tells who crosses they do
    /// from wherever they are seen from the landmark. From elsewhere they come to their place in the
    /// template, because that map does not go on without them. `absent`: what is in its templates.
    fn awaited(
        &self,
        landmark: &str,
        next: &Map,
        absent: &BTreeSet<usize>,
        [from, shift]: [DVec3; 2],
    ) -> Vec<(Id, Entity)> {
        if !self.volumes(landmark).is_empty() {
            return Vec::new();
        }
        let is_seen = self.seen_from(from);
        let people = self.people.iter().map(|id| (*id, &self.objects[id]));
        let people = people.filter(|(_, own)| own.is_visible && !own.name.is_empty());
        let texts = people.filter_map(|(id, own)| {
            let entities = next.entities.iter().enumerate();
            let mut same = entities.filter(|(_, other)| {
                other.name("targetname") == own.name && other.name("classname") == own.class
            });
            let (number, text) = same.next()?;
            if !absent.contains(&number) || same.any(|(other, _)| !absent.contains(&other)) {
                return None;
            }
            // Feet stand right on the floor.
            let place = own.place.translation + DVec3::Z * 8.0;
            let mut text = text.clone();
            let mut set = |key: &str, value: String| {
                text.pairs
                    .retain(|(own, _)| !own.eq_ignore_ascii_case(key.as_bytes()));
                text.pairs.push((key.into(), value.into()));
            };
            set(ARRIVES, "0 0 0 0 0 0".to_owned());
            if let Some(health) = health_of(own) {
                set(HEALTH, health.to_string());
            }
            if is_seen(place).unwrap_or(true) && cluster_at(next, place + shift).is_some() {
                let (_, turn, origin) = own.place.to_scale_rotation_translation();
                let [x, y, z] = (origin + shift).to_array();
                let [pitch, yaw, roll] = placement::angles(turn);
                set("origin", format!("{x} {y} {z}"));
                set("angles", format!("{pitch} {yaw} {roll}"));
            }
            take_added(&mut text, own);
            Some((id, text))
        });
        texts.collect()
    }

    /// Whether a place is seen from another one. `None` if the map does not tell.
    fn seen_from(&self, from: DVec3) -> impl Fn(DVec3) -> Option<bool> + '_ {
        let seen = self
            .map
            .visibility
            .as_ref()
            .zip(cluster_at(&self.map, from));
        let seen = seen.and_then(|(visibility, own)| visibility.visible_from(own).ok());
        move |place| {
            let own = cluster_at(&self.map, place);
            seen.as_ref()
                .map(|seen| own.is_some_and(|own| seen.contains(own)))
        }
    }

    /// The volumes that tell who crosses with a landmark.
    pub(crate) fn volumes(&self, landmark: &str) -> Vec<usize> {
        let volumes = self.objects.values().filter_map(|object| {
            let is_it = object.class == "trigger_transition" && object.name == landmark;
            object.mover.filter(|_| is_it)
        });
        volumes.collect()
    }

    /// People and things that go along: through the volume of a landmark, or by what is seen from its
    /// place if it has none.
    fn crossing(&self, landmark: &str, from: DVec3) -> Vec<Id> {
        let volumes = self.volumes(landmark);
        let has_volume = !volumes.is_empty();
        let is_seen = self.seen_from(from);
        let goes = |id: &&Id| {
            let object = &self.objects[id];
            if !object.is_visible
                || self.debris.contains_key(id)
                || object.parent.is_some()
                || self.turrets.contains_key(id)
                || self.entities[object.entity].model.is_some()
            {
                return false;
            }
            let middle = self.middle_of(object);
            let far = middle.distance(from);
            let holds = |volume: &usize| {
                let inside = self.world.meet(*volume, POINT, middle, DVec3::ZERO);
                inside.is_some()
            };
            if self.ridden() == Some(**id) || volumes.iter().any(holds) {
                return true;
            }
            let is_boat = self.boats.contains_key(id);
            let is_free = match &object.kind {
                _ if has_volume => false,
                Kind::Thing(thing) => !thing.is_frozen || is_boat,
                Kind::Door(_) => object.class == DOOR,
                Kind::Enemy(enemy) => enemy.has_company() || self.is_mate(**id),
                _ => false,
            };
            let is_seen = || is_seen(middle).unwrap_or(far <= CROSSES_WITHIN);
            is_free && (is_boat && far < BOATS_CROSS_WITHIN || is_seen())
        };
        let alive = |id: &&Id| is_person(self.objects[id].class.as_bytes());
        let people = self.people.iter().filter(alive);
        let doors = self
            .acting
            .iter()
            .filter(|id| self.objects[id].class == DOOR);
        let all = self.things.iter().chain(people).chain(doors);
        all.filter(goes).copied().collect()
    }

    pub(crate) fn middle_of(&self, object: &Object) -> DVec3 {
        let bounds = object.mover.map(|mover| self.world.bounds(mover));
        bounds.map_or(object.place.translation, |[min, max]| min.midpoint(max))
    }

    /// The text of somebody or of something as it is now, so far away. If it takes the place of another
    /// thing, which has a number, it is known by the name of that one.
    fn text_of(&self, id: Id, shift: DVec3, instead: Option<(usize, &Entity)>) -> Entity {
        let object = &self.objects[&id];
        let own = &self.entities[object.entity];
        let mut text = instead.map_or(own, |(_, other)| other).clone();
        let (name, flags) = (text.text("targetname"), text.flags());
        // How far a door is open is told apart from its place.
        let is_door = matches!(object.kind, Kind::Door(_));
        let place = if is_door { object.start } else { object.place };
        let place = DAffine3::from_translation(shift) * place;
        let (_, turn, origin) = place.to_scale_rotation_translation();
        let [x, y, z] = origin.to_array();
        let [pitch, yaw, roll] = placement::angles(turn);
        let mut set = |key: &str, value: Option<String>| {
            text.pairs
                .retain(|(own, _)| !own.eq_ignore_ascii_case(key.as_bytes()));
            let value = value.map(|value| (key.into(), value.into()));
            text.pairs.extend(value);
        };
        set("origin", Some(format!("{x} {y} {z}")));
        set("angles", Some(format!("{pitch} {yaw} {roll}")));
        let name = if instead.is_some() {
            name
        } else {
            object.name.clone()
        };
        set("targetname", Some(name));
        set("parentname", None);
        let speeds = object.body.filter(|_| self.things.contains(&id));
        let speeds = speeds.map_or([DVec3::ZERO; 2], |body| {
            [self.bodies.velocity(body), self.bodies.spin(body)]
        });
        let words = |numbers: &[f64]| -> String {
            let words: Vec<_> = numbers.iter().map(f64::to_string).collect();
            words.join(" ")
        };
        let numbers = speeds.map(|speed| speed.to_array());
        set(ARRIVES, Some(words(numbers.as_flattened())));
        set(INSTEAD, instead.map(|(number, _)| number.to_string()));
        set(RIDDEN, self.view_tilt(id).map(|tilt| tilt.to_string()));
        set(
            AJAR,
            match &object.kind {
                Kind::Door(door) => {
                    let Ajar {
                        share,
                        is_open,
                        is_locked,
                    } = door.ajar();
                    Some(words(&[share, is_open.into(), is_locked.into()]))
                }
                _ => None,
            },
        );
        let health = health_of(object);
        set(HEALTH, health.map(|health| health.to_string()));
        if let Some(boat) = self.boats.get(&id) {
            let [has_gun, is_locked] = boat.keys().map(|is_on| u8::from(is_on).to_string());
            set("EnableGun", Some(has_gun));
            set("VehicleLocked", Some(is_locked));
            set(LOAD, Some(boat.cannon.load.to_string()));
        }
        if let Kind::Thing(thing) = &object.kind
            && !thing.is_frozen
        {
            set("spawnflags", Some((flags & !FROZEN).to_string()));
            set("forcetoenablemotion", None);
            set("damagetoenablemotion", None);
        }
        if is_person(object.class.as_bytes()) {
            // Whoever a maker has made is no pattern any more.
            set("spawnflags", Some((flags & !IS_SAMPLE).to_string()));
            set(PATTERN, None);
            if self.is_mate(id) {
                set("squadname", Some(SQUAD.to_owned()));
            }
        }
        take_added(&mut text, object);
        text
    }

    /// The next map, with the player in it.
    pub fn arrive(map: Rc<Map>, solids: Solids, luggage: &Luggage, player: &mut Player) -> Self {
        let mut game = Self::build(map, solids, Some("OnMapTransition"), Some(&luggage.globals));
        game.kit = luggage.kit.clone();
        game.veil = luggage.veil;
        game.take_from(luggage);
        game.bring_blocks(&luggage.landmark);
        game.let_player_in(luggage, player);
        game
    }

    /// What both maps know is as in the one before.
    pub(crate) fn take_from(&mut self, luggage: &Luggage) {
        for id in self.objects.keys().copied().collect::<Vec<_>>() {
            let Some(object) = self.objects.get(&id) else {
                continue;
            };
            let name = self.entities[object.entity].name("globalname");
            if luggage.gone.contains(&name) {
                self.remove(id, false);
            } else if let Some(ajar) = luggage.doors.get(&name) {
                self.with_kind(id, |game, kind| {
                    if let Kind::Door(door) = kind {
                        game.leave_ajar(id, door, *ajar);
                    }
                });
            } else if let Some((place, is_frozen)) = luggage.places.get(&name) {
                self.put(id, *place);
                self.with_kind(id, |game, kind| {
                    if let Kind::Thing(thing) = kind {
                        game.hold_still(id, thing, *is_frozen);
                    }
                });
            } else if let Some(is_on) = luggage.switched.get(&name) {
                self.with_kind(id, |game, kind| match kind {
                    Kind::Trigger(trigger) => trigger.switch(*is_on),
                    Kind::Brush(solidity) => game.switch_on(id, *solidity, *is_on),
                    _ => {}
                });
            }
        }
        self.open_bridge(&luggage.landmark);
    }

    pub(crate) fn let_player_in(&mut self, luggage: &Luggage, player: &mut Player) {
        // Somebody may stand there, but only a wall sends the player elsewhere.
        if let Some((boat, tilt)) = self.let_go_on(luggage) {
            self.go_on_riding(boat, tilt, player);
        } else {
            self.without_people(|game| game.let_in(player, luggage.shift));
        }
        self.disarm(player);
        self.let_out(player);
        if let Some((number, held)) = &luggage.held {
            let first = self.map.entities.len() - luggage.count();
            self.take_over(first + number, held);
        }
    }

    fn let_in(&mut self, player: &mut Player, shift: DVec3) {
        let (feet, velocity) = (player.feet() + shift, player.velocity());
        let raised = feet + DVec3::Z * PLACEHOLDERS.step_height;
        let is_free = |feet: &DVec3| player.is_flying() || self.world.is_free(player.body(), *feet);
        if let Some(feet) = [feet, raised].into_iter().find(is_free) {
            player.teleport(feet, velocity, &self.world);
        } else {
            self.warnings.push(format!(
                "there is no room for the player who comes into {} at {feet:.0}, the player is at \
                 its start",
                self.map.name
            ));
            let start = placement::start(&self.map).map(|(feet, _)| feet.as_dvec3());
            player.teleport(start.unwrap_or(feet), DVec3::ZERO, &self.world);
        }
    }

    /// Whatever has come along now goes on as it was. Returns the boat in which the player sits, and how
    /// much of its tilt is in the view.
    fn let_go_on(&mut self, luggage: &Luggage) -> Option<(Id, f64)> {
        let first = self.map.entities.len() - luggage.count();
        let mut ridden = None;
        for id in self.objects.keys().copied().collect::<Vec<_>>() {
            let entity = self.objects[&id].entity;
            if entity < first {
                continue;
            }
            let own = &self.entities[entity];
            let numbers = own.numbers::<6>(ARRIVES).map(|own| own.map(f64::from));
            let tilt = own.number(RIDDEN);
            let health = own.number(HEALTH).filter(|health| *health > 0.0);
            let ajar = own
                .numbers::<3>(AJAR)
                .map(|[share, is_open, is_locked]| Ajar {
                    share: f64::from(share).clamp(-1.0, 1.0),
                    is_open: is_open != 0.0,
                    is_locked: is_locked != 0.0,
                });
            let Some([x, y, z, a, b, c]) = numbers else {
                continue;
            };
            let speeds = [DVec3::new(x, y, z), DVec3::new(a, b, c)];
            let body = self.objects[&id].body.filter(|_| self.things.contains(&id));
            if let Some(body) =
                body.filter(|body| self.bodies.is_loose(*body) && speeds != [DVec3::ZERO; 2])
            {
                // It may have been touched while everything else found its place.
                self.put(id, self.objects[&id].start);
                self.bodies.set_velocity(body, speeds[0], speeds[1]);
            }
            self.with_kind(id, |game, kind| match kind {
                Kind::Door(door) => {
                    if let Some(ajar) = ajar {
                        game.leave_ajar(id, door, ajar);
                    }
                }
                Kind::Enemy(enemy) => enemy.health = health,
                _ => {}
            });
            if let Some(tilt) = tilt.filter(|_| self.boats.contains_key(&id)) {
                ridden = Some((id, tilt));
            }
        }
        ridden
    }

    /// Exits in which the player stands now wait until the player has left them.
    fn disarm(&mut self, player: &Player) {
        for id in self.acting.clone() {
            self.with_kind(id, |game, kind| {
                if let Kind::Exit(way) = kind {
                    way.is_armed = !game.is_inside(id, player, player.feet());
                }
            });
        }
    }

    /// Whether the player was in a volume on the straight way from a place.
    pub(crate) fn is_inside(&self, id: Id, player: &Player, from: DVec3) -> bool {
        self.objects[&id].mover.is_some_and(|mover| {
            let way = player.feet() - from;
            self.world.meet(mover, player.body(), from, way).is_some()
        })
    }

    /// Closes the ways back in a map that nobody came into from another one: they are walls then.
    pub(crate) fn close_ways_back(&mut self, made: &[Id]) {
        for &id in made {
            let Some(object) = self.objects.get_mut(&id) else {
                continue;
            };
            if let Kind::Exit(way) = &mut object.kind
                && way.leads_back
            {
                way.is_on = false;
                object.has_solid_body = true;
                self.set_solid(id, true);
            }
        }
    }

    pub(crate) fn watch_exit(&mut self, id: Id, way: &mut Way, player: &Player, from: DVec3) {
        if !self.is_inside(id, player, from) {
            way.is_armed = true;
        } else if way.is_armed
            && way.is_on
            && way.by_touch
            && !player.is_flying()
            && !self.is_dead()
        {
            way.is_armed = false;
            self.leave(way);
        }
    }

    pub(crate) fn tell_exit(&mut self, way: &mut Way, input: &str) -> bool {
        if input == "changelevel" {
            self.leave(way);
            return true;
        }
        switch(&mut way.is_on, input)
    }

    /// Triggers that lead to their own map are there for something else.
    fn leave(&mut self, way: &Way) {
        if way.exit.map != self.map.name && self.exit.is_none() {
            self.gather_squad(&way.exit.landmark);
            self.exit = Some(way.exit.clone());
        }
    }
}
