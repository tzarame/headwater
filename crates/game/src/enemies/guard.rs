//! The antlion guard: it comes out of the ground, roars, shoves whoever is near, charges at whoever is far away,
//! throws what lies around and calls antlions. `docs/behaviour/enemies.md`, 13.1 and 13.4.
//!
//! shortcut: it walks on the ways of people, so it cuts corners, but it does not follow through what is too
//! narrow for it. Read the links for large bodies when it walks into a wall on a map.

use glam::{DVec2, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, Player, TICK};
use headwater_world::keep;
use headwater_world::particles::GUARD_COMES;
use headwater_world::timing::Pace;

use super::antlion;
use super::{Enemy, Mind, box_of_body, do_touch, events};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::decisions::{GRAVITY, STEP_OF_PEOPLE};
use crate::jolts::Swipe;
use crate::kit::number;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::people::{shortest, standing, yaw_of};
use crate::shakes::Shake;
use crate::signals::steps;
use crate::sounds::Event;

pub const CLASS: &str = "npc_antlionguard";
pub const BODY: Body = Body {
    width: 105.0,
    height: 141.0,
};
/// Bit of `spawnflags`: its body stays for ever, under the same name.
pub const STAYS: u32 = 65_536;

const RUN: &str = "uprun1";
const COMES: &str = "floor_break";
const ROARS: &str = "roar";
const SHOVES: &str = "shove";
const SETS_OUT: &str = "charge_startfast";
const CHARGES: &str = "charge_loop";
const GIVES_UP: &str = "charge_cancel";
const HITS: &str = "charge_hit";
const CRASHES: [&str; 3] = ["charge_crash", "charge_crash02", "charge_crash03"];
const STOPS: &str = "charge_stop";
const THROWS: &str = "physthrow";
const BARKS: &str = "bark";
const DIES: &str = "death01";
/// By where the blow comes from: ahead on the left and on the right, behind on the left and on the right.
const REELS: [&str; 4] = ["physhit_fl", "physhit_fr", "physhit_rl", "physhit_rr"];

const SHOVE_EVENT: &str = "ae_antlionguard_shove";
const THROW_EVENT: &str = "ae_antlionguard_shove_physobject";
const LAST_MOMENT: &str = "ae_antlionguard_charge_earlyout";
const VOICE_EVENT: &str = "ae_antlionguard_voice_bark";
const LIMP_EVENT: &str = "ae_npc_ragdoll";
const DYING: &str = "NPC_AntlionGuard.Die";
const HITS_HARD: &str = "NPC_AntlionGuard.HitHard";
const SHOVED: &str = "NPC_AntlionGuard.Shove";
/// OUR CHOICE: which voice belongs to which event, the document only lists both.
const VOICES: [(&str, &str); 6] = [
    ("ae_antlionguard_voice_roar", "NPC_AntlionGuard.Roar"),
    ("ae_antlionguard_voice_growl", "NPC_AntlionGuard.GrowlHigh"),
    (VOICE_EVENT, "NPC_AntlionGuard.Anger"),
    ("ae_antlionguard_voice_pain", "NPC_AntlionGuard.Confused"),
    (STEPS[0], "NPC_AntlionGuard.StepLight"),
    (STEPS[1], "NPC_AntlionGuard.StepHeavy"),
];
const STEPS: [&str; 2] = [
    "ae_antlionguard_footstep_light",
    "ae_antlionguard_footstep_heavy",
];
/// While it lives.
const HUMS: [&str; 2] = ["NPC_AntlionGuard.GrowlIdle", "NPC_AntlionGuard.BreathSound"];
pub const SOUNDS: [&str; 11] = [
    HUMS[0],
    HUMS[1],
    DYING,
    HITS_HARD,
    SHOVED,
    VOICES[0].1,
    VOICES[1].1,
    VOICES[2].1,
    VOICES[3].1,
    VOICES[4].1,
    VOICES[5].1,
];

// Numbers. All that has no word about it is in 13.1 and 13.4, with the reasons.

