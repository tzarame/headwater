//! `npc_maker` and `npc_template_maker`: they create enemies and people, again and again if the map
//! wants that. `docs/behaviour/map-logic.md`, section 3.9.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::enemies::sample_of;
use headwater_world::keep;
use headwater_world::objects::RISE;

use super::numbers::{MOST_ENEMIES, MOST_MADE};
use super::sand::{MAKER, Nest};
use super::strider::CLASS as STRIDER;
use super::{box_of_body, breed, do_touch};
use crate::Game;
use crate::decisions::WALKER;
use crate::object::{Id, Keys, Kind, number};
use crate::signals::steps;

/// Bits of `spawnflags`.
const LEAVE_NO_CORPSE: u32 = 16;
const HAS_NO_LIMIT: u32 = 32;
const WAITS_FOR_NO_LOOK: u32 = 128;
const IS_ANYWHERE_NEAR: u32 = 256;

/// What most maps say.
const USUAL_PAUSE: f64 = 5.0;
const USUAL_RADIUS: f64 = 256.0;
/// Places that are tried around a maker that does not name one.
const TRIES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Far {
    Nearest,
    Farthest,
}
keep!(
    enum Far {
        Nearest,
        Farthest,
    }
);

pub struct Spawner {
    flags: u32,
    is_on: bool,
    /// How many it can still create, `None` without a limit.
    left: Option<i64>,
    /// How many of them can live at once.
    most_alive: usize,
    /// In steps.
    pause: u64,
    radius: f64,
    /// Name of the places where they appear.
    destination: String,
    /// Which of them: one that the player does not see or sees, and the nearest or the farthest one. Otherwise any.
    sight: Option<bool>,
    distance: Option<Far>,
    /// Places where somebody has just appeared, and until when they rest.
    /// shortcut: another maker with the same places does not know of that. Keep it at the place when a map
    /// has two such makers at work at once.
    resting: Vec<(Id, u64)>,
    next: u64,
    /// Signals to create one that have not been followed yet, and whether around the place.
    asked: Vec<bool>,
    alive: Vec<Id>,
    /// Only if it makes antlions.
    pub(super) nest: Option<Nest>,
}
keep!(struct Spawner {
    flags, is_on, left, most_alive, pause, radius, destination, sight, distance, resting, next, asked, alive, nest,
});

impl Spawner {
    pub fn new(entity: &Entity) -> Self {
        let flags = entity.flags();
        let count = |key: &str| entity.number(key).map_or(1, |count| count as i64);
        let pause = entity.number("SpawnFrequency").unwrap_or(USUAL_PAUSE);
        let is_nest = entity.name("classname") == MAKER;
        let nest = is_nest.then(|| Nest::new(entity));
        let pool = nest.as_ref().and_then(|(_, begins)| *begins);
        Self {
            flags,
            is_on: !entity.is_on("StartDisabled"),
            left: pool.or((flags & HAS_NO_LIMIT == 0).then(|| count("MaxNPCCount"))),
            most_alive: count("MaxLiveChildren").clamp(0, MOST_ENEMIES as i64) as usize,
            pause: steps(pause.max(0.0)).max(1),
            radius: entity.number("Radius").unwrap_or(USUAL_RADIUS),
            destination: entity.name("DestinationGroup"),
            sight: match entity.number("CriterionVisibility") {
                Some(0.0) => Some(true),
                Some(1.0) => Some(false),
                _ => None,
            },
            distance: match entity.number("CriterionDistance") {
                Some(0.0) => Some(Far::Nearest),
                Some(1.0) => Some(Far::Farthest),
                _ => None,
            },
            resting: Vec::new(),
            next: 0,
            asked: Vec::new(),
            alive: Vec::new(),
            nest: nest.map(|(nest, _)| nest),
        }
    }

