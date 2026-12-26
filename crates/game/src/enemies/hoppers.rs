//! Mines that jump: `docs/behaviour/enemies.md`, section 19. Whoever comes near wakes one, whoever comes nearer lets it
//! jump. The gravity gun tears one out of the floor, and from then on it is the player's.
//!
//! shortcut: people do not walk around them. The clips of `d3_c17_04` keep them away from its hole; let `ways` ask for
//! these places if soldiers die of them elsewhere.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::enemies::{HOPPER, HOPPER_LAMP};
use headwater_world::figures::Told;
use headwater_world::keep;

use super::numbers::LOOKS_EVERY;
use super::senses::Feeling;
use crate::bodies::Handle;
use crate::damage::{Blow, harm};
use crate::decisions::GRAVITY;
use crate::grenades::{Charge, EXPLODES};
use crate::object::{Id, Keys, Kind, NOBODY, Object, PLAYER};
use crate::signals::steps;
use crate::weapons::{BULLET, Strike};
use crate::{Event, Game};

const TURNS_ON: &str = "NPC_CombineMine.TurnOn";
const TURNS_OFF: &str = "NPC_CombineMine.TurnOff";
const WARNS: &str = "NPC_CombineMine.ActiveLoop";
const CLOSES: &str = "NPC_CombineMine.CloseHooks";
const OPENS: &str = "NPC_CombineMine.OpenHooks";
const HOPS: &str = "NPC_CombineMine.Hop";
const TURNS_OVER: &str = "NPC_CombineMine.FlipOver";
const SOUNDS: [&str; 7] = [TURNS_ON, TURNS_OFF, WARNS, CLOSES, OPENS, HOPS, TURNS_OVER];

pub fn sounds(class: &str) -> &'static [&'static str] {
    if class == HOPPER { &SOUNDS } else { &[] }
}

/// So near somebody wakes it, and so near lets it jump, for those of whom the map does not say it.
const WARNS_WITHIN: f64 = 200.0;
const JUMPS_WITHIN: f64 = 100.0;
/// What most maps say.
const DELAY: f64 = 0.2;
const HURTS: f64 = 150.0;
const REACH: f64 = 125.0;
/// To the eyes of somebody who stands.
const JUMPS_UP: f64 = 60.0;
/// As long as its sounds: until its hooks are out of the floor, until they are in it, and until it is awake then.
const OPENS_IN: f64 = 0.23;
const CLOSES_IN: f64 = 0.11;
const WAKES_IN: f64 = 0.41;
/// So many explode in one step at most.
const AT_ONCE: usize = 4;
/// It hangs so far below the middle of a scanner: the point `claw` of its model.
const CLAW: DVec3 = DVec3::new(8.0, -1.0, -33.0);
/// Maps have it so far above the floor at most.
const GROUND: f64 = 24.0;
/// It holds on to the floor once it was slower than this for so long, not more degrees aslant, and as near as its
/// hooks reach.
const LIES: f64 = 20.0;
const LIES_FOR: f64 = 0.2;
const MOST_ASLANT: f64 = 30.0;
const HOOKS: f64 = 4.0;
/// So fast it jumps up to turn over, and so long it rests before it tries that again.
const TURNS_WITH: f64 = 200.0;
const TURNS_AGAIN: f64 = 1.0;
/// It looks from so far above its middle.
const EYES: f64 = 5.0;
/// The dial of its legs when they are open.
const OPEN: f64 = 65.0;
/// Whom one of the map fights is up to the police.
const OF_COMBINE: &str = "npc_metropolice";

