//! Who is whose enemy, and how enemies notice and forget. `docs/behaviour/enemies.md`, sections 2.1
//! to 2.3.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashSet};

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::{Hit, Player};
use headwater_world::keep;

use super::allies::is_grigori;
use super::numbers::*;
use super::{Enemy, Mind};
use crate::Game;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::people::yaw_of;
use crate::signals::steps;
use crate::weapons::{BULLET, PIECE};

/// The state of the map in which nobody looks for the player yet.
const PRECRIMINAL: &str = "gordon_precriminal";
/// The one in which antlions follow the player.
const ALLIED: &str = "antlion_allied";
/// Bit of `spawnflags`: it waits until the player sees it.
const WAITS_FOR_LOOK: u32 = 1;
/// Whoever wants to see a place looks no farther than this beside it, as a cosine: the picture is
/// never wider.
const LOOK: f64 = 0.5;

/// No map is larger, from one corner to the opposite one, in units.
const ACROSS_A_MAP: f64 = 60_000.0;

/// Those who do not fight each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    /// Its manhacks too.
    Police,
    Scanner,
    /// Headcrabs and zombies.
    Beast,
    Antlion,
    Barnacle,
    /// Of the player.
    Ally,
    /// Nobody fights it unless a signal wants that.
    Target,
}
keep!(
    enum Side {
        Police,
        Scanner,
        Beast,
        Antlion,
        Barnacle,
        Ally,
        Target,
    }
);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Feeling {
    Hates,
    Fears,
    Likes,
    /// It has nothing to do with it.
    Ignores,
}
keep!(
    enum Feeling {
        Hates,
        Fears,
        Likes,
        Ignores,
    }
);

/// What the map says about two of them, in place of the usual.
pub struct Relation {
    subject: Who,
    target: String,
    feeling: Feeling,
    /// The highest one counts, and of these the last one.
    rank: i64,
    /// The target feels the same for the subject.
    is_mutual: bool,
    /// It is only for those who are this near to the thing that says so when that begins to count, and
    /// who these are. `None`: for everybody.
    radius: Option<f64>,
    near: Option<BTreeSet<Id>>,
    /// The thing that says so.
    by: Id,
}
keep!(struct Relation { subject, target, feeling, rank, is_mutual, radius, near, by });

#[derive(Clone)]
enum Who {
    /// A name, the start of one and `*`, or a class. In lower case.
    Named(String),
    One(Id),
}
keep!(
    enum Who {
        Named(name),
        One(id),
    }
);

impl Relation {
    /// Whether it is only what this one feels.
    fn is_of(&self, id: Id) -> bool {
        matches!(self.subject, Who::One(one) if one == id)
    }

    /// `ai_relationship`. `None` if it says nothing that is known.
    pub fn of(entity: &Entity) -> Option<Self> {
        Some(Self {
            subject: Who::Named(entity.name("subject")),
            target: entity.name("target"),
            feeling: match entity.whole("disposition") {
                1 => Feeling::Hates,
                2 => Feeling::Fears,
                3 => Feeling::Likes,
                4 => Feeling::Ignores,
                _ => return None,
            },
            rank: entity.whole("rank"),
            is_mutual: entity.whole("reciprocal") == 1,
            radius: entity.number("radius").filter(|radius| *radius > 0.0),
            near: None,
            by: PLAYER,
        })
    }
}

/// What an enemy waits for before it does anything (2.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sleep {
    /// It is hurt, sees the player or hears a shot.
    Threat,
    /// The player can see its place, or looks at it.
    Visible,
    Look,
    /// The signal `Wake`.
    Told,
}
keep!(
    enum Sleep {
        Threat,
        Visible,
        Look,
        Told,
    }
);

impl Sleep {
    pub fn new(entity: &Entity) -> Option<Self> {
        match entity.whole("sleepstate") {
            1 => Some(Self::Threat),
            2 => Some(Self::Visible),
            3 => Some(Self::Told),
            _ if entity.flags() & WAITS_FOR_LOOK != 0 => Some(Self::Look),
            _ => None,
        }
    }
}

/// Something that the player has made heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Noise {
    Step,
    /// Of a crowbar, and of a crossbow, which is not heard as far.
    Blow,
    Bolt,
    Shot,
    Blast,
    /// Something falls that the player has sent on its way.
    Thing,
}
keep!(
    enum Noise {
        Step,
        Blow,
        Bolt,
        Shot,
        Blast,
        Thing,
    }
);

impl Noise {
    pub const ALL: [Self; 6] = [
        Self::Step,
        Self::Blow,
        Self::Bolt,
        Self::Shot,
        Self::Blast,
        Self::Thing,
    ];

    /// How far it is heard, if it is as loud as it can be.
    fn reach(self) -> f64 {
        match self {
            Self::Step | Self::Bolt | Self::Thing => STEP_REACH,
            Self::Blow => BLOW_REACH,
            Self::Shot => SHOT_REACH,
            Self::Blast => BLAST_REACH,
        }
    }
}

