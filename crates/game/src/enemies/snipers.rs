//! The sniper: nobody sees more of him than a beam. He leads it to whom he sees, holds it there, and then a
//! bullet comes that flies so slowly that one can get away from it. `docs/behaviour/enemies.md`, section 20.
//!
//! shortcut: only explosions hurt him. Fire does too in the document, but nothing in the maps throws it.
//! shortcut: the key `misses` does nothing, all snipers of the maps have 0 there.

use std::collections::VecDeque;

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::enemies::BODY_OF_SNIPER;
use headwater_world::items::PATTERN;
use headwater_world::keep;

use super::numbers::*;
use super::{Enemy, Mind, box_of_body, crosses};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::grenades::Charge;
use crate::kit::number;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::people::yaw_of;
use crate::signals::steps;
use crate::weapons::BULLET;

const FIRES: &str = "NPC_Sniper.FireBullet";
const LOADS: &str = "NPC_Sniper.Reload";
const PASSES: &str = "NPC_Sniper.SonicBoom";
pub const SOUNDS: [&str; 3] = [FIRES, LOADS, PASSES];
pub const DIES: [&str; 1] = ["NPC_Sniper.Die"];

/// Bits of `spawnflags`: he leaves no body, and he is not there yet.
const LEAVES_NO_BODY: u32 = 262_144;
const IS_OFF: u32 = 524_288;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    /// The beam goes from one place to another one until this step, and then he may shoot there.
    Searches {
        from: DVec3,
        to: DVec3,
        since: u64,
        ends: u64,
        shoots: bool,
    },
    /// It comes to his foe, and stays there until this step.
    Aims {
        from: DVec3,
        since: u64,
        ends: u64,
    },
    /// His foe is gone. He waits there until this step.
    Waits(u64),
    /// Without a beam.
    Loads(u64),
    Hides(u64),
}
keep!(
    enum Does {
        Searches { from, to, since, ends, shoots },
        Aims { from, since, ends },
        Waits(own),
        Loads(own),
        Hides(own),
    }
);

pub struct Sniper {
    is_on: bool,
    does: Does,
    /// Where the beam ends if nothing is in between.
    aim: DVec3,
    /// The points that he looks at while he sees nobody.
    group: String,
    /// How long he holds it on somebody who is not the player, and how much longer at most.
    paints: [f64; 2],
    /// Where his foe was in the last second.
    path: VecDeque<DVec3>,
    /// A bullet in the air: where it is, how fast, and whether the player has heard it.
    bullet: Option<(DVec3, DVec3, bool)>,
}
keep!(struct Sniper { is_on, does, aim, group, paints, path, bullet });

impl Sniper {
    pub fn new(entity: &Entity, place: DAffine3) -> Self {
        let key = |key: &str, usual: f64| entity.number(key).unwrap_or(usual).max(0.0);
        Self {
            is_on: entity.flags() & IS_OFF == 0,
            does: Does::Waits(0),
            aim: place.transform_point3(DVec3::X * SNIPER_SEES),
            group: String::new(),
            paints: [
                key("PaintInterval", SNIPER_PAINTS),
                key("PaintIntervalVariance", 0.0),
            ],
            path: VecDeque::new(),
            bullet: None,
        }
    }

    fn shows_beam(&self) -> bool {
        self.is_on && !matches!(self.does, Does::Loads(_) | Does::Hides(_))
    }
}

/// The end of a beam on its way from one place to another one, as seen from here.
fn swing(eyes: DVec3, ends: [DVec3; 2], share: f64) -> DVec3 {
    let [from, to] = ends.map(|end| (end - eyes).normalize_or_zero());
    eyes + from.lerp(to, share) * SNIPER_SEES
}

/// The line that somebody has gone lately turns to the other side at least twice.
fn zigzags(path: &VecDeque<DVec3>) -> bool {
    let ways: Vec<_> = path
        .iter()
        .zip(path.iter().skip(1))
        .map(|(from, to)| (to - from).truncate())
        .filter(|way| way.length() > 1.0)
        .collect();
    let turns = ways.windows(2).filter(|pair| pair[0].dot(pair[1]) < 0.0);
    turns.count() >= 2
}

