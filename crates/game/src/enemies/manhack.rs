//! The manhack: it flies at somebody and cuts. `docs/behaviour/enemies.md`, section 7. What it does not
//! reach in a straight line it reaches over the nodes of the map.

use glam::{DAffine3, DVec3};
use headwater_movement::{Body, Player, TICK};
use headwater_world::enemies::BLUR;
use headwater_world::keep;

use super::flight::Wings;
use super::numbers::*;
use super::{Enemy, Way, box_of_body, do_touch};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::decisions::{HARMLESS_FOR_THINGS, PULSE_THROWS};
use crate::object::{Id, PLAYER};
use crate::people::yaw_of;
use crate::signals::steps;
use crate::sounds::Event;
use crate::weapons::Strike;

const ANNOUNCES: &str = "NPC_Manhack.ChargeAnnounce";
const CUTS: &str = "NPC_Manhack.Slice";
const GRINDS: &str = "NPC_Manhack.Grind";
const IS_KNOCKED: &str = "NPC_Manhack.Bat";
const UNPACKS: &str = "NPC_Manhack.Unpack";
const SPLASHES: &str = "NPC_Manhack.Splash";
const FLIES: [&str; 2] = ["NPC_Manhack.EngineSound1", "NPC_Manhack.BladeSound"];
pub const SOUNDS: [&str; 8] = [
    ANNOUNCES, CUTS, GRINDS, IS_KNOCKED, UNPACKS, SPLASHES, FLIES[0], FLIES[1],
];

pub const BODY: Body = Body {
    width: 20.0,
    height: 24.0,
};
/// From its place, which is its middle, down to its lower side.
const HALF: DVec3 = DVec3::new(0.0, 0.0, BODY.height / 2.0);

/// Bit of `spawnflags`: it is folded until `Unpack`.
const IS_FOLDED: u32 = 65_536;
/// The same: its ways lead over the nodes in the air. Those of others lead over the ones on the
/// ground, high enough above them.
const USES_AIR: u32 = 262_144;
/// The mark that its blades leave on a wall.
const CUT: &str = "manhackcut";
/// Kinds of harm that make it burst and not fall.
pub const BURSTS: u32 = harm::CLUB | harm::BLAST | harm::CRUSH;

pub struct Flight {
    /// Where it stays as long as nothing happens.
    home: DVec3,
    wings: Wings,
    state: State,
    /// The steps from which on it can charge and cut again.
    charges: u64,
    cuts: u64,
    grinds: u64,
    /// The gravity gun has sent it away: the next wall hurts it.
    is_pushed: bool,
    /// Since which step it is in water.
    wet: Option<u64>,
}
keep!(struct Flight { home, wings, state, charges, cuts, grinds, is_pushed, wet });

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Folded,
    /// Until this step.
    Unfolds(Option<u64>),
    Flies,
    /// Straight to a place, until this step.
    Charges(DVec3, u64),
    /// It cannot steer until this step.
    Reels(u64),
}
keep!(
    enum State {
        Folded,
        Unfolds(step),
        Flies,
        Charges(place, step),
        Reels(step),
    }
);

impl Flight {
    pub fn new(flags: u32, place: DAffine3) -> Self {
        Self {
            home: place.translation,
            wings: Wings::default(),
            state: if flags & IS_FOLDED != 0 {
                State::Folded
            } else {
                State::Flies
            },
            charges: 0,
            cuts: 0,
            grinds: 0,
            is_pushed: false,
            wet: None,
        }
    }

    pub fn unpack(&mut self) {
        if self.state == State::Folded {
            self.state = State::Unfolds(None);
        }
    }
}

