//! What a map makes groups of policemen do: attack along its points, fight more or less boldly, and
//! hide at other points than before. `docs/behaviour/enemies.md`, sections 3.2 and 3.5 to 3.7.

use std::collections::BTreeSet;

use glam::{DVec3, dvec3};
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::keep;

use super::allies::{Company, Escort, Order, is_grigori};
use super::numbers::*;
use super::police::{Does, Holds, Officer};
use super::{Enemy, HUMAN, Mind};
use crate::Game;
use crate::object::{Id, Keys, Kind};
use crate::people::{shortest, yaw_of};
use crate::signals::steps;

/// `ai_goal_assault` and `ai_goal_standoff`.
pub struct Mission {
    /// Whom it is for: a name, or the start of one and `*`. Others can come later.
    actor: String,
    task: Task,
    is_on: bool,
    /// Those who have it already.
    known: BTreeSet<Id>,
    /// The same for those who do not fight.
    escorts: Vec<Escort>,
}
keep!(struct Mission { actor, task, is_on, known, escorts });

enum Task {
    /// The name of the points where they gather.
    Attack {
        rally: String,
        /// They wait there for the signal `BeginAssault`.
        waits: bool,
        has_begun: bool,
    },
    Defend(Manner),
    /// `ai_goal_lead` and `ai_goal_follow`, with the name of where to or whom.
    Accompany(Company, String),
    /// `ai_changehintgroup`: other points for those whom it finds.
    Regroup {
        /// It finds those who have its name as their group, and not as their own name or class.
        by_group: bool,
        radius: f64,
        group: String,
        is_bound: bool,
    },
}
keep!(enum Task {
    Attack { rally, waits, has_begun }, Defend(manner), Accompany(company, name), Regroup { by_group,
    radius, group, is_bound },
});

/// How boldly somebody fights: the table in 3.5.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    /// He hides to load, if there is something to hide behind.
    pub hides_to_load: bool,
    /// Seconds between two bursts, from and to.
    pub pauses: [f64; 2],
    /// Which of the bursts of his gun he fires.
    pub burst: usize,
    /// How often he hides when he is hurt.
    pub hides_when_hurt: f64,
    /// After so many seconds he forgets a foe whom he does not see.
    pub forgets: f64,
    /// What he does when the fight has changed. `None` for whom the map says nothing.
    pub reacts: Option<Reaction>,
    /// He stays behind his cover as long as it is one (`stayatcover`).
    pub stays_in_cover: bool,
}
keep!(struct Manner { hides_to_load, pauses, burst, hides_when_hurt, forgets, reacts, stays_in_cover });

/// `hintgroupchangereaction` (3.7): when he looks for another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reaction {
    /// When he has nothing else to do.
    AtEase,
    /// When he would hide anyway.
    WhenHiding,
    AtOnce,
}
keep!(
    enum Reaction {
        AtEase,
        WhenHiding,
        AtOnce,
    }
);

/// For whom the map says nothing: like the middle step, which maps ask for most often.
pub const USUAL: Manner = Manner {
    hides_to_load: true,
    pauses: PAUSES,
    burst: 0,
    hides_when_hurt: HIDES_WHEN_HURT,
    forgets: FORGETS_AFTER,
    reacts: None,
    stays_in_cover: false,
};

/// By the key `Aggressiveness`. Bursts and pauses are those of the 28 `env_gunfire` of the maps, by the
/// share of the time in which they fire: 6, 11, 23, 42 and 60 percent. How often he hides when he is
/// hurt: three times in a life, twice, once, every second one of them, never. When he forgets: the times
/// that `assaulttimeout` has most often in the maps, 3 at 252 of 466 points.
const MANNERS: [Manner; 5] = [
    Manner {
        pauses: [5.0, 9.0],
        hides_when_hurt: 0.25,
        ..USUAL
    },
    Manner {
        pauses: [2.0, 5.0],
        hides_when_hurt: 0.17,
        forgets: 5.0,
        ..USUAL
    },
    Manner {
        forgets: 3.0,
        ..USUAL
    },
    Manner {
        burst: 1,
        hides_when_hurt: 0.04,
        forgets: 2.0,
        ..USUAL
    },
    Manner {
        // To load takes 2.17 s and his pauses are shorter: whoever went away for it would fall silent.
        hides_to_load: false,
        pauses: [0.1, 1.0],
        burst: 2,
        hides_when_hurt: 0.0,
        forgets: 1.0,
        ..USUAL
    },
];