impl Game {
    /// The beams of the snipers, from the eye to what they meet.
    pub fn beams(&self) -> impl Iterator<Item = [DVec3; 2]> {
        self.objects.values().filter_map(|object| {
            let Kind::Enemy(enemy) = &object.kind else {
                return None;
            };
            let Mind::Sniper(sniper) = &enemy.mind else {
                return None;
            };
            let from = object.place.translation;
            let way = (sniper.aim - from).normalize_or_zero() * SNIPER_SEES;
            sniper.shows_beam().then(|| {
                let met = self.trace(BULLET, from, way);
                [from, met.map_or(from + way, |own| own.place)]
            })
        })
    }

    pub(super) fn tell_sniper(
        &mut self,
        sniper: &mut Sniper,
        input: &str,
        parameter: &str,
    ) -> bool {
        match input {
            "enablesniper" => sniper.is_on = true,
            "disablesniper" => sniper.is_on = false,
            "sweepgrouprandomly" => {
                sniper.group = parameter.trim().to_ascii_lowercase();
                if let Does::Waits(ends) = &mut sniper.does {
                    *ends = self.now;
                }
            }
            "stopsweeping" => sniper.group = String::new(),
            // To one point, or to the points with this name.
            _ if input.starts_with("sweeptarget") => {
                let found = self.find(parameter);
                if let Some(point) = found.first() {
                    let to = self.objects[point].place.translation;
                    let seconds = self.entities[self.objects[point].entity].number("speed");
                    self.sweep(sniper, to, seconds.unwrap_or(SNIPER_SEARCHES), false);
                }
            }
            _ => return false,
        }
        true
    }

    fn sweep(&self, sniper: &mut Sniper, to: DVec3, seconds: f64, shoots: bool) {
        sniper.does = Does::Searches {
            from: sniper.aim,
            to,
            since: self.now,
            ends: self.now + steps(seconds.max(0.1)),
            shoots,
        };
    }

    /// One step of him.
    pub(super) fn snipe(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        sniper: &mut Sniper,
        player: &mut Player,
    ) {
        if let Some(bullet) = sniper.bullet.take() {
            sniper.bullet = self.fly_slowly(id, bullet, player);
        }
        if !sniper.is_on {
            return;
        }
        let eyes = self.objects[&id].place.translation;
        if self.grenade_near(eyes, SNIPER_FEELS).is_some() {
            // Until nothing is there that can explode.
            sniper.does = Does::Hides(self.now + 1);
        }
        let foe = enemy
            .senses
            .sees()
            .filter(|foe| self.is_foe_there(id, enemy, *foe));
        let chest = foe.map(|foe| {
            let [min, max] = self.box_around(foe, player);
            min.midpoint(max)
        });
        if let Some(chest) = chest
            && self
                .now
                .is_multiple_of(steps(SNIPER_REMEMBERS / SNIPER_POINTS))
        {
            sniper.path.push_back(chest);
            while sniper.path.len() > SNIPER_POINTS as usize {
                sniper.path.pop_front();
            }
        }
        let share = |since: u64, ends: u64| {
            let whole = (ends - since).max(1) as f64;
            ((self.now - since) as f64 / whole).min(1.0)
        };
        match sniper.does {
            Does::Hides(ends) if self.now < ends => {}
            Does::Loads(ends) if self.now < ends => {}
            Does::Aims { from, since, ends } => match foe.zip(chest) {
                None => sniper.does = Does::Waits(self.now + steps(SNIPER_WAITS)),
                Some((foe, chest)) => {
                    let there = share(since, since + steps(SNIPER_COMES));
                    sniper.aim = swing(eyes, [from, chest], there);
                    if self.now >= ends {
                        let velocity = self.speed_of(foe, player);
                        self.fire_slowly(id, sniper, chest, velocity);
                    }
                }
            },
            _ if foe.is_some() => {
                let seconds = match foe {
                    Some(PLAYER) => SNIPER_WARNS,
                    _ => sniper.paints[0] + sniper.paints[1] * self.random(),
                };
                sniper.path.clear();
                sniper.does = Does::Aims {
                    from: sniper.aim,
                    since: self.now,
                    ends: self.now + steps(SNIPER_COMES + seconds),
                };
            }
            Does::Waits(ends) if self.now < ends => {}
            Does::Searches {
                from,
                to,
                since,
                ends,
                shoots,
            } => {
                sniper.aim = swing(eyes, [from, to], share(since, ends));
                if self.now >= ends {
                    if shoots {
                        self.fire_slowly(id, sniper, to, DVec3::ZERO);
                    } else {
                        self.look_elsewhere(id, sniper, player);
                    }
                }
            }
            _ => self.look_elsewhere(id, sniper, player),
        }
    }