#[derive(Default)]
pub struct Senses {
    /// Whom it fights.
    pub foe: Option<Foe>,
    /// Somebody who is in sight, but not for long enough yet, and since when.
    glimpse: Option<(Id, u64)>,
    /// The player in sight, friend or not: since when, the last time, and whether that is known.
    player: Option<(u64, u64, bool)>,
    /// A place where somebody may be.
    pub lead: Option<Lead>,
    /// How many of the others have had their turn to be looked for.
    passed_over: usize,
    /// The step in which it looks around again, and that in which it did so last.
    pub next: u64,
    last: u64,
    /// From its squad: whom, where, and when it hears of it.
    news: Option<(Id, DVec3, u64)>,
}
keep!(struct Senses { foe, glimpse, player, lead, passed_over, next, last, news });

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: Id,
    /// Where it stood when it was seen last.
    pub place: DVec3,
    pub seen: u64,
    pub is_seen: bool,
    is_lost_from_sight: bool,
}
keep!(struct Foe { id, place, seen, is_seen, is_lost_from_sight });

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead {
    pub place: DVec3,
    /// It only looks there until this step.
    pub goes: u64,
    /// It is there, and stays until this step.
    until: Option<u64>,
    /// How many steps it did not get on.
    blocked: u64,
}
keep!(struct Lead { place, goes, until, blocked });

impl Senses {
    /// Its foe, or somebody whom it is about to notice, as long as it sees them.
    pub fn sees(&self) -> Option<Id> {
        let foe = self.foe.filter(|foe| foe.is_seen).map(|foe| foe.id);
        foe.or(self.glimpse.map(|(who, _)| who))
    }

    /// Somebody tells it of a foe at this place, and it knows that from this step on.
    pub fn hear_of(&mut self, foe: Id, place: DVec3, when: u64) {
        self.news.get_or_insert((foe, place, when));
    }

    /// Whatever it knows of others is gone.
    pub fn begin_anew(&mut self) {
        (self.foe, self.glimpse, self.player, self.news) = (None, None, None, None);
    }

    pub fn follow(&mut self, place: DVec3, goes: u64) {
        self.lead = Some(Lead {
            place,
            goes,
            until: None,
            blocked: 0,
        });
    }
}

fn is_gunship(enemy: &Enemy) -> bool {
    matches!(enemy.mind, Mind::Gunship(_))
}

impl Game {
    // Relations (2.2).

    /// `!player D_LI 9999` and more of the same: what one enemy feels.
    pub(super) fn relate(&mut self, id: Id, text: &str) {
        let words: Vec<_> = text.split_whitespace().collect();
        for words in words.chunks(3) {
            let [target, feeling, rest @ ..] = words else {
                continue;
            };
            let feeling = match &feeling.to_ascii_uppercase()[..] {
                "D_HT" => Feeling::Hates,
                "D_FR" => Feeling::Fears,
                "D_LI" => Feeling::Likes,
                "D_NU" => Feeling::Ignores,
                _ => continue,
            };
            let rank = rest.first().and_then(|rank| rank.parse().ok());
            let target = target.to_ascii_lowercase();
            self.feel_for(id, target, feeling, rank.unwrap_or_default());
        }
    }

    /// Only the last one of the same rank would count: it takes the place of the one before.
    fn feel_for(&mut self, id: Id, target: String, feeling: Feeling, rank: i64) {
        self.relations
            .retain(|own| !own.is_of(id) || own.target != target || own.rank != rank);
        self.relations.push(Relation {
            subject: Who::One(id),
            target,
            feeling,
            rank,
            is_mutual: false,
            radius: None,
            near: None,
            by: id,
        });
    }

    /// Somebody is dead or gone.
    pub(crate) fn forget_relations_of(&mut self, id: Id) {
        self.relations.retain(|own| !own.is_of(id));
    }

    /// An `ai_relationship` begins to count.
    pub(crate) fn apply_relation(&mut self, id: Id, own: &Relation) {
        self.revert_relation(id);
        let place = self.objects[&id].place.translation;
        let near = own.radius.map(|radius| {
            let people = self.people.iter().copied();
            let near =
                people.filter(|who| self.objects[who].place.translation.distance(place) < radius);
            near.collect::<BTreeSet<_>>()
        });
        let mut add = |subject: Who, target: String| {
            self.relations.push(Relation {
                subject,
                target,
                near: near.clone(),
                by: id,
                ..*own
            });
        };
        add(own.subject.clone(), own.target.clone());
        if let (true, Who::Named(subject)) = (own.is_mutual, &own.subject) {
            add(Who::Named(own.target.clone()), subject.clone());
        }
    }

    pub(crate) fn revert_relation(&mut self, id: Id) {
        self.relations.retain(|own| own.by != id);
    }