/// By a number of the map. What the table does not say stays as in `other`.
fn manner_of(number: &str, other: Manner) -> Manner {
    let number = number.trim().parse().ok();
    let manner = number.and_then(|number: usize| MANNERS.get(number));
    Manner {
        reacts: other.reacts,
        stays_in_cover: other.stays_in_cover,
        ..manner.copied().unwrap_or(USUAL)
    }
}

impl Mission {
    /// `None` for classes that are no such goals.
    pub fn of(class: &str, entity: &Entity) -> Option<Self> {
        let task = match class {
            "ai_goal_assault" => Task::Attack {
                rally: entity.name("rallypoint"),
                waits: entity.whole("assaultcue") == 1,
                has_begun: false,
            },
            "ai_goal_standoff" => Task::Defend(Manner {
                reacts: Some(match entity.whole("hintgroupchangereaction") {
                    1 => Reaction::WhenHiding,
                    2 => Reaction::AtOnce,
                    _ => Reaction::AtEase,
                }),
                stays_in_cover: entity.is_on("stayatcover"),
                ..manner_of(&entity.text("Aggressiveness"), USUAL)
            }),
            "ai_changehintgroup" => Task::Regroup {
                by_group: entity.whole("searchtype") == 2,
                radius: entity.number("radius").unwrap_or_default(),
                group: entity.name("newhintgroup"),
                is_bound: entity.is_on("hintlimiting"),
            },
            _ => {
                let goal = match entity.name("goal") {
                    name if name.is_empty() => "!player".to_owned(),
                    name => name,
                };
                Task::Accompany(Company::of(class, entity)?, goal)
            }
        };
        Some(Self {
            actor: match task {
                Task::Regroup { .. } => entity.name("searchname"),
                _ => entity.name("actor"),
            },
            task,
            is_on: entity.is_on("StartActive"),
            known: BTreeSet::new(),
            escorts: Vec::new(),
        })
    }
}

/// What somebody does in an attack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attack {
    goal: Id,
    /// The point where he goes or stands.
    pub point: Id,
    stage: Stage,
    /// Since when he stands there or has seen nobody from there, or has not come nearer.
    since: u64,
    /// How near he has come.
    nearest: f64,
    /// Since when he should be at this point and is not.
    begun: u64,
    /// No way leads to his foe. Until this step he keeps to his point.
    keeps: u64,
    /// He has left his way or his point for a foe.
    pub hunts: bool,
}
keep!(struct Attack { goal, point, stage, since, begun, nearest, keeps, hunts });

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// On the way to where all of them gather, and there.
    Gathers,
    Waits,
    /// On the way to a point of the attack, and there.
    Goes,
    Holds,
}
keep!(
    enum Stage {
        Gathers,
        Waits,
        Goes,
        Holds,
    }
);

impl Attack {
    /// He is not at his point yet, or an ally has run away from there.
    pub fn is_away(&self, own: DVec3, there: DVec3) -> bool {
        matches!(self.stage, Stage::Gathers | Stage::Goes)
            || (there - own).truncate().length() > 2.0 * THERE
    }

    /// How far he is, from 1 on.
    pub fn progress(&self) -> usize {
        self.stage as usize + 1
    }

    fn new(goal: Id, point: Id, stage: Stage, since: u64) -> Self {
        Self {
            goal,
            point,
            stage,
            since,
            nearest: f64::INFINITY,
            begun: since,
            keeps: 0,
            hunts: false,
        }
    }
}

/// Bit of an `assault_assaultpoint`: whoever comes there goes on at once.
const GOES_ON: u32 = 1;

/// Whether the map holds somebody in the air who shall come down on a rope.
pub fn hangs_on_rope(entity: &Entity) -> bool {
    headwater_world::ropes::hangs(entity)
}