    pub fn tell(&mut self, input: &str, parameter: &str, now: u64) -> bool {
        if let Some(nest) = &mut self.nest {
            if nest.tell(input, parameter, now) {
                return true;
            }
            if input == "setspawnfrequency" {
                if let Some(pause) = number(parameter) {
                    self.pause = steps(pause.max(0.0)).max(1);
                    self.next = self.next.min(now + self.pause);
                }
                return true;
            }
        }
        let given = number(parameter).map(|number| number as i64);
        match input {
            "spawn" | "spawnnpcinradius" => {
                // More than there can ever be do not wait.
                if self.asked.len() < MOST_ENEMIES {
                    self.asked.push(input != "spawn");
                }
            }
            // Only the map text says how large a pool is.
            "addmaxchildren" | "setmaxchildren"
                if self.nest.as_ref().is_some_and(Nest::has_pool) => {}
            "addmaxchildren" => {
                if let (Some(left), Some(more)) = (&mut self.left, given) {
                    *left = left.saturating_add(more);
                }
            }
            "setmaxchildren" => {
                if let (Some(left), Some(count)) = (&mut self.left, given) {
                    *left = count;
                }
            }
            "setmaxlivechildren" => {
                if let Some(count) = given {
                    self.most_alive = count.clamp(0, MOST_ENEMIES as i64) as usize;
                }
            }
            "changedestinationgroup" => self.destination = parameter.trim().to_ascii_lowercase(),
            _ => return crate::logic::switch(&mut self.is_on, input),
        }
        true
    }
}

impl Game {
    pub(crate) fn run_maker(&mut self, id: Id, maker: &mut Spawner, player: &Player) {
        if let Some(nest) = &mut maker.nest {
            nest.fill(&mut maker.left, self.now);
        }
        let before = maker.alive.len();
        maker
            .alive
            .retain(|child| self.people.contains(child) || self.rollers.contains_key(child));
        if before > 0 && maker.alive.is_empty() {
            self.fire(id, "OnAllLiveChildrenDead", "", id);
            if maker.left == Some(0) {
                self.fire(id, "OnAllSpawnedDead", "", id);
            }
        }
        // 0 sets no limit (`docs/behaviour/map-logic.md`, 3.9).
        let has_room = maker.most_alive == 0 || maker.alive.len() < maker.most_alive;
        let can_make = maker.left.is_none_or(|left| left > 0) && has_room;
        if !can_make {
            // Whoever asks for more than there are or can live gets nothing, also later.
            maker.asked.clear();
            return;
        }
        if self.now < maker.next || !(maker.is_on || !maker.asked.is_empty()) {
            return;
        }
        let is_around = maker.asked.first().copied().unwrap_or_default();
        // If there is no room now, it tries again later.
        maker.next = self.now + maker.pause;
        let Some(child) = self.create_somebody(id, maker, is_around, player) else {
            return;
        };
        if !maker.asked.is_empty() {
            maker.asked.remove(0);
            if !maker.asked.is_empty() {
                // Several signals mean several of them at once.
                maker.next = self.now;
            }
        }
        maker.alive.push(child);
        self.let_place_rest(maker, child);
        self.fire(id, "OnSpawnNPC", "", child);
        if let Some(left) = &mut maker.left {
            *left -= 1;
            if *left <= 0 {
                self.fire(id, "OnAllSpawned", "", id);
            }
        }
    }

    /// `ReuseDelay`: for so long nobody appears again where this one has.
    fn let_place_rest(&self, maker: &mut Spawner, child: Id) {
        maker.resting.retain(|(_, until)| self.now < *until);
        let place = self.objects[&child].place.translation;
        let far = |id: &Id| self.objects[id].place.translation.distance(place);
        let points = self.find(&maker.destination);
        let nearest = points.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        if let Some(point) = nearest.copied() {
            let rests = self.entities[self.objects[&point].entity].number("ReuseDelay");
            let until = self.now + steps(rests.unwrap_or_default().max(0.0));
            maker.resting.push((point, until));
        }
    }

