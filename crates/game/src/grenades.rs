//! Grenades in the air, and explosions of every kind. `docs/behaviour/weapons.md`, sections 4.5 and 6.2.

use glam::{DAffine3, DMat3, DQuat, DVec3};
use headwater_movement::{Body, PLACEHOLDERS, Player, TICK};
use headwater_world::decisions::{
    BLIP_FAST, BLIP_SLOW, BLIPS_FAST_FOR, FUSE, GRENADE_SPINS, ROCKET_SPARES, SHELL_LIVES,
};
use headwater_world::items::{BAIT, GRENADE, SHELL};
use headwater_world::keep;

use crate::Game;
use crate::damage::{Blow, harm};
use crate::dust::Dust;
use crate::enemies::Noise;
use crate::enemies::Turret;
use crate::object::{Id, Kind, PLAYER};
use crate::shakes::Shake;
use crate::signals::steps;
use crate::sounds::Event;
use crate::weapons::{BULLET, Strike};

const BLIPS: &str = "Grenade.Blip";
pub const EXPLODES: &str = "BaseGrenade.Explode";
const SPLASHES: &str = "GrenadeBugBait.Splat";
pub const SOUNDS: [&str; 3] = [BLIPS, EXPLODES, SPLASHES];
/// Bait stays so long where it has fallen, unseen, for its sound.
const HEARD_FOR: f64 = 2.0;

/// The mark under an explosion.
const SCORCH: &str = "scorch";
/// How far below an explosion the floor can be to be marked.
const ABOVE_FLOOR: f64 = 64.0;
/// How fast soldiers run (`docs/behaviour/enemies.md`, 14.2), in units per second.
const FLIES_AWAY: f64 = 215.0;

pub(crate) const BALL: Body = Body {
    width: 6.0,
    height: 6.0,
};

/// What an explosion does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Charge {
    pub amount: f64,
    pub radius: f64,
    pub by: Id,
    /// The bits of `env_explosion` that leave something of it out (6.8).
    pub without: u32,
    /// Of its blows, see [`harm`].
    pub kind: u32,
}
keep!(struct Charge { amount, radius, by, without, kind });

pub(crate) const FIREBALL: u32 = 4;
const MARK: u32 = 16;
pub(crate) const SOUND: u32 = 64;
/// Not one of those bits, and no map has it: `env_explosion` leaves the shaking to `env_shake`.
pub(crate) const SHAKES: u32 = 1 << 31;

/// What flies there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Missile {
    /// It explodes after its time.
    #[default]
    Grenade,
    /// These do it at the first touch.
    Shell,
    Bait,
}
keep!(
    enum Missile {
        Grenade,
        Shell,
        Bait,
    }
);

#[derive(Default)]
pub struct Grenade {
    pub charge: Charge,
    /// In the last step.
    velocity: DVec3,
    /// The step in which it explodes.
    explodes: u64,
    missile: Missile,
    blips: u64,
}
keep!(struct Grenade { charge, velocity, explodes, missile, blips });

/// It turns over as it goes, in radians per second.
fn spin(velocity: DVec3) -> DVec3 {
    DVec3::Z.cross(velocity) * GRENADE_SPINS
}

impl Game {
    /// A grenade leaves a hand or a barrel.
    pub(crate) fn throw_grenade(
        &mut self,
        (from, velocity): (DVec3, DVec3),
        charge: Charge,
        missile: Missile,
    ) {
        let class = match missile {
            Missile::Grenade => GRENADE,
            Missile::Shell => SHELL,
            Missile::Bait => BAIT,
        };
        let is_shell = missile != Missile::Grenade;
        let Some(id) = self.make(class, DAffine3::from_translation(from)) else {
            return;
        };
        self.set_solid(id, false);
        let object = self.objects.get_mut(&id).expect("it was just made");
        match object.body {
            // Nothing pushes it around.
            Some(body) if is_shell => {
                object.body = None;
                self.bodies.remove(body);
            }
            Some(body) => self.bodies.set_velocity(body, velocity, spin(velocity)),
            None => {}
        }
        let grenade = Grenade {
            charge,
            velocity,
            explodes: self.now + steps(if is_shell { SHELL_LIVES } else { FUSE }),
            missile,
            blips: self.now + 1,
        };
        if let Some(object) = self.objects.get_mut(&id) {
            object.kind = Kind::Grenade(grenade);
        }
        self.acting.insert(id);
    }