    fn is_called(&self, id: Id, name: &str) -> bool {
        let Some(object) = self.objects.get(&id) else {
            return false;
        };
        match name.strip_suffix('*') {
            _ if name == "!player" => id == PLAYER,
            Some(start) => {
                let is_named = object.name.starts_with(start) && !object.name.is_empty();
                // Names count first, and only if nobody has one like that a class does (`map-logic.md`).
                let mut names = self.names.range((start.to_owned(), 0)..);
                let has_any = names
                    .next()
                    .is_some_and(|(name, _)| name.starts_with(start));
                is_named || !has_any && object.class.starts_with(start)
            }
            None => object.class == name || object.name == name && !name.is_empty(),
        }
    }

    /// What the map has told somebody to feel for somebody else.
    fn told_of(&self, id: Id, whom: Id) -> Option<&Relation> {
        let is_meant = |own: &&Relation| {
            let is_subject = match &own.subject {
                Who::Named(name) => self.is_called(id, name),
                Who::One(one) => *one == id,
            };
            let is_near = own.near.as_ref().is_none_or(|near| near.contains(&id));
            is_subject && is_near && self.is_called(whom, &own.target)
        };
        // Of those with the same rank the last one is found.
        let told = self.relations.iter().filter(is_meant);
        told.max_by_key(|own| own.rank)
    }

    /// What the map has told somebody to feel, if anything.
    pub(super) fn feels_as_told(&self, id: Id, whom: Id) -> Option<Feeling> {
        self.told_of(id, whom).map(|told| told.feeling)
    }

    /// Whether the map has told somebody to leave another one alone.
    pub(super) fn spares(&self, id: Id, whom: Id) -> bool {
        let told = self.told_of(id, whom);
        told.is_some_and(|own| own.feeling != Feeling::Hates)
    }

    /// Of several foes the one with the highest rank counts most, however far away that is (2.3).
    fn rank_of(&self, id: Id, whom: Id) -> i64 {
        self.told_of(id, whom).map_or(0, |told| told.rank)
    }

    /// What somebody feels for somebody else.
    pub(super) fn feels(&self, id: Id, breed: &super::Breed, whom: Id) -> Feeling {
        // Friends leave turrets to the player (15.4).
        if breed.side == Side::Ally && self.turrets.contains_key(&whom) {
            return Feeling::Ignores;
        }
        if let Some(told) = self.told_of(id, whom) {
            return told.feeling;
        }
        let other = if whom == PLAYER {
            None
        } else {
            match self.objects.get(&whom).and_then(Self::breed_of) {
                Some(other) => Some(other.side),
                None => return Feeling::Ignores,
            }
        };
        use Side::{Ally, Antlion, Barnacle, Beast, Police, Scanner};
        match (breed.side, other) {
            (Scanner, _) | (_, Some(Side::Target)) => Feeling::Ignores,
            (Police, None) if self.is_innocent() => Feeling::Ignores,
            (Ally, None | Some(Ally)) | (Antlion, Some(Antlion)) => Feeling::Likes,
            // Not their guard: on `d2_prison_03` the friends of the player come when he has killed it.
            (Antlion, None)
                if self.are_antlions_friends() && breed.class != super::guard::CLASS =>
            {
                Feeling::Likes
            }
            (_, None) => Feeling::Hates,
            (Police, Some(Police | Scanner)) | (Beast | Barnacle, Some(Beast | Barnacle)) => {
                Feeling::Likes
            }
            _ => Feeling::Hates,
        }
    }

    /// Whether antlions follow the player and leave him alone.
    pub(super) fn are_antlions_friends(&self) -> bool {
        self.globals.get(ALLIED) == Some(&true)
    }

    pub(crate) fn hates(&self, id: Id, enemy: &Enemy, whom: Id) -> bool {
        if let Mind::Finder(gaze) = &enemy.mind {
            return self.eyes_hate(id, enemy, gaze, whom);
        }
        self.feels(id, enemy.breed, whom) == Feeling::Hates
    }

    /// Whether the police does not look for the player yet. In the suit nobody is innocent.
    pub(crate) fn is_innocent(&self) -> bool {
        self.globals.get(PRECRIMINAL) == Some(&true) && !self.kit.has_suit
    }

    // Sight.

    /// Whether nothing that stops a bullet is between two points. People and enemies do not count.
    pub(crate) fn is_clear(&self, from: DVec3, to: DVec3) -> bool {
        self.is_way_clear(from, to, |hit| self.is_wall(hit, &self.sieves))
    }

    /// Whether one point can be seen from the other: also through glass.
    pub(crate) fn is_visible(&self, from: DVec3, to: DVec3) -> bool {
        self.is_way_clear(from, to, |hit| self.is_wall(hit, &self.panes))
    }

    /// The same for bullets that shall break what is in between.
    pub(super) fn is_clear_for_bullets(&self, from: DVec3, to: DVec3) -> bool {
        let breaks = |hit: &Hit| {
            let owner = hit.mover.and_then(|mover| self.of_mover(mover));
            owner.is_some_and(|id| self.toughness(id).is_some())
        };
        self.is_way_clear(from, to, |hit| {
            self.is_wall(hit, &self.sieves) && !breaks(hit)
        })
    }