    fn create_somebody(
        &mut self,
        id: Id,
        maker: &Spawner,
        is_around: bool,
        player: &Player,
    ) -> Option<Id> {
        let entities = self.entities.clone();
        let number = sample_of(self.objects[&id].entity, &entities)?;
        let breed = breed(&entities[number].name("classname"));
        let enemies = self
            .people
            .iter()
            .filter_map(|id| match &self.objects[id].kind {
                Kind::Enemy(enemy) => Some(enemy.is_made),
                _ => None,
            });
        let enemies: Vec<_> = enemies.collect();
        let made = enemies.iter().filter(|is_made| **is_made).count();
        let count = breed.map_or(maker.alive.len(), |_| enemies.len());
        if count >= MOST_ENEMIES || breed.is_some() && made >= MOST_MADE {
            return None;
        }
        // People who are no enemies are all alike, and their places are those of their feet.
        let body = breed.map_or(WALKER, |breed| breed.body);
        let below = breed.map_or(0.0, |breed| breed.below);
        let own = self.objects[&id].place;
        let mut places = Vec::new();
        if !maker.destination.is_empty() {
            let is_resting =
                |id: &Id| (maker.resting.iter()).any(|(own, until)| own == id && self.now < *until);
            let named = self.find(&maker.destination).into_iter();
            let named = named.filter(|id| !is_resting(id));
            places.extend(named.map(|id| self.objects[&id].place));
            // Not always the same one.
            let first = (self.random() * places.len() as f64) as usize;
            places.rotate_left(first);
            let is_seen = |place: &DAffine3| self.is_watched(place.translation, player);
            places.retain(|place| maker.sight.is_none_or(|wanted| is_seen(place) == wanted));
            let far = |place: &DAffine3| place.translation.distance(player.feet());
            match maker.distance {
                Some(Far::Nearest) => places.sort_by(|a, b| far(a).total_cmp(&far(b))),
                Some(Far::Farthest) => places.sort_by(|a, b| far(b).total_cmp(&far(a))),
                None => {}
            }
        } else if let Some(nest) = &maker.nest {
            places = self.holes(id, nest, player);
        } else if is_around || maker.flags & IS_ANYWHERE_NEAR != 0 {
            for _ in 0..TRIES {
                let angle = self.random() * std::f64::consts::TAU;
                let distance = self.random().sqrt() * maker.radius;
                let aside = DVec3::new(angle.cos(), angle.sin(), 0.0) * distance;
                let mut place = own;
                place.translation += aside;
                if self.world.is_open(own.translation, place.translation) {
                    places.push(place);
                }
            }
        } else {
            places.push(own);
        }
        // Its makers stand on the ground.
        let above = self.point_above(own.translation);
        let above = above.filter(|_| breed.is_some_and(|breed| breed.class == STRIDER));
        let above = above.map(|point| DAffine3 {
            translation: point,
            ..own
        });
        // Those of the map are good as they are, also between walls.
        let is_hole = maker.nest.as_ref().is_some_and(Nest::is_at_points);
        let place = places.into_iter().find_map(|mut place| {
            if is_hole {
                let floor = self.without_people(|game| game.floor_at(place.translation));
                place.translation = floor.unwrap_or(place.translation) + DVec3::Z * below;
                return Some(place);
            }
            let feet = breed.map_or(place.translation, |breed| breed.feet(place.translation));
            let raised = feet + DVec3::Z * f64::from(RISE);
            let feet = self
                .room_near(body, feet)
                .or_else(|| self.room_near(body, raised))
                // Something can be in the way where the map has him, but not on the floor below, where he will stand.
                .or_else(|| self.room_near(body, self.floor_at(feet)?))
                .or_else(|| {
                    // Only somebody who stands there is a reason to wait, no wall is.
                    let is_taken = self.without_people(|game| {
                        let near = game.room_near(body, feet);
                        near.or_else(|| game.room_near(body, raised)).is_some()
                    });
                    (!is_taken).then_some(feet)
                })?;
            place.translation = feet + DVec3::Z * below;
            let room = box_of_body(body, feet);
            let is_free = !do_touch(room, box_of_body(player.body(), player.feet()), 0.0);
            let is_hidden = maker.flags & WAITS_FOR_NO_LOOK == 0 || !self.is_watched(feet, player);
            (is_free && is_hidden).then_some(place)
        });
        let child = self.create(number, &entities[number], above.or(place)?);
        self.settle(&[child]);
        self.put_down(&[child]);
        let leaves_nothing = maker.flags & LEAVE_NO_CORPSE != 0;
        self.with_kind(child, |_, kind| {
            if let Kind::Enemy(enemy) = kind {
                enemy.is_made = true;
                enemy.flags |= if leaves_nothing {
                    super::LEAVES_NO_CORPSE
                } else {
                    0
                };
            }
        });
        self.hide_below(child, maker);
        Some(child)
    }

    /// Somebody from this sample is there now, whatever is around. `None` if there are too many already.
    pub(super) fn copy_of(&mut self, sample: usize, place: DAffine3) -> Option<Id> {
        let enemies = self.people.iter().filter(|id| self.is_enemy(**id));
        if enemies.count() >= MOST_ENEMIES {
            return None;
        }
        let entities = self.entities.clone();
        let id = self.create(sample, &entities[sample], place);
        self.settle(&[id]);
        self.with_kind(id, |_, kind| {
            if let Kind::Enemy(enemy) = kind {
                enemy.is_made = true;
            }
        });
        Some(id)
    }
}
