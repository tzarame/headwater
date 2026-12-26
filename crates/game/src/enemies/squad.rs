//! The squad of the player: who joins it, what the key for it tells its people, and how they keep up.
//! `docs/behaviour/enemies.md`, section 21, and `docs/behaviour/map-logic.md`, 3.9.1.
//!
//! Whoever is in it carries its name as that of his squad, and so all of them know of whom one of them sees.

use std::collections::BTreeMap;

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, Player, Who};
use headwater_world::enemies::ARMED_CITIZEN;
use headwater_world::keep;

use super::Enemy;
use super::allies::RUNS;
use super::numbers::*;
use super::police::Officer;
use crate::Game;
use crate::hands::ahead;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::signals::steps;

const POINT: Body = Body {
    width: 0.0,
    height: 0.0,
};
pub const MANAGER: &str = "ai_ally_manager";
pub const SQUAD: &str = "player_squad";
/// Bit of `spawnflags`: he follows no commands.
pub(super) const IS_DEAF: u32 = 1 << 20;
/// `hinttype` of the points where they wait, and of those where they cross into the next map.
const WAITS_AT: i64 = 900;
const CROSSES_AT: i64 = 902;
/// There they make way for the player, who comes nearer than [`APART`], if one is so near.
const YIELDS_AT: i64 = 950;
const YIELDS_WITHIN: f64 = 200.0;
/// He runs so far in the seconds after which he would leave.
const COMES_FROM: f64 = 3500.0;
/// Behind these one can stand as well.
const COVERS: [i64; 2] = [100, 101];
/// So many are in it at most, and from this near they join.
const MOST: usize = 5;
const JOINS_WITHIN: f64 = 300.0;
/// Two presses within so many seconds call them back.
const TWICE_WITHIN: f64 = 0.3;
/// Points so near to where they shall go are theirs, and so far they stand from each other.
const POSTS_WITHIN: f64 = 300.0;
const APART: f64 = 60.0;
/// They follow like those whom a map tells to with `formation` 0.
const FOLLOWS: [f64; 2] = [80.0, 150.0];
/// Who is farther behind than this fights on the way, and leaves after so many seconds without a way.
const BEHIND: f64 = 600.0;
const LEAVES_AFTER: f64 = 20.0;
/// From this far on those who stand follow again, and those who follow are put on the way that the player has come, so
/// far behind the player, not more often than every few seconds.
const LOST: f64 = 1000.0;
const PUT_BEHIND: f64 = 400.0;
const PUT_EVERY: f64 = 5.0;
/// Our own: how far apart the known places on that way are.
const TRACKS: f64 = 50.0;
/// Our own: the player stands who has not gone farther than the ring is wide in which they follow. They walk through
/// it in a second.
const RING: f64 = 70.0;
const STANDS_AFTER: f64 = 1.0;
/// Our own, a cosine: whoever is so far aside is not in the way. Two bodies meet at 60 units within 30 degrees.
const AHEAD: f64 = 0.85;
/// Our own: only one of them says hello if several join together, and this is longer than any of the words.
const GREETS_EVERY: f64 = 5.0;

const GREETS: [&str; 6] = [
    "npc_citizen.squad_greet01",
    "npc_citizen.squad_greet02",
    "npc_citizen.squad_greet03",
    "npc_citizen.squad_greet04",
    "npc_citizen.squad_greet05",
    "npc_citizen.squad_greet06",
];
const AFFIRMS: [&str; 9] = [
    "npc_citizen.squad_affirm01",
    "npc_citizen.squad_affirm02",
    "npc_citizen.squad_affirm03",
    "npc_citizen.squad_affirm04",
    "npc_citizen.squad_affirm05",
    "npc_citizen.squad_affirm06",
    "npc_citizen.squad_affirm07",
    "npc_citizen.squad_affirm08",
    "npc_citizen.squad_affirm09",
];
const COMES: [&str; 4] = [
    "npc_citizen.squad_approach01",
    "npc_citizen.squad_approach02",
    "npc_citizen.squad_approach03",
    "npc_citizen.squad_approach04",
];
pub fn sounds() -> impl Iterator<Item = &'static str> {
    GREETS.into_iter().chain(AFFIRMS).chain(COMES)
}