/// So far it knows where others are, through walls too.
pub const FEELS: f64 = 2048.0;
/// From how near it shoves, how far beside its look, how far that gets, and how it pushes: away and up.
const SHOVES_FROM: f64 = 100.0;
const SHOVE_ANGLE: f64 = 35.0;
const SHOVE_REACH: f64 = 84.0;
const SHOVE_PUSH: [f64; 2] = [300.0, 200.0];
const HEAVIEST_SHOVED: f64 = 1000.0;
/// What a shove and a charge take from whoever is not the player: a soldier dies of either.
const SHOVES_OTHERS: f64 = 50.0;
const RAMS_OTHERS: f64 = 500.0;
/// Farther away than this it charges or throws, so long after the end of the last time.
const ATTACKS_FROM: f64 = 230.0;
const RESTS: f64 = 4.0;
/// How wide the way of a charge has to be.
const CHARGE_WAY: Body = Body {
    width: 110.0,
    height: 80.0,
};
/// Degrees in a second. With more nobody gets out of its way.
const CHARGE_TURNS: f64 = 30.0;
const CHARGE_PUSH: [f64; 2] = [470.0, 200.0];
/// OUR CHOICE: what is before it when it runs into a wall or shoves, narrower than itself, or walls beside its
/// way would count. How far before it a wall ends the charge, and how far beside its look its foe can be at
/// first.
const FRONT: Body = Body {
    width: 80.0,
    height: 80.0,
};
const WALL_AHEAD: f64 = 24.0;
const CHARGE_ANGLE: f64 = 10.0;
/// OUR CHOICE: so near it has met somebody. In one step it runs 5.
const TOUCHES: f64 = 8.0;
/// OUR CHOICE: so near it has come back to where it begins to run into a door.
const BEGINS_WITHIN: f64 = 40.0;
/// What it throws, from how far it fetches that, and how many seconds that flies.
const THROWS_WITHIN: f64 = 330.0;
const THROWS_MASS: std::ops::RangeInclusive<f64> = 30.0..=150.0;
const FLIES_FOR: f64 = 1.0;
/// What a thing that it has thrown takes from the player at most.
pub const HARDEST_THROW: f64 = 40.0;
/// OUR CHOICE: for how long it tries to get to a thing, and how near to it its claws reach.
const FETCHES_FOR: f64 = 3.0;
const FETCHES_TO: f64 = 60.0;
/// How far from the player those come out that it has called.
const CALLS_WITHIN: [f64; 2] = [355.0, 710.0];
const TRIES: usize = 12;
/// A blast or a thing that has taken so much of its health makes it reel, but not more often than that.
const REELS_FROM: f64 = 50.0;
const REELS_EVERY: f64 = 4.0;
/// OUR CHOICE: so far ahead it looks whether its way is too narrow for it.
const LOOKS_AHEAD: f64 = 100.0;
/// OUR CHOICE: somebody is near also if so little is between their boxes, since it is wider than 100 at the
/// corners, and not higher or lower than that.
const BESIDE: f64 = 24.0;
const REACHES_UP: f64 = 100.0;

/// How the ground shakes when it steps, comes out and runs into a wall.
const STEP_SHAKES: Shake = shake([1.0, 40.0, 0.3, 800.0]);
const COMING_SHAKES: Shake = shake([4.0, 255.0, 4.0, 2000.0]);
const CRASH_SHAKES: Shake = shake([5.0, 10.0, 1.0, 800.0]);

const fn shake([amplitude, frequency, duration, radius]: [f64; 4]) -> Shake {
    Shake {
        amplitude,
        frequency,
        duration,
        radius,
        flags: 0,
    }
}

pub struct Guard {
    state: State,
    has_roared: bool,
    /// The steps from which on it charges or throws again, and can reel again.
    attacks: u64,
    reels: u64,
    /// The map lets it call antlions, whether it has charged since it did so, and those who have come.
    calls: bool,
    has_charged: bool,
    called: Vec<Id>,
    /// Something heavy or a blast has met it, from there.
    struck: Option<DVec3>,
    /// Names of what the map wants it to run into, and of where it begins to run.
    rams: Option<[String; 2]>,
}
keep!(struct Guard { state, has_roared, attacks, reels, calls, has_charged, called, struck, rams });