impl Game {
    pub(crate) fn tell_goal(
        &mut self,
        id: Id,
        goal: &mut Mission,
        input: &str,
        parameter: &str,
    ) -> bool {
        match (input, &mut goal.task) {
            ("setaggressiveness", Task::Defend(manner)) => {
                *manner = manner_of(parameter, *manner);
                let manner = *manner;
                for man in &goal.known {
                    self.with_officer(*man, |_, officer| {
                        officer.manner = manner;
                        officer.unsettle();
                    });
                }
                return true;
            }
            ("activate", Task::Regroup { .. }) => {
                self.regroup(id, goal);
                return true;
            }
            ("activate", _) => goal.is_on = true,
            ("deactivate", _) => goal.is_on = false,
            ("beginassault", Task::Attack { has_begun, .. }) => *has_begun = true,
            _ => return false,
        }
        if input != "beginassault" {
            for own in std::mem::take(&mut goal.escorts) {
                self.halt(own.man);
            }
            // Whoever had it can get it again.
            for man in std::mem::take(&mut goal.known) {
                self.with_officer(man, |_, officer| {
                    officer.attack.take_if(|attack| attack.goal == id);
                    officer.order.take_if(|order| order.by == id);
                    if let Task::Defend(_) = goal.task {
                        officer.manner = USUAL;
                    }
                });
            }
        }
        true
    }

    fn with_officer(&mut self, id: Id, act: impl FnOnce(&mut Self, &mut Officer)) {
        if !self.is_living_enemy(id) {
            return;
        }
        self.with_kind(id, |game, kind| {
            if let Kind::Enemy(enemy) = kind
                && let Mind::Police(officer) = &mut enemy.mind
            {
                act(game, officer);
            }
        });
    }

    /// Those whom it finds have other points from now on, or none.
    fn regroup(&mut self, id: Id, goal: &Mission) {
        let Task::Regroup {
            by_group,
            radius,
            group,
            is_bound,
        } = &goal.task
        else {
            return;
        };
        let place = self.objects[&id].place.translation;
        let found = if *by_group {
            self.people.iter().copied().collect()
        } else {
            self.find(&goal.actor)
        };
        for man in found {
            let Some(object) = self.objects.get(&man) else {
                continue;
            };
            if *radius > 0.0 && object.place.translation.distance(place) > *radius {
                continue;
            }
            self.with_officer(man, |_, officer| {
                if !by_group || officer.group == goal.actor {
                    officer.take_group(group, *is_bound);
                }
            });
        }
    }

    /// Looks for policemen who do not know of it yet.
    pub(crate) fn run_goal(&mut self, id: Id, goal: &mut Mission) {
        let is_turn = (self.now + u64::from(id)).is_multiple_of(steps(LOOKS_EVERY));
        if !goal.is_on || !is_turn {
            return;
        }
        goal.known.retain(|man| self.people.contains(man));
        goal.escorts.retain_mut(|own| self.escort(own));
        for man in self.find(&goal.actor) {
            if goal.known.contains(&man) || !self.people.contains(&man) {
                continue;
            }
            if !self.is_living_enemy(man) {
                if let Task::Accompany(company, whom) = &goal.task
                    && let Some(whom) = self.find(whom).first().copied()
                {
                    goal.known.insert(man);
                    let order = Order::new(id, *company, whom, self.now);
                    goal.escorts.push(Escort::new(man, order));
                }
                continue;
            }
            let attack = match &goal.task {
                Task::Attack { rally, .. } => {
                    let Some(point) = self.rally_for(man, rally) else {
                        continue;
                    };
                    Some(Attack::new(id, point, Stage::Gathers, self.now))
                }
                Task::Defend(_) | Task::Regroup { .. } | Task::Accompany(..) => None,
            };
            let order = match &goal.task {
                Task::Accompany(company, whom) => {
                    let Some(whom) = self.find(whom).first().copied() else {
                        continue;
                    };
                    Some(Order::new(id, *company, whom, self.now))
                }
                _ => None,
            };
            goal.known.insert(man);
            self.with_officer(man, |_, officer| match goal.task {
                Task::Attack { .. } => officer.attack = attack,
                Task::Defend(manner) => officer.manner = manner,
                Task::Accompany(..) => officer.order = order,
                Task::Regroup { .. } => {}
            });
        }
    }

