//! Volumes that notice the player and people, and the use key. `docs/behaviour/map-logic.md`, sections 3.1, 3.3
//! and 3.6.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, PLACEHOLDERS, Player, TICK};
use headwater_world::keep;
use headwater_world::placement::rotation;

use headwater_world::decisions::{HURT_REST, HURT_SHARE};

use crate::asks::Autosave;
use crate::damage::{Blow, harm};
use crate::decisions::{
    ENDS_TOUCH_WHEN_SWITCHED_OFF, GETS_IN_FROM, HURTS_EVERY, PERSON, SUNK, USE_REACH,
    WAITS_FOR_GUIDE,
};
use crate::hands::ahead;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::signals::{Connection, steps};
use crate::{Event, Game, Jump, look_of};

/// Bits of `spawnflags` that mean the player: the player, everything, only on foot, only in a vehicle.
const PLAYER_BITS: u32 = 1 | 64 | WALKER;
const RIDER: u32 = 32;
const WALKER: u32 = 512;

/// And people: people, everything. Which of them bit 16 means, "allies", is not described.
const PEOPLE_BITS: u32 = 2 | 64;

/// And loose things: all of them, or all but debris.
const THING_BITS: u32 = 8 | 64;

/// A `damage` that is meant to kill (`docs/behaviour/weapons.md`, 6.3).
const DEADLY: f64 = 150.0;

/// The end of the ray from the eyes, as thin as the collision world allows.
const POINT: Body = Body {
    width: 0.1,
    height: 0.1,
};

/// Whoever is pushed against something stops so far away from it, in units.
const GAP: f64 = 0.05;
/// A push that is left and slower than this has ended, in units a second.
const SLOWEST_PUSH: f64 = 1.0;

pub struct Trigger {
    action: Action,
    is_on: bool,
    sees_player: bool,
    /// Whether the player has to sit in a vehicle, or must not.
    rides: Option<bool>,
    sees_people: bool,
    sees_things: bool,
    sees_debris: bool,
    filter: String,
    /// Who was inside in the last step.
    inside: BTreeSet<Id>,
    /// The step from which it can act again, `None` for never.
    next: Option<u64>,
    /// See [`Game::miss_guide`].
    missed: u64,
}
keep!(struct Trigger { action, is_on, sees_player, rides, sees_people, sees_things, sees_debris, filter, inside, next, missed });

enum Action {
    /// Acts once and removes itself.
    Once,
    /// Pause in steps, `None` to act only once.
    Multiple(Option<u64>),
    /// `wait` 0: acts once for everybody who comes in (`docs/behaviour/map-logic.md`, 3.1).
    Each,
    Teleport {
        target: String,
        /// The place is counted from here, if there is a name.
        landmark: String,
        keeps_look: bool,
    },
    Hurt(Harm),
    Look {
        target: String,
        /// Smallest cosine of the angle between the look and the way to the target.
        cosine: f64,
        /// How many steps one has to look, and for how many the player did.
        time: [u64; 2],
        /// After so many steps inside without that look `OnTimeout` comes instead, and how many of them are
        /// left. 0 for never, and none left if one of both has come in this stay
        /// (`docs/behaviour/map-logic.md`, 3.3).
        timeout: [u64; 2],
        /// It is gone after the first of them.
        is_once: bool,
    },
    /// `trigger_push`: takes the player along, this fast (`movement.md`, 13.4). How strong it is on land is
    /// question 4; the rule for water serves there too: the speeds on the maps are those of somebody who
    /// walks (95 out of a door in `d1_trainstation_03`, 200 out of the way of others in `d1_canals_03`).
    Push(DVec3),
    /// `trigger_wind`: takes things along and nobody who walks (`way-prison.md`, 3.2.1). What each of them
    /// gets, somewhere around the numbers of the map, is decided when it comes in.
    /// shortcut: the ball of the AR2 flies on through it, blow that aside when somebody misses it.
    Wind {
        angles: [f32; 3],
        speed: f64,
        /// How much another speed can differ, and another direction, in degrees.
        noise: [f64; 2],
        blown: BTreeMap<Id, DVec3>,
    },
    /// `trigger_playermovement`: whoever crouches does not get up inside, or everybody crouches there.
    KeepLow {
        everybody: bool,
    },
    /// Asks for a save once.
    Save(Autosave),
}
keep!(enum Action {
    Once,
    Multiple(pause),
    Each,
    Teleport { target, landmark, keeps_look },
    Hurt(harm),
    Look { target, cosine, time, timeout, is_once },
    Push(speed),
    Wind { angles, speed, noise, blown },
    KeepLow { everybody },
    Save(autosave),
});

