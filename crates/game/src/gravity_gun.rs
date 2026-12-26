//! The gravity gun: it pulls things, holds and throws them, and pushes those that are near.
//! `docs/behaviour/weapons.md`, 4.6. How something is held stands in `hands`, what it does when it hits
//! somebody in `hits`.

use glam::DVec3;
use headwater_movement::{Body, Player, TICK};
use headwater_world::decisions::BALL_SPEED;
use headwater_world::keep;

use crate::Game;
use crate::balls::Caught;
use crate::damage::{Blow, harm};
use crate::decisions::*;
use crate::hands::{Grip, ahead};
use crate::object::{Id, Kind, PLAYER};
use crate::signals::steps;
use crate::sounds::Event;
use crate::weapons::BULLET;

pub const CLASS: &str = "weapon_physcannon";
/// The movement of the hands while they hold something: `hold_idle`, the only one with this activity.
pub(crate) const HOLDS: &str = "act_vm_reload";
/// Its script does not name this one.
const HUMS: &str = "Weapon_PhysCannon.HoldSound";
pub const SOUNDS: [&str; 1] = [HUMS];

/// What the script of the weapon calls its sounds.
const LAUNCHES: &str = "single_shot";
const MISSES: &str = "empty";
const TAKES: &str = "special1";
const OPENS: &str = "special2";
const CLOSES: &str = "melee_hit";
const DROPS: &str = "melee_miss";
const TOO_HEAVY: &str = "special3";

#[derive(Default)]
pub struct Claws {
    /// How far they are open, from 0 to 1, one step earlier and now.
    pub open: [f64; 2],
    is_open: bool,
    /// The last step in which there was something to take.
    last: u64,
    /// The other key was held one step earlier.
    was_pulling: bool,
    /// What comes nearer.
    pub pulls: Option<Id>,
    /// The ball of an AR2 between them.
    pub ball: Option<Id>,
}
keep!(struct Claws { open, is_open, last, was_pulling, pulls, ball });

/// Something that the player looks at.
struct Aimed {
    id: Id,
    /// From the eyes to the point where the look meets it.
    far: f64,
    point: DVec3,
}

/// A number for things of this mass: the first one for those that hands can lift, and evenly on to the
/// one for the heaviest that the gun can take.
fn by_mass(mass: f64, [light, heavy]: [f64; 2]) -> f64 {
    let share = (mass - HEAVIEST_LIFTED) / (HEAVIEST_PULLED - HEAVIEST_LIFTED);
    light + (heavy - light) * share.clamp(0.0, 1.0)
}

impl Game {
    pub(crate) fn gun_speed(mass: f64) -> f64 {
        if mass > HEAVIEST_PULLED {
            PUSH_OF_HEAVY / mass
        } else {
            by_mass(mass, PUSH_SPEEDS)
        }
    }

    /// How something turns that is made to fly flat.
    pub(crate) fn spin_of(&self, id: Id) -> Option<DVec3> {
        let handling = self.arms.handling.get(&self.objects.get(&id)?.entity)?;
        let around = self.objects[&id].place.transform_vector3(DVec3::Z);
        handling
            .spins
            .then_some(around * SPIN_OF_BLADES.to_radians())
    }