    /// One step of its flight. What has a body flies, bounces and rolls like every loose thing.
    pub(crate) fn fly_grenade(&mut self, id: Id, grenade: &mut Grenade, player: &Player) {
        let place = self.objects[&id].place;
        let from = place.translation;
        let end = grenade.explodes;
        let is_shell = grenade.missile != Missile::Grenade;
        if self.now >= end {
            self.remove(id, false);
            if grenade.missile == Missile::Bait {
                return;
            }
            self.explode(from, grenade.charge, EXPLODES, player);
            return;
        }
        if !self.objects[&id].is_visible {
            // It is only heard any more.
            return;
        }
        if !is_shell {
            if self.now >= grenade.blips {
                self.tell(id, Event::Plays(BLIPS.to_owned()));
                let fast = end - steps(BLIPS_FAST_FOR);
                grenade.blips = if self.now >= fast {
                    self.now + steps(BLIP_FAST)
                } else {
                    (self.now + steps(BLIP_SLOW)).min(fast)
                };
            }
            if let Some(body) = self.objects[&id].body {
                grenade.velocity = self.bodies.velocity(body);
                return;
            }
        }
        // Without a body there is nothing that could bounce: it stops at the first wall.
        let time = TICK.as_secs_f64();
        grenade.velocity.z -= PLACEHOLDERS.gravity * time;
        let mut next = place;
        let way = grenade.velocity * time;
        let body = match grenade.missile {
            Missile::Shell => BULLET,
            _ => BALL,
        };
        let half = DVec3::Z * body.height / 2.0;
        let hit = self.world.sweep(body, from - half, way);
        next.translation += way * hit.as_ref().map_or(1.0, |hit| hit.share);
        if hit.is_some() {
            if grenade.missile == Missile::Bait {
                self.put(id, next);
                self.set_hidden(id, true);
                self.tell(id, Event::Plays(SPLASHES.to_owned()));
                self.tell(id, Event::Dusts(Dust::of_bait(next.translation)));
                grenade.explodes = self.now + steps(HEARD_FOR);
                self.land_bait(next.translation, player);
                return;
            }
            if is_shell {
                self.remove(id, false);
                self.explode(next.translation, grenade.charge, EXPLODES, player);
                return;
            }
            grenade.velocity = DVec3::ZERO;
        }
        let there = next.translation;
        let bottom = self.world.bottom();
        if !there.is_finite() || bottom.is_none_or(|bottom| there.z < bottom) {
            self.remove(id, false);
            return;
        }
        next.matrix3 = if grenade.missile == Missile::Shell {
            let way = grenade.velocity;
            let up = way.z.atan2(way.truncate().length());
            let turn = DQuat::from_rotation_z(way.y.atan2(way.x)) * DQuat::from_rotation_y(-up);
            DMat3::from_quat(turn)
        } else {
            let turn = DQuat::from_scaled_axis(spin(grenade.velocity) * time);
            DMat3::from_quat(turn) * next.matrix3
        };
        self.put(id, next);
    }

    /// The nearest grenade that will still explode, if somebody at this place can see it. One that flies
    /// away faster than people run does not count: he may have thrown it.
    pub(crate) fn grenade_near(&self, eyes: DVec3, reach: f64) -> Option<DVec3> {
        let own = self.acting.iter().filter_map(|id| {
            let object = self.objects.get(id)?;
            let place = object.place.translation;
            let away = (place - eyes).normalize_or_zero();
            let leaves = |velocity: DVec3| velocity.dot(away) > FLIES_AWAY;
            let is_it = match &object.kind {
                Kind::Grenade(own) => own.missile == Missile::Grenade && !leaves(own.velocity),
                Kind::Rocket(own) => own.burns() && !leaves(own.velocity),
                _ => false,
            };
            is_it.then_some(place)
        });
        let own = own.chain(self.shells_near());
        let near = own.filter(|place| place.distance(eyes) < reach);
        let nearest = near.min_by(|a, b| a.distance(eyes).total_cmp(&b.distance(eyes)));
        nearest.filter(|place| self.is_clear(eyes, *place + DVec3::Z * BALL.height))
    }