    fn key_of(&self, id: Id) -> &Entity {
        &self.entities[self.objects[&id].entity]
    }

    /// Of the points with this name the one with the highest `priority` that nobody else has, and of
    /// these the nearest.
    fn rally_for(&self, man: Id, name: &str) -> Option<Id> {
        let own = self.objects[&man].place.translation;
        let is_taken = |point: Id| {
            self.people.iter().any(|other| {
                matches!(&self.objects[other].kind, Kind::Enemy(enemy)
                    if matches!(&enemy.mind, Mind::Police(officer)
                        if officer.attack.is_some_and(|attack| attack.point == point)))
            })
        };
        let points = self.find(name).into_iter().map(|point| {
            let priority = self.key_of(point).whole("priority");
            let far = self.objects[&point].place.translation.distance(own);
            (is_taken(point), -priority, far, point)
        });
        let best = points.min_by(|a, b| {
            let order = (a.0, a.1).cmp(&(b.0, b.1));
            order.then(a.2.total_cmp(&b.2))
        });
        best.map(|(.., point)| point)
    }

    /// One of the points with this name.
    fn point_called(&mut self, name: &str) -> Option<Id> {
        if name.is_empty() {
            return None;
        }
        let points = self.find(name);
        let one = (self.random() * points.len() as f64) as usize;
        points.get(one).copied()
    }