/// Somebody in the squad.
#[derive(Default)]
pub struct Mate {
    /// So many have joined before him.
    number: u32,
    /// Where he shall stand.
    post: Option<DVec3>,
    is_under_way: bool,
    /// Since when he is behind and finds no way.
    lost: Option<u64>,
    /// When he was put behind the player.
    put: Option<u64>,
}
keep!(struct Mate { number, post, is_under_way, lost, put });

#[derive(Default)]
pub struct Squad {
    mates: BTreeMap<Id, Mate>,
    /// They stand where they were sent.
    stands: bool,
    /// The first press of the key, until it is clear that no second one comes.
    pressed: Option<u64>,
    greeted: Option<u64>,
    /// The way that the player has come, the newest place last.
    trail: Vec<DVec3>,
    /// Where the player stands, and since when.
    stop: Option<(DVec3, u64)>,
    /// Who comes along into the next map from farther away, and the points from where they do.
    gathered: Vec<(Id, DVec3)>,
    /// Who has died.
    dead: Vec<Id>,
    /// How many have joined, and how many orders there were.
    joined: u32,
    orders: u32,
}
keep!(struct Squad { joined, orders, mates, stands, pressed, greeted, trail, stop, gathered, dead });

/// The squad as the screen shows it (21.1.1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SquadStatus {
    /// Everybody in it, whoever joined first at the start, and whether he heals others.
    pub mates: Vec<(Id, bool)>,
    /// They stand where they were sent.
    pub stands: bool,
    /// How many orders the player has given.
    pub orders: u32,
    /// Who of them has died so far.
    pub dead: Vec<Id>,
}

impl Squad {
    pub(crate) fn gathered(&self) -> impl Iterator<Item = (Id, DVec3)> + '_ {
        self.gathered.iter().copied()
    }
}

/// `ai_ally_manager`: how many people and how many medics the squad shall have, and whom it has just called.
pub struct Manager {
    most: [u32; 2],
    called: Option<(u64, [u32; 2])>,
}
keep!(struct Manager { most, called });

/// Whoever is called needs a moment to be there: a second call within so many seconds counts him.
const CALLED_FOR: f64 = 1.0;
/// `SpawnAlly0` to `SpawnAlly9`.
const COUNTS_TO: u32 = 10;

impl Manager {
    pub fn new(entity: &Entity) -> Self {
        let most = ["maxallies", "maxmedics"].map(|key| entity.whole(key).clamp(0, 10) as u32);
        Self { most, called: None }
    }
}

/// Whether the text of a citizen says that he listens to the player.
fn listens(enemy: &Enemy) -> bool {
    enemy.breed.class == ARMED_CITIZEN && enemy.flags & IS_DEAF == 0
}

impl Game {
    /// What the screen shows of the squad.
    pub fn squad(&self) -> SquadStatus {
        let mates = self.squad.mates.iter().filter_map(|(id, mate)| {
            let Kind::Enemy(enemy) = &self.objects.get(id)?.kind else {
                return None;
            };
            let heals = enemy.flags & super::helping::IS_MEDIC != 0;
            Some((mate.number, (*id, heals)))
        });
        let mut mates: Vec<_> = mates.collect();
        mates.sort_unstable();
        SquadStatus {
            mates: mates.into_iter().map(|(_, mate)| mate).collect(),
            stands: self.squad.stands,
            orders: self.squad.orders,
            dead: self.squad.dead.clone(),
        }
    }

    pub(crate) fn is_mate(&self, id: Id) -> bool {
        self.squad.mates.contains_key(&id)
    }

    /// The player leaves the map. Whoever has a way to the player comes along, from a point that the map has for that.
    pub(crate) fn gather_squad(&mut self, landmark: &str) {
        let volumes = self.volumes(landmark);
        let points = self.objects.values().filter(|object| {
            let place = object.place.translation;
            matches!(object.kind, Kind::Hint(true))
                && self.entities[object.entity].whole("hinttype") == CROSSES_AT
                && volumes.iter().any(|volume| {
                    let meets = self.world.meet(*volume, POINT, place, DVec3::ZERO);
                    meets.is_some()
                })
        });
        let points: Vec<_> = points.map(|object| object.place.translation).collect();
        let mates: Vec<_> = self.squad.mates.keys().copied().collect();
        let comes = |game: &mut Self, id: &Id| {
            let own = game.objects[id].place.translation;
            let way = game.find_way(own, game.player_feet);
            way.is_some_and(|(way, _)| {
                let steps = way.windows(2).map(|ends| ends[0].distance(ends[1]));
                steps.sum::<f64>() <= COMES_FROM
            })
        };
        let coming: Vec<_> = mates.into_iter().filter(|id| comes(self, id)).collect();
        self.squad.gathered = coming.into_iter().zip(points).collect();
    }