    /// Harms everybody and everything around, the less the farther away and nothing behind walls
    /// (6.2). Everything that explodes comes here. Returns whom and what it has hurt.
    pub(crate) fn explode(
        &mut self,
        place: DVec3,
        charge: Charge,
        sound: &'static str,
        player: &Player,
    ) -> Vec<Id> {
        let down = self.trace(BULLET, place, DVec3::NEG_Z * ABOVE_FLOOR);
        let has = |part: u32| charge.without & part == 0;
        let floor = down.filter(|_| has(MARK)).map(|strike| Strike {
            leaves: Some(SCORCH),
            is_bullet: false,
            ..strike
        });
        let sound = has(SOUND).then_some(sound);
        self.tell(
            PLAYER,
            Event::Exploded {
                place,
                floor,
                sound,
            },
        );
        if has(FIREBALL) {
            self.blasts.push((place, self.now));
        }
        if has(SHAKES) {
            self.shake(None, place, Shake::of_blast(charge.radius));
        }
        self.make_noise(Noise::Blast, place);
        self.blast_limps(place, charge);
        self.blast_snipers(place, charge);

        let share = |[min, max]: [DVec3; 2]| {
            let middle = min.midpoint(max);
            (1.0 - middle.distance(place) / charge.radius, middle, max)
        };
        let mut hit = Vec::new();
        let (own, middle, _) = share([
            player.feet(),
            player.feet() + DVec3::Z * player.body().height,
        ]);
        let is_open = |to: DVec3| self.is_clear(place, to);
        if own > 0.0 && !player.is_flying() && (is_open(middle) || is_open(player.eyes())) {
            hit.push((PLAYER, own));
        }
        for (id, object) in &self.objects {
            let is_alive = self.people.contains(id);
            let is_loose = matches!(object.kind, Kind::Thing(_)) && object.is_visible;
            let is_turret = self.turrets.get(id).is_some_and(Turret::is_of_floor);
            let is_apc = self.apcs.contains_key(id) || is_turret;
            let is_met = is_alive || is_apc || matches!(object.kind, Kind::Breakable(_));
            if !is_loose && !(is_met && object.is_solid) || object.mover.is_none() {
                continue;
            }
            let [min, max] = self.box_around(*id, player);
            // An APC is so large that its middle would be out of reach, and a turret sits in its hole.
            let near = [place.clamp(min, max); 2];
            let (own, middle, top) = share(if is_apc { near } else { [min, max] });
            if own <= 0.0 {
                continue;
            }
            let is_met = if is_alive {
                is_open(middle) || is_open(middle.with_z(top.z))
            } else {
                // Nothing but the thing itself is in between.
                let met = self.trace(BULLET, place, middle - place);
                met.is_none_or(|strike| strike.thing.is_some_and(|(thing, _)| thing == *id))
            };
            if is_met {
                hit.push((*id, own));
            }
        }
        // Points at which somebody shall shoot, too.
        for id in &self.targets {
            let there = self.objects[id].place.translation;
            let own = 1.0 - there.distance(place) / charge.radius;
            if own > 0.0 && is_open(there) {
                hit.push((*id, own));
            }
        }
        let outer = self.blast_reach.replace(charge.radius);
        for &(id, share) in &hit {
            let is_own = id == PLAYER && charge.by == PLAYER && charge.kind & harm::ROCKET != 0;
            let spares = if is_own { ROCKET_SPARES } else { 1.0 };
            let blow = Blow {
                amount: charge.amount * share * spares,
                kind: charge.kind,
                from: Some(place),
                at: None,
                by: charge.by,
            };
            // Something can be gone because of what was hit before it.
            if self.objects.contains_key(&id) {
                self.hurt(id, blow);
            }
        }
        self.blast_reach = outer;
        hit.into_iter().map(|(id, _)| id).collect()
    }
}