    /// One step of an attack. Returns whether there is nothing else to do: a foe or an empty gun may
    /// need him.
    pub(super) fn attack(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        run: &'static str,
        player: &mut Player,
    ) -> bool {
        officer.stays = false;
        let Some(attack) = officer.attack else {
            return false;
        };
        if !self.objects.contains_key(&attack.point) || !self.objects.contains_key(&attack.goal) {
            officer.attack = None;
            return false;
        }
        let there = self.objects[&attack.point].place;
        let key = self.key_of(attack.point).clone();
        let target = self.target(enemy, player);
        let foe = target.filter(|_| enemy.senses.foe.is_some_and(|foe| foe.is_seen));
        let has_to_load = self.is_empty(officer) && !officer.is_loading();
        if target.is_some() && !officer.is_drawn() || foe.is_some() && has_to_load {
            officer.stays = matches!(attack.stage, Stage::Waits | Stage::Holds);
            return false;
        }
        let own = self.objects[&id].place.translation;
        let is_away = attack.is_away(own, there.translation);
        let mut attack = attack;
        if !is_away {
            attack.begun = self.now;
        }
        // The map does not go on before Grigori is there, whatever has kept him.
        let late = self.now.saturating_sub(attack.begun);
        if is_grigori(enemy)
            && is_away
            && late >= steps(LATE)
            && self.put_there(id, enemy, there, late >= steps(TOO_LATE))
        {
            return true;
        }
        let is_pressed = foe.is_some_and(|foe| foe.distance(own) < DEFENDS_WITHIN);
        if self.is_ally(enemy) && is_pressed && !officer.passes {
            // He cannot shoot while he walks.
            if self.own_goal(id).is_some() {
                self.halt(id);
            }
            officer.attack = Some(Attack {
                since: self.now,
                ..attack
            });
            return false;
        }
        let hunts = self.is_diverted(id, enemy, officer, &mut attack, player);
        attack.hunts = hunts;
        match attack.stage {
            Stage::Gathers | Stage::Goes => {
                if attack.stage == Stage::Goes && foe.is_some() && key.is_on("clearoncontact") {
                    self.leave_point(id, officer, attack, &key);
                    return true;
                }
                if attack.stage == Stage::Goes && hunts {
                    // Afterwards the way begins anew.
                    officer.attack = Some(Attack {
                        since: self.now,
                        nearest: f64::INFINITY,
                        ..attack
                    });
                    return false;
                }
                let place = self.floor_at(there.translation);
                let place = place.unwrap_or(there.translation);
                let left = place - self.objects[&id].place.translation;
                let near = key.number("assaulttolerance").unwrap_or(ARRIVES_WITHIN);
                // Where another one stands already he does not have to push his way.
                let near = if self.is_taken(id, place) {
                    near * 2.0
                } else {
                    near
                };
                let is_there =
                    left.truncate().length() < near.max(THERE) && left.z.abs() < HUMAN.height;
                // He may walk to and fro before something that is in the way.
                let far = left.length();
                let mut attack = attack;
                if far < attack.nearest - THERE {
                    (attack.nearest, attack.since) = (far, self.now);
                }
                officer.attack = Some(attack);
                let gives_up =
                    !is_grigori(enemy) && self.now >= attack.since + steps(NO_WAY_TO_POINT);
                let walks = !is_there && !gives_up && self.go(id, enemy, place, run, player);
                if walks {
                    self.crouch(id, enemy, false);
                    if let Some(foe) = foe {
                        self.shoot_on_the_way(id, enemy, officer, foe, player);
                    }
                } else if is_there || gives_up {
                    // The map waits for this signal, whether there is a way or not. He makes the last
                    // steps all the same, if nobody stands there.
                    if gives_up || self.is_taken(id, place) {
                        self.halt(id);
                    }
                    self.fire(attack.point, "OnArrival", "", id);
                    let gathers = attack.stage == Stage::Gathers;
                    let stage = if gathers { Stage::Waits } else { Stage::Holds };
                    let attack = Attack {
                        stage,
                        since: self.now,
                        ..attack
                    };
                    officer.attack = Some(attack);
                    // Without a next one the attack is over for him, and he goes for whom he knows of.
                    if !gathers && key.flags() & GOES_ON != 0 {
                        self.leave_point(id, officer, attack, &key);
                    }
                } else {
                    // He looks for a way again soon.
                    self.keep_showing(enemy, enemy.calm);
                    return target.is_none();
                }
                return true;
            }
            Stage::Waits => {
                let goal = &self.objects[&attack.goal].kind;
                let may_go = matches!(goal, Kind::Mission(Mission {
                    task: Task::Attack { waits, has_begun, .. },
                    ..
                }) if !waits || *has_begun);
                let since = if may_go { attack.since } else { self.now };
                officer.attack = Some(Attack { since, ..attack });
                let delay = key.number("assaultdelay").unwrap_or_default();
                if may_go && self.now >= since + steps(delay) {
                    let next = self.point_called(&key.name("assaultpoint"));
                    self.advance_attack(officer, attack.goal, next);
                    enemy.seeks = self.now;
                    return true;
                }
            }
            Stage::Holds => {
                if key.is_on("forcecrouch") {
                    self.crouch(id, enemy, true);
                }
                let since = if foe.is_some() || hunts {
                    self.now
                } else {
                    attack.since
                };
                officer.attack = Some(Attack { since, ..attack });
                if hunts {
                    return false;
                }
                let time = key.number("assaulttimeout").unwrap_or_default();
                // Who shall never leave a point does so all the same if another one follows.
                let stays = key.is_on("nevertimeout") && key.name("nextassaultpoint").is_empty();
                if !stays && self.now >= since + steps(time) {
                    enemy.seeks = self.now;
                    self.leave_point(id, officer, attack, &key);
                    return true;
                }
            }
        }
        // Grigori may have run away from somebody, and others may have followed one. Then they come back.
        let is_away = attack.is_away(own, there.translation);
        let comes_back =
            key.is_on("allowdiversion") || is_grigori(enemy) && (foe.is_none() || officer.passes);
        if comes_back && is_away {
            let place = self.floor_at(there.translation);
            self.go(id, enemy, place.unwrap_or(there.translation), run, player);
            return true;
        }
        // He stands there, and fights from there.
        officer.stays = true;
        if self.own_goal(id).is_some() {
            if let Some(foe) = foe {
                self.shoot_on_the_way(id, enemy, officer, foe, player);
            }
            return true;
        }
        if target.is_some() {
            return false;
        }
        self.halt(id);
        self.keep_showing(enemy, enemy.calm);
        let own = self.objects[&id].place.translation;
        let ahead = there.transform_vector3(dvec3(100.0, 0.0, 0.0));
        if shortest(yaw_of(&there) - yaw_of(&self.objects[&id].place)).abs() > 1.0 {
            self.face(id, own + ahead, player);
        }
        true
    }