    /// The same for the look of the player at something that a scene waits for: people and things in
    /// between do not count, but doors do.
    pub(crate) fn is_in_view(&self, from: DVec3, to: DVec3) -> bool {
        self.is_way_clear(from, to, |hit| {
            let is_wall = |id: Id| matches!(self.objects[&id].kind, Kind::Door(_) | Kind::Brush(_));
            match hit.mover {
                None => !self.panes.contains(&(None, hit.piece)),
                Some(mover) => self.of_mover(mover).is_some_and(is_wall),
            }
        })
    }

    fn is_way_clear(&self, from: DVec3, to: DVec3, stops: impl Fn(&Hit) -> bool) -> bool {
        let way = to - from;
        // Damaged files put things so far away that there would be no end of it.
        if way.length() > ACROSS_A_MAP {
            return false;
        }
        let pieces = (way.length() / PIECE).ceil().max(1.0);
        let step = way / pieces;
        let start = from - DVec3::Z * BULLET.height / 2.0;
        (0..pieces as usize).all(|n| {
            let from = start + step * n as f64;
            // Mostly nothing is there at all.
            self.world.sweep(BULLET, from, step).is_none()
                || !self.world.all_on_way(BULLET, from, step).iter().any(&stops)
        })
    }

    /// Whether this thing of the collision world is a person or an enemy.
    pub(crate) fn is_somebody(&self, mover: Option<usize>) -> bool {
        let id = mover.and_then(|mover| self.of_mover(mover));
        id.is_some_and(|id| self.people.contains(&id))
    }

    /// Whether something counts that is in between, if these pieces do not.
    fn is_wall(&self, hit: &Hit, open: &HashSet<(Option<usize>, usize)>) -> bool {
        let owner = hit.mover.map(|mover| self.of_mover(mover));
        match owner {
            None => !open.contains(&(None, hit.piece)),
            Some(Some(id)) if self.people.contains(&id) => false,
            // Three legs and a barrel hide nobody, nor themselves.
            Some(Some(id)) if self.turrets.contains_key(&id) => false,
            // Whoever sits in a boat looks over its edge.
            Some(Some(id)) if self.ridden() == Some(id) => false,
            Some(owner) => {
                let entity = owner.map(|id| self.objects[&id].entity);
                !open.contains(&(entity, hit.piece))
            }
        }
    }

    /// Whether the player looks at a place.
    pub(crate) fn is_watched(&self, place: DVec3, player: &Player) -> bool {
        let ahead = crate::hands::ahead(self.look);
        let place = place + DVec3::Z * 8.0;
        let way = place - player.eyes();
        way.normalize_or_zero().dot(ahead) > LOOK && self.is_visible(player.eyes(), place)
    }

    pub(super) fn eyes_of(&self, id: Id, enemy: &Enemy) -> DVec3 {
        if matches!(enemy.mind, Mind::Dropship(_)) {
            // Beside its gun, for its container is in the way of all others.
            return self.objects[&id]
                .place
                .transform_point3(super::dropship::EYES);
        }
        let height = if enemy.is_low {
            LOW_EYES
        } else {
            enemy.breed.eyes
        };
        self.objects[&id].place.translation + DVec3::Z * height
    }

    /// Whether an enemy sees somebody with these eyes and this chest: near enough, not behind it,
    /// and with nothing in between.
    pub(super) fn sees(&self, id: Id, enemy: &Enemy, eyes: DVec3, chest: DVec3) -> bool {
        let own = self.eyes_of(id, enemy);
        let way = eyes - own;
        if let Mind::Finder(gaze) = &enemy.mind {
            let ahead = self.objects[&id].place.transform_vector3(DVec3::X);
            let is_open = || self.is_visible(own, eyes) || self.is_visible(own, chest);
            let caught = gaze.catches(way, ahead);
            return caught.is_some_and(|is_blocked| !is_blocked || is_open());
        }
        let is_strider = matches!(enemy.mind, Mind::Strider(_));
        let flies = is_strider || matches!(enemy.mind, Mind::Helicopter(_) | Mind::Gunship(_));
        let is_driver = matches!(enemy.mind, Mind::Driver(_));
        let mount = super::turrets::Mount::of(enemy.breed.class);
        let sight = match () {
            () if Self::is_sniper(enemy) => SNIPER_SEES,
            () if is_driver => super::drivers::sight(enemy.flags),
            () if mount.is_some() => super::turrets::SEES,
            () if is_gunship(enemy) => super::gunship::RANGE,
            () if is_strider => super::strider::RANGE,
            () if flies => super::helicopter::RANGE,
            () => SIGHT,
        };
        if way.length() > sight {
            return false;
        }
        let yaw = yaw_of(&self.objects[&id].place).to_radians();
        let ahead = DVec3::new(yaw.cos(), yaw.sin(), 0.0);
        let angle = mount.map_or(SIGHT_ANGLE, |mount| mount.turns()[0]);
        let is_ahead = way.normalize_or_zero().dot(ahead) >= angle.to_radians().cos();
        // Our choice: Grigori notices whoever comes from behind as well.
        let is_beside = is_grigori(enemy) && way.length() < RETREATS_FROM;
        (is_ahead || is_beside || flies || is_driver)
            && (self.is_visible(own, eyes) || self.is_visible(own, chest))
    }