/// Most of them last until a step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Buried,
    Called,
    Hunts,
    /// It shows something and nothing else happens.
    Shows(u64),
    Shoves(u64),
    SetsOut(u64),
    Charges,
    /// Goes to a thing that it wants to throw.
    Fetches(u64, Id),
    Throws(u64, Id),
    Barks(u64),
    Dies(u64),
}
keep!(
    enum State {
        Buried,
        Called,
        Hunts,
        Shows(end),
        Shoves(end),
        SetsOut(end),
        Charges,
        Fetches(end, thing),
        Throws(end, thing),
        Barks(end),
        Dies(end),
    }
);

impl Guard {
    pub fn new(entity: &Entity) -> Self {
        Self {
            state: if entity.is_on("startburrowed") {
                State::Buried
            } else {
                State::Hunts
            },
            has_roared: false,
            attacks: 0,
            reels: 0,
            calls: entity.is_on("allowbark"),
            has_charged: false,
            called: Vec::new(),
            struck: None,
            rams: None,
        }
    }

    pub fn tell(&mut self, input: &str, parameter: &str) -> bool {
        match input {
            "unburrow" if self.state == State::Buried => self.state = State::Called,
            "unburrow" => {}
            "enablebark" => self.calls = true,
            "disablebark" => self.calls = false,
            "setchargetarget" => {
                let mut names = parameter.split_whitespace().map(str::to_ascii_lowercase);
                let names = names.next().zip(names.next());
                self.rams = names.map(|(what, from)| [what, from]);
            }
            "clearchargetarget" => self.rams = None,
            _ => return false,
        }
        true
    }

    /// Whether nothing gets to it.
    pub fn is_below(&self) -> bool {
        matches!(self.state, State::Buried | State::Called)
    }

    pub fn is_dying(&self) -> bool {
        matches!(self.state, State::Dies(_))
    }

    pub fn is_struck(&mut self, blow: Blow) {
        if blow.kind & (harm::BLAST | harm::CRUSH) != 0 && blow.amount >= REELS_FROM {
            self.struck = blow.from;
        }
    }
}

impl Game {
    /// It dies, and falls when it has shown that.
    pub(super) fn begin_death(&mut self, id: Id, enemy: &mut Enemy) -> bool {
        let Mind::Guard(guard) = &mut enemy.mind else {
            return false;
        };
        if guard.is_dying() {
            return false;
        }
        let end = self.now + self.length_of(id, DIES, 2.87);
        guard.state = State::Dies(end);
        self.halt(id);
        self.hum(id, enemy, &[]);
        self.show_anew(enemy, DIES);
        // Whatever it showed until now goes on in this step, but not in the next one.
        self.act_like(id, DIES);
        enemy.is_new = false;
        true
    }