/// Its lamp (19.1): how far above its bottom the two parts are, the colors, how strong the weak light is, and what is
/// left of the color of the circle in the dark.
const GLOW_AT: f64 = 14.0;
const CIRCLE_AT: f64 = 9.7;
/// The picture of the glow is so wide.
const PICTURE: f32 = 64.0;
const RED: [f32; 3] = [1.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 1.0, 0.0];
const WHITE: [f32; 3] = [1.0; 3];
const WEAK: f32 = 0.25;
const DARK: f32 = 0.125;
/// For how long it is lit and then dark: one that waits for the player's enemies, and one that holds on to nothing.
const WINKS: [f64; 2] = [1.25, 0.2];
const BLINKS: [f64; 2] = [0.2, 0.2];
/// How long the sound of its warning is, and when that is loud.
const WARNING: f64 = 1.45;
const BEATS: [[f64; 2]; 2] = [[0.0, 0.25], [0.7, 0.85]];

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// Maps have some of them above the floor.
    Settles,
    /// Its hooks hold it.
    Stands,
    /// Until this step the gravity gun tears at it.
    Tears(u64),
    /// It falls, flies, lies or is held. Since which step it is slow.
    Loose(Option<u64>),
    /// It turns over in the air until this step.
    Turns(u64),
    /// Its hooks go into the floor until this step.
    Grips(u64),
    /// It wakes up until this step.
    Wakes(u64),
    /// It jumps in this step.
    Crouches(u64),
    Jumps,
    /// The map has told it to sleep: its hooks are out of the floor in this step.
    Folds(u64),
    /// It is a thing like others until the player has had it.
    Sleeps,
}
keep!(
    enum State {
        Settles,
        Stands,
        Tears(until),
        Loose(since),
        Turns(until),
        Grips(until),
        Wakes(until),
        Crouches(until),
        Jumps,
        Folds(until),
        Sleeps,
    }
);

/// What its lamp tells.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sign {
    Sleeps,
    Stands,
    Loose,
    Warns,
    Jumps,
}
keep!(
    enum Sign {
        Sleeps,
        Stands,
        Loose,
        Warns,
        Jumps,
    }
);

pub struct Hopper {
    state: State,
    /// It is the player's.
    is_own: bool,
    warns_within: f64,
    jumps_within: f64,
    delay: f64,
    charge: Charge,
    is_held: bool,
    /// Somebody is near.
    warns: bool,
    /// It does not turn over before this step.
    rests: u64,
    /// The dial of its legs before the last step and now.
    legs: [f64; 2],
    /// The glow and the circle.
    lamp: Option<[Id; 2]>,
    /// What the lamp tells, and since when.
    sign: (Sign, u64),
    /// It explodes in this step.
    ends: Option<u64>,
}
keep!(struct Hopper {
    state, is_own, warns_within, jumps_within, delay, charge, is_held, warns, rests, legs, lamp, sign, ends,
});

impl Hopper {
    pub fn new(entity: &Entity) -> Self {
        let above_zero = |key: &str, usual: f64| {
            let own = entity.number(key).filter(|own| *own > 0.0);
            own.unwrap_or(usual)
        };
        let (state, legs) = if entity.is_on("startdisarmed") {
            (State::Sleeps, OPEN)
        } else {
            (State::Settles, 0.0)
        };
        Self {
            state,
            is_own: false,
            warns_within: above_zero("warnradius", WARNS_WITHIN),
            jumps_within: above_zero("detonateradius", JUMPS_WITHIN),
            delay: above_zero("explosiondelay", DELAY),
            charge: Charge {
                amount: above_zero("explosiondamage", HURTS),
                radius: above_zero("explosionradius", REACH),
                by: NOBODY,
                without: 0,
                kind: harm::BLAST,
            },
            is_held: false,
            warns: false,
            rests: 0,
            legs: [legs; 2],
            lamp: None,
            // None begins like this, so the first step makes the lamp.
            sign: (Sign::Jumps, 0),
            ends: None,
        }
    }
}

impl Hopper {
    pub fn dials(&self, share: f64) -> Vec<(&'static str, f64)> {
        let [before, now] = self.legs;
        vec![("blendstates", before + (now - before) * share)]
    }

    /// Whether its hooks are in the floor, or on the way there.
    fn holds(&self) -> bool {
        use State::{Crouches, Grips, Settles, Stands, Tears, Wakes};
        matches!(
            self.state,
            Settles | Stands | Tears(_) | Grips(_) | Wakes(_) | Crouches(_)
        )
    }