    /// Whether the player can be seen by this enemy.
    fn sees_player(&self, id: Id, enemy: &Enemy, player: &Player) -> bool {
        let chest = player.feet() + DVec3::Z * player.body().height / 2.0;
        // Whoever flies is not in the game.
        !player.is_flying() && !self.is_dead() && self.sees(id, enemy, player.eyes(), chest)
    }

    /// Living enemies that this one fights and sees, with their distances.
    fn others_in_sight(&self, id: Id, enemy: &mut Enemy) -> Vec<(f64, Id)> {
        let own = self.eyes_of(id, enemy);
        let foe = enemy.senses.foe.map(|foe| foe.id);
        let turrets = self.turrets.keys().filter(|own| self.is_turret_up(**own));
        let others = self.people.iter().chain(&self.targets).chain(turrets);
        let others = others.filter(|other| **other != id);
        let others = others.filter_map(|other| {
            let object = &self.objects[other];
            // Those who are hidden are below the ground.
            let breed = Self::breed_of(object).filter(|_| object.is_visible)?;
            let place = object.place.translation;
            let distance = own.distance(place);
            let sight = match &enemy.mind {
                Mind::Gunship(_) => super::gunship::RANGE,
                Mind::Finder(gaze) => gaze.most(),
                _ => SIGHT,
            };
            let is_foe = distance < sight && self.hates(id, enemy, *other);
            let eyes = place + DVec3::Z * breed.eyes;
            let chest = breed.feet(place) + DVec3::Z * breed.body.height / 2.0;
            is_foe.then_some((distance, *other, eyes, chest))
        });
        let mut others: Vec<_> = others.collect();
        others.sort_by(|a, b| a.0.total_cmp(&b.0));
        others.sort_by_cached_key(|own| Reverse(self.rank_of(id, own.1)));
        let sees = |other: &&(f64, Id, DVec3, DVec3)| self.sees(id, enemy, other.2, other.3);
        // The first one that it sees is enough, and its foe.
        let from = enemy.senses.passed_over;
        let turn = others.iter().skip(from).take(LOOKS_FOR);
        let mut seen: Vec<_> = Vec::from_iter(turn.clone().find(sees));
        let has_foe = seen.iter().any(|own| Some(own.1) == foe);
        if !has_foe {
            seen.extend(others.iter().find(|own| Some(own.1) == foe).filter(sees));
        }
        let next = from + LOOKS_FOR;
        let next = match foe {
            // Whoever is in sight has to stay there for a moment to be noticed.
            None if !seen.is_empty() => from,
            _ if !seen.is_empty() || next >= others.len() => 0,
            _ => next,
        };
        let seen = seen.iter().map(|own| (own.0, own.1)).collect();
        enemy.senses.passed_over = next;
        seen
    }

    // Noticing (2.3).

    /// The player makes a noise here.
    pub(crate) fn make_noise(&mut self, noise: Noise, place: DVec3) {
        self.make_low_noise(noise, place, 1.0);
    }

    /// The same for one that is only so loud, up to 1.
    pub(crate) fn make_low_noise(&mut self, noise: Noise, place: DVec3, share: f64) {
        let reach = noise.reach() * share;
        // Until everybody has listened the loudest one counts.
        let counts = |(step, _, last)| last > reach && self.now < step + steps(LOOKS_EVERY);
        if !self.noises[noise as usize].is_some_and(counts) {
            self.noises[noise as usize] = Some((self.now, place, reach));
        }
    }

    /// Whether it still sleeps.
    pub(super) fn is_asleep(&mut self, id: Id, enemy: &mut Enemy, player: &Player) -> bool {
        let Some(sleep) = enemy.sleep else {
            return false;
        };
        if self.now < enemy.senses.next {
            return true;
        }
        let place = self.eyes_of(id, enemy);
        let is_far = place.distance(player.eyes()) > FAR;
        let wakes = match sleep {
            _ if player.is_flying() => false,
            Sleep::Threat => {
                self.sees_player(id, enemy, player)
                    || self.noises[Noise::Shot as usize].is_some_and(|(step, from, _)| {
                        step > enemy.senses.last && from.distance(place) < SHOT_REACH
                    })
            }
            Sleep::Visible => !is_far && self.is_visible(player.eyes(), place),
            Sleep::Look => !is_far && self.is_watched(place, player),
            Sleep::Told => false,
        };
        enemy.senses.last = self.now;
        enemy.senses.next = self.now + steps(LOOKS_SELDOM);
        if wakes {
            self.wake(id, enemy);
        }
        !wakes
    }