/// What `trigger_hurt` does (`docs/behaviour/weapons.md`, 6.3).
#[derive(Clone)]
struct Harm {
    /// What the map says, and what it is now.
    damage: f64,
    now: f64,
    kind: u32,
    /// It doubles each time up to this, as long as somebody is inside.
    cap: Option<f64>,
    /// The last step in which somebody was inside.
    last: u64,
}
keep!(struct Harm { damage, now, kind, cap, last });

impl Harm {
    fn new(entity: &Entity) -> Self {
        let damage = entity.number("damage").unwrap_or_default().max(0.0);
        let cap = entity.number("damagecap").unwrap_or(damage);
        Self {
            damage,
            now: damage,
            kind: entity.whole("damagetype") as u32
                | if damage >= DEADLY { harm::DEADLY } else { 0 },
            cap: (entity.whole("damagemodel") == 1).then_some(cap.max(damage)),
            last: 0,
        }
    }

    /// Somebody is inside in this step.
    fn feel(&mut self, step: u64) {
        if step > self.last + steps(HURT_REST) {
            self.now = self.damage;
        }
        self.last = step;
    }

    /// How much it does this time.
    fn next(&mut self) -> f64 {
        let amount = self.now * HURT_SHARE;
        self.now = self.cap.map_or(self.now, |cap| (self.now * 2.0).min(cap));
        amount
    }
}

/// Whether a place is in a box, or very near to it.
pub(crate) fn holds([min, max]: [DVec3; 2], place: DVec3) -> bool {
    place.distance(place.clamp(min, max)) < 1.0
}

impl Trigger {
    /// `None` for classes that do nothing yet.
    pub fn new(class: &str, entity: &Entity) -> Option<Self> {
        let flags = entity.flags();
        let number = |key: &str| entity.number(key).unwrap_or_default();
        let action = match class {
            "trigger_once" => Action::Once,
            "trigger_multiple" => {
                let wait = number("wait");
                if wait == 0.0 {
                    Action::Each
                } else {
                    Action::Multiple((wait > 0.0).then(|| steps(wait)))
                }
            }
            "trigger_teleport" => Action::Teleport {
                target: entity.name("target"),
                landmark: entity.name("landmark"),
                keeps_look: flags & 32 != 0,
            },
            "trigger_hurt" => Action::Hurt(Harm::new(entity)),
            "trigger_look" => Action::Look {
                target: entity.name("target"),
                cosine: number("FieldOfView"),
                time: [steps(number("LookTime").max(0.0)), 0],
                timeout: [steps(number("Timeout").max(0.0)); 2],
                is_once: flags & 128 != 0,
            },
            "trigger_push" => {
                let to = rotation(entity.numbers("pushdir").unwrap_or_default());
                let fastest = PLACEHOLDERS.fastest_fall;
                let speed = number("speed").clamp(-fastest, fastest);
                Action::Push((to * glam::Vec3::X).as_dvec3() * speed)
            }
            "trigger_wind" => Action::Wind {
                angles: entity.numbers("angles").unwrap_or_default(),
                speed: number("Speed").clamp(0.0, PLACEHOLDERS.fastest_fall),
                noise: ["SpeedNoise", "DirectionNoise"].map(|key| number(key).clamp(0.0, 180.0)),
                blown: BTreeMap::new(),
            },
            // shortcut: whoever is inside still climbs steps, which bit 128 forbids too. The blades of
            // `d1_town_01` hang over a flat floor.
            "trigger_playermovement" if flags & (128 | 2048) != 0 => Action::KeepLow {
                everybody: flags & 2048 != 0,
            },
            "trigger_autosave" => Action::Save(Autosave::new(entity)),
            _ => return None,
        };
        // Of a teleport this bit means the look.
        let rider = if class == "trigger_teleport" {
            0
        } else {
            RIDER
        };
        Some(Self {
            action,
            is_on: !entity.is_on("StartDisabled"),
            // One that saves has no bits, and nobody else could be saved.
            sees_player: flags & (PLAYER_BITS | rider) != 0 || class == "trigger_autosave",
            rides: match flags {
                _ if flags & rider != 0 => Some(true),
                _ => (flags & WALKER != 0).then_some(false),
            },
            sees_people: flags & PEOPLE_BITS != 0,
            sees_things: flags & THING_BITS != 0,
            sees_debris: flags & 8 != 0,
            filter: entity.name("filtername"),
            inside: BTreeSet::new(),
            next: Some(0),
            missed: 0,
        })
    }
}

