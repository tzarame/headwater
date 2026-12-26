//! Those who fight on the side of the player, and how a map sends them ahead or along: Father Grigori,
//! citizens with an SMG1 and Alyx in the prison. `docs/behaviour/way-ravenholm.md`, section 3, and
//! `docs/behaviour/enemies.md`, 15 and 16.
//!
//! What is left open is decided here:
//! - He never goes to an enemy by himself: he shoots from where he is.
//! - He waits for the player only while he is nearer to the goal.
//! - What the player does to him does not hurt him.
//!
//! The description gives his health, his shots, from how near he runs, and when he is put to his point.
//! The rest of how he keeps alive is our choice as well. Nothing tells whether the game does the same; we
//! only saw in our own runs over `d1_town_02a` what he died of without it:
//! - He runs to the next node or the one behind it, not into a corner, and past others if he is caught.
//! - He goes on with his way while nobody is near to it, and stands and shoots if he cannot get away.
//! - He notices who comes from behind within [`RETREATS_FROM`], and takes his next foe without a pause.
//! - His own explosions do not hurt him, and what enemies throw at him not more than it hurts the player.
//! - He steps aside if the player is before his gun.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::arms::USABLE;
use headwater_world::charging::CHARGER;
use headwater_world::enemies::{AIMS, ARMED_ALYX, ARMED_BARNEY};
use headwater_world::keep;
use headwater_world::objects::{RUN, WALK};

use super::numbers::*;
use super::police::{Does, Gun, Officer, PISTOL_SHOT, passes_player};
use super::{Enemy, Mind, Side};
use crate::Game;
use crate::damage::Blow;
use crate::decisions::STEP_OF_PEOPLE;
use crate::extracting::{CALLS, LEADS};
use crate::object::{Id, Keys, Kind, Object, PLAYER};
use crate::people::{standing, yaw_of};
use crate::signals::steps;

pub const RIFLE_SHOT: &str = "Weapon_Shotgun.NPC_Single";
pub const SOUNDS: [&str; 1] = [RIFLE_SHOT];
pub const SMG_SHOT: &str = "Weapon_SMG1.NPC_Single";
pub const ROCKET_SHOT: &str = "Weapon_RPG.NPC_Single";
pub const AR2_SHOT: &str = "Weapon_AR2.NPC_Single";
pub const PAINS: [&str; 5] = [
    "npc_citizen.pain01",
    "npc_citizen.pain02",
    "npc_citizen.pain03",
    "npc_citizen.pain04",
    "npc_citizen.pain05",
];
const WALKS: &str = "walkholdall1";
pub const RUNS: &str = "run_holding_all";
/// The movement of the scripts on `d1_town_02a`: 71 units down and 49 ahead in 3 seconds.
const LEAPS_DOWN: &str = "graveyard_jump_down";

const CITIZENS: Gun = Gun {
    aim: &AIMS[6],
    run: "run_aiming_all",
    shot: "gesture_shoot_smg1",
    loads: ["reload_smg1", "crouch_reload_smg1"],
    sound: SMG_SHOT,
    harm: "sk_npc_dmg_smg1",
    clip: 45,
    bursts: [[2, 7], [7, 15], [10, 10]],
    every: 0.13,
    range: SOLDIER_RANGE,
    spread: SPREAD,
    pellets: 1,
    whole: None,
};
/// The AR2 of citizens and of Barney.
const RIFLE: Gun = Gun {
    aim: &AIMS[8],
    run: "run_aiming_ar2_all",
    shot: "gesture_shoot_ar2",
    loads: ["reload_ar2", "crouch_reload_smg1"],
    sound: AR2_SHOT,
    harm: "sk_npc_dmg_ar2",
    clip: 30,
    ..CITIZENS
};
/// The guns of citizens, that of Alyx and that of Barney. They have no turns, and nothing hides from them for long: the
/// player kills most.
pub static GUNS: [Gun; 6] = [
    CITIZENS,
    // One rocket, and as long as with the SMG1 until the next one is in.
    Gun {
        aim: &AIMS[11],
        shot: "gesture_shoot_rpg",
        sound: ROCKET_SHOT,
        harm: "sk_npc_dmg_rpg_round",
        clip: 1,
        bursts: [[1, 1]; 3],
        range: SIGHT,
        ..CITIZENS
    },
    Gun {
        aim: &AIMS[8],
        ..RIFLE
    },
    Gun {
        aim: &AIMS[9],
        shot: "gesture_shoot_shotgun",
        loads: ["reload_shotgun1", "crouch_reload_smg1"],
        sound: RIFLE_SHOT,
        harm: "sk_npc_dmg_buckshot",
        clip: 6,
        bursts: [[1, 1]; 3],
        every: 1.5,
        range: SHOTGUN_RANGE,
        pellets: PELLETS,
        ..CITIZENS
    },
    Gun {
        aim: &AIMS[10],
        ..RIFLE
    },
    Gun {
        aim: &AIMS[7],
        shot: "",
        sound: PISTOL_SHOT,
        harm: "sk_npc_dmg_alyxgun",
        clip: 30,
        every: 0.1,
        ..CITIZENS
    },
];