    /// `allowdiversion`: whether he leaves his way or his point for a foe now.
    fn is_diverted(
        &self,
        id: Id,
        enemy: &mut Enemy,
        officer: &Officer,
        attack: &mut Attack,
        player: &Player,
    ) -> bool {
        let key = self.key_of(attack.point);
        let own = self.objects[&id].place.translation;
        let there = self.objects[&attack.point].place.translation;
        let (Some(foe), Some(place)) = (enemy.senses.foe, self.target(enemy, player)) else {
            return false;
        };
        let radius = key.number("allowdiversionradius").unwrap_or_default();
        let is_far = radius > 0.0 && place.distance(there) >= radius;
        if !key.is_on("allowdiversion") || is_far {
            return false;
        }
        let goal = self.own_goal(id);
        // The last steps to a point he makes all the same: only from there he may see somebody.
        let ends_there = |to: DVec3| (to - there).truncate().length() < ARRIVES_WITHIN;
        if attack.stage == Stage::Holds && goal.is_some_and(ends_there) {
            return false;
        }
        if foe.is_seen
            && matches!(officer.holds, Holds::Gun(gun) if place.distance(own) <= gun.range)
        {
            // Something may be before his gun, as the rail of the upper floor of `d2_prison_07`.
            if self.line_of_fire(id, enemy, player).is_some() {
                return true;
            }
            // Whoever runs to his foe already goes on: at the next corner he would only lose him again.
            if attack.stage == Stage::Goes && !attack.hunts {
                return false;
            }
        }
        // From the balcony on that map no way leads to the player.
        let is_vain = self.persons.get(&id).is_some_and(|own| own.vain > 0);
        if goal.is_none() && is_vain && self.now >= attack.keeps {
            attack.keeps = self.now + steps(NO_WAY_TO_POINT);
            enemy.seeks = self.now;
        }
        let time = steps(key.number("assaulttimeout").unwrap_or_default());
        self.now >= attack.keeps && (foe.is_seen || self.now < foe.seen + time)
    }

    /// He is done with a point. The next one follows, if there is one.
    fn leave_point(&mut self, id: Id, officer: &mut Officer, attack: Attack, key: &Entity) {
        self.fire(attack.point, "OnAssaultClear", "", id);
        let next = self.point_called(&key.name("nextassaultpoint"));
        self.advance_attack(officer, attack.goal, next);
    }

    /// To a point of the attack, which may have a group of points for as long as it lasts, or to its end.
    fn advance_attack(&mut self, officer: &mut Officer, goal: Id, next: Option<Id>) {
        officer.attack = next.map(|point| Attack::new(goal, point, Stage::Goes, self.now));
        let group = next.map(|point| self.key_of(point).name("assaultgroup"));
        match group {
            Some(group) if !group.is_empty() => {
                officer.take_group(&group, false);
                officer.group_ends = true;
            }
            None if officer.group_ends => officer.take_group("", false),
            _ => {}
        }
    }

    /// He runs on and shoots at whom he sees.
    pub(super) fn shoot_on_the_way(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        officer: &mut Officer,
        foe: DVec3,
        player: &Player,
    ) {
        self.look_aside(id, foe);
        if self.is_ally(enemy) {
            // He has to stand for that.
            return;
        }
        self.fire_burst(id, enemy, officer, foe, player);
        officer.does = Does::Ready;
    }

    /// They come down one after another at the same place, and the first may still be there. Then the
    /// next one steps aside: to the nearest place with nobody in it.
    pub(super) fn step_aside(&mut self, id: Id, enemy: &mut Enemy, officer: &mut Officer) {
        let own = self.objects[&id].place.translation;
        if !self.is_taken(id, own) {
            return;
        }
        let around = (0..8).filter_map(|n| {
            let angle = f64::from(n) * std::f64::consts::FRAC_PI_4;
            let aside = dvec3(angle.cos(), angle.sin(), 0.0) * (HUMAN_ROOM + THERE);
            let up = DVec3::Z * HUMAN.height / 2.0;
            let place = self.floor_at(own + aside)?;
            self.is_clear(own + up, place + up).then_some(place)
        });
        let place = around.into_iter().find(|place| !self.is_taken(id, *place));
        if let Some(place) = place {
            self.set_out(id, enemy, officer, place, Does::Moves);
        }
    }
}