impl Trigger {
    pub fn is_on(&self) -> bool {
        self.is_on
    }

    pub fn switch(&mut self, is_on: bool) {
        self.is_on = is_on;
    }

    /// Somebody is not in the map any more, and no signal tells of that.
    pub fn forget(&mut self, who: Id) {
        self.inside.remove(&who);
    }

    /// How much it harms the player up to a step who stays inside, `None` for one who is not.
    pub fn harm_until(&self, now: u64, end: u64) -> Option<f64> {
        let Action::Hurt(harm) = &self.action else {
            return None;
        };
        let mut harm = harm.clone();
        let begin = self.next.filter(|_| self.is_on)?.max(now);
        let blows = (begin..=end).step_by(steps(HURTS_EVERY) as usize);
        let is_inside = self.inside.contains(&PLAYER);
        is_inside.then(|| blows.map(|_| harm.next()).sum())
    }
}

impl Game {
    pub(crate) fn tell_trigger(
        &mut self,
        id: Id,
        trigger: &mut Trigger,
        input: &str,
        activator: Id,
    ) -> bool {
        if input == "touchtest" {
            let output = if !trigger.inside.is_empty() {
                "OnTouching"
            } else {
                "OnNotTouching"
            };
            self.fire(id, output, "", activator);
            return true;
        }
        let was_on = trigger.is_on;
        let is_known = crate::logic::switch(&mut trigger.is_on, input);
        if was_on && !trigger.is_on {
            for who in std::mem::take(&mut trigger.inside) {
                if ENDS_TOUCH_WHEN_SWITCHED_OFF {
                    self.fire(id, "OnEndTouch", "", who);
                }
            }
        }
        is_known
    }

    /// Tells the triggers where the player went in this step: `from` there on a straight way.
    pub(crate) fn notice(&mut self, player: &mut Player, from: DVec3, look: [f32; 2]) {
        self.current = DVec3::ZERO;
        self.keeps_low = false;
        for id in self.acting.clone() {
            // Doors and others are not taken out of their place for nothing.
            if matches!(
                self.objects.get(&id).map(|o| &o.kind),
                Some(Kind::Trigger(_) | Kind::Exit(_))
            ) {
                self.with_kind(id, |game, kind| match kind {
                    Kind::Trigger(trigger) => game.touch(id, trigger, player, from, look),
                    Kind::Exit(way) => game.watch_exit(id, way, player, from),
                    _ => {}
                });
            }
            if self.jump.is_some() || self.exit.is_some() {
                // The others see the player in the new place.
                break;
            }
        }
    }

    /// Whoever stands or falls inside of a push goes along with it. After it that speed ends as friction
    /// ends all others, also in the air: the push behind the fence of `d1_town_01` is only 40 deep and has
    /// to throw the player back. In water it is a current.
    pub(crate) fn push_along(&mut self, player: &mut Player) {
        let is_free = !player.is_swimming() && !player.is_flying();
        let time = TICK.as_secs_f64();
        self.pushed_along = if !is_free {
            DVec3::ZERO
        } else if self.current != DVec3::ZERO {
            self.current
        } else {
            self.pushed_along * (-PLACEHOLDERS.stopping * time).exp()
        };
        if self.pushed_along.length() < SLOWEST_PUSH {
            self.pushed_along = DVec3::ZERO;
            return;
        }
        let way = self.pushed_along * time;
        let hit = self.world.sweep(player.body(), player.feet(), way);
        // Not quite up to what is in the way.
        let share = hit.map_or(1.0, |hit| hit.share - GAP / way.length());
        if share > 0.0 {
            player.carry_to(player.feet() + way * share, &self.world);
        }
    }