/// `ai_goal_lead` and `ai_goal_follow`: what the text of the map says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Company {
    Leads {
        is_running: bool,
        /// How far the player may be when he begins, and on the way.
        begins: f64,
        waits: f64,
        /// If the player is farther away than this he comes back.
        comes_back: Option<f64>,
        /// The player needs this weapon first.
        needs: Option<&'static str>,
    },
    /// Not nearer than the first and not farther away than the second.
    Follows([f64; 2]),
}
keep!(enum Company { Leads { is_running, begins, waits, comes_back, needs }, Follows(own) });

impl Company {
    pub fn of(class: &str, entity: &Entity) -> Option<Self> {
        let number = |key: &str, usual: f64| entity.number(key).unwrap_or(usual);
        Some(match class {
            "ai_goal_lead" | "ai_goal_lead_weapon" => Self::Leads {
                is_running: entity.is_on("run"),
                begins: number("waitdistance", LEADS_WITHIN),
                waits: number("leaddistance", LEADS_WITHIN),
                comes_back: entity
                    .is_on("retrieve")
                    .then(|| number("retrievedistance", COMES_BACK_FROM)),
                needs: {
                    let own = entity.name("weaponname");
                    USABLE.into_iter().find(|weapon| *weapon == own)
                },
            },
            "ai_goal_follow" => Self::Follows(match entity.whole("formation") {
                1 => [150.0, 300.0],
                5 => [120.0, 220.0],
                _ => [80.0, 150.0],
            }),
            _ => return None,
        })
    }
}

/// What the map has told somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Order {
    pub by: Id,
    company: Company,
    /// Where he leads to, or whom he follows.
    pub goal: Id,
    stage: Stage,
    since: u64,
    /// Since when the player is where he leads to, and he is not.
    late: Option<u64>,
}
keep!(struct Order { by, company, goal, stage, since, late });

/// Somebody who does not fight and has such an order.
pub struct Escort {
    pub man: Id,
    order: Order,
    /// How often he has called the player, and from which step on he does it again.
    calls: usize,
    next_call: u64,
}
keep!(struct Escort { man, order, calls, next_call });