    pub(crate) fn holds_by_gun(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.is_by_gun())
    }

    pub(crate) fn quieten_gun(&mut self) {
        self.tell(PLAYER, Event::Quiet(HUMS.to_owned()));
    }

    /// The middle of what its beam pulls or holds, `share` of the way from the step before to the last
    /// one.
    pub(crate) fn beam_end(&self, share: f64) -> Option<DVec3> {
        let held = self.held.as_ref().filter(|held| held.is_by_gun());
        let object = &self
            .objects
            .get(&held.map(|held| held.id()).or(self.claws.pulls)?)?;
        let middle = self.bodies.middle(object.body?);
        let own = object.place.inverse().transform_point3(middle);
        Some(object.place_at(share).transform_point3(own))
    }

    /// It lets go of what it holds and closes its claws, because it leaves the hands.
    pub(crate) fn rest_gun(&mut self) {
        if self.holds_by_gun() {
            self.open_hands();
        }
        self.let_ball_go(ahead(self.look) * BALL_SPEED);
        self.claws = Claws::default();
    }

    /// One step with it in the hands: `pushes` when the first key goes down, `pulls` as long as the
    /// other one is held.
    pub(crate) fn work_gravity_gun(
        &mut self,
        number: usize,
        player: &Player,
        look: [f32; 2],
        [pushes, pulls]: [bool; 2],
    ) {
        let was_pulling = std::mem::replace(&mut self.claws.was_pulling, pulls);
        let begins = pulls && !was_pulling;
        self.claws.pulls = None;
        let keys = [pushes, pulls].map(|key| key && self.are_hands_ready());
        if let Some(caught) = self.work_ball(player, ahead(look), keys) {
            self.open_claws(number, caught != Caught::Pushed);
            let (sound, activity, pause) = match caught {
                Caught::Holds if pushes || begins => {
                    let speed = if pushes {
                        Self::gun_speed(0.0)
                    } else {
                        BALL_SPEED
                    };
                    if !self.are_hands_ready() {
                        return;
                    }
                    self.let_ball_go(ahead(look) * speed);
                    (LAUNCHES, "act_vm_primaryattack", PUSH_PAUSE)
                }
                Caught::Holds => return,
                Caught::Pushed => (LAUNCHES, "act_vm_primaryattack", PUSH_PAUSE),
                Caught::Takes => (TAKES, "act_vm_secondaryattack", TAKE_PAUSE),
            };
            self.sound(number, sound);
            self.pause_hands(activity, pause);
            return;
        }
        let holds = self.holds_by_gun();
        let aimed = if self.is_holding() {
            None
        } else {
            self.thing_ahead(player, look, PULLS_WITHIN)
        };
        let is_light = |aimed: &Aimed| {
            let body = self.objects[&aimed.id].body;
            body.is_some_and(|body| self.bodies.mass(body) <= HEAVIEST_PULLED)
        };
        let aimed = aimed.filter(|aimed| self.can_move(aimed.id));
        let is_light = aimed.as_ref().is_some_and(is_light);
        let is_nailed = aimed.as_ref().is_some_and(|aimed| {
            let kind = &self.objects[&aimed.id].kind;
            matches!(kind, Kind::Thing(thing) if thing.is_nailed_for_gun)
        });
        self.open_claws(number, holds || is_light && !is_nailed);
        if !self.are_hands_ready() {
            return;
        }
        if holds {
            if pushes {
                self.throw();
                self.sound(number, LAUNCHES);
                self.pause_hands("act_vm_primaryattack", PUSH_PAUSE);
            } else if begins {
                let held = self
                    .held
                    .as_ref()
                    .and_then(|held| self.objects.get(&held.id()));
                if let Some(body) = held.and_then(|held| held.body) {
                    self.bodies
                        .set_velocity(body, player.velocity(), DVec3::ZERO);
                }
                self.open_hands();
                self.sound(number, DROPS);
                self.pause_hands("act_vm_secondaryattack", TAKE_PAUSE);
            }
        } else if pushes {
            let did_push = self.push_ahead(player, look, aimed);
            self.sound(number, if did_push { LAUNCHES } else { MISSES });
            self.pause_hands("act_vm_primaryattack", PUSH_PAUSE);
        } else if let Some(aimed) = aimed.filter(|_| pulls && !is_nailed) {
            if !is_light {
                if begins {
                    self.sound(number, TOO_HEAVY);
                }
            } else if !self.let_hopper_go(aimed.id) {
                self.claws.pulls = Some(aimed.id);
            } else if aimed.far > TAKES_WITHIN {
                self.pull(aimed.id, player);
            } else {
                self.take_by_gun(aimed.id, look);
                self.sound(number, TAKES);
                self.tell(PLAYER, Event::Hums(HUMS.to_owned()));
                self.pause_hands("act_vm_secondaryattack", TAKE_PAUSE);
            }
        }
    }

    fn open_claws(&mut self, number: usize, is_fit: bool) {
        if is_fit {
            self.claws.last = self.now;
        }
        let is_open =
            is_fit || self.claws.is_open && self.now < self.claws.last + steps(CLAWS_WAIT);
        if is_open != std::mem::replace(&mut self.claws.is_open, is_open) {
            self.sound(number, if is_open { OPENS } else { CLOSES });
        }
        let step = TICK.as_secs_f64() / CLAWS_OPEN_IN;
        let now = self.claws.open[1];
        let next = if is_open { now + step } else { now - step };
        self.claws.open = [now, next.clamp(0.0, 1.0)];
    }

    /// The first loose thing on the look or near it, if nothing else is before it.
    fn thing_ahead(&self, player: &Player, look: [f32; 2], reach: f64) -> Option<Aimed> {
        let eyes = player.eyes();
        let way = ahead(look) * reach;
        let wide = Body {
            width: PULL_WIDTH,
            height: PULL_WIDTH,
        };
        let is_near = |id: &&Id| {
            let far = self.objects[id].mover.map(|mover| self.world.bounds(mover));
            let is_light = matches!(&self.objects[id].kind,
                Kind::Thing(thing) if thing.matter.mass < LIGHTEST_PIECE_PULLED);
            let is_chip = is_light && self.debris.contains_key(id);
            !is_chip && far.is_some_and(|[min, max]| eyes.distance(eyes.clamp(min, max)) < reach)
        };
        let near: Vec<_> = self.things.iter().filter(is_near).collect();
        [BULLET, wide].into_iter().find_map(|body| {
            let start = eyes - DVec3::Z * body.height / 2.0;
            let met = near.iter().filter_map(|id| {
                let share = self.world.meet(self.objects[id].mover?, body, start, way)?;
                Some((share, **id))
            });
            let (share, id) = met.min_by(|a, b| a.0.total_cmp(&b.0))?;
            let point = eyes + way * share;
            let before = self.trace_past(BULLET, eyes, way * share, |entity| {
                self.lets_reach_through(entity)
            });
            let is_open = before.is_none_or(|strike| {
                strike.thing.is_some_and(|(own, _)| own == id) || strike.place.distance(point) < 1.0
            });
            is_open.then_some(Aimed {
                id,
                far: eyes.distance(point),
                point,
            })
        })
    }

    /// Whether it does not stand still for good.
    fn can_move(&self, id: Id) -> bool {
        let object = &self.objects[&id];
        let is_loose = matches!(&object.kind, Kind::Thing(thing)
            if !thing.is_frozen || thing.freed_by_gun || self.hoppers.contains_key(&id));
        is_loose && (object.parent.is_none() || self.clings(id)) && object.body.is_some()
    }

    /// Tears something off the place where it hangs.
    fn tear_off(&mut self, id: Id) {
        self.tear_roller_off(id);
        self.tear_hopper_out(id);
        self.with_kind(id, |game, kind| {
            if let Kind::Thing(thing) = kind
                && thing.is_frozen
            {
                game.free(id, thing, PLAYER);
            }
        });
    }

    /// Something comes nearer.
    fn pull(&mut self, id: Id, player: &Player) {
        self.tear_off(id);
        let Some(body) = self.objects[&id].body else {
            return;
        };
        self.claws.pulls = Some(id);
        let way = player.eyes() - self.bodies.middle(body);
        let speed = by_mass(self.bodies.mass(body), PULL_SPEEDS);
        let time = TICK.as_secs_f64();
        let own = self.bodies.velocity(body);
        let change = way.normalize_or_zero() * speed - own;
        let change = change.clamp_length_max(speed / PULL_GAINS_IN * time);
        // It does not fall meanwhile.
        let next = own + change + DVec3::Z * GRAVITY * time;
        let spin = self.bodies.spin(body);
        self.bodies.set_velocity(body, next, spin);
    }

    fn take_by_gun(&mut self, id: Id, look: [f32; 2]) {
        self.tear_off(id);
        self.with_kind(id, |game, kind| {
            if let Kind::Thing(thing) = kind {
                game.grab(id, thing, look, Grip::Gun);
            }
        });
    }

    /// Pushes whoever or whatever is near. Returns whether there was anything.
    fn push_ahead(&mut self, player: &Player, look: [f32; 2], aimed: Option<Aimed>) -> bool {
        let eyes = player.eyes();
        let aimed = aimed.filter(|aimed| aimed.far < PUSHES_WITHIN);
        let reach = aimed.as_ref().map_or(PUSHES_WITHIN, |aimed| aimed.far);
        let wide = Body {
            width: PULL_WIDTH,
            height: PULL_WIDTH,
        };
        let met = [BULLET, wide].into_iter().find_map(|body| {
            let strike = self.trace_past(body, eyes, ahead(look) * reach, |entity| {
                self.lets_reach_through(entity)
            })?;
            let (id, _) = strike.thing?;
            self.is_living_enemy(id).then_some((id, strike))
        });
        if let Some((id, strike)) = met {
            self.sparks.push((strike.place, strike.normal, self.now));
            let amount = self.with_kind(id, |game, kind| match kind {
                Kind::Enemy(enemy) => game.harm_of_pulse(enemy),
                _ => 0.0,
            });
            let blow = Blow {
                amount,
                kind: harm::PULSE,
                from: Some(eyes),
                at: Some(strike.place),
                by: PLAYER,
            };
            self.hurt(id, blow);
            return true;
        }
        let Some(Aimed { id, point, .. }) = aimed else {
            return false;
        };
        if self.is_buggy(id) {
            self.push_buggy(id, ahead(look), point);
            return true;
        }
        self.tear_off(id);
        let Some(body) = self.objects[&id].body else {
            return false;
        };
        let mass = self.bodies.mass(body);
        let (along, around) = (self.bodies.velocity(body), self.bodies.spin(body));
        let way = ahead(look) * Self::gun_speed(mass);
        self.bodies.strike(body, way * mass, point);
        let turned = (self.bodies.spin(body) - around) * SPIN_OF_PUSH;
        let spin = self.spin_of(id).unwrap_or(around + turned);
        self.bodies.set_velocity(body, along + way, spin);
        self.let_fly(id, PLAYER, true);
        true
    }
}