    fn touch(
        &mut self,
        id: Id,
        trigger: &mut Trigger,
        player: &mut Player,
        from: DVec3,
        look: [f32; 2],
    ) {
        let before = std::mem::take(&mut trigger.inside);
        if trigger.is_on
            && let Some(mover) = self.objects[&id].mover
        {
            let way = player.feet() - from;
            if trigger.sees_player
                && trigger
                    .rides
                    .is_none_or(|rides| rides == player.is_seated())
                && !player.is_flying()
                && self.world.meet(mover, player.body(), from, way).is_some()
            {
                trigger.inside.insert(PLAYER);
            }
            if trigger.sees_people {
                let is_there = |who: &&Id| {
                    let person = &self.objects[who];
                    let feet = person.place.translation;
                    let from = self.brought.get(who).copied().unwrap_or(feet);
                    let way = feet - from;
                    person.is_visible && self.world.meet(mover, PERSON, from, way).is_some()
                };
                trigger.inside.extend(self.people.iter().filter(is_there));
            }
            if trigger.sees_things {
                let is_there = |who: &&Id| {
                    let object = &self.objects[who];
                    let is_seen = matches!(&object.kind,
                        Kind::Thing(thing) if trigger.sees_debris || !thing.is_debris());
                    let own = object.mover.filter(|_| is_seen && object.is_visible);
                    own.is_some_and(|own| self.world.do_overlap(mover, own))
                };
                trigger.inside.extend(self.things.iter().filter(is_there));
                let is_there = |who: &&Id| {
                    let place = self.objects.get(who).map(|own| own.place.translation);
                    place.is_some_and(|place| {
                        (self.world.meet(mover, POINT, place, DVec3::ZERO)).is_some()
                    })
                };
                trigger.inside.extend(self.sensors.iter().filter(is_there));
            }
            trigger
                .inside
                .retain(|who| self.passes(&trigger.filter, *who));
        }
        let entered: Vec<_> = trigger.inside.difference(&before).copied().collect();
        for who in &entered {
            self.fire(id, "OnStartTouch", "", *who);
        }
        for who in before.difference(&trigger.inside) {
            self.fire(id, "OnEndTouch", "", *who);
        }
        if let Some(last) = before.last().filter(|_| trigger.inside.is_empty()) {
            self.fire(id, "OnEndTouchAll", "", *last);
        }
        if let Action::Look { time, timeout, .. } = &mut trigger.action
            && !trigger.inside.contains(&PLAYER)
        {
            time[1] = 0;
            timeout[1] = timeout[0];
            return;
        }
        // The player comes before all others.
        let Some(&first) = trigger.inside.first() else {
            if trigger.is_on && trigger.sees_people && !trigger.sees_player {
                self.miss_guide(id, trigger, player);
            }
            return;
        };
        let is_ready = trigger.next.is_some_and(|next| next <= self.now);
        match &mut trigger.action {
            Action::Once => {
                self.fire(id, "OnTrigger", "", first);
                self.remove(id, false);
            }
            Action::Multiple(wait) if is_ready => {
                trigger.next = wait.map(|wait| self.now.saturating_add(wait));
                self.fire(id, "OnTrigger", "", first);
            }
            Action::Each => {
                for who in entered {
                    self.fire(id, "OnTrigger", "", who);
                }
            }
            Action::Hurt(harm) => {
                harm.feel(self.now);
                if !is_ready {
                    return;
                }
                trigger.next = Some(self.now + steps(HURTS_EVERY));
                let place = self.whereabouts(id).map(|there| there.bounds);
                let blow = Blow {
                    amount: harm.next(),
                    kind: harm.kind,
                    from: place.map(|[min, max]| min.midpoint(max)),
                    at: None,
                    by: id,
                };
                for who in &trigger.inside {
                    self.hurt(*who, blow);
                    self.fire(id, "OnHurt", "", *who);
                }
                if first == PLAYER {
                    self.fire(id, "OnHurtPlayer", "", PLAYER);
                }
            }
            Action::Save(own) if first == PLAYER => {
                // Whoever has too little health can come back.
                if self.ask_for_save(own) {
                    self.remove(id, false);
                }
            }
            Action::Push(way) if first == PLAYER => self.current += *way,
            Action::Wind {
                angles,
                speed,
                noise,
                blown,
            } => {
                for who in &trigger.inside {
                    if entered.contains(who) || !blown.contains_key(who) {
                        let mut other = |most: f64| (2.0 * self.random() - 1.0) * most;
                        let [pitch, yaw, _] = *angles;
                        let turned = [pitch, yaw].map(|angle| angle + other(noise[1]) as f32);
                        blown.insert(*who, ahead(turned) * (*speed + other(noise[0])).max(0.0));
                    }
                    self.blow_away(*who, blown[who]);
                }
                blown.retain(|who, _| trigger.inside.contains(who));
            }
            Action::KeepLow { everybody } if first == PLAYER => {
                self.keeps_low |= *everybody || player.is_crouched();
            }
            Action::Look {
                target,
                cosine,
                time: [time, looked],
                timeout: [timeout, left],
                is_once,
            } => {
                let ahead = ahead(look);
                let seen = self.find(target).first().is_some_and(|target| {
                    let way = self.objects[target].place.translation - player.eyes();
                    way.normalize_or_zero().dot(ahead) >= *cosine
                });
                *looked = if seen { *looked + 1 } else { 0 };
                // Only one of both comes in one stay if it does not wait for ever.
                let is_over = *timeout > 0 && *left == 0;
                let output = if *looked == (*time).max(1) && !is_over {
                    *left = 0;
                    "OnTrigger"
                } else if *left > 0 {
                    *left -= 1;
                    if *left > 0 {
                        return;
                    }
                    "OnTimeout"
                } else {
                    return;
                };
                let is_once = *is_once;
                self.fire(id, output, "", PLAYER);
                if is_once {
                    self.remove(id, false);
                }
            }
            Action::Teleport {
                target,
                landmark,
                keeps_look,
            } if !entered.is_empty() => {
                let place_of = |name: &str| {
                    let found = self.find(name);
                    found.first().map(|id| self.objects[id].place)
                };
                let Some(place) = place_of(target) else {
                    return;
                };
                let landmark = place_of(landmark).filter(|_| !landmark.is_empty());
                for who in entered {
                    if who == PLAYER {
                        self.teleport(player, place, landmark, *keeps_look);
                        continue;
                    }
                    let mut there = place;
                    if let Some(landmark) = landmark {
                        there = self.objects[&who].place;
                        there.translation += place.translation - landmark.translation;
                    }
                    self.put(who, there);
                }
            }
            _ => {}
        }
    }