    pub(crate) fn tell_manager(
        &mut self,
        id: Id,
        own: &mut Manager,
        input: &str,
        parameter: &str,
    ) -> bool {
        let most = parameter
            .trim()
            .parse::<u32>()
            .ok()
            .map(|most| most.min(COUNTS_TO));
        match input {
            "setmaxallies" => own.most[0] = most.unwrap_or(own.most[0]),
            "setmaxmedics" => own.most[1] = most.unwrap_or(own.most[1]),
            "replenish" => self.replenish(id, own),
            _ => return false,
        }
        true
    }

    /// Calls as many as the squad has too few, medics first. One of them takes the place of somebody else.
    fn replenish(&mut self, id: Id, own: &mut Manager) {
        let mates = self.squad().mates;
        let count = |own: usize| own as u32;
        let there = [
            count(mates.len()),
            count(mates.iter().filter(|(_, heals)| *heals).count()),
        ];
        for (count, output) in there.iter().zip(["OnZeroAllies", "OnZeroMedicAllies"]) {
            if *count == 0 {
                self.fire(id, output, "", PLAYER);
            }
        }
        let called = own
            .called
            .filter(|(at, _)| self.now < at + steps(CALLED_FOR));
        let called = called.map_or([0; 2], |(_, called)| called);
        let short = |n: usize| own.most[n].saturating_sub(there[n] + called[n]);
        let medics = short(1).min(short(0));
        let others = short(0) - medics;
        for _ in 0..medics {
            self.fire(id, "SpawnMedicAlly", "", PLAYER);
        }
        for number in 0..others.min(COUNTS_TO) {
            self.fire(id, &format!("SpawnAlly{number}"), "", PLAYER);
        }
        own.called = Some((self.now, [called[0] + medics + others, called[1] + medics]));
    }

    pub(crate) fn work_squad(&mut self, player: &Player) {
        let people = &self.people;
        self.squad.mates.retain(|id, _| people.contains(id));
        // Those who came along into this map are there before anybody sees it.
        if self.now == 1 || self.now.is_multiple_of(steps(LOOKS_EVERY)) {
            for id in self.people.clone() {
                if self.may_join(id, player) {
                    self.take_in(id);
                }
            }
        }
        let now = self.now;
        if std::mem::take(&mut self.wants.command) {
            if self.squad.pressed.take().is_some() {
                self.call_back();
            } else {
                self.squad.pressed = Some(now);
            }
        } else if let Some(at) = self.squad.pressed
            && now >= at + steps(TWICE_WITHIN)
        {
            self.squad.pressed = None;
            self.send_ahead(player);
        }
        let feet = player.feet();
        let squad = &mut self.squad;
        if player.is_on_floor()
            && squad
                .trail
                .last()
                .is_none_or(|last| last.distance(feet) > TRACKS)
        {
            squad.trail.push(feet);
            let old = squad
                .trail
                .len()
                .saturating_sub((2.0 * LOST / TRACKS) as usize);
            squad.trail.drain(..old);
        }
        self.let_player_through(player);
        let squad = &mut self.squad;
        if squad
            .stop
            .is_none_or(|(place, _)| place.distance(feet) > RING)
        {
            squad.stop = Some((feet, now));
            if !squad.stands {
                // Who still is near enough stays at his point.
                let is_far = |post: &mut DVec3| post.distance(feet) > FOLLOWS[1];
                let mates = squad.mates.values_mut();
                mates.for_each(|mate| _ = mate.post.take_if(is_far));
            }
        }
    }