    /// One step of a guard.
    pub(super) fn prowl(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        guard: &mut Guard,
        player: &mut Player,
    ) {
        if guard.state == State::Buried {
            self.set_hidden(id, true);
            return;
        }
        if guard.state == State::Called {
            let place = self.objects[&id].place;
            if let Some(floor) = self.ground_below(place.translation) {
                self.shift(id, standing(yaw_of(&place), floor));
            }
            self.set_hidden(id, false);
            self.set_solid(id, true);
            self.hum(id, enemy, &HUMS);
            guard.state = State::Shows(self.play_out(id, enemy, COMES, 3.77));
            self.shake_ground(id, COMING_SHAKES);
            self.raise_dust(id, GUARD_COMES, self.objects[&id].place.translation, 1.0);
            return;
        }
        self.sound_like_guard(id, enemy);
        if self.own_goal(id).is_none() {
            self.keep_on_floor(id, player);
        }
        if let State::Dies(end) = guard.state {
            if self.now == enemy.since + 1 {
                self.utter(id, DYING);
            }
            if self.now >= end || self.happens(id, enemy, &[LIMP_EVENT], 2.83) {
                let blow = Blow {
                    amount: 1.0,
                    kind: 0,
                    from: None,
                    at: None,
                    by: enemy.senses.foe.map_or(id, |foe| foe.id),
                };
                self.end(id, enemy, blow);
            }
            return;
        }
        if let Some(from) = guard.struck.take()
            && self.now >= guard.reels
        {
            guard.reels = self.now + steps(REELS_EVERY);
            let side = self.bearing(id, from);
            let number = usize::from(side < 0.0) + 2 * usize::from(side.abs() > 90.0);
            guard.state = State::Shows(self.play_out(id, enemy, REELS[number], 2.4));
            return;
        }
        match guard.state {
            State::Hunts => self.seek_out(id, enemy, guard, player),
            State::Shows(end) if self.now >= end => guard.state = State::Hunts,
            State::Shoves(end) => {
                if self.happens(id, enemy, &[SHOVE_EVENT], 0.5) {
                    self.claw_aside(id, enemy, player);
                }
                if self.now >= end {
                    guard.state = State::Hunts;
                }
            }
            State::SetsOut(end) => {
                self.steer_charge(id, enemy, guard, player);
                let is_late = self.happens(id, enemy, &[LAST_MOMENT], 0.77);
                if self.charge_ends(id, enemy, guard, player) {
                    return;
                }
                if is_late && guard.rams.is_none() && !self.can_charge(id, enemy, player) {
                    guard.attacks = self.now + steps(RESTS);
                    guard.state = State::Shows(self.play_out(id, enemy, GIVES_UP, 1.57));
                } else if self.now >= end {
                    self.show_anew(enemy, CHARGES);
                    guard.state = State::Charges;
                }
            }
            State::Charges => {
                self.steer_charge(id, enemy, guard, player);
                self.charge_ends(id, enemy, guard, player);
            }
            State::Fetches(end, thing) => {
                self.bring_to_throw(id, enemy, guard, (end, thing), player)
            }
            State::Throws(end, thing) => {
                if self.happens(id, enemy, &[THROW_EVENT], 0.5) {
                    self.throw_at_foe(id, enemy, thing, player);
                }
                if self.now >= end {
                    guard.attacks = self.now + steps(RESTS);
                    guard.state = State::Hunts;
                }
            }
            State::Barks(end) => {
                if self.happens(id, enemy, &[VOICE_EVENT], 0.5) {
                    self.call_antlion(id, guard, player.feet());
                }
                if self.now >= end {
                    guard.state = State::Hunts;
                }
            }
            _ => {}
        }
    }

    /// Lets it stand and show this. Returns the step in which that is over.
    fn play_out(&mut self, id: Id, enemy: &mut Enemy, movement: &'static str, usual: f64) -> u64 {
        self.halt(id);
        self.show_anew(enemy, movement);
        self.now + self.length_of(id, movement, usual)
    }

    /// Its steps and its voice, whether it walks or shows something.
    fn sound_like_guard(&mut self, id: Id, enemy: &Enemy) {
        let mut heard = Vec::new();
        for (event, sound) in VOICES {
            let walks = self.steps_of(id).is_some_and(|(pace, times)| {
                events(pace, &[event]).any(|time| Pace::is_due(time, times))
            });
            if walks || !enemy.shows.is_empty() && self.happens(id, enemy, &[event], f64::MAX) {
                heard.push((event, sound));
            }
        }
        for (event, sound) in heard {
            self.tell(id, Event::Plays(sound.to_owned()));
            if event == STEPS[1] {
                self.shake_ground(id, STEP_SHAKES);
            }
        }
    }

    /// `SetChargeTarget`: it runs into something again and again, always from the same place, until that is gone
    /// or the map wants no more of it (`docs/behaviour/way-prison.md`, 3.2). Returns whether it is about that.
    fn run_into_door(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        guard: &mut Guard,
        player: &mut Player,
    ) -> bool {
        let Some([_, from]) = &guard.rams else {
            return false;
        };
        let from = self.find(from).first().copied();
        let Some(what) = self.rammed(guard) else {
            guard.rams = None;
            return false;
        };
        let to = self.feet_of(what, player);
        let own = self.objects[&id].place.translation;
        let from = from.map_or(own, |from| self.feet_of(from, player));
        if (from - own).truncate().length() > BEGINS_WITHIN && self.go(id, enemy, from, RUN, player)
        {
            return true;
        }
        self.halt(id);
        let is_there = (from - own).truncate().length() <= BEGINS_WITHIN;
        // As near as it gets, if no way leads there.
        let is_ready = (is_there || self.searched == self.now) && self.now >= guard.attacks;
        if self.bearing(id, to).abs() > CHARGE_ANGLE {
            self.keep_showing(enemy, "");
            self.face(id, to, player);
        } else if is_ready {
            guard.state = State::SetsOut(self.play_out(id, enemy, SETS_OUT, 1.2));
        } else {
            self.keep_showing(enemy, "");
        }
        true
    }