    /// Some triggers for the player are off until somebody has come along, and the player can wait
    /// there for ever if nobody does. Then the one who should come is put into this one
    /// (`docs/behaviour/way-eli-town.md`, section 6).
    fn miss_guide(&mut self, id: Id, trigger: &mut Trigger, player: &Player) {
        let object = &self.objects[&id];
        let is_enabling = |own: &&Connection| {
            let is_first = |output: &&str| own.output.eq_ignore_ascii_case(output);
            own.input == "enable" && ["OnTrigger", "OnStartTouch"].iter().any(is_first)
        };
        let opened = object.connections.iter().filter(is_enabling);
        let is_waited_at = |other: Id| {
            let is_shut = matches!(&self.objects[&other].kind, Kind::Trigger(other)
                if other.sees_player
                    && !other.is_on
                    && matches!(other.action, Action::Once | Action::Multiple(_) | Action::Each));
            is_shut && self.is_inside(other, player, player.feet())
        };
        let mut opened = opened.flat_map(|own| self.find(&own.target));
        let volume = object.mover.filter(|_| opened.any(is_waited_at));
        let Some(volume) = volume.map(|mover| self.world.bounds(mover)) else {
            trigger.missed = 0;
            return;
        };
        let can_come = |who: &&Id| {
            let own = &self.objects[who];
            let is_free = own.is_visible && own.parent.is_none() && !self.is_enemy(**who);
            is_free && self.stands(**who) && self.passes(&trigger.filter, **who)
        };
        // Whoever is on the way there, or else the nearest one of those with a part in the scenes, or
        // else of all.
        let rank = |who: &Id| {
            let is_expected = self.heads_for(*who).is_some_and(|goal| holds(volume, goal));
            let plays = self.persons.get(who).is_some_and(|person| person.plays);
            (Reverse(is_expected), Reverse(plays))
        };
        let far = |who: &Id| {
            let middle = volume[0].midpoint(volume[1]);
            self.objects[who].place.translation.distance(middle)
        };
        let likely = self.people.iter().filter(can_come).min_by(|a, b| {
            let ranks = rank(a).cmp(&rank(b));
            ranks.then_with(|| far(a).total_cmp(&far(b)))
        });
        let Some(who) = likely.copied().filter(|who| !self.is_at_work(*who)) else {
            return;
        };
        trigger.missed += 1;
        if trigger.missed >= steps(WAITS_FOR_GUIDE) {
            trigger.missed = 0;
            let [who_label, label] = [who, id].map(|id| self.label(self.objects[&id].entity));
            self.notes
                .push(format!("{who_label} does not come and is put into {label}"));
            self.fetch(who, volume, player);
        }
    }