    fn sleeps(&self) -> bool {
        matches!(self.state, State::Folds(_) | State::Sleeps)
    }

    fn move_legs(&mut self) {
        let now = self.legs[1];
        let is_open = !self.holds() || matches!(self.state, State::Tears(_));
        let next = if is_open {
            now + OPEN / steps(OPENS_IN) as f64
        } else {
            now - OPEN / steps(CLOSES_IN) as f64
        };
        self.legs = [now, next.clamp(0.0, OPEN)];
    }

    /// The color of its lamp, how strong that is from 0 to 1, and how wide the glow.
    fn shine(&self, now: u64) -> ([f32; 3], f32, f32) {
        let (sign, since) = self.sign;
        let own = if self.is_own { GREEN } else { RED };
        let lit = |[on, off]: [f64; 2]| {
            let is_on = (now - since) % (steps(on) + steps(off)) < steps(on);
            if is_on { 1.0 } else { 0.0 }
        };
        match sign {
            Sign::Sleeps => (WHITE, WEAK, 16.0),
            Sign::Stands if self.is_own => (own, lit(WINKS), 32.0),
            Sign::Stands => (own, 1.0, 32.0),
            Sign::Loose => (own, lit(BLINKS), if self.is_held { 16.0 } else { 32.0 }),
            Sign::Warns => {
                let at = (now - since) % steps(WARNING);
                let is_loud = |[from, to]: &[f64; 2]| (steps(*from)..steps(*to)).contains(&at);
                let strength = if BEATS.iter().any(is_loud) { 1.0 } else { WEAK };
                (own, strength, 48.0)
            }
            // Whosever it is, it harms the player.
            Sign::Jumps => (RED, 1.0, 64.0),
        }
    }
}

impl Game {
    /// Whether the gravity gun can move it already. If its hooks are in the floor it tears at them first.
    pub(crate) fn let_hopper_go(&mut self, id: Id) -> bool {
        let Some(hopper) = self.hoppers.get_mut(&id) else {
            return true;
        };
        match hopper.state {
            State::Tears(_) | State::Folds(_) => false,
            _ if hopper.holds() => {
                hopper.state = State::Tears(self.now + steps(OPENS_IN));
                self.tell(id, Event::Plays(OPENS.to_owned()));
                false
            }
            _ => true,
        }
    }

    /// The gravity gun has pushed it: that takes no time.
    pub(crate) fn tear_hopper_out(&mut self, id: Id) {
        if self.hoppers.get(&id).is_some_and(Hopper::holds)
            && let Some(mut hopper) = self.hoppers.remove(&id)
        {
            self.tell(id, Event::Plays(OPENS.to_owned()));
            self.pull_hopper_up(id, &mut hopper);
            self.hoppers.insert(id, hopper);
        }
    }

    fn pull_hopper_up(&mut self, id: Id, hopper: &mut Hopper) {
        (hopper.state, hopper.is_own) = (State::Loose(None), true);
        self.free_hopper(id);
        self.fire(id, "OnPulledUp", "", PLAYER);
    }

    /// `Disarm`. It leaves alone what the player has put down, and is too late for one that jumps.
    pub(crate) fn tell_hopper(&mut self, id: Id, input: &str) -> bool {
        let now = self.now;
        let Some(hopper) = self.hoppers.get_mut(&id).filter(|_| input == "disarm") else {
            return false;
        };
        if hopper.is_own || hopper.sleeps() || hopper.state == State::Jumps {
            return true;
        }
        if hopper.holds() {
            hopper.state = State::Folds(now + steps(OPENS_IN));
            self.tell(id, Event::Plays(OPENS.to_owned()));
        } else {
            hopper.state = State::Folds(now);
        }
        true
    }