    /// Whoever is in front of a player who comes nearer goes aside before they meet. Without a point for that he does so
    /// when they do, as everybody (`passing`).
    fn let_player_through(&mut self, player: &Player) {
        let is_turn = self.now.is_multiple_of(steps(LOOKS_EVERY));
        if !is_turn || self.squad.stands || player.velocity().truncate().length() < STANDS_STILL {
            return;
        }
        let feet = player.feet();
        let mates: Vec<_> = self
            .squad
            .mates
            .iter()
            .filter(|(_, mate)| mate.post.is_none())
            .collect();
        let mates: Vec<_> = mates.into_iter().map(|(id, _)| *id).collect();
        for id in mates {
            let way = self.objects[&id].place.translation - feet;
            let comes = way
                .normalize_or_zero()
                .dot(player.velocity().normalize_or_zero())
                > AHEAD;
            if comes && way.length() < APART {
                self.yield_to(id, feet);
            }
        }
    }

    /// Whoever sees the player from near joins, and those whom the map has made for the squad do at once.
    fn may_join(&self, id: Id, player: &Player) -> bool {
        let Kind::Enemy(enemy) = &self.objects[&id].kind else {
            return false;
        };
        if !listens(enemy) || self.squad.mates.contains_key(&id) || self.squad.mates.len() >= MOST {
            return false;
        }
        if enemy.squad == SQUAD {
            return true;
        }
        let far = self.objects[&id].place.translation.distance(player.feet());
        far < JOINS_WITHIN
            && !self.is_led(id)
            && !self.is_scripted(id)
            && !self.fights_player(id)
            && self.is_visible(self.eyes_of(id, enemy), player.eyes())
    }

    fn take_in(&mut self, id: Id) {
        let mate = Mate {
            number: self.squad.joined,
            ..Mate::default()
        };
        self.squad.joined += 1;
        self.squad.mates.insert(id, mate);
        if let Kind::Enemy(enemy) = &mut self.objects.get_mut(&id).expect("he is there").kind {
            SQUAD.clone_into(&mut enemy.squad);
        }
        self.fire(id, "OnJoinedPlayerSquad", "", PLAYER);
        let is_time = |at| self.now >= at + steps(GREETS_EVERY);
        if self.squad.greeted.is_none_or(is_time) {
            self.squad.greeted = Some(self.now);
            self.utter_one(id, &GREETS);
        }
    }

    /// He is not in it any more, dead or alive.
    pub(crate) fn leave_squad(&mut self, id: Id, enemy: &mut Enemy) {
        if self.squad.mates.remove(&id).is_some() {
            enemy.squad.clear();
            if enemy.health.is_some_and(|health| health <= 0.0) {
                self.squad.dead.push(id);
            }
            self.fire(id, "OnLeftPlayerSquad", "", PLAYER);
        }
    }

    /// `SetSquad` and `RemoveFromPlayerSquad`. Whom the map lets go stays where he is and does not come back.
    pub(super) fn set_squad(&mut self, id: Id, enemy: &mut Enemy, name: &str) {
        let name = name.trim().to_ascii_lowercase();
        if name == SQUAD {
            enemy.flags &= !IS_DEAF;
            enemy.squad = name;
            return;
        }
        self.leave_squad(id, enemy);
        enemy.flags |= IS_DEAF;
        enemy.squad = if ["null", "none"].contains(&&*name) {
            String::new()
        } else {
            name
        };
    }

    /// The use key on somebody lets him join, or make way if he has done so. Returns whether he does either.
    pub(crate) fn ask_of_squad(&mut self, id: Id) -> bool {
        if self.is_mate(id) {
            return self.yield_to(id, self.player_feet);
        }
        let listens = matches!(&self.objects[&id].kind, Kind::Enemy(enemy) if listens(enemy));
        let mates = &self.squad.mates;
        let joins = listens && !mates.contains_key(&id) && mates.len() < MOST;
        if joins {
            self.take_in(id);
        }
        joins
    }

    fn call_back(&mut self) {
        self.squad.orders += 1;
        self.squad.stands = false;
        let mates: Vec<_> = self.squad.mates.keys().copied().collect();
        for id in &mates {
            self.set_post(*id, None);
            self.fire(*id, "OnFollowOrder", "", PLAYER);
        }
        self.nearest_says(&mates, &COMES);
    }

    fn set_post(&mut self, id: Id, post: Option<DVec3>) {
        if let Some(mate) = self.squad.mates.get_mut(&id) {
            mate.post = post;
            mate.is_under_way = post.is_some();
        }
    }

    fn nearest_says(&mut self, mates: &[Id], words: &[&str]) {
        let far = |id: &Id| {
            self.objects[id]
                .place
                .translation
                .distance(self.player_feet)
        };
        let nearest = mates.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        if let Some(id) = nearest {
            self.utter_one(*id, words);
        }
    }