    /// What the map wants it to run into, as long as that is there.
    fn rammed(&self, guard: &Guard) -> Option<Id> {
        let [what, _] = guard.rams.as_ref()?;
        self.find(what).first().copied()
    }

    /// Where a charge goes: to what the map wants, or to its foe.
    fn goal_of_charge(&self, enemy: &Enemy, guard: &Guard, player: &Player) -> Option<DVec3> {
        let rammed = self.rammed(guard).map(|what| self.feet_of(what, player));
        rammed.or_else(|| self.target(enemy, player))
    }

    /// Decides what to do about its foe, and goes there.
    fn seek_out(&mut self, id: Id, enemy: &mut Enemy, guard: &mut Guard, player: &mut Player) {
        if self.run_into_door(id, enemy, guard, player) {
            return;
        }
        let Some(to) = self.target(enemy, player) else {
            self.approach(id, enemy, RUN, player);
            return;
        };
        let way = to - self.objects[&id].place.translation;
        let far = way.truncate().length();
        let beside = self.bearing(id, to).abs();
        if !guard.has_roared {
            self.halt(id);
            if beside > CHARGE_ANGLE {
                self.keep_showing(enemy, "");
                self.face(id, to, player);
                return;
            }
            guard.has_roared = true;
            guard.state = State::Shows(self.play_out(id, enemy, ROARS, 4.67));
            return;
        }
        // It does not shove at where somebody was.
        let is_near = enemy.senses.foe.is_some_and(|foe| {
            let is_there = foe.is_seen && (foe.id == PLAYER || self.objects.contains_key(&foe.id));
            let is_beside = || {
                let boxes = [id, foe.id].map(|id| self.box_around(id, player));
                do_touch(boxes[0], boxes[1], BESIDE)
            };
            is_there && (far < SHOVES_FROM || is_beside())
        });
        if is_near && way.z.abs() < REACHES_UP {
            self.halt(id);
            if beside > SHOVE_ANGLE {
                self.keep_showing(enemy, "");
                self.face(id, to, player);
            } else {
                guard.state = State::Shoves(self.play_out(id, enemy, SHOVES, 2.1));
            }
            return;
        }
        // Not in every step: these are long looks.
        let is_look = (self.now + u64::from(id)).is_multiple_of(10);
        let can_charge = is_look && self.can_charge(id, enemy, player);
        let is_rested = self.now >= guard.attacks;
        if can_charge && is_rested {
            self.halt(id);
            if beside > CHARGE_ANGLE {
                self.keep_showing(enemy, "");
                self.face(id, to, player);
            } else {
                guard.has_charged = true;
                guard.state = State::SetsOut(self.play_out(id, enemy, SETS_OUT, 1.2));
            }
            return;
        }
        guard.called.retain(|own| self.people.contains(own));
        // OUR CHOICE: the first call comes after a charge too, so that one sees first what it does alone.
        if guard.calls && guard.has_charged && guard.called.is_empty() {
            guard.has_charged = false;
            guard.state = State::Barks(self.play_out(id, enemy, BARKS, 2.5));
            return;
        }
        if is_look
            && !can_charge
            && is_rested
            && far > ATTACKS_FROM
            && let Some(thing) = self.thing_to_throw(id)
        {
            guard.state = State::Fetches(self.now + steps(FETCHES_FOR), thing);
            return;
        }
        let is_shut = is_look && self.is_way_too_narrow(id);
        if is_shut && !self.things_in_reach(id, player).is_empty() {
            // What lies there makes the way narrow, or helps to.
            guard.state = State::Shoves(self.play_out(id, enemy, SHOVES, 2.1));
            return;
        }
        if is_shut || !self.go(id, enemy, to, RUN, player) {
            self.halt(id);
            if is_shut {
                enemy.seeks = enemy.seeks.max(self.now + steps(1.0));
            } else if self.searched == self.now && self.waits_near(id, enemy, to) {
                return;
            }
            self.keep_showing(enemy, "");
            self.face(id, to, player);
        }
    }