    pub(super) fn wake(&mut self, id: Id, enemy: &mut Enemy) {
        if enemy.sleep.take().is_none() {
            return;
        }
        enemy.senses.next = self.now;
        self.fire(id, "OnWake", "", id);
        let entities = self.entities.clone();
        let entity = &entities[self.objects[&id].entity];
        let radius = entity.number("wakeradius").unwrap_or_default();
        let wakes_squad = entity.is_on("wakesquad");
        let place = self.objects[&id].place.translation;
        if radius <= 0.0 && !wakes_squad {
            return;
        }
        for other in self.people.clone() {
            let distance = self.objects[&other].place.translation.distance(place);
            self.with_kind(other, |game, kind| {
                if let Kind::Enemy(own) = kind {
                    let is_mate = wakes_squad && !own.squad.is_empty() && own.squad == enemy.squad;
                    if distance < radius || is_mate {
                        game.wake(other, own);
                    }
                }
            });
        }
    }

    /// Looks around and listens, if it is time for that.
    pub(super) fn sense(&mut self, id: Id, enemy: &mut Enemy, player: &Player) {
        // The map can take somebody away at any time, also between two looks.
        let is_finder = matches!(enemy.mind, Mind::Finder(_));
        let is_gone = |foe: &mut Foe| !is_finder && !self.objects.contains_key(&foe.id);
        enemy.senses.foe.take_if(is_gone);
        if self.now < enemy.senses.next || enemy.breed.side == Side::Barnacle {
            return;
        }
        let feels = match &enemy.mind {
            Mind::Antlion(lion) if lion.is_below() => return,
            Mind::Guard(guard) if guard.is_below() || guard.is_dying() => return,
            Mind::Antlion(lion) => Some(lion.reach()),
            Mind::Guard(_) => Some(super::guard::FEELS),
            _ => None,
        };
        let own = self.eyes_of(id, enemy);
        let is_far = own.distance(player.eyes()) > FAR;
        let pause = if is_far { LOOKS_SELDOM } else { LOOKS_EVERY };
        let last = std::mem::replace(&mut enemy.senses.last, self.now);
        enemy.senses.next = self.now + steps(pause);

        let hates_player = self.hates(id, enemy, PLAYER);
        if matches!(&enemy.mind, Mind::Headcrab(crab) if crab.is_buried()) {
            // From below the ground it hears steps and nothing else.
            self.listen(id, enemy, last, hates_player, &[Noise::Step]);
            return;
        }
        let is_blind = enemy.flags & super::IS_BLIND != 0;
        let sees_player = if let Some(reach) = feels {
            self.feels_player(id, player, reach)
        } else {
            !is_blind && self.sees_player(id, enemy, player)
        };
        let passes = match &mut enemy.mind {
            Mind::Finder(gaze) => self.has_free_pass(gaze, sees_player, player.feet()),
            _ => false,
        };
        let sees_player = sees_player && !passes;
        self.watch_player(id, enemy, sees_player && (hates_player || !is_finder));
        let mut seen = if let Some(reach) = feels {
            self.feels_others(id, enemy, reach)
        } else if is_blind {
            Vec::new()
        } else {
            self.others_in_sight(id, enemy)
        };
        if sees_player && hates_player {
            let distance = own.distance(player.eyes());
            // For a sniper nobody else counts then.
            let share = if Self::is_sniper(enemy) { 0.0 } else { 1.0 };
            seen.push((distance * share, PLAYER));
        }
        self.listen(id, enemy, last, hates_player, &Noise::ALL);
        self.think_of_foe(id, enemy, &seen, player);
        let news = enemy.senses.news.take_if(|(.., when)| *when <= self.now);
        if let Some((foe, place, _)) = news
            && enemy.senses.foe.is_none()
            && self.is_foe_there(id, enemy, foe)
        {
            self.find_foe(id, enemy, foe, place, false);
        }
        let is_companion = |who: Id| {
            let own = self.objects.get(&who).filter(|_| who != PLAYER);
            let breed = own.and_then(Self::breed_of);
            breed.is_some_and(|breed| breed.class == "npc_monk")
        };
        let known = enemy.senses.foe.filter(|foe| foe.id == PLAYER);
        let known = known.filter(|foe| self.now < foe.seen + steps(LOOKS_FOR_PLAYER));
        let to_player = if sees_player && hates_player {
            Some(own.distance(player.eyes()))
        } else {
            known.map(|foe| own.distance(foe.place))
        };
        let counts = |(far, who): &&(f64, Id)| {
            !is_companion(*who)
                || self.rank_of(id, *who) > self.rank_of(id, PLAYER)
                || to_player.is_none_or(|player| far * COMPANION_NEARER < player)
        };
        // Whoever has a foe and sees it does not look for a nearer one, only for one with a higher rank.
        let held = enemy.senses.foe.filter(|foe| foe.is_seen);
        let held = held.filter(|_| Self::holds_on(enemy));
        let held = held.map(|foe| self.rank_of(id, foe.id));
        let ranked = seen.iter().filter(counts);
        let ranked = ranked.map(|(far, who)| (self.rank_of(id, *who), (*far, *who)));
        let ranked = ranked.filter(|(rank, _)| held.is_none_or(|held| *rank > held));
        let nearest =
            ranked.min_by(|(a, one), (b, other)| b.cmp(a).then(one.0.total_cmp(&other.0)));
        let nearest = nearest.map(|(_, own)| own);
        let Some((_, best)) = nearest else {
            enemy.senses.glimpse = None;
            return;
        };
        let known = enemy.senses.foe.map(|foe| foe.id);
        if known.is_none() && is_grigori(enemy) {
            // Our choice: the next one can be beside him already.
            let place = self.feet_of(best, player);
            self.find_foe(id, enemy, best, place, true);
            return;
        }
        match enemy.senses.glimpse {
            _ if known == Some(best) => enemy.senses.glimpse = None,
            Some((who, since)) if who == best => {
                if self.now >= since + steps(NOTICES_AFTER) {
                    let place = self.feet_of(best, player);
                    self.find_foe(id, enemy, best, place, true);
                }
            }
            _ => enemy.senses.glimpse = Some((best, self.now)),
        }
    }