    fn teleport(
        &mut self,
        player: &mut Player,
        place: DAffine3,
        landmark: Option<DAffine3>,
        keeps_look: bool,
    ) {
        let (feet, velocity) = match landmark {
            Some(landmark) => (
                place.translation + player.feet() - landmark.translation,
                player.velocity(),
            ),
            None => (place.translation, DVec3::ZERO),
        };
        player.teleport(feet, velocity, &self.world);
        let keeps_look = keeps_look || landmark.is_some();
        self.jump = Some(Jump {
            look: (!keeps_look).then(|| look_of(place)),
        });
    }

    /// The use key and the gravity gun reach through these brushes (way-coast.md, 3.6).
    pub(crate) fn lets_reach_through(&self, entity: Option<usize>) -> bool {
        entity.is_some_and(|n| {
            let text = &self.entities[n];
            text.class().eq_ignore_ascii_case(b"func_brush") && text.flags() & 2 != 0
        })
    }

    /// The use key: whatever is nearest along the look and reacts to it.
    pub(crate) fn use_things(&mut self, player: &mut Player, look: [f32; 2], is_using: bool) {
        let was_using = std::mem::replace(&mut self.was_using, is_using);
        let is_pressed = is_using && !was_using;
        if !is_using {
            return;
        }
        if self.ride.is_some() {
            if is_pressed {
                self.want_out(player);
            }
            return;
        }
        if self.mans.is_some() {
            if is_pressed {
                self.leave_tank();
            }
            return;
        }
        if self.held.is_some() {
            if is_pressed {
                self.open_hands();
            }
            return;
        }
        let ahead = ahead(look);
        let way = ahead * USE_REACH;
        let from = player.eyes() - DVec3::Z * POINT.height / 2.0;
        let share = |id: &Id| {
            let object = &self.objects[id];
            let reach = match &object.kind {
                Kind::Door(door) if door.is_usable() => USE_REACH,
                Kind::Wheel(_) => USE_REACH,
                Kind::Thing(thing) if thing.is_usable() && !self.debris.contains_key(id) => {
                    USE_REACH
                }
                Kind::Charger(_) | Kind::Chest(_) => USE_REACH,
                Kind::Thing(_) if self.boats.contains_key(id) => GETS_IN_FROM,
                _ if self.charges_by_key(*id) || self.can_be_spoken_to(*id) => USE_REACH,
                _ => return None,
            };
            let share = self.world.meet(object.mover?, POINT, from, way)?;
            (share * USE_REACH <= reach).then_some((share, *id))
        };
        let nearest = self.objects.keys().filter_map(share);
        let Some((share, id)) = nearest.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            if is_pressed {
                self.take_tank(player);
            }
            return;
        };
        // Not through a wall. But a handle can be sunk into its box, whose body has no hole.
        let mover = self.objects[&id].mover.expect("it was met");
        let [min, max] = self.world.bounds(mover);
        // The buttons of the Combine lie as a whole in a model.
        let holds = |own: usize| {
            let entity = self.entity_of(own);
            let class = entity.map(|own| self.entities[own].class());
            let [low, high] = self.world.bounds(own);
            class.is_some_and(|class| class.starts_with(b"prop_dynamic"))
                && low.cmplt(max).all()
                && high.cmpgt(min).all()
        };
        let wall = self
            .world
            .all_on_way(POINT, from, way)
            .into_iter()
            .find(|hit| {
                !self.lets_reach_through(hit.mover.and_then(|own| self.entity_of(own)))
                    && !hit.mover.is_some_and(holds)
            });
        if wall.is_some_and(|wall| (share - wall.share) * USE_REACH > SUNK) {
            return;
        }
        self.with_kind(id, |game, kind| match kind {
            Kind::Wheel(wheel) => {
                if !wheel.hold() && is_pressed {
                    game.tell(id, Event::Refused);
                }
            }
            Kind::Door(door) if is_pressed => {
                if door.is_locked() {
                    game.tell(id, Event::Refused);
                }
                game.operate(id, door, Some(player.feet()), PLAYER);
            }
            Kind::Thing(_) if game.boats.contains_key(&id) => {
                if is_pressed {
                    game.get_in(id, player);
                } else {
                    game.turn_by_key(id, player);
                }
            }
            Kind::Thing(thing) if is_pressed => game.use_thing(id, thing, look),
            Kind::Charger(charger) => game.use_charger(id, charger, is_pressed),
            Kind::Chest(chest) if is_pressed => game.open_chest(id, chest),
            _ if is_pressed => {
                game.fire(id, "OnPlayerUse", "", PLAYER);
                if game.charges_by_key(id) {
                    game.charge(id, "!player", PLAYER);
                } else {
                    game.speak_to(id);
                }
            }
            _ => {}
        });
    }
}