impl Escort {
    pub fn new(man: Id, order: Order) -> Self {
        Self {
            man,
            order,
            calls: 0,
            next_call: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// For the player.
    Waits,
    Goes,
    /// Back to the player.
    Fetches,
    /// He is there. The player is not yet.
    Arrived,
}
keep!(
    enum Stage {
        Waits,
        Goes,
        Fetches,
        Arrived,
    }
);

impl Order {
    pub fn new(by: Id, company: Company, goal: Id, since: u64) -> Self {
        Self {
            by,
            company,
            goal,
            stage: Stage::Waits,
            since,
            late: None,
        }
    }
}

impl Officer {
    /// Whether the player shall follow him.
    pub fn leads(&self) -> bool {
        let company = self.order.map(|order| order.company);
        matches!(company, Some(Company::Leads { .. }))
    }

    /// Whether the map lets him follow the player (`ai_goal_follow`).
    pub fn follows_player(&self) -> bool {
        let order = self.order.filter(|order| order.goal == PLAYER);
        order.is_some_and(|order| matches!(order.company, Company::Follows(_)))
    }
}

impl Enemy {
    /// Whether a map has told him to lead or to follow somebody, and he does it now.
    pub(crate) fn has_company(&self) -> bool {
        matches!(&self.mind, Mind::Police(officer) if officer.order.is_some())
    }
}

impl Game {
    pub(crate) fn is_ally(&self, enemy: &Enemy) -> bool {
        enemy.breed.side == Side::Ally
    }

    /// Nobody is there to fight. Goes on with what the map wants of him, or stands there.
    pub(super) fn accompany(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &mut Player,
    ) {
        if !officer.leads() && self.go_with_squad(id, enemy, officer, player) {
            return;
        }
        let order = officer.order.take();
        let order = order.filter(|order| self.objects.contains_key(&order.goal));
        let own = self.objects[&id].place.translation;
        let to_player = own.distance(player.feet());
        let Some(mut order) = order else {
            self.stand_by(id, enemy, None, player);
            return;
        };
        let before = order.stage;
        let goal = self.place_of_goal(&order, player.feet());
        let goal = officer.halts.unwrap_or(goal);
        order.stage = self.next_stage(&order, own, goal, player.feet());
        match order.company {
            Company::Follows(_) => {
                if order.stage == Stage::Goes {
                    self.go_or_leap(id, enemy, officer, (goal, RUNS), player);
                } else {
                    self.stand_by(id, enemy, Some(goal), player);
                }
            }
            Company::Leads {
                is_running,
                waits,
                comes_back,
                ..
            } => {
                let gait = if is_running { RUNS } else { WALKS };
                let ahead = player.feet().distance(goal);
                let is_late = ahead < comes_back.unwrap_or(waits) && order.stage != Stage::Arrived;
                order.late = is_late.then(|| order.late.unwrap_or(self.now));
                let late = order.late.map_or(0, |since| self.now - since);
                // The map does not go on without her (16.3).
                let is_lost = takes_at_most(enemy).is_some() && late >= steps(ALYX_LATE);
                let there = self.objects[&order.goal].place;
                if is_lost && self.put_there(id, enemy, there, late >= steps(2.0 * ALYX_LATE)) {
                    order.stage = Stage::Goes;
                    officer.order = Some(order);
                    return;
                }
                match order.stage {
                    Stage::Goes => {
                        self.go_or_leap(id, enemy, officer, (goal, gait), player);
                    }
                    Stage::Fetches => {
                        self.go_or_leap(id, enemy, officer, (player.feet(), gait), player);
                    }
                    Stage::Waits | Stage::Arrived => {
                        self.stand_by(id, enemy, Some(player.feet()), player);
                    }
                }
                if order.stage == Stage::Arrived {
                    if before != Stage::Arrived {
                        self.fire(order.by, "OnArrival", "", id);
                    }
                    if to_player < waits {
                        self.fire(order.by, "OnSuccess", "", id);
                        return;
                    }
                }
            }
        }
        if order.stage != before {
            order.since = self.now;
            enemy.seeks = self.now;
        }
        officer.order = Some(order);
    }

    /// Where he shall go, or where he is whom he follows.
    pub(super) fn place_of_goal(&self, order: &Order, player: DVec3) -> DVec3 {
        if order.goal == PLAYER {
            return player;
        }
        let goal = self.objects[&order.goal].place.translation;
        match order.company {
            Company::Leads { .. } => self.floor_at(goal).unwrap_or(goal),
            Company::Follows(_) => goal,
        }
    }

    fn next_stage(&self, order: &Order, own: DVec3, goal: DVec3, player: DVec3) -> Stage {
        let (left, to_player) = (own.distance(goal), own.distance(player));
        match order.company {
            Company::Follows([near, far]) => match order.stage {
                Stage::Goes if left > near => Stage::Goes,
                _ if left > far => Stage::Goes,
                _ => Stage::Waits,
            },
            Company::Leads {
                begins,
                waits,
                comes_back,
                needs,
                ..
            } => {
                let is_behind = player.distance(goal) > left;
                let has_waited = self.now >= order.since + steps(CALLS_FOR);
                match order.stage {
                    _ if needs.is_some_and(|needs| !self.kit.weapons.contains_key(needs)) => {
                        Stage::Waits
                    }
                    Stage::Arrived => Stage::Arrived,
                    _ if left < ARRIVES_WITHIN => Stage::Arrived,
                    // He sets out only when the player is near.
                    Stage::Waits if to_player < begins.min(waits) || !is_behind => Stage::Goes,
                    Stage::Waits if comes_back.is_some_and(|far| to_player > far) && has_waited => {
                        Stage::Fetches
                    }
                    Stage::Goes if to_player > waits && is_behind => Stage::Waits,
                    Stage::Fetches if to_player < comes_back.unwrap_or(waits).min(waits) => {
                        Stage::Goes
                    }
                    same => same,
                }
            }
        }
    }

    /// The same for somebody who does not fight. Returns whether the map still wants it.
    pub(super) fn escort(&mut self, escort: &mut Escort) -> bool {
        let (id, order) = (escort.man, &mut escort.order);
        if !self.people.contains(&id) || !self.objects.contains_key(&order.goal) {
            return false;
        }
        let person = self.persons.get(&id);
        let is_busy = person.is_some_and(|own| own.is_extracting());
        if self.is_led(id) || is_busy {
            return true;
        }
        let (own, player) = (self.objects[&id].place.translation, self.player_feet);
        let goal = self.place_of_goal(order, player);
        let before = order.stage;
        order.stage = self.next_stage(order, own, goal, player);
        let is_running = match order.company {
            Company::Leads { is_running, .. } => is_running,
            Company::Follows([_, far]) => own.distance(goal) > far,
        };
        let gait = if is_running { RUN } else { WALK };
        let to = match order.stage {
            Stage::Goes => Some(goal),
            Stage::Fetches => Some(player),
            Stage::Waits | Stage::Arrived => None,
        };
        match to {
            None => self.halt(id),
            // Whoever is followed goes on meanwhile.
            Some(to)
                if self
                    .heads_for(id)
                    .is_none_or(|own| own.distance(to) > FOLLOWS) =>
            {
                let near = if let Company::Follows([near, _]) = order.company {
                    near
                } else {
                    0.0
                };
                self.send(id, order.by, to, gait, near);
            }
            Some(_) => {}
        }
        if order.stage != before {
            order.since = self.now;
        }
        if matches!(order.company, Company::Leads { .. }) {
            self.call_along(escort);
        }
        let order = &escort.order;
        if order.stage != Stage::Arrived {
            return true;
        }
        if before != Stage::Arrived {
            self.fire(order.by, "OnArrival", "", id);
        }
        let Company::Leads { waits, .. } = order.company else {
            return true;
        };
        let is_done = own.distance(player) < waits;
        if is_done {
            self.fire(order.by, "OnSuccess", "", id);
        }
        !is_done
    }

    /// What a vortigaunt says while he leads (13.6): once when he begins, and to a player who stays behind.
    fn call_along(&mut self, own: &mut Escort) {
        let line = match own.order.stage {
            Stage::Goes if own.calls == 0 => LEADS,
            Stage::Waits if own.calls > 0 && self.now >= own.next_call => {
                own.next_call = self.now + steps(self.between(CALLS_EVERY));
                CALLS[own.calls % CALLS.len()]
            }
            _ => return,
        };
        let class = self.entities[self.objects[&own.man].entity].class();
        if class.eq_ignore_ascii_case(CHARGER.as_bytes()) {
            own.calls += 1;
            self.say_line(own.man, line);
        }
    }

    /// Whether somebody is too near. Grigori counts how long a zombie needs until it strikes him: there have to be so
    /// many seconds left after his next shot. Others keep clear of all alike.
    pub(super) fn is_threatened(
        &self,
        id: Id,
        enemy: &Enemy,
        officer: &Officer,
        spare: f64,
    ) -> bool {
        let own = self.objects[&id].place.translation;
        let is_empty = self.is_empty(officer);
        let loads = officer.loads_for(self.now, is_empty.then_some(RIFLE_LOADS));
        self.foes_of(id, enemy).any(|foe| {
            let object = &self.objects[&foe];
            let within = if is_grigori(enemy) {
                // Nobody runs away from a fast one, and one bullet is enough for a headcrab.
                let mut walks = ZOMBIES_WALK.iter();
                let speed = walks.find(|(class, _)| *class == object.class);
                speed.map_or(0.0, |(_, speed)| {
                    STRIKE_RANGE + speed * (loads + RIFLE_AT + spare)
                })
            } else {
                CLEAR_OF_FOE
            };
            own.distance(object.place.translation) < within
        })
    }

    pub(super) fn foes_of<'a>(&'a self, id: Id, enemy: &'a Enemy) -> impl Iterator<Item = Id> + 'a {
        let others = self.people.iter().copied();
        others.filter(move |other| self.is_living_enemy(*other) && self.hates(id, enemy, *other))
    }

    /// Runs from whoever is too near to a node beside him that is farther from all of them, or to the one
    /// behind it, and loads meanwhile. Returns whether he does.
    pub(super) fn retreat(&mut self, id: Id, enemy: &mut Enemy, officer: &mut Officer) -> bool {
        // Before every shot, and now and then while he can do nothing else.
        let is_busy = officer.does != Does::Ready || officer.is_loading();
        let is_look = (self.now + u64::from(id)).is_multiple_of(steps(LOOKS_EVERY));
        if is_busy && !is_look || self.now < officer.hides {
            return false;
        }
        if !self.is_threatened(id, enemy, officer, SPARE_TIME[0]) {
            return false;
        }
        let foes = self.places_of_foes(id, enemy);
        let own = self.objects[&id].place.translation;
        let is_caught = room_from(&foes, own) < CAUGHT_WITHIN;
        let mut place = self.way_away(id, &foes, STRIKE_RANGE);
        if place.is_none() && is_caught {
            // One blow in passing is better than all of them in a corner.
            place = self.way_away(id, &foes, BREAKS_PAST);
        }
        let Some(place) = place else {
            return false;
        };
        self.load_on_the_way(id, officer);
        self.set_out(id, enemy, officer, place, Does::Backs);
        true
    }

    /// Where he has more room, if he can get there without coming so near to anybody.
    fn way_away(&mut self, id: Id, foes: &[DVec3], near: f64) -> Option<DVec3> {
        let own = self.objects[&id].place.translation;
        let is_open = |from: DVec3, place: DVec3| self.is_way_open(foes, from, place, near);
        let room = |place: DVec3| room_from(foes, place);
        let first = self.places_beside(own).into_iter();
        let first: Vec<_> = first.filter(|place| is_open(own, *place)).collect();
        let next = first.iter().flat_map(|from| {
            let next = self.places_beside(*from).into_iter();
            // He may also take the straight way there.
            let next = next.filter(|place| is_open(*from, *place) && is_open(own, *place));
            next.map(|place| vec![*from, place])
        });
        let gains = |place: DVec3| room(place) - room(own);
        let is_good = |place: DVec3| gains(place) > RETREATS_GAIN && !self.is_taken(id, place);
        let last = |way: &Vec<DVec3>| way[way.len() - 1];
        let ways = first.iter().map(|place| vec![*place]).chain(next);
        let mut ways: Vec<_> = ways.filter(|way| is_good(last(way))).collect();
        // First where it goes on from there: nobody runs into a corner.
        let goes_on = |way: &Vec<DVec3>| {
            let place = last(way);
            let mut next = self.places_beside(place).into_iter();
            let far = place.distance(own);
            next.any(|next| next.distance(own) > far + RETREATS_GAIN && is_open(place, next))
        };
        ways.sort_by_cached_key(|way| (!goes_on(way), -room(last(way)) as i64));
        // Beside the nodes there is room as well.
        let mut open = self.around(own, &RETREATS);
        open.retain(|place| is_open(own, *place) && is_good(*place));
        open.sort_by(|a, b| room(*b).total_cmp(&room(*a)));
        ways.extend(open.into_iter().map(|place| vec![place]));
        // A gate can be shut between two nodes.
        let way = self.without_people(|game| {
            ways.into_iter().find(|way| {
                let from = [own].into_iter().chain(way.iter().copied());
                from.zip(way)
                    .all(|(from, place)| game.can_walk(from, *place))
            })
        });
        way.and_then(|way| way.last().copied())
    }

    /// The floor of a place, or one beside it if somebody stands there.
    pub(super) fn free_place_near(&mut self, id: Id, there: DVec3) -> DVec3 {
        let places = self.without_people(|game| {
            let own = game.floor_at(there);
            let beside = game.around(there, &STEPS_ASIDE);
            own.into_iter().chain(beside).collect::<Vec<_>>()
        });
        let free = places
            .iter()
            .find(|place| self.has_room(id, **place) && !self.is_taken(id, **place));
        *free.or(places.first()).unwrap_or(&there)
    }

    /// Floors in all directions, the nearest first.
    pub(super) fn around(&self, own: DVec3, distances: &[f64]) -> Vec<DVec3> {
        let places = distances.iter().flat_map(|far| {
            let turns = (0..16).map(|n| f64::from(n) * std::f64::consts::FRAC_PI_8);
            turns.map(move |turn| own + DVec3::new(turn.cos(), turn.sin(), 0.0) * *far)
        });
        places.filter_map(|place| self.floor_at(place)).collect()
    }

    /// Whether the map wants him somewhere else, and he can go.
    pub(super) fn has_to_go(&self, id: Id, officer: &Officer) -> bool {
        officer.does == Does::Ready && self.is_wanted(id, officer)
    }

    /// The same whatever he does.
    pub(super) fn is_wanted(&self, id: Id, officer: &Officer) -> bool {
        let own = self.objects[&id].place.translation;
        let is_away = officer.attack.is_some_and(|attack| {
            let point = self.objects.get(&attack.point);
            point.is_some_and(|point| attack.is_away(own, point.place.translation))
        });
        officer.order.is_some() || is_away
    }

    /// Whether nobody would get him on the next part of his way. He runs four times as fast as most of them
    /// walk, and they are more than he can shoot: who waits until nobody is near never gets on.
    pub(super) fn can_pass(&self, id: Id, enemy: &Enemy, officer: &Officer) -> bool {
        let own = self.objects[&id].place.translation;
        let mut way = self.way_ahead(id, PASSES_AHEAD);
        if way.is_empty() {
            let order = officer.order.map(|order| order.goal);
            let goal = officer.attack.map(|attack| attack.point).or(order);
            let goal = match goal {
                Some(PLAYER) => self.player_feet,
                Some(goal) if self.objects.contains_key(&goal) => {
                    self.objects[&goal].place.translation
                }
                _ => return false,
            };
            let ahead = (goal - own).clamp_length_max(PASSES_AHEAD);
            way = (0..=8).map(|n| own + ahead * f64::from(n) / 8.0).collect();
        }
        self.foes_of(id, enemy).all(|foe| {
            let foe = self.objects[&foe].place.translation;
            // Away from somebody is always good.
            let near = PASSES_BESIDE.min(foe.distance(own) - 1.0);
            way.iter().all(|place| place.distance(foe) > near)
        })
    }

    fn places_of_foes(&self, id: Id, enemy: &Enemy) -> Vec<DVec3> {
        let foes = self.foes_of(id, enemy);
        foes.map(|foe| self.objects[&foe].place.translation)
            .collect()
    }

    /// Whether the straight way leads neither past an enemy nor past the player. Whoever is near already
    /// does not shut a way that leads away from there.
    fn is_way_open(&self, foes: &[DVec3], from: DVec3, place: DVec3, near: f64) -> bool {
        let passes = |other: DVec3, near: f64| {
            let (way, to) = (place - from, other - from);
            let along = (to.dot(way) / way.length_squared().max(1.0)).clamp(0.0, 1.0);
            let nearest = to.distance(way * along);
            nearest < near && nearest < to.length() - 1.0
        };
        !foes.iter().any(|foe| passes(*foe, near)) && !passes(self.player_feet, HUMAN_ROOM)
    }

    /// The player or a wall is before his gun. A few steps aside are enough, and not towards anybody.
    pub(super) fn clear_shot(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &Player,
    ) {
        let Some(goal) = self.eyes_of_foe(enemy, player) else {
            return;
        };
        officer.moves = self.now + steps(STEPS_ASIDE_EVERY);
        let foes = self.places_of_foes(id, enemy);
        let eyes = DVec3::Z * enemy.breed.eyes;
        let own = self.objects[&id].place.translation;
        let least = RETREATS_FROM.min(room_from(&foes, own));
        let place = self.without_people(|game| {
            let places = game.around(own, &STEPS_ASIDE);
            places.into_iter().find(|place| {
                let from = *place + eyes;
                !passes_player(player, from, goal)
                    && room_from(&foes, *place) >= least
                    && game.is_way_open(&foes, own, *place, STRIKE_RANGE)
                    && game.is_clear(from, goal)
                    && game.can_walk(own, *place)
            })
        });
        if let Some(place) = place {
            self.set_out(id, enemy, officer, place, Does::Moves);
        }
    }

    /// Where one can only jump, a script of the map takes him over. If it is gone he jumps himself.
    pub(super) fn go_or_leap(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        (to, gait): (DVec3, &'static str),
        player: &mut Player,
    ) {
        if self.go(id, enemy, to, gait, player) {
            return;
        }
        let own = self.objects[&id].place.translation;
        // Nothing carries him up.
        let is_below = |place: DVec3| place.z < own.z - STEP_OF_PEOPLE;
        let is_there = |edge: DVec3| (edge - own).truncate().length() < THERE;
        let detour = enemy.detour;
        let detour = detour.filter(|[_, edge, below]| is_there(*edge) && is_below(*below));
        let Some([_, edge, below]) = detour else {
            return;
        };
        let is_script = |object: &Object| {
            let far = object.place.translation.distance(edge);
            matches!(object.kind, Kind::Script(_)) && far < 2.0 * THERE
        };
        if self.objects.values().any(is_script) {
            return;
        }
        if self.bearing(id, below).abs() > LOOKS_BESIDE {
            self.face(id, below, player);
            return;
        }
        self.halt(id);
        enemy.detour = None;
        self.show_anew(enemy, LEAPS_DOWN);
        officer.ends = self.now + self.length_of(id, LEAPS_DOWN, 3.0);
        officer.does = Does::Leaps;
    }

    pub(super) fn leap_on(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        player: &Player,
    ) {
        if self.now < officer.ends {
            return;
        }
        let mut place = self.objects[&id].place;
        place.translation = self.free_place_near(id, place.translation);
        self.shift_past(id, place, player);
        officer.does = Does::Ready;
        enemy.seeks = self.now;
    }

    /// Stands, and looks at somebody.
    pub(super) fn stand_by(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        whom: Option<DVec3>,
        player: &mut Player,
    ) {
        if self.own_goal(id).is_some() {
            self.halt(id);
        }
        self.keep_showing(enemy, enemy.calm);
        if let Some(whom) = whom
            && self.bearing(id, whom).abs() > LOOKS_BESIDE
        {
            self.face(id, whom, player);
        }
    }

    /// Whoever is late is put where the map waits, or beside it if somebody stands there, while the player does
    /// not look, or in any case. Returns whether that was done.
    pub(super) fn put_there(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        there: DAffine3,
        in_any_case: bool,
    ) -> bool {
        let own = self.objects[&id].place.translation;
        let place = self.free_place_near(id, there.translation);
        let is_seen = [own, place]
            .iter()
            .any(|feet| self.is_seen(*feet, self.look));
        let is_far = place.distance(own) > ARRIVES_WITHIN;
        let goes = is_far && (!is_seen || in_any_case);
        if goes {
            self.halt(id);
            self.shift(id, standing(yaw_of(&there), place));
            enemy.detour = None;
        }
        goes
    }

    /// Nobody hurts Alyx or Barney while the map leads them: else a save would be loaded in the middle of the
    /// story. And in a second they never take more than so much.
    pub(super) fn may_hurt_companion(
        &self,
        id: Id,
        enemy: &mut Enemy,
        blow: &mut Blow,
        most: f64,
    ) -> bool {
        let is_busy = self.is_led(id) || self.is_scripted(id);
        let Mind::Police(officer) = &mut enemy.mind else {
            return false;
        };
        if is_busy || self.now < officer.spared {
            return false;
        }
        blow.amount = blow.amount.min(most);
        officer.spared = self.now + steps(blow.amount / most);
        true
    }

    /// Whoever was not hurt for a while gets better, Alyx also under fire.
    pub(super) fn recover(&mut self, enemy: &mut Enemy) {
        let full = self.full_health(enemy);
        let is_time = self.now.is_multiple_of(steps(CITIZEN_RECOVERS));
        let is_calm = is_alyx(enemy) || self.now >= enemy.push.0 + steps(RECOVERS_AFTER);
        if let Some(health) = &mut enemy.health
            && is_time
            && is_calm
        {
            *health = (*health + 1.0).min(full.max(*health));
        }
    }
}

/// The map does not go on without him, so much is decided only for him.
pub(crate) fn is_grigori(enemy: &Enemy) -> bool {
    enemy.breed.class == "npc_monk"
}

/// Alyx with her gun. The map is over if she dies.
pub(crate) fn is_alyx(enemy: &Enemy) -> bool {
    enemy.breed.class == ARMED_ALYX
}

/// Alyx and Barney, without whom the map does not go on: so much hurts them in a second at most.
pub(super) fn takes_at_most(enemy: &Enemy) -> Option<f64> {
    match enemy.breed.class {
        ARMED_ALYX => Some(ALYX_TAKES),
        ARMED_BARNEY => Some(BARNEY_TAKES),
        _ => None,
    }
}

/// How far the nearest of them is from a place.
fn room_from(foes: &[DVec3], place: DVec3) -> f64 {
    let far = foes.iter().map(|foe| foe.distance(place));
    far.fold(f64::MAX, f64::min)
}