    /// Whether it keeps its foe while it sees that. Grigori helps where the need is greatest, and a sniper prefers
    /// the player.
    fn holds_on(enemy: &Enemy) -> bool {
        !is_grigori(enemy) && !Self::is_sniper(enemy)
    }

    pub(super) fn feet_of(&self, who: Id, player: &Player) -> DVec3 {
        if who == PLAYER {
            player.feet()
        } else {
            self.objects[&who].place.translation
        }
    }

    /// Tells the map that somebody has seen the player, friend or not.
    fn watch_player(&mut self, id: Id, enemy: &mut Enemy, is_seen: bool) {
        let now = self.now;
        let mut is_found = false;
        match &mut enemy.senses.player {
            None if is_seen => enemy.senses.player = Some((now, now, false)),
            Some((since, last, is_known)) => {
                if is_seen {
                    *last = now;
                    if !*is_known && now >= *since + steps(NOTICES_AFTER) {
                        *is_known = true;
                        is_found = true;
                    }
                } else if !*is_known {
                    enemy.senses.player = None;
                } else if now >= *last + steps(FORGETS_AFTER) {
                    enemy.senses.player = None;
                    self.fire(id, "OnLostPlayer", "", PLAYER);
                }
            }
            None => {}
        }
        if is_found {
            self.fire(id, "OnFoundPlayer", "", PLAYER);
            // Whomever hidden eyes name then, their squad hears of the player: the map may take them away now.
            if matches!(enemy.mind, Mind::Finder(_)) {
                self.tell_squad(&enemy.squad, PLAYER, self.player_feet);
            }
        }
    }

    fn listen(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        last: u64,
        hates_player: bool,
        noises: &[Noise],
    ) {
        let own = self.eyes_of(id, enemy);
        for &noise in noises {
            let Some((step, place, reach)) = self.noises[noise as usize] else {
                continue;
            };
            let output = match noise {
                Noise::Step => Some("OnHearPlayer"),
                Noise::Thing => None,
                _ => Some("OnHearCombat"),
            };
            let knows_more = enemy.senses.foe.is_some();
            if step <= last || own.distance(place) > reach || knows_more {
                continue;
            }
            // One who already goes there hears nothing new.
            if let Some(output) = output
                && enemy.senses.lead.is_none()
            {
                self.fire(id, output, "", PLAYER);
            }
            if hates_player {
                let goes = enemy.senses.lead.map(|lead| lead.goes);
                let goes = goes.unwrap_or(self.now + steps(LISTENS));
                enemy.senses.follow(place, goes);
            }
        }
    }

    /// Whether somebody still is there to be fought.
    pub(super) fn is_foe_there(&self, id: Id, enemy: &Enemy, foe: Id) -> bool {
        let is_there = if foe == PLAYER {
            !self.is_dead()
        } else {
            self.can_be_fought(foe)
        };
        is_there && self.hates(id, enemy, foe)
    }

    fn think_of_foe(&mut self, id: Id, enemy: &mut Enemy, seen: &[(f64, Id)], player: &Player) {
        let Some(mut foe) = enemy.senses.foe else {
            return;
        };
        if !self.is_foe_there(id, enemy, foe.id) {
            enemy.senses.foe = None;
            // Somebody else is found next, or nobody is left.
            if matches!(enemy.mind, Mind::Finder(_)) && seen.is_empty() {
                self.fire(id, "OnLostEnemy", "", foe.id);
            }
            return;
        }
        foe.is_seen = seen.iter().any(|(_, who)| *who == foe.id);
        if foe.is_seen {
            foe.seen = self.now;
            foe.is_lost_from_sight = false;
            foe.place = self.feet_of(foe.id, player);
        }
        let passed = self.now - foe.seen;
        if passed >= steps(LOST_FROM_SIGHT) && !foe.is_lost_from_sight {
            foe.is_lost_from_sight = true;
            self.fire(id, "OnLostEnemyLOS", "", foe.id);
        }
        enemy.senses.foe = Some(foe);
        let forgets = match &enemy.mind {
            Mind::Police(officer) => officer.manner.forgets,
            _ => FORGETS_AFTER,
        };
        if passed >= steps(forgets) {
            self.fire(id, "OnLostEnemy", "", foe.id);
            enemy.senses.foe = None;
            enemy.senses.follow(foe.place, self.now);
        }
    }