    /// An explosion near it is its end as well unless it sleeps, and nothing else is.
    pub(crate) fn hurt_hopper(&mut self, id: Id, blow: Blow) {
        let end = self.now + steps(DELAY);
        let is_awake = |own: &&mut Hopper| !own.sleeps();
        let middle = self.objects[&id].body.map(|body| self.bodies.middle(body));
        let is_near = blow
            .from
            .zip(middle)
            .is_none_or(|(a, b)| a.distance(b) < REACH);
        if blow.kind & harm::BLAST != 0
            && is_near
            && let Some(hopper) = self.hoppers.get_mut(&id).filter(is_awake)
        {
            hopper.ends.get_or_insert(end);
            return;
        }
        self.with_kind(id, |game, kind| {
            if let Kind::Thing(thing) = kind {
                game.shove(id, thing, &blow);
            }
        });
    }

    /// It has run into something. Returns whether it does not matter how hard.
    pub(crate) fn hopper_meets(&mut self, id: Id, other: Option<Id>) -> bool {
        let flies =
            |own: &&Hopper| !own.holds() && !own.sleeps() && !own.is_held && own.ends.is_none();
        let Some(is_own) = self.hoppers.get(&id).filter(flies).map(|own| own.is_own) else {
            return false;
        };
        let is_foe = other.is_some_and(|other| self.is_foe_of_hopper(id, is_own, other));
        if is_foe && let Some(hopper) = self.hoppers.get_mut(&id) {
            hopper.ends = Some(self.now);
        }
        is_foe
    }

    /// That of the player fights whoever fights the player, all others whomever the Combine fights.
    fn is_foe_of_hopper(&self, id: Id, is_own: bool, who: Id) -> bool {
        let is_there = if who == PLAYER {
            !self.is_dead()
        } else {
            self.is_living_enemy(who) && self.objects[&who].is_visible
        };
        is_there
            && if is_own {
                who != PLAYER && self.fights_player(who)
            } else {
                let breed = super::breed(OF_COMBINE);
                breed.is_some_and(|breed| self.feels(id, breed, who) == Feeling::Hates)
            }
    }

    /// `EquipMine`: one hangs below a scanner from now on.
    pub(super) fn equip_mine(&mut self, scanner: Id) {
        let place = self.objects[&scanner].place * DAffine3::from_translation(CLAW);
        let Some(id) = self.make(HOPPER, place) else {
            return;
        };
        if let Some(hopper) = self.hoppers.get_mut(&id) {
            (hopper.state, hopper.legs) = (State::Loose(None), [OPEN; 2]);
        }
        self.meet_things(id, false);
        self.attach(id, scanner);
    }

    /// `DeployMine`, or the end of the scanner. Returns whether it had one.
    pub(super) fn deploy_mine(&mut self, scanner: Id) -> bool {
        let children = self.objects[&scanner].children.iter().copied();
        let mines: Vec<_> = children
            .filter(|id| self.hoppers.contains_key(id))
            .collect();
        for id in &mines {
            self.take_off(*id);
            self.meet_things(*id, true);
            self.free_hopper(*id);
        }
        !mines.is_empty()
    }

    /// What of the map itself is straight below it, not farther below its lowest point than this. Nothing if anything
    /// that could go away is in between.
    fn floor_below_hopper(&mut self, id: Id, middle: DVec3, reach: f64) -> Option<Strike> {
        let [lowest, _] = self.world.bounds(self.objects[&id].mover?);
        let way = DVec3::NEG_Z * (middle.z - lowest.z + reach);
        let floor = self.without(id, |game| game.trace(BULLET, middle, way));
        floor.filter(|own| own.thing.is_none())
    }

    fn fix_hopper(&mut self, id: Id) {
        self.with_kind(id, |game, kind| {
            if let Kind::Thing(thing) = kind {
                game.hold_still(id, thing, true);
            }
        });
    }

    fn free_hopper(&mut self, id: Id) {
        self.with_kind(id, |game, kind| {
            if let Kind::Thing(thing) = kind {
                game.free(id, thing, PLAYER);
            }
        });
    }