    fn speed_of(&self, who: Id, player: &Player) -> DVec3 {
        if who == PLAYER {
            player.velocity()
        } else {
            self.walks(who)
        }
    }

    /// The beam goes to something that breaks near where the player looks, or else to one of his points.
    fn look_elsewhere(&mut self, id: Id, sniper: &mut Sniper, player: &Player) {
        let from = self.objects[&id].place.translation;
        let eyes = player.eyes();
        let ahead = crate::hands::ahead(self.look);
        let near = self.objects.iter().filter_map(|(thing, object)| {
            let is_it = matches!(object.kind, Kind::Breakable(_) | Kind::Thing(_));
            let breaks = is_it && object.is_solid && object.is_visible;
            let breaks = breaks && self.toughness(*thing).is_some_and(|own| own.health > 0.0);
            let [min, max] = self.world.bounds(object.mover.filter(|_| breaks)?);
            let middle = min.midpoint(max);
            let along = (middle - eyes).dot(ahead);
            let aside = middle.distance(eyes + ahead * along);
            (along > 0.0 && aside < SNIPER_BESIDE).then_some((aside, middle))
        });
        let mut near: Vec<_> = near.collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The nearest few that he can see.
        let seen = near.into_iter().take(LOOKS_FOR);
        let seen = seen.map(|(_, middle)| middle);
        let thing = seen.into_iter().find(|middle| {
            let met = self.trace(BULLET, from, *middle - from);
            met.is_none_or(|own| own.place.distance(*middle) < SNIPER_FEELS)
        });
        if let Some(thing) = thing {
            let shoots = self.random() < SNIPER_SHOOTS_THINGS;
            self.sweep(sniper, thing, SNIPER_SEARCHES, shoots);
            return;
        }
        let group = &sniper.group;
        let is_point = |entity: &Entity| {
            entity.name("classname") == "info_snipertarget"
                && !group.is_empty()
                && entity.name("groupname") == *group
        };
        let points = self.entities.iter().filter(|entity| is_point(entity));
        let points: Vec<_> = points.cloned().collect();
        if points.is_empty() {
            sniper.does = Does::Waits(self.now + steps(SNIPER_WAITS));
            return;
        }
        let point = &points[(self.random() * points.len() as f64) as usize];
        let to = headwater_world::placement::exact(point).translation;
        let seconds = point.number("speed").unwrap_or(SNIPER_SEARCHES);
        self.sweep(sniper, to, seconds, false);
    }

    /// The bullet leaves towards where somebody will be when it gets there.
    fn fire_slowly(&mut self, id: Id, sniper: &mut Sniper, at: DVec3, velocity: DVec3) {
        let from = self.objects[&id].place.translation;
        let goal = if zigzags(&sniper.path) {
            // He does not know to which side next.
            let sum: DVec3 = sniper.path.iter().sum();
            sum / sniper.path.len() as f64
        } else {
            at + velocity * at.distance(from) / SNIPER_BULLET
        };
        let way = (goal - from).normalize_or_zero();
        sniper.bullet = Some((from, way * SNIPER_BULLET, false));
        sniper.does = Does::Loads(self.now + steps(SNIPER_LOADS));
        self.utter(id, FIRES);
        self.utter(id, LOADS);
    }