    /// It knows once more where somebody is, if that one still lives.
    pub(super) fn find_again(&mut self, id: Id, enemy: &mut Enemy, foe: Id, player: &Player) {
        if self.is_foe_there(id, enemy, foe) {
            let place = self.feet_of(foe, player);
            self.find_foe(id, enemy, foe, place, false);
        }
    }

    /// An enemy knows of somebody from now on. `is_seen`: it found out by itself.
    fn find_foe(&mut self, id: Id, enemy: &mut Enemy, foe: Id, place: DVec3, is_seen: bool) {
        let is_new = enemy.senses.foe.is_none();
        enemy.senses.glimpse = None;
        enemy.senses.lead = None;
        enemy.senses.foe = Some(Foe {
            id: foe,
            place,
            seen: self.now,
            is_seen,
            is_lost_from_sight: false,
        });
        if is_seen {
            self.fire(id, "OnFoundEnemy", "", foe);
        }
        if !is_new {
            return;
        }
        self.utter_one(id, enemy.breed.alert);
        if enemy.squad.is_empty() || !is_seen {
            return;
        }
        self.tell_squad(&enemy.squad, foe, place);
    }

    /// All of a squad know of somebody a moment later.
    pub(super) fn tell_squad(&mut self, squad: &str, foe: Id, place: DVec3) {
        if squad.is_empty() {
            return;
        }
        let when = self.now + steps(NEWS_TIME);
        for other in self.people.clone() {
            self.with_kind(other, |_, kind| {
                if let Kind::Enemy(own) = kind
                    && own.squad == squad
                {
                    own.senses.hear_of(foe, place, when);
                }
            });
        }
    }

    /// A script makes somebody an enemy, by this name. That is stronger than what the map says about
    /// all others like this one (2.2). People who are no enemies do not care.
    pub(crate) fn set_on(&mut self, id: Id, foe: Id, name: &str) {
        self.with_kind(id, |game, kind| {
            let Kind::Enemy(enemy) = kind else {
                return;
            };
            game.feel_for(id, name.to_owned(), Feeling::Hates, i64::MAX);
            game.wake(id, enemy);
            if let Mind::Fast(runner) = &mut enemy.mind {
                runner.set_on(foe);
            }
            let place = if foe == PLAYER {
                game.player_feet
            } else {
                game.objects[&foe].place.translation
            };
            game.find_foe(id, enemy, foe, place, false);
        });
    }

    /// Whoever is hurt knows from where, and by whom.
    pub(super) fn feel_blow(&mut self, id: Id, enemy: &mut Enemy, blow: crate::Blow) {
        let foe = enemy.senses.foe.map(|foe| foe.id);
        let is_other = Self::holds_on(enemy)
            && foe.is_some_and(|foe| {
                foe != blow.by && self.rank_of(id, blow.by) >= self.rank_of(id, foe)
            });
        let is_new = foe.is_none() || is_other && self.is_foe_there(id, enemy, blow.by);
        if !is_new || enemy.breed.side == Side::Barnacle {
            return;
        }
        let Some(from) = blow.from else {
            return;
        };
        // Bullets come from the eyes, and nobody can go there.
        let from = self.floor_at(from).unwrap_or(from);
        if self.is_foe_there(id, enemy, blow.by) {
            self.find_foe(id, enemy, blow.by, from, true);
        } else {
            enemy.senses.follow(from, self.now + steps(LISTENS));
        }
    }

    /// Where it wants to go to look for somebody. Forgets a place where it has stood for long
    /// enough. `is_blocked` tells about the last step.
    pub(super) fn follow_lead(&self, id: Id, enemy: &mut Enemy, is_blocked: bool) -> Option<Lead> {
        let lead = enemy.senses.lead.as_mut()?;
        let way = (lead.place - self.objects[&id].place.translation).truncate();
        lead.blocked = if is_blocked { lead.blocked + 1 } else { 0 };
        let is_there = way.length() < THERE || lead.blocked > steps(GIVES_UP);
        // Whoever has begun to look around ends that too.
        if is_there || lead.until.is_some() {
            let until = *lead.until.get_or_insert(self.now + steps(SEARCHES));
            if self.now >= until {
                enemy.senses.lead = None;
                return None;
            }
        }
        Some(*lead)
    }
}

impl Lead {
    /// Whether it is on its way there, and does not only look.
    pub fn is_walked(&self, now: u64) -> bool {
        self.until.is_none() && now >= self.goes
    }
}