    /// One step of all of them.
    pub(crate) fn work_hoppers(&mut self, player: &Player) {
        let mut exploded = 0;
        for id in self.hoppers.keys().copied().collect::<Vec<_>>() {
            let Some(mut hopper) = self.hoppers.remove(&id) else {
                continue;
            };
            let Some(body) = self.objects.get(&id).and_then(|own| own.body) else {
                continue;
            };
            let middle = self.bodies.middle(body);
            if hopper.ends.is_some_and(|step| self.now >= step) && exploded < AT_ONCE {
                exploded += 1;
                self.remove(id, true);
                let by = if hopper.is_own { PLAYER } else { NOBODY };
                self.explode(
                    middle,
                    Charge {
                        by,
                        ..hopper.charge
                    },
                    EXPLODES,
                    player,
                );
                continue;
            }
            self.move_hopper(id, &mut hopper, body, player);
            hopper.move_legs();
            self.show_hopper(id, &mut hopper);
            self.hoppers.insert(id, hopper);
        }
    }

    fn move_hopper(&mut self, id: Id, hopper: &mut Hopper, body: Handle, player: &Player) {
        let is_held = self.held.as_ref().is_some_and(|held| held.is(id));
        let was_held = std::mem::replace(&mut hopper.is_held, is_held);
        if is_held {
            if !was_held {
                (hopper.state, hopper.is_own) = (State::Loose(None), true);
            }
            return;
        }
        let middle = self.bodies.middle(body);
        let velocity = self.bodies.velocity(body);
        let Object { place, parent, .. } = &self.objects[&id];
        let (place, is_carried) = (*place, parent.is_some());
        let up = place.transform_vector3(DVec3::Z);
        match hopper.state {
            State::Settles => {
                hopper.state = State::Stands;
                self.fix_hopper(id);
                let lowest = self.objects[&id].mover.map(|own| self.world.bounds(own)[0]);
                let floor = self.floor_below_hopper(id, middle, GROUND);
                if let Some((lowest, floor)) = lowest.zip(floor) {
                    let down = DVec3::Z * (floor.place.z - lowest.z);
                    self.put(id, DAffine3::from_translation(down) * place);
                }
            }
            State::Stands => self.look_from_hopper(id, hopper, middle, player),
            State::Tears(until) if self.now >= until => self.pull_hopper_up(id, hopper),
            State::Loose(_) if is_carried => {}
            State::Loose(since) => {
                let is_slow = self.claws.pulls != Some(id) && velocity.length() < LIES;
                let since = is_slow.then(|| since.unwrap_or(self.now));
                hopper.state = State::Loose(since);
                if since.is_none_or(|since| self.now < since + steps(LIES_FOR)) {
                    return;
                }
                let Some(floor) = self.floor_below_hopper(id, middle, HOOKS) else {
                    return;
                };
                if up.dot(floor.normal) >= MOST_ASLANT.to_radians().cos() {
                    self.fix_hopper(id);
                    self.tell(id, Event::Plays(CLOSES.to_owned()));
                    hopper.state = State::Grips(self.now + steps(CLOSES_IN));
                } else if self.now >= hopper.rests {
                    self.tell(id, Event::Plays(TURNS_OVER.to_owned()));
                    self.bodies
                        .set_velocity(body, DVec3::Z * TURNS_WITH, DVec3::ZERO);
                    let until = self.now + steps(2.0 * TURNS_WITH / GRAVITY);
                    hopper.rests = until + steps(TURNS_AGAIN);
                    hopper.state = State::Turns(until);
                }
            }
            State::Turns(until) if self.now >= until => hopper.state = State::Loose(None),
            State::Turns(until) => {
                // Upside down any way is as good as another.
                let around = up.cross(DVec3::Z).try_normalize();
                let around = around.unwrap_or(place.transform_vector3(DVec3::X));
                let left = (until - self.now) as f64 * TICK.as_secs_f64();
                let spin = around * up.angle_between(DVec3::Z) / left;
                self.bodies.set_velocity(body, velocity, spin);
            }
            State::Grips(until) if self.now >= until => {
                self.tell(id, Event::Plays(TURNS_ON.to_owned()));
                hopper.state = State::Wakes(self.now + steps(WAKES_IN));
            }
            State::Wakes(until) if self.now >= until => {
                (hopper.state, hopper.warns) = (State::Stands, false);
            }
            State::Crouches(until) if self.now >= until => {
                hopper.state = State::Jumps;
                self.free_hopper(id);
                self.tell(id, Event::Plays(HOPS.to_owned()));
                let speed = (2.0 * GRAVITY * JUMPS_UP).sqrt();
                self.bodies
                    .set_velocity(body, DVec3::Z * speed, DVec3::ZERO);
            }
            // At the top it hangs for a moment.
            State::Jumps if velocity.z <= GRAVITY * TICK.as_secs_f64() => {
                hopper.ends.get_or_insert(self.now);
            }
            State::Folds(until) if self.now >= until => {
                self.tell(id, Event::Plays(TURNS_OFF.to_owned()));
                self.free_hopper(id);
                hopper.state = State::Sleeps;
            }
            _ => {}
        }
    }