    /// OUR CHOICE: if no way leads to its foe it does not stand there, but runs from one node beside that foe to
    /// the next one. Returns whether it does.
    fn waits_near(&mut self, id: Id, enemy: &mut Enemy, foe: DVec3) -> bool {
        let own = self.objects[&id].place.translation;
        let mut places = self.places_beside(foe);
        places.retain(|place| place.distance(own) > BODY.width);
        if places.is_empty() {
            return false;
        }
        let place = places[(self.now / steps(1.0)) as usize % places.len()];
        // The search in vain was for another place.
        self.persons.entry(id).or_default().vain = 0;
        self.send(id, id, place, RUN, 0.0);
        let is_going = self.own_goal(id).is_some();
        enemy.detour = is_going.then_some([foe, place, place]);
        is_going
    }

    /// Goes to a thing until its claws reach that, and throws it.
    fn bring_to_throw(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        guard: &mut Guard,
        (end, thing): (u64, Id),
        player: &mut Player,
    ) {
        let there = self.objects.get(&thing).map(|own| own.place.translation);
        let to = there.zip(self.target(enemy, player));
        let Some((there, to)) = to.filter(|_| self.now < end) else {
            guard.attacks = self.now + steps(RESTS);
            guard.state = State::Hunts;
            return;
        };
        let reach = self.box_around(id, player);
        if do_touch(reach, self.box_around(thing, player), FETCHES_TO) {
            self.halt(id);
            if self.bearing(id, to).abs() > SHOVE_ANGLE {
                self.keep_showing(enemy, "");
                self.face(id, to, player);
            } else {
                guard.state = State::Throws(self.play_out(id, enemy, THROWS, 1.4), thing);
            }
        } else if !self.go(id, enemy, there, RUN, player) {
            guard.attacks = self.now + steps(RESTS);
            guard.state = State::Hunts;
        }
    }

    /// Whether its foe is where a charge gets, and nothing but people is between them.
    fn can_charge(&mut self, id: Id, enemy: &Enemy, player: &Player) -> bool {
        let from = self.objects[&id].place.translation;
        let Some(to) = self.target(enemy, player) else {
            return false;
        };
        let way = to - from;
        let far = way.truncate().length();
        let is_seen = enemy.senses.foe.is_some_and(|foe| foe.is_seen);
        if !is_seen || far <= ATTACKS_FROM || way.z.abs() > far / 2.0 {
            return false;
        }
        let up = DVec3::Z * 2.0 * STEP_OF_PEOPLE;
        // Up to the place before its foe: that one can stand at a wall.
        let way = way * ((far - CHARGE_WAY.width / 2.0) / far);
        self.without_people(|game| game.world.sweep(CHARGE_WAY, from + up, way).is_none())
    }

    /// Turns a little towards its foe while it charges.
    fn steer_charge(&mut self, id: Id, enemy: &Enemy, guard: &Guard, player: &mut Player) {
        let Some(to) = self.goal_of_charge(enemy, guard, player) else {
            return;
        };
        let place = self.objects[&id].place;
        let most = CHARGE_TURNS * TICK.as_secs_f64();
        let turn = self.bearing(id, to);
        // Whoever has stepped aside is behind it soon.
        if turn.abs() < 90.0 {
            let yaw = shortest(yaw_of(&place) + turn.clamp(-most, most));
            self.push(id, standing(yaw, place.translation), player, false);
        }
    }

    /// Whether a charge has met its foe or a wall, or has gone past.
    fn charge_ends(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        guard: &mut Guard,
        player: &mut Player,
    ) -> bool {
        let is_over = self.has_charge_ended(id, enemy, guard, player);
        if is_over {
            guard.attacks = self.now + steps(RESTS);
        }
        is_over
    }