impl Game {
    pub(super) fn hover(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        flight: &mut Flight,
        player: &Player,
    ) {
        match flight.state {
            State::Folded => {
                return;
            }
            State::Unfolds(None) => {
                self.utter(id, UNPACKS);
                self.show_anew(enemy, "deploy");
                let end = self.now + self.length_of(id, enemy.shows, UNFOLDS);
                flight.state = State::Unfolds(Some(end));
                return;
            }
            State::Unfolds(Some(end)) if self.now < end => return,
            State::Unfolds(_) => flight.state = State::Flies,
            _ => {}
        }
        if enemy.shows != "fly" {
            self.dress(id, Some(BLUR));
            self.show_anew(enemy, "fly");
        }
        self.hum(id, enemy, &FLIES);
        let place = self.objects[&id].place;
        let middle = place.translation;
        if self.is_drowned(id, enemy, flight, middle) {
            return;
        }

        let foe = enemy.senses.foe;
        let eyes = foe.map(|foe| match foe.id {
            PLAYER if foe.is_seen => player.eyes(),
            id if foe.is_seen => {
                let [min, max] = self.box_around(id, player);
                min.midpoint(max)
            }
            _ => foe.place + DVec3::Z * HEAD_HEIGHT,
        });
        let lead = enemy.senses.lead.filter(|lead| self.now >= lead.goes);
        let lead = lead.map(|lead| lead.place + DVec3::Z * HEAD_HEIGHT);
        let goal = eyes.or(lead).unwrap_or(flight.home);
        let bobs = self.time(1.0) * 3.0 + f64::from(id);
        let goal = goal + DVec3::Z * FLIGHT_BOBS * bobs.sin();
        let is_seen = foe.is_some_and(|foe| foe.is_seen);
        match flight.state {
            State::Reels(end) if self.now < end => {
                // It loses its speed meanwhile.
                flight.wings.velocity *= 1.0 - TICK.as_secs_f64();
            }
            State::Charges(to, end) if self.now < end => {
                let way = to - middle;
                if way.length() > THERE {
                    flight.wings.velocity = way.normalize_or_zero() * CHARGE_SPEED;
                } else {
                    flight.state = State::Flies;
                }
            }
            _ => {
                flight.state = State::Flies;
                let above = (enemy.flags & USES_AIR == 0).then_some(HEAD_HEIGHT);
                let next = self.next_corner(BODY, &mut flight.wings, middle, goal, above);
                // From where it has come there was a way, and something may lie between it and all others here.
                let is_away = middle.distance(flight.home) > HEAD_HEIGHT;
                let next = if flight.wings.is_lost && is_away {
                    flight.home
                } else {
                    next
                };
                // It gets slower before it is there.
                let wanted = ((next - middle) * 2.0).clamp_length_max(FLIGHT_SPEED);
                self.steer(id, &mut flight.wings, wanted);
                if is_seen
                    && self.now >= flight.charges
                    && middle.distance(goal) < CHARGE_RANGE
                    && let Some(eyes) = eyes
                {
                    self.utter(id, ANNOUNCES);
                    flight.charges = self.now + steps(CHARGE_EVERY);
                    let time = CHARGE_RANGE / CHARGE_SPEED;
                    flight.state = State::Charges(eyes, self.now + steps(time));
                }
            }
        }
        let towards = foe.map(|foe| foe.place).unwrap_or(goal);
        let mut yaw = yaw_of(&place);
        if foe.is_some() || flight.wings.velocity.truncate().length() > 1.0 {
            let most = FLIGHT_TURNS * TICK.as_secs_f64();
            yaw += self.bearing(id, towards).clamp(-most, most);
        }
        let flies = (0.0, Some(flight.wings.velocity));
        let way = self.drift(id, enemy, flies, yaw, player);
        let is_stopped = way != Way::Free;
        flight.is_pushed &= matches!(flight.state, State::Reels(_));
        if flight.is_pushed && way == Way::Blocked {
            flight.is_pushed = false;
            let speed = flight.wings.velocity.length();
            let blow = Blow {
                amount: (speed - HARMLESS_FOR_THINGS) * self.share_of_hits(id),
                kind: harm::CRUSH,
                from: None,
                at: None,
                by: PLAYER,
            };
            if blow.amount > 0.0 && self.wound(id, enemy, blow) {
                return;
            }
        }
        self.cut(id, enemy, flight, player);
        if is_stopped && self.now >= flight.grinds {
            flight.grinds = self.now + steps(CUTS_EVERY);
            if matches!(flight.state, State::Charges(..)) {
                self.utter(id, GRINDS);
                self.cut_wall(id, flight.wings.velocity);
                let [back, up] = LEAPS_BACK;
                let away = -flight.wings.velocity.with_z(0.0).normalize_or_zero();
                flight.wings.velocity = away * back / 2.0 + DVec3::Z * up;
                flight.state = State::Reels(self.now + steps(RECOVERS));
            }
        }
        if foe.is_none() {
            self.follow_lead(id, enemy, is_stopped);
        }
    }