    fn look_from_hopper(&mut self, id: Id, hopper: &mut Hopper, middle: DVec3, player: &Player) {
        if !(self.now + u64::from(id)).is_multiple_of(steps(LOOKS_EVERY)) {
            return;
        }
        let others = self.people.iter().copied().chain([PLAYER]);
        let foes = others.filter(|who| self.is_foe_of_hopper(id, hopper.is_own, *who));
        let near = foes.map(|who| {
            let [min, max] = self.box_around(who, player);
            (middle.distance(middle.clamp(min, max)), min.midpoint(max))
        });
        let near: Vec<_> = near.filter(|(far, _)| *far < hopper.warns_within).collect();
        hopper.warns = !near.is_empty();
        let eyes = middle + DVec3::Z * EYES;
        let mut near = near.into_iter();
        if near.any(|(far, there)| far < hopper.jumps_within && self.is_visible(eyes, there)) {
            hopper.state = State::Crouches(self.now + steps(hopper.delay));
        }
    }

    /// Its lamp, and the sound of its warning.
    fn show_hopper(&mut self, id: Id, hopper: &mut Hopper) {
        let sign = match hopper.state {
            State::Folds(_) | State::Sleeps => Sign::Sleeps,
            State::Crouches(_) | State::Jumps => Sign::Jumps,
            State::Stands if hopper.warns => Sign::Warns,
            State::Settles | State::Stands | State::Tears(_) => Sign::Stands,
            _ => Sign::Loose,
        };
        if sign != hopper.sign.0 {
            let before = std::mem::replace(&mut hopper.sign, (sign, self.now)).0;
            if sign == Sign::Warns {
                self.tell(id, Event::Hums(WARNS.to_owned()));
            } else if before == Sign::Warns {
                self.tell(id, Event::Quiet(WARNS.to_owned()));
            }
            if hopper.lamp.is_none() {
                let mut part = |mark: &str, up: f64| {
                    let place = self.objects[&id].place * DAffine3::from_translation(DVec3::Z * up);
                    let part = self.make_marked(mark, place)?;
                    self.attach(part, id);
                    Some(part)
                };
                let [glow, circle] = HOPPER_LAMP;
                let parts = part(glow, GLOW_AT).zip(part(circle, CIRCLE_AT));
                hopper.lamp = parts.map(<[Id; 2]>::from);
            }
        }
        let Some([glow, circle]) = hopper.lamp else {
            return;
        };
        let (color, strength, width) = hopper.shine(self.now);
        let of_circle = color.map(|part| part * strength.max(DARK));
        for (part, color, alpha, scale) in [
            (glow, color, strength, width / PICTURE),
            (circle, of_circle, 1.0, 1.0),
        ] {
            if let Some(object) = self.objects.get_mut(&part) {
                object.told = Told {
                    color: Some(color),
                    alpha: Some(alpha),
                    scale: Some(scale),
                    ..object.told
                };
            }
        }
    }
}
