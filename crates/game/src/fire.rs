//! Fire, and explosions that the map or its things make: `docs/behaviour/weapons.md`, section 6.8.

use glam::{DAffine3, DQuat, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::decisions::BLAST_SMOKE;
use headwater_world::enemies::APC_WRECK;
use headwater_world::items::PATTERN;
use headwater_world::keep;
use headwater_world::particles::{self, Source};

use crate::damage::{Blow, harm};
use crate::decisions::{
    BLAST_REACH, BURNS, BURNS_PEOPLE, FIRE_FALLS, HEAT, SCORCHES_WITHIN, SMOULDERS,
};
use crate::grenades::{Charge, SHAKES};
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::signals::steps;
use crate::traps::Trap;
use crate::weapons::BULLET;
use crate::{Event, Game, seconds};

/// So far above its lowest point a wreck burns (`docs/formats/particles.md`, 5).
const FIRE_IN_WRECK: f64 = 60.0;
const BURNING_THING: &str = "General.BurningObject";
const BURNING_FLESH: &str = "General.BurningFlesh";
const SCREAMS: &str = "NPC_MetroPolice.OnFireScream";
const BANG: &str = "BaseExplosionEffect.Sound";
pub const BURNS_PLAYER: &str = "HL2Player.BurnPain";
pub const SOUNDS: [&str; 5] = [BURNING_THING, BURNING_FLESH, SCREAMS, BANG, BURNS_PLAYER];

/// Harm comes once in a second.
const EVERY: f64 = 1.0;

/// How something burns.
pub struct Flames {
    /// The step in which it hurts again.
    next: u64,
    /// The step in which they go out by themselves.
    ends: Option<u64>,
    since: u64,
}
keep!(struct Flames { next, ends, since });

/// An explosion that happens in the next step: what it breaks explodes one step later.
pub struct Burst {
    place: DVec3,
    charge: Charge,
    /// Whoever lives and is hurt by it burns.
    ignites: bool,
}
keep!(struct Burst { place, charge, ignites });

/// `env_explosion`.
pub struct Mine {
    charge: Charge,
    can_repeat: bool,
}
keep!(struct Mine { charge, can_repeat });

impl Mine {
    pub fn new(entity: &Entity) -> Self {
        let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        let (flags, amount) = (entity.flags(), number("imagnitude"));
        let own = number("iradiusoverride");
        Self {
            charge: Charge {
                amount: if flags & 1 != 0 { 0.0 } else { amount },
                radius: if own > 0.0 { own } else { BLAST_REACH },
                by: PLAYER,
                without: flags | SHAKES,
                kind: harm::BLAST,
            },
            can_repeat: flags & 2 != 0,
        }
    }
}

/// `env_fire`.
pub struct Fire {
    /// How far it warms others.
    size: f64,
    /// Steps until it is as large as it gets.
    grows: u64,
    harm: f64,
    /// How much heat lights it, `None` if none does.
    lights_at: Option<f64>,
    heat: f64,
    /// For how long it burns, `None` without an end.
    lasts: Option<u64>,
    is_gone_after: bool,
    falls: bool,
    is_on: bool,
    burns: Option<Flames>,
}
keep!(struct Fire { size, grows, harm, lights_at, heat, lasts, is_gone_after, falls, is_on, burns });

impl Fire {
    pub fn new(entity: &Entity) -> Self {
        let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        let flags = entity.flags();
        let has = |bit: u32| flags & bit != 0;
        Self {
            size: number("firesize"),
            grows: if has(8) {
                0
            } else {
                steps(number("fireattack"))
            },
            harm: number("damagescale"),
            lights_at: (!has(8)).then(|| number("ignitionpoint")),
            heat: 0.0,
            lasts: (!has(1)).then(|| steps(number("health"))),
            is_gone_after: has(128),
            falls: !has(16),
            is_on: !entity.is_on("startdisabled"),
            burns: None,
        }
        .lit(has(4))
    }

    /// It begins with the map, and nobody hears `OnIgnited`.
    fn lit(mut self, burns: bool) -> Self {
        if burns {
            self.start(0);
        }
        self
    }

    fn start(&mut self, now: u64) {
        self.heat = 0.0;
        self.burns = Some(Flames {
            next: now + 1,
            ends: self.lasts.map(|lasts| now.saturating_add(lasts)),
            since: now,
        });
    }

    /// It gets warmer, and burns when that is enough.
    fn warm(&mut self, heat: f64) {
        if self.is_on && self.burns.is_none() {
            self.heat += heat;
        }
    }

    /// From 0 to 1.
    fn share(&self, now: u64) -> f64 {
        let since = self.burns.as_ref().map_or(now, |flames| flames.since);
        ((now - since) as f64 / self.grows.max(1) as f64).min(1.0)
    }
}

impl Game {
    /// Sets something on fire, for so many seconds or until it is gone. Whatever burns already goes on.
    pub(crate) fn ignite(&mut self, id: Id, by: Id, seconds: Option<f64>) {
        let is_person = self.people.contains(&id);
        if self.burning.contains_key(&id) || !(is_person || self.things.contains(&id)) {
            return;
        }
        let flames = Flames {
            next: self.now + steps(EVERY),
            ends: seconds.map(|seconds| self.now.saturating_add(steps(seconds.max(0.0)))),
            since: self.now,
        };
        self.burning.insert(id, (by, flames));
        self.fire(id, "OnIgnite", "", by);
        if self.own_goal(id).is_some() {
            // Whoever burns walks in another way.
            self.halt(id);
        }
        let sound = if is_person {
            BURNING_FLESH
        } else {
            BURNING_THING
        };
        self.tell(id, Event::Hums(sound.to_owned()));
        if self.objects[&id].class == "npc_metropolice" {
            self.tell(id, Event::Plays(SCREAMS.to_owned()));
        }
    }

    /// Whether harm by fire lights it: some things, zombies and headcrabs.
    pub(crate) fn catches_fire(&self, id: Id) -> bool {
        let class = self.objects.get(&id).map_or("", |object| &object.class);
        [
            "npc_zombie",
            "npc_fastzombie",
            "npc_poisonzombie",
            "npc_headcrab",
        ]
        .iter()
        .any(|own| class.starts_with(own))
            || self.things.contains(&id) && self.toughness(id).is_some_and(|own| own.fuel.burns)
    }

    /// One step of everything that burns.
    pub(crate) fn burn(&mut self, player: &Player) {
        let burning: Vec<_> = self.burning.keys().copied().collect();
        for id in burning {
            let Some(object) = self.objects.get(&id) else {
                self.burning.remove(&id);
                continue;
            };
            let is_corpse = object.class == "corpse";
            let is_person = self.people.contains(&id);
            let around = self.box_around(id, player);
            // Water only puts out people, up to the middle (rules 7 and 8).
            let middle = around[0].midpoint(around[1]);
            let is_drowned = (is_person || is_corpse) && self.is_wet(middle);
            let now = self.now;
            let (by, flames) = self.burning.get_mut(&id).expect("it was just listed");
            if is_corpse && flames.ends.is_none() {
                flames.ends = Some(now + steps(SMOULDERS));
            }
            if is_drowned || flames.ends.is_some_and(|end| now >= end) {
                self.burning.remove(&id);
                for sound in [BURNING_THING, BURNING_FLESH] {
                    self.tell(id, Event::Quiet(sound.to_owned()));
                }
                continue;
            }
            if now < flames.next {
                continue;
            }
            flames.next = now + steps(EVERY);
            let blow = Blow {
                amount: BURNS,
                kind: harm::FIRE,
                from: None,
                at: None,
                by: *by,
            };
            // Things next to it do not catch fire: the maps do that with signals.
            self.scorch(around, SCORCHES_WITHIN, id, blow, player, false);
            if !is_corpse {
                let amount = if is_person { BURNS_PEOPLE } else { BURNS };
                self.hurt(id, Blow { amount, ..blow });
            }
        }
        for burst in std::mem::take(&mut self.bursts) {
            let hurt = self.explode(burst.place, burst.charge, BANG, player);
            for id in hurt.into_iter().filter(|_| burst.ignites) {
                if self.people.contains(&id) {
                    self.ignite(id, burst.charge.by, None);
                }
            }
        }
    }

    /// Hurts everybody, and `things` that burn, so near to a box.
    fn scorch(
        &mut self,
        [min, max]: [DVec3; 2],
        within: f64,
        own: Id,
        blow: Blow,
        player: &Player,
        things: bool,
    ) {
        let is_near = |[low, high]: [DVec3; 2]| {
            let apart = (low - max).max(min - high).max(DVec3::ZERO);
            apart.length() < within
        };
        let mut met = Vec::new();
        if !player.is_flying() && is_near(self.box_around(PLAYER, player)) {
            met.push(PLAYER);
        }
        let others = self
            .people
            .iter()
            .chain(self.things.iter().filter(|_| things));
        let near = others.filter(|id| **id != own && is_near(self.box_around(**id, player)));
        let near = near.filter(|id| self.people.contains(id) || self.catches_fire(**id));
        met.extend(near.copied());
        for id in met {
            self.hurt(id, blow);
        }
    }

    /// Something breaks: it can explode.
    pub(crate) fn burst(&mut self, id: Id, by: Id, place: DVec3) {
        let bursts = self.toughness(id).map(|own| own.bursts);
        if let Some([amount, radius]) = bursts.filter(|own| own.iter().all(|number| *number > 0.0))
        {
            let charge = Charge {
                amount,
                radius,
                by,
                without: 0,
                kind: harm::BLAST,
            };
            let handling = self.arms.handling.get(&self.objects[&id].entity);
            self.bursts.push(Burst {
                place,
                charge,
                ignites: handling.is_some_and(|own| own.ignites),
            });
        }
    }

    pub(crate) fn set_off(&mut self, id: Id, mine: &Mine) {
        let place = self.objects[&id].place.translation;
        let charge = Charge {
            by: id,
            ..mine.charge
        };
        self.bursts.push(Burst {
            place,
            charge,
            ignites: false,
        });
        if !mine.can_repeat {
            self.remove(id, false);
        }
    }

    /// One step of an `env_fire`.
    pub(crate) fn tend(&mut self, id: Id, fire: &mut Fire, player: &Player) {
        if std::mem::take(&mut fire.falls) {
            let place = self.objects[&id].place;
            let down = self.trace(BULLET, place.translation, DVec3::NEG_Z * FIRE_FALLS);
            if let Some(floor) = down {
                let there = DAffine3 {
                    translation: floor.place,
                    ..place
                };
                self.put(id, there);
            }
        }
        let share = fire.share(self.now);
        let Some(flames) = &mut fire.burns else {
            let is_hot = fire
                .lights_at
                .is_some_and(|point| fire.heat >= point.max(1.0));
            if fire.is_on && is_hot {
                self.kindle(id, fire);
            }
            return;
        };
        if flames.ends.is_some_and(|end| self.now >= end) {
            self.put_out(id, fire);
            return;
        }
        if self.now < flames.next {
            return;
        }
        if flames.next == flames.since + 1 {
            self.tell(id, Event::Hums(BURNING_THING.to_owned()));
        }
        flames.next = self.now + steps(EVERY);
        let place = self.objects[&id].place.translation;
        let blow = Blow {
            amount: fire.harm,
            kind: harm::FIRE,
            from: None,
            at: None,
            by: id,
        };
        self.scorch([place; 2], fire.size / 2.0 * share, id, blow, player, true);
        self.warm(place, fire.size, HEAT * EVERY);
    }

    /// Warms every `env_fire` so near to a place.
    pub(crate) fn warm(&mut self, place: DVec3, radius: f64, heat: f64) {
        for id in &self.fires {
            if let Some(object) = self.objects.get_mut(id)
                && object.place.translation.distance(place) < radius
                && let Kind::Fire(fire) = &mut object.kind
            {
                fire.warm(heat);
            }
        }
    }

    /// How many of them burn so near to a place.
    pub(crate) fn fires_near(&self, place: DVec3, radius: f64) -> usize {
        let burns = |id: &&Id| {
            let own = self
                .objects
                .get(id)
                .filter(|own| own.place.translation.distance(place) < radius);
            own.is_some_and(|own| matches!(&own.kind, Kind::Fire(fire) if fire.burns.is_some()))
        };
        self.fires.iter().filter(burns).count()
    }

    fn kindle(&mut self, id: Id, fire: &mut Fire) {
        fire.start(self.now);
        self.fire(id, "OnIgnited", "", id);
    }

    fn put_out(&mut self, id: Id, fire: &mut Fire) {
        if fire.burns.take().is_none() {
            return;
        }
        self.tell(id, Event::Quiet(BURNING_THING.to_owned()));
        self.fire(id, "OnExtinguished", "", id);
        if fire.is_gone_after {
            self.remove(id, false);
        }
    }

    pub(crate) fn tell_fire(&mut self, id: Id, fire: &mut Fire, input: &str) -> bool {
        match input {
            "startfire" if fire.is_on && fire.burns.is_none() => self.kindle(id, fire),
            "startfire" => {}
            "extinguish" | "extinguishtemporary" => self.put_out(id, fire),
            "enable" => fire.is_on = true,
            "disable" => {
                (fire.is_on, fire.heat) = (false, 0.0);
                self.put_out(id, fire);
            }
            _ => return false,
        }
        true
    }

    /// From now on this piece of something burns, for the eyes only, until it is gone.
    pub(crate) fn burn_piece(&mut self, id: Id) {
        self.fiery.insert(id, self.now);
    }

    /// Everything that sends out particles now: what burns, rockets, sparks and the smoke of explosions.
    /// `share` is that of [`Self::placed`].
    pub fn flames(&self, share: f64) -> impl Iterator<Item = Source<'static>> {
        /// The only point of the model of a rocket. It is behind its tail and looks ahead.
        const NOZZLE: &str = "0";
        /// Added to the number of what somebody has lit, so that a fire of the map has another one.
        const LIT: u64 = 1 << 32;
        let burning = self.burning.iter().filter_map(move |(id, (_, flames))| {
            let object = self.objects.get(id).filter(|object| object.is_visible)?;
            let is_body = self.people.contains(id) || object.class == "corpse";
            let place = if is_body {
                object.place_at(share)
            } else {
                // It stands upright in the middle of a thing, however that lies.
                let [min, max] = self.world.bounds(object.mover?);
                DAffine3::from_translation(min.midpoint(max))
            };
            let effect = if is_body {
                particles::SOMEBODY
            } else {
                particles::THING
            };
            Some(Source {
                id: LIT | u64::from(*id),
                body: is_body.then_some(*id),
                ..Source::new(effect, place, seconds(flames.since))
            })
        });
        let fires = self.fires.iter().filter_map(|id| {
            let object = self.objects.get(id)?;
            let Kind::Fire(fire) = &object.kind else {
                return None;
            };
            let effect = particles::of_fire(&self.map.entities[object.entity]);
            let place = DAffine3::from_translation(object.place.translation);
            let since = seconds(fire.burns.as_ref()?.since);
            Some(Source {
                id: u64::from(*id),
                strength: fire.share(self.now) as f32,
                ..Source::new(effect, place, since)
            })
        });
        let rockets = self.acting.iter().filter_map(move |id| {
            let object = self.objects.get(id)?;
            let Kind::Rocket(rocket) = &object.kind else {
                return None;
            };
            let place = object.place_at(share);
            let body = self.timing.bodies.get(&object.entity);
            let nozzle = body.and_then(|body| body.point(NOZZLE, place, 0.0, None));
            rocket.trail(*id, nozzle.unwrap_or(place), self.now)
        });
        // Other sums of a number and a fire are smaller.
        const PIECES: u64 = 1 << 40;
        let pieces = self.fiery.iter().filter_map(move |(id, since)| {
            let object = self.objects.get(id)?;
            let pattern = self.entities[object.entity].get(PATTERN);
            let (effect, place) = if pattern == Some(APC_WRECK.as_bytes()) {
                let [min, max] = self.world.bounds(object.mover?);
                let place = min.midpoint(max).with_z(min.z + FIRE_IN_WRECK);
                (particles::WRECK, place)
            } else {
                (particles::PIECE, object.place_at(share).translation)
            };
            let place = DAffine3::from_translation(place);
            Some(Source {
                id: PIECES | u64::from(*id),
                ..Source::new(effect, place, seconds(*since))
            })
        });
        let systems = self.acting.iter().filter_map(|id| {
            let object = self.objects.get(id)?;
            let Kind::Trap(trap) = &object.kind else {
                return None;
            };
            let Trap::Particles {
                since: Some(since),
                points,
            } = &**trap
            else {
                return None;
            };
            let effect = particles::of_system(&self.map.entities[object.entity])?;
            let place = DAffine3::from_translation(object.place.translation);
            Some(Source {
                id: u64::from(*id),
                points: points.iter().map(|point| point.as_vec3()).collect(),
                ..Source::new(effect, place, seconds(*since))
            })
        });
        let burning = burning.chain(fires).chain(pieces).chain(systems);
        let burning = burning.chain(self.burning_parts());
        burning.chain(rockets).chain(self.flying_sparks())
    }

    /// Sparks, and the smoke of explosions.
    fn flying_sparks(&self) -> impl Iterator<Item = Source<'static>> {
        /// Added to their numbers: no other ones are as large.
        const SPARKS: u64 = 1 << 62;
        const SMOKE: u64 = 1 << 61;
        let sparks = self.sparks.iter().map(|(place, away, step)| {
            let turn = DQuat::from_rotation_arc(DVec3::Z, away.normalize_or(DVec3::Z));
            let place = DAffine3::from_rotation_translation(turn, *place);
            (SPARKS, particles::SPARKS, place, *step, 1.0)
        });
        let smoke = self.blasts.iter().map(|(place, step)| {
            let place = DAffine3::from_translation(*place);
            (SMOKE, particles::SMOKE, place, *step, BLAST_SMOKE)
        });
        let mut last = (0, 0);
        sparks
            .chain(smoke)
            .map(move |(kind, effect, place, step, size)| {
                // Those of one step go together, so each keeps its number among them.
                last = if last.0 == kind | step {
                    (last.0, last.1 + 1)
                } else {
                    (kind | step, 0)
                };
                Source {
                    id: last.0 | last.1 << 48,
                    size,
                    ..Source::new(effect, place, seconds(step))
                }
            })
    }
}