    /// One press: to where the player looks, or against whom.
    fn send_ahead(&mut self, player: &Player) {
        let mates: Vec<_> = self.squad.mates.keys().copied().collect();
        if mates.is_empty() {
            return;
        }
        let way = ahead(self.look) * SIGHT;
        let trace = |game: &mut Self| game.trace(POINT, player.eyes(), way);
        let Some(hit) = self.with_walls_for(Who::Thing, trace) else {
            return;
        };
        let foe = hit.thing.map(|(id, _)| id).filter(|id| {
            matches!(&self.objects[&mates[0]].kind, Kind::Enemy(own)
                if self.is_foe_there(mates[0], own, *id))
        });
        let there = match foe {
            // Their guns reach as far as the player sees, so they fight him from beside the player.
            Some(_) => Some(player.feet()),
            // Before a wall, not in it.
            None => self.floor_at(hit.place - way.normalize_or_zero() * THERE),
        };
        let posts = there.map_or_else(Vec::new, |there| self.posts_near(there, &mates));
        if posts.is_empty() {
            return;
        }
        self.squad.orders += 1;
        self.squad.stands = true;
        for id in &mates {
            let own = self.objects[id].place.translation;
            let post = posts
                .iter()
                .find(|(who, _)| who == id)
                .map(|(_, post)| *post);
            self.set_post(*id, Some(post.unwrap_or(own)));
            self.fire(*id, "OnStationOrder", "", PLAYER);
            if let Some(foe) = foe {
                self.with_kind(*id, |game, kind| {
                    if let Kind::Enemy(enemy) = kind {
                        game.find_again(*id, enemy, foe, player);
                    }
                });
            }
        }
        self.nearest_says(&mates, &AFFIRMS);
    }

    /// Points of these kinds near a place that nobody stands on, the nearest first.
    fn points_near(&self, there: DVec3, kinds: &[i64]) -> Vec<DVec3> {
        let points = self.objects.values().filter(|object| {
            matches!(object.kind, Kind::Hint(true))
                && object.place.translation.distance(there) < POSTS_WITHIN
                && kinds.contains(&self.entities[object.entity].whole("hinttype"))
        });
        let mut points: Vec<_> = points.map(|object| object.place.translation).collect();
        points.sort_by(|a, b| a.distance(there).total_cmp(&b.distance(there)));
        points
    }

    /// A place for each of them who has a way there.
    fn posts_near(&mut self, there: DVec3, mates: &[Id]) -> Vec<(Id, DVec3)> {
        let mut places = self.points_near(there, &[COVERS[0], COVERS[1], WAITS_AT]);
        places.push(there);
        places.extend(self.without_people(|game| game.around(there, &[APART, 2.0 * APART])));
        let mut posts: Vec<(Id, DVec3)> = Vec::new();
        let mut left = mates.to_vec();
        for place in places {
            let is_taken = posts.iter().any(|(_, post)| post.distance(place) < APART);
            if is_taken || place.distance(self.player_feet) < APART {
                continue;
            }
            // The nearest takes it, so that nobody stands in the way of another one.
            left.sort_by(|a, b| {
                let far = |id| self.objects[id].place.translation.distance(place);
                far(a).total_cmp(&far(b))
            });
            let goes = |id: &Id| {
                let own = self.objects[id].place.translation;
                self.find_way(own, place).is_some()
            };
            if let Some(number) = left.iter().position(goes) {
                posts.push((left.remove(number), place));
            }
        }
        posts
    }

    /// Whether he has to go somewhere even if somebody is there to fight: he is far behind, or on his way to where
    /// the player has sent him.
    pub(super) fn is_called_away(&self, id: Id) -> bool {
        self.squad
            .mates
            .get(&id)
            .is_some_and(|mate| match mate.post {
                Some(_) => self.squad.stands && mate.is_under_way,
                None => self.is_left_behind(id),
            })
    }

    /// Whether the player is so far away that whoever follows him runs, whatever is there to fight.
    pub(super) fn is_left_behind(&self, id: Id) -> bool {
        let own = self.objects[&id].place.translation;
        own.distance(self.player_feet) > BEHIND
    }