    /// One step of a bullet that takes its time. `None` when it has met something.
    fn fly_slowly(
        &mut self,
        id: Id,
        (from, velocity, was_heard): (DVec3, DVec3, bool),
        player: &Player,
    ) -> Option<(DVec3, DVec3, bool)> {
        let way = velocity * TICK.as_secs_f64();
        let amount = number(&self.arms.skill, "sk_npc_dmg_sniper_round");
        let strike = self.trace(BULLET, from, way);
        let far = strike.map_or(way.length(), |strike| strike.place.distance(from));
        let own = box_of_body(player.body(), player.feet());
        let met = crosses(own, from, way).filter(|share| share * way.length() <= far);
        if met.is_some() && !player.is_flying() && !self.is_dead() {
            let blow = Blow {
                amount,
                kind: harm::BULLET,
                from: Some(from),
                at: None,
                by: id,
            };
            self.hurt(PLAYER, blow);
            return None;
        }
        let along = (player.eyes() - from).dot(way) / way.length_squared().max(1e-9);
        // Not before it is past the ears: it can still hit.
        let is_past = !was_heard && (0.0..1.0).contains(&along);
        let is_heard = is_past && (from + way * along).distance(player.eyes()) < SNIPER_HEARD;
        if is_heard {
            self.tell(PLAYER, crate::Event::Plays(PASSES.to_owned()));
        }
        if let Some(strike) = strike {
            self.strike(strike, amount, harm::BULLET, from, id);
            return None;
        }
        let to = from + way;
        let bottom = self.world.bottom();
        let is_lost = bottom.is_none_or(|bottom| to.z < bottom) || from.distance(to) == 0.0;
        // Whoever shoots into the sky does not wait for it.
        let is_far = self
            .objects
            .get(&id)
            .is_none_or(|own| own.place.translation.distance(to) > 4.0 * SNIPER_SEES);
        (!is_lost && !is_far).then_some((to, velocity, was_heard || is_heard))
    }

    /// An explosion near his window kills him. Nothing else does.
    pub(crate) fn blast_snipers(&mut self, place: DVec3, charge: Charge) {
        if charge.amount < SNIPER_BLAST {
            return;
        }
        let near = self.objects.iter().filter_map(|(id, object)| {
            let Kind::Enemy(enemy) = &object.kind else {
                return None;
            };
            let is_on = matches!(&enemy.mind, Mind::Sniper(sniper) if sniper.is_on);
            let from = object.place.translation;
            let is_near = is_on && from.distance(place) < SNIPER_FEELS;
            (is_near && self.is_clear(place, from)).then_some(*id)
        });
        for id in near.collect::<Vec<_>>() {
            self.fire(id, "OnDeath", "", charge.by);
            self.utter(id, DIES[0]);
            let object = &self.objects[&id];
            let flags = self.entities[object.entity].flags();
            let window = object.place;
            self.remove(id, false);
            if flags & LEAVES_NO_BODY == 0 {
                self.throw_out(window);
            }
        }
    }

    /// The body of a soldier falls out of a window.
    fn throw_out(&mut self, window: DAffine3) {
        let entities = self.entities.clone();
        let is_it = |own: &Entity| own.get(PATTERN) == Some(BODY_OF_SNIPER.as_bytes());
        let Some(number) = entities.iter().position(is_it) else {
            return;
        };
        let yaw = yaw_of(&window);
        let ahead = window.transform_vector3(DVec3::X);
        // Its middle is as high as the window.
        let middle = window.translation + ahead * SNIPER_FALLS_OUT;
        let place = super::standing(yaw, middle - DVec3::Z * super::HUMAN.height / 2.0);
        let id = self.create(number, &entities[number], place);
        self.throw_limp(id, ahead * SNIPER_FLIES_OUT);
        self.lay_among_corpses(id, false);
    }

    /// Whether somebody is a sniper: only the player counts for him if he sees both.
    pub(super) fn is_sniper(enemy: &Enemy) -> bool {
        enemy.breed.class == "npc_sniper"
    }
}