    fn has_charge_ended(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        guard: &mut Guard,
        player: &mut Player,
    ) -> bool {
        let place = self.objects[&id].place;
        let own = place.translation;
        let around = self.box_around(id, player);
        let foe = enemy.senses.foe.map(|foe| foe.id);
        let foe = foe.filter(|foe| *foe == PLAYER || self.is_living_enemy(*foe));
        // Whoever stands in its way to a door is met too.
        let mut foes = self.rammed(guard).into_iter().chain(foe);
        let met = foes.find(|foe| do_touch(around, self.box_around(*foe, player), TOUCHES));
        if let Some(met) = met {
            let harm = [
                number(&self.arms.skill, "sk_antlionguard_dmg_charge"),
                RAMS_OTHERS,
            ];
            self.batter(id, met, harm, CHARGE_PUSH, player);
            self.utter(id, HITS_HARD);
            guard.state = State::Shows(self.play_out(id, enemy, HITS, 1.0));
            return true;
        }
        let ahead = place.transform_vector3(DVec3::X) * WALL_AHEAD;
        let up = DVec3::Z * 2.0 * STEP_OF_PEOPLE;
        let wall = self.without_people(|game| {
            let hit = game.world.sweep(FRONT, own + up, ahead);
            hit.is_some_and(|hit| hit.normal.z.abs() < 0.7)
        });
        if wall {
            self.utter(id, HITS_HARD);
            self.shake_ground(id, CRASH_SHAKES);
            let one = (self.random() * CRASHES.len() as f64) as usize;
            guard.state = State::Shows(self.play_out(id, enemy, CRASHES[one], 2.5));
            return true;
        }
        let is_past = self
            .goal_of_charge(enemy, guard, player)
            .is_none_or(|to| self.bearing(id, to).abs() > 90.0);
        if is_past {
            guard.state = State::Shows(self.play_out(id, enemy, STOPS, 1.83));
        }
        is_past
    }

    /// Its claws throw aside whoever and whatever is before it.
    fn claw_aside(&mut self, id: Id, enemy: &Enemy, player: &mut Player) {
        self.utter(id, SHOVED);
        let place = self.objects[&id].place;
        let reach = self.reach_of_claws(id);
        let foe = enemy.senses.foe.map(|foe| foe.id);
        let foe = foe.filter(|foe| *foe == PLAYER || self.is_living_enemy(*foe));
        let chest = place.translation + DVec3::Z * BODY.height / 2.0;
        let is_met = |foe: &Id| {
            let own = self.box_around(*foe, player);
            do_touch(reach, own, 0.0) && self.is_clear(chest, own[0].midpoint(own[1]))
        };
        if let Some(foe) = foe.filter(is_met) {
            let harm = [
                number(&self.arms.skill, "sk_antlionguard_dmg_shove"),
                SHOVES_OTHERS,
            ];
            self.batter(id, foe, harm, SHOVE_PUSH, player);
        }
        for thing in self.things_in_reach(id, player) {
            let Some(body) = self.objects[&thing].body else {
                continue;
            };
            let way = self.bodies.middle(body) - place.translation;
            let velocity = push_away(way, SHOVE_PUSH);
            self.bodies.set_velocity(body, velocity, DVec3::ZERO);
            self.let_fly(thing, id, false);
        }
    }

    fn reach_of_claws(&self, id: Id) -> [DVec3; 2] {
        let place = self.objects[&id].place;
        let ahead = place.transform_vector3(DVec3::X) * SHOVE_REACH;
        let [min, max] = box_of_body(FRONT, place.translation);
        [min.min(min + ahead), max.max(max + ahead)]
    }

    /// Loose things before it that are not too heavy for it.
    fn things_in_reach(&self, id: Id, player: &Player) -> Vec<Id> {
        let reach = self.reach_of_claws(id);
        let near = self.things.iter().filter(|thing| {
            let object = &self.objects[thing];
            let is_light = |body| self.bodies.mass(body) <= HEAVIEST_SHOVED;
            let is_free = matches!(&object.kind, Kind::Thing(own) if !own.is_frozen);
            is_free
                && object.body.is_some_and(is_light)
                && do_touch(reach, self.box_around(**thing, player), 0.0)
        });
        near.copied().collect()
    }

    /// Hurts somebody and throws them away. `harm`: the player, and all others.
    fn batter(&mut self, id: Id, whom: Id, harm: [f64; 2], push: [f64; 2], player: &mut Player) {
        let from = self.objects[&id].place.translation;
        let way = self.feet_of(whom, player) - from;
        let blow = Blow {
            amount: harm[usize::from(whom != PLAYER)],
            kind: harm::CLUB,
            from: Some(from),
            at: None,
            by: id,
        };
        if whom == PLAYER {
            if !self.is_player_safe() {
                self.jolt(harm[0], Swipe::Down);
            }
            if !player.is_apart() {
                let velocity = player.velocity() + push_away(way, push);
                // Off the floor, or it would slow the player down at once.
                player.teleport(player.feet(), velocity, &self.world);
            }
        }
        self.hurt(whom, blow);
    }