    /// Its blades have met a wall in this direction: they leave a mark there, and sparks fly.
    fn cut_wall(&mut self, id: Id, way: DVec3) {
        let middle = self.objects[&id].place.translation;
        let way = way.normalize_or_zero() * CUT_REACH;
        let met = self.without(id, |game| game.trace(BODY, middle, way));
        let Some(strike) = met else {
            return;
        };
        if strike
            .thing
            .is_some_and(|(id, _)| self.people.contains(&id))
        {
            return;
        }
        self.sparks.push((strike.place, strike.normal, self.now));
        let strike = Strike {
            leaves: Some(CUT),
            ..strike
        };
        self.tell(id, Event::Struck(strike));
    }

    /// Cuts a foe that it touches, and leaps back.
    fn cut(&mut self, id: Id, enemy: &Enemy, flight: &mut Flight, player: &Player) {
        let Some(foe) = enemy.senses.foe.map(|foe| foe.id) else {
            return;
        };
        let feet = self.objects[&id].place.translation - HALF;
        let is_there = foe == PLAYER || self.is_living_enemy(foe);
        // One step of a charge is longer than the reach.
        let reach = CUT_REACH + flight.wings.velocity.length() * TICK.as_secs_f64();
        if self.now < flight.cuts
            || !is_there
            || !do_touch(box_of_body(BODY, feet), self.box_around(foe, player), reach)
        {
            return;
        }
        flight.cuts = self.now + steps(CUTS_EVERY);
        self.utter(id, CUTS);
        let away = feet - self.feet_of(foe, player);
        let blow = Blow {
            amount: crate::kit::number(&self.arms.skill, "sk_manhack_melee_dmg"),
            kind: harm::CLAWS,
            from: Some(feet),
            at: None,
            by: id,
        };
        self.hurt(foe, blow);
        let [back, up] = LEAPS_BACK;
        flight.wings.velocity = away.with_z(0.0).normalize_or_zero() * back + DVec3::Z * up;
        flight.state = State::Reels(self.now + steps(RECOVERS));
    }

    /// A blow with a club sends it away.
    pub(super) fn knock(&mut self, id: Id, enemy: &Enemy, flight: &mut Flight, blow: Blow) {
        let flies = !matches!(flight.state, State::Folded | State::Unfolds(_));
        let is_pulse = blow.kind & harm::PULSE != 0;
        let is_club = blow.kind & harm::CLUB != 0;
        if !(is_club || is_pulse) || !flies || enemy.corpse.is_some() {
            return;
        }
        flight.is_pushed = is_pulse;
        let speed = if is_pulse { PULSE_THROWS[1] } else { KNOCKED };
        let place = self.objects[&id].place.translation;
        let away = blow.from.map(|from| place - from).unwrap_or(DVec3::Z);
        flight.wings.velocity = away.normalize_or_zero() * speed;
        flight.state = State::Reels(self.now + steps(REELS));
        self.utter(id, IS_KNOCKED);
    }

    /// Water stops it after a while.
    fn is_drowned(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        flight: &mut Flight,
        middle: DVec3,
    ) -> bool {
        if !self.is_wet(middle) {
            flight.wet = None;
            return false;
        }
        if flight.wet.is_none() {
            self.utter(id, SPLASHES);
        }
        let since = *flight.wet.get_or_insert(self.now);
        if self.now < since + steps(FLOODS_AFTER) {
            return false;
        }
        self.drown(id, enemy)
    }
}