    /// How many orders of the player have reached him.
    pub(super) fn orders_of(&self, id: Id) -> u32 {
        let is_mate = self.squad.mates.contains_key(&id);
        if is_mate { self.squad.orders } else { 0 }
    }

    /// Where the player has sent him.
    pub(super) fn post_of(&self, id: Id) -> Option<DVec3> {
        let mate = self.squad.mates.get(&id).filter(|_| self.squad.stands);
        mate?.post
    }

    /// Where he goes, if he is in the squad.
    pub(super) fn goal_in_squad(&self, id: Id) -> Option<DVec3> {
        let mate = self.squad.mates.get(&id)?;
        Some(mate.post.unwrap_or(self.player_feet))
    }

    /// Goes with the player or stands where he was sent. Returns whether he is in the squad.
    pub(super) fn go_with_squad(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &mut Player,
    ) -> bool {
        let Some(mut mate) = self.squad.mates.remove(&id) else {
            return false;
        };
        let own = self.objects[&id].place.translation;
        let far = own.distance(player.feet());
        if self.squad.stands && far > LOST {
            // The squad would be lost on every map.
            mate.post = None;
        }
        let stop = self
            .squad
            .stop
            .filter(|(_, since)| self.now == since + steps(STANDS_AFTER));
        if let Some((place, _)) = stop
            && mate.post.is_none()
        {
            mate.post = self.rest_near(id, place);
        }
        let (goal, [near, most]) = match officer.halts.or(mate.post) {
            Some(post) => (post, [THERE, 2.0 * THERE]),
            None => (player.feet(), FOLLOWS),
        };
        let left = own.distance(goal);
        mate.is_under_way = left > if mate.is_under_way { near } else { most };
        if mate.is_under_way {
            self.go_or_leap(id, enemy, officer, (goal, RUNS), player);
        } else {
            self.stand_by(id, enemy, Some(player.feet()), player);
        }
        if mate.post.is_none() && officer.halts.is_none() && far > LOST {
            let is_time = mate.put.is_none_or(|at| self.now >= at + steps(PUT_EVERY));
            if is_time && self.put_behind(id, enemy, player) {
                mate.put = Some(self.now);
            }
        }
        let is_lost = far > BEHIND && mate.is_under_way && self.own_goal(id).is_none();
        mate.lost = is_lost.then(|| mate.lost.unwrap_or(self.now));
        let leaves = mate
            .lost
            .is_some_and(|since| self.now >= since + steps(LEAVES_AFTER));
        self.squad.mates.insert(id, mate);
        if leaves {
            self.leave_squad(id, enemy);
        }
        true
    }

    /// He goes to a point that the map has for that. Returns `false` if none is near.
    fn yield_to(&mut self, id: Id, player: DVec3) -> bool {
        let own = self.objects[&id].place.translation;
        let points = self.points_near(own, &[YIELDS_AT]).into_iter();
        let is_free =
            |place: &DVec3| place.distance(own) < YIELDS_WITHIN && place.distance(player) >= APART;
        let points: Vec<_> = points.filter(is_free).collect();
        let place = points
            .into_iter()
            .find(|place| self.find_way(own, *place).is_some());
        if place.is_some() {
            self.set_post(id, place);
        }
        place.is_some()
    }

    /// While the player stands they wait at points that the map has for that, where they are in nobody's way.
    fn rest_near(&mut self, id: Id, player: DVec3) -> Option<DVec3> {
        let own = self.objects[&id].place.translation;
        let taken: Vec<_> = self
            .squad
            .mates
            .values()
            .filter_map(|mate| mate.post)
            .collect();
        let is_free = |place: &DVec3| {
            place.distance(player) >= APART
                && taken.iter().all(|post| post.distance(*place) >= APART)
        };
        let points = self.points_near(player, &[WAITS_AT]);
        let points: Vec<_> = points.into_iter().filter(is_free).collect();
        points
            .into_iter()
            .find(|place| self.find_way(own, *place).is_some())
    }

    /// On the way that the player has come, while nobody sees it.
    fn put_behind(&mut self, id: Id, enemy: &mut Enemy, player: &Player) -> bool {
        let feet = player.feet();
        let trail = self.squad.trail.iter().rev();
        let place = trail
            .copied()
            .find(|place| place.distance(feet) >= PUT_BEHIND);
        place.is_some_and(|place| {
            self.put_there(id, enemy, DAffine3::from_translation(place), false)
        })
    }
}