    /// The nearest loose thing beside it that is neither too light nor too heavy.
    fn thing_to_throw(&self, id: Id) -> Option<Id> {
        let own = self.objects[&id].place.translation;
        let near = self.things.iter().filter_map(|thing| {
            let object = &self.objects[thing];
            let is_free = matches!(&object.kind, Kind::Thing(own) if !own.is_frozen);
            let body = object.body.filter(|_| is_free && object.is_solid)?;
            let far = self.bodies.middle(body).distance(own);
            let is_it = far < THROWS_WITHIN && THROWS_MASS.contains(&self.bodies.mass(body));
            is_it.then_some((far, *thing))
        });
        let nearest = near.min_by(|a, b| a.0.total_cmp(&b.0));
        nearest.map(|(_, thing)| thing)
    }

    fn throw_at_foe(&mut self, id: Id, enemy: &Enemy, thing: Id, player: &Player) {
        let body = self.objects.get(&thing).and_then(|object| object.body);
        let Some((body, to)) = body.zip(self.target(enemy, player)) else {
            return;
        };
        self.utter(id, SHOVED);
        let way = to + DVec3::Z * 2.0 * STEP_OF_PEOPLE - self.bodies.middle(body);
        // It falls on the way there.
        let velocity = way / FLIES_FOR + DVec3::Z * GRAVITY * FLIES_FOR / 2.0;
        self.bodies.set_velocity(body, velocity, DVec3::ZERO);
        self.let_fly(thing, id, false);
    }

    /// An antlion comes out of the sand around the player.
    fn call_antlion(&mut self, id: Id, guard: &mut Guard, around: DVec3) {
        let own = self.objects[&id].place.translation;
        let circles = self.circles_of_thumpers();
        for _ in 0..TRIES {
            let angle = self.random() * std::f64::consts::TAU;
            let far = self.between(CALLS_WITHIN);
            let aside = DVec2::from_angle(angle) * far;
            let Some((feet, true)) = self.ground(around + aside.extend(0.0)) else {
                continue;
            };
            let is_kept_off =
                |(middle, radius): &antlion::Circle| (feet - *middle).length() < *radius;
            let has_room = self.room_near(antlion::BODY, feet).is_some();
            if circles.iter().any(is_kept_off) || !has_room {
                continue;
            }
            let Some(child) = self.make(antlion::CLASS, antlion::looking(feet, own)) else {
                return;
            };
            self.set_hidden(child, true);
            self.with_kind(child, |_, kind| {
                if let Kind::Enemy(enemy) = kind
                    && let Mind::Antlion(lion) = &mut enemy.mind
                {
                    lion.call("", false);
                }
            });
            guard.called.push(child);
            self.fire(id, "OnSummon", "", child);
            return;
        }
    }

    fn shake_ground(&mut self, id: Id, shake: Shake) {
        self.shake(Some(id), self.objects[&id].place.translation, shake);
    }

    /// Whether a wall is on both sides of its next steps, or something right above them.
    fn is_way_too_narrow(&mut self, id: Id) -> bool {
        const PROBE: Body = Body {
            width: 8.0,
            height: 8.0,
        };
        let way = self.way_ahead(id, LOOKS_AHEAD);
        self.without_people(|game| {
            // A thin wall may be anywhere on it.
            way.windows(2).any(|pair| {
                let ahead = (pair[1] - pair[0]).truncate().normalize_or_zero();
                let aside = ahead.perp().extend(0.0) * BODY.width;
                let low = pair[1] + DVec3::Z * 2.0 * STEP_OF_PEOPLE;
                let room = |way: DVec3| {
                    let hit = game.world.sweep(PROBE, low, way);
                    way.length() * hit.map_or(1.0, |hit| hit.share)
                };
                let up = DVec3::Z * (BODY.height - 2.0 * STEP_OF_PEOPLE);
                let is_narrow = room(aside) + room(-aside) + PROBE.width < BODY.width;
                ahead != DVec2::ZERO && is_narrow || room(up) < up.z - 1.0
            })
        })
    }
}

/// A push along the floor and upwards.
fn push_away(way: DVec3, [along, up]: [f64; 2]) -> DVec3 {
    way.with_z(0.0).normalize_or_zero() * along + DVec3::Z * up
}
