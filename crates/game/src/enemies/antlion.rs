//! Antlions: they come out of the sand, run, jump and fly at somebody, strike, and stay away from thumpers
//! that are on. With bait they do what the player wants. `docs/behaviour/enemies.md`, 13.1 to 13.3 and 13.5.
//! Where they come from: `sand`.
//!
//! shortcut: nothing here knows of cars. Read 13.3 when the player drives over the beach among them.

use glam::{DVec2, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, PLACEHOLDERS, Player, TICK};
use headwater_world::enemies::{ANTLION_PIECES, WINGS};
use headwater_world::keep;
use headwater_world::particles::{self, LION_COMES, LION_GOES};

use super::numbers::BITE_REACH;
use super::senses::Foe;
use super::{Enemy, Mind, Way, box_of_body, do_touch};
use crate::Game;
use crate::damage::{Blow, harm};
use crate::decisions::STEP_OF_PEOPLE;
use crate::jolts::Swipe;
use crate::kit::number;
use crate::object::{Id, Keys, Kind, PLAYER};
use crate::people::{shortest, standing, yaw_of};
use crate::signals::steps;
use crate::sounds::Event;

pub const CLASS: &str = "npc_antlion";
/// How fast its pieces fly apart and for how long they lie there: `burst` and `fadetime` of its model.
const PIECES_FLY: f64 = 200.0;
const PIECES_LIE: f64 = 10.0;
pub const BODY: Body = Body {
    width: 80.0,
    height: 62.0,
};

const COMES: &str = "NPC_Antlion.BurrowOut";
const LEAVES: &str = "NPC_Antlion.BurrowIn";
const HITS: &str = "NPC_Antlion.MeleeAttack";
const LANDS: &str = "NPC_Antlion.Land";
const TOUCHES: &str = "NPC_Antlion.JumpTouch";
const FLUTTERS: [&str; 1] = ["NPC_Antlion.WingsOpen"];
/// Of a movement: an event and what is heard then.
const CRIES: [(&str, &str); 2] = [
    ("ae_antlion_melee1_sound", "NPC_Antlion.MeleeAttackSingle"),
    ("ae_antlion_melee2_sound", "NPC_Antlion.MeleeAttackDouble"),
];
const STEPS: [(&str, &str); 2] = [
    ("ae_antlion_walk_footstep", "NPC_Antlion.Footstep"),
    ("ae_antlion_footstep_soft", "NPC_Antlion.FootstepSoft"),
];
pub const SOUNDS: [&str; 10] = [
    COMES,
    LEAVES,
    HITS,
    LANDS,
    TOUCHES,
    FLUTTERS[0],
    CRIES[0].1,
    CRIES[1].1,
    STEPS[0].1,
    STEPS[1].1,
];

const RUN: &str = "run_all";
const NEAR_STRIKES: [&str; 4] = ["attack1", "attack2", "attack3", "attack4"];
/// They carry it ahead.
const FAR_STRIKES: [&str; 3] = ["attack6", "pounce", "pounce2"];
const TAKES_OFF: &str = "fly_in";
const FLIES: &str = "jump_glide";
const LANDS_WITH: &str = "jump_stop";
const FLIPS: &str = "flip1";
const RAGES: &str = "frustration";
/// It has noticed the bait, and has found nobody there.
const NOTICES: &str = "distract";
const SNIFFS: &str = "distract_arrived";
const DIGS_OUT: &str = "digout";
const DIGS_IN: &str = "digin";
const DROWNS: &str = "drown";

const HIT_EVENTS: [&str; 2] = ["ae_antlion_melee_hit1", "ae_antlion_melee_pounce"];
const OUT_EVENT: &str = "ae_antlion_burrow_out";
const IN_EVENT: &str = "ae_antlion_burrow_in";
const GONE_EVENT: &str = "ae_antlion_vanish";
const JUMP_EVENT: &str = "ae_antlion_start_jump";
const FOLD_EVENT: &str = "ae_antlion_close_wings";

/// Bit of `spawnflags`: it goes into the sand if somebody is too far away or cannot be reached.
const GIVES_UP: u32 = 65_536;
/// How far it feels others through all walls if the map does not say it, `eludedist`.
const USUAL_ELUDES: f64 = 2048.0;

// Numbers. All that has no word about it is in 13.1 to 13.3.

/// Nobody hurts it before it is out so far, and it is in nobody's way.
const OUT_AFTER: f64 = 0.6;
/// Others beside it come from other sides, on this circle around their foe. OUR CHOICE: whoever is at most so
/// many degrees away from there goes straight on.
const GATHERS_AT: f64 = 250.0;
const IS_ASIDE: f64 = 40.0;
/// OUR CHOICE: so long it does not try that again if no way leads there.
const GOES_STRAIGHT_FOR: f64 = 5.0;
/// How near it strikes, on the spot and with a step ahead.
const NEAR: f64 = 90.0;
const FAR: f64 = 150.0;
/// How far ahead a strike gets. Half of the box that it needs is [`STRIKE_BOX`].
const REACH: f64 = 90.0;
pub const STRIKE_BOX: [f64; 3] = [20.0, 20.0, 30.0];
/// OUR CHOICE: so far beside its look somebody can be, in degrees, when it begins.
const STRIKE_ANGLE: f64 = 20.0;
/// So many strike at the player at once. OUR CHOICE: the others go around them in arcs of so many degrees.
const STRIKE_AT_ONCE: usize = 3;
const WAITS_IN_ARCS: f64 = 45.0;
/// From where it jumps, and how often if there is a way. Where nothing else leads it jumps at once again if
/// the last jump has brought it so much nearer.
const JUMPS_FROM: std::ops::Range<f64> = 250.0..1000.0;
const JUMPS_EVERY: f64 = 5.0;
const BRINGS_NEARER: f64 = 100.0;
/// OUR CHOICE: if it cannot come down beside its foe then, these shares of the way there are tried.
const PARTS_OF_WAY: [f64; 3] = [1.0, 0.7, 0.4];
/// How far from its foe it comes down, how fast it gets there, and how long that takes.
const LANDS_WITHIN: f64 = 60.0;
const FLIES_WITH: f64 = 600.0;
const FLIES_FOR: [f64; 2] = [0.5, 1.5];
const JUMP_SHOVES: f64 = 150.0;
/// OUR CHOICE: so fast it slides off somebody on whom it has come down.
const SLIDES_WITH: f64 = 150.0;
/// OUR CHOICE: those who stand on the floor nearer to each other than this part, each so fast.
const APART: f64 = 60.0;
const PARTS_WITH: f64 = 60.0;
/// The push of the gravity gun, and how near an explosion has to be to throw it on its back. OUR CHOICE:
/// both lift it a little, or it would not leave the floor.
const TOSSED_WITH: f64 = 400.0;
const TOSSED_UP: f64 = 100.0;
const TOSSED_WITHIN: f64 = 200.0;
/// On its back it takes so many times the harm.
const SOFT_SIDE: f64 = 2.0;
/// It drowns in deeper water, which is the middle of its body, after so many rounds of the movement.
const TOO_DEEP: f64 = 24.0;
const DROWNS_FOR: f64 = 3.0;
/// OUR CHOICE: it stays so far outside of the circle of a thumper, goes round it in arcs of so many degrees,
/// and walks so far to a side when it has raged there.
const OUTSIDE: f64 = 48.0;
const ARC: f64 = 25.0;
const WANDERS: f64 = 50.0;
/// Beside a thumper it only fights whom it reaches on the spot.
const DEFENDS: f64 = NEAR;
/// OUR CHOICE: so long no way may lead to its foe before it goes into the sand.
const CUT_OFF_FOR: f64 = 4.0;
/// It fights whoever is so near to the bait, and takes so long to notice that.
const FIGHTS_AT_BAIT: f64 = 350.0;
const NOTICES_FOR: f64 = 0.4;
/// With the player: how near a foe has to be to him, how far from him it goes after one, and how near it stays.
const FIGHTS_BESIDE_PLAYER: f64 = 800.0;
const GOES_AFTER: f64 = 1200.0;
const STAYS_WITHIN: f64 = 300.0;
/// OUR CHOICE: so near it has arrived, at the bait too, where there is room for four of them side by side, and so
/// far beside its look the player may be when it stands there.
const ARRIVES: f64 = 60.0;
const ARRIVES_AT_BAIT: f64 = 120.0;
const LOOKS_ASIDE: f64 = 45.0;
/// How long the movements take if the file does not tell it, and when it hits, leaves the floor and is gone.
const TIMES: Times = Times {
    comes: 1.27,
    leaves: 1.65,
    gone: 1.0,
    strike: 1.5,
    hit: 0.55,
    take_off: 0.57,
    land: 0.7,
    flip: 3.87,
    rage: 2.0,
    drown: 0.47,
};

struct Times {
    comes: f64,
    leaves: f64,
    gone: f64,
    strike: f64,
    hit: f64,
    take_off: f64,
    land: f64,
    flip: f64,
    rage: f64,
    drown: f64,
}

pub struct Antlion {
    state: State,
    /// How far its foe was when it jumped last.
    was_far: f64,
    /// From which step on it can jump again.
    jumps: u64,
    /// The map does not let it jump.
    /// shortcut: the links of the graph for jumps would still be allowed. Read them when an antlion that
    /// must not jump gets stuck on a map.
    stays_down: bool,
    /// The name of a thing where the map wants it to fight.
    fights_at: String,
    /// What the player wants of it.
    pub(super) obeys: Obeys,
    /// Without `ignorebugbait`, and whether it has not shown yet that it has noticed the bait.
    minds_bait: bool,
    is_new_to_it: bool,
    /// Whether it is after somebody now.
    has_target: bool,
    /// So far it feels others, and whether it goes into the sand if its foe is farther away.
    eludes: f64,
    gives_up: bool,
    /// Something has just thrown it on its back, so fast.
    tossed: Option<DVec3>,
    /// It does not go around its foe before this step.
    straight: u64,
    /// Since when no way leads to its foe.
    cut_off: Option<u64>,
    /// Where it stands at the edge of a circle, in degrees from the place that is nearest to its foe.
    aside: f64,
}
keep!(struct Antlion {
    state, was_far, jumps, stays_down, fights_at, obeys, minds_bait, is_new_to_it, has_target, eludes,
    gives_up, tossed, straight, cut_off, aside,
});

/// What the bait has told it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Obeys {
    Nobody,
    /// It goes with the player.
    Follows,
    /// It fights where the bait fell until it hears something new. Whether it has shown that it is there.
    Bait {
        place: DVec3,
        has_arrived: bool,
    },
}
keep!(enum Obeys { Nobody, Follows, Bait { place, has_arrived } });

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// In the ground until somebody calls it.
    Buried,
    Called,
    /// It comes out until this step, or goes.
    Comes(u64),
    Goes(u64),
    /// It has come into the map somewhere above the floor.
    Falls,
    Runs,
    Strikes(u64),
    /// It is about to leave the floor.
    TakesOff,
    /// Whether it strikes whom it meets there.
    Flies(bool),
    Lands(u64),
    /// On its back.
    Lies(u64),
    /// At the edge of a circle.
    Rages(u64),
    Drowns(u64),
}
keep!(
    enum State {
        Buried,
        Called,
        Comes(end),
        Goes(end),
        Falls,
        Runs,
        Strikes(end),
        TakesOff,
        Flies(strikes),
        Lands(end),
        Lies(end),
        Rages(end),
        Drowns(end),
    }
);

/// What an antlion does for the player: where it goes, and how near to which place it fights.
#[derive(Clone, Copy)]
struct Errand {
    place: DVec3,
    around: DVec3,
    fights_within: f64,
    /// Nearer than this it does not go on, and so near to the place it has arrived.
    far: f64,
    arrives: f64,
}

/// Around a thumper that is on: its place and how far it is felt.
pub type Circle = (DVec3, f64);

impl Antlion {
    pub fn new(entity: &Entity) -> Self {
        // Some maps write `No`.
        let is_buried = entity.is_on("startburrowed");
        Self {
            state: if is_buried {
                State::Buried
            } else {
                State::Falls
            },
            was_far: 0.0,
            jumps: 0,
            stays_down: false,
            fights_at: String::new(),
            obeys: Obeys::Nobody,
            minds_bait: !entity.is_on("ignorebugbait"),
            is_new_to_it: false,
            has_target: false,
            eludes: entity.number("eludedist").unwrap_or(USUAL_ELUDES),
            gives_up: entity.flags() & GIVES_UP != 0,
            tossed: None,
            straight: 0,
            cut_off: None,
            aside: 0.0,
        }
    }

    /// Lets it come out of the sand, to fight there if this names a thing, or to go with the player.
    pub fn call(&mut self, fights_at: &str, follows: bool) {
        self.state = State::Called;
        fights_at.clone_into(&mut self.fights_at);
        if follows {
            self.obeys = Obeys::Follows;
        }
    }

    /// Bait has fallen there.
    pub fn smells_bait(&mut self, place: DVec3) {
        if self.minds_bait {
            self.obeys = Obeys::Bait {
                place,
                has_arrived: false,
            };
            self.is_new_to_it = true;
        }
    }

    /// The player squeezes the bait: it drops what it does and goes with him.
    pub fn is_called_back(&mut self) {
        if self.minds_bait {
            self.obeys = Obeys::Follows;
            self.has_target = false;
            self.fights_at.clear();
        }
    }

    pub fn tell(&mut self, input: &str, parameter: &str) -> bool {
        match input {
            "unburrow" if self.state == State::Buried => self.state = State::Called,
            "unburrow" => {}
            "disablejump" => self.stays_down = true,
            "enablejump" => self.stays_down = false,
            "fighttoposition" => self.fights_at = parameter.trim().to_ascii_lowercase(),
            _ => return false,
        }
        true
    }

    /// What is left of a blow. `None`: nothing gets to it. `since` is when it began what it shows.
    pub fn feels(&self, mut blow: Blow, passed: u64) -> Option<Blow> {
        match self.state {
            State::Buried | State::Called => return None,
            State::Comes(_) if passed < steps(OUT_AFTER) => return None,
            State::Lies(_) => blow.amount *= SOFT_SIDE,
            _ => {}
        }
        if blow.kind & harm::PULSE != 0 {
            blow.amount = 0.0;
        }
        Some(blow)
    }

    /// It has lived through this blow.
    pub fn is_struck(&mut self, place: DVec3, blow: Blow) {
        let from = blow.from.unwrap_or(place);
        let is_tossed = blow.kind & harm::PULSE != 0
            || blow.kind & harm::BLAST != 0 && from.distance(place) < TOSSED_WITHIN;
        if is_tossed {
            let away = (place - from).with_z(0.0).normalize_or_zero();
            self.tossed = Some(away * TOSSED_WITH + DVec3::Z * TOSSED_UP);
        }
    }

    /// So far it feels others.
    pub fn reach(&self) -> f64 {
        self.eludes
    }

    fn is_out(&self) -> bool {
        !self.is_below() && !matches!(self.state, State::Drowns(_))
    }

    pub fn is_below(&self) -> bool {
        matches!(self.state, State::Buried | State::Called)
    }
}

impl Game {
    /// An explosion that kills one tears it to pieces. `false` if that does not happen, or the game lacks
    /// them (`docs/formats/particles.md`, 5).
    pub(super) fn burst_antlion(&mut self, id: Id, enemy: &Enemy, blow: &Blow) -> bool {
        if enemy.breed.class != CLASS || blow.kind & harm::BLAST == 0 {
            return false;
        }
        let mut place = self.objects[&id].place;
        let feet = enemy.breed.feet(place.translation);
        place.translation = feet + DVec3::Z * enemy.breed.body.height / 2.0;
        let pieces = self.throw_pieces(&ANTLION_PIECES, place, PIECES_FLY, PIECES_LIE);
        if pieces.is_empty() {
            return false;
        }
        let spray = Event::Sprays {
            effect: particles::BURST,
            place: place.translation,
        };
        self.tell(id, spray);
        true
    }

    /// One step of an antlion.
    pub(super) fn swarm(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        lion: &mut Antlion,
        player: &mut Player,
    ) {
        self.sound_events(id, &STEPS);
        let place = self.objects[&id].place;
        let (feet, yaw) = (place.translation, yaw_of(&place));
        let falls = (PLACEHOLDERS.gravity, None);
        if lion.is_out() && self.is_wet(feet + DVec3::Z * TOO_DEEP) {
            self.leave_air(id, enemy);
            self.show_anew(enemy, DROWNS);
            let round = self.length_of(id, DROWNS, TIMES.drown) as f64;
            lion.state = State::Drowns(self.now + (round * DROWNS_FOR) as u64);
        }
        if let Some(velocity) = lion.tossed.take().filter(|_| lion.is_out()) {
            self.leave_air(id, enemy);
            self.show_anew(enemy, FLIPS);
            let flies = (PLACEHOLDERS.gravity, Some(velocity));
            self.drift(id, enemy, flies, yaw, player);
            lion.state = State::Lies(self.now + self.length_of(id, FLIPS, TIMES.flip));
            return;
        }
        if matches!(
            lion.state,
            State::Comes(_) | State::Runs | State::Strikes(_) | State::Lands(_) | State::Rages(_)
        ) && self.own_goal(id).is_none()
            && !self.keep_on_floor(id, player)
        {
            self.leave_air(id, enemy);
            self.keep_showing(enemy, "");
            lion.state = State::Falls;
        }
        for (event, sound) in CRIES {
            if self.happens(id, enemy, &[event], f64::MAX) {
                self.utter(id, sound);
            }
        }
        match lion.state {
            State::Buried => self.set_hidden(id, true),
            State::Called => {
                // Some wait a little below the ground.
                if self.floor_at(feet).is_none()
                    && let Some(floor) = self.ground_below(feet)
                {
                    self.shift(id, standing(yaw, floor));
                }
                self.set_hidden(id, false);
                self.set_solid(id, false);
                self.show_anew(enemy, DIGS_OUT);
                lion.state = State::Comes(self.now + self.length_of(id, DIGS_OUT, TIMES.comes));
            }
            State::Comes(end) => {
                if self.happens(id, enemy, &[OUT_EVENT], 0.03) {
                    self.utter(id, COMES);
                    self.raise_dust(id, LION_COMES, self.objects[&id].place.translation, 1.0);
                }
                if self.now - enemy.since == steps(OUT_AFTER) {
                    self.set_solid(id, true);
                }
                if self.now >= end {
                    lion.state = State::Runs;
                }
            }
            State::Goes(end) => {
                if self.happens(id, enemy, &[IN_EVENT], 0.37) {
                    self.utter(id, LEAVES);
                    self.raise_dust(id, LION_GOES, self.objects[&id].place.translation, 1.0);
                }
                if self.happens(id, enemy, &[GONE_EVENT], TIMES.gone) || self.now >= end {
                    let friend = lion.obeys == Obeys::Follows && self.are_antlions_friends();
                    let hole = friend.then(|| self.way_up_near(self.player_feet)).flatten();
                    if let Some(hole) = hole {
                        self.set_hidden(id, true);
                        self.set_solid(id, false);
                        self.shift(id, hole);
                        lion.state = State::Called;
                    } else {
                        enemy.is_lost = true;
                    }
                }
            }
            State::Falls => {
                let way = self.drift(id, enemy, falls, yaw, player);
                if !self.slides_off(id, enemy, way, player)
                    && enemy.flyer.as_ref().is_none_or(Player::is_on_floor)
                {
                    lion.state = State::Runs;
                }
            }
            State::Runs => self.close_in(id, enemy, lion, player),
            State::Strikes(end) => {
                if self.happens(id, enemy, &HIT_EVENTS, TIMES.hit) {
                    let amount = number(&self.arms.skill, "sk_antlion_swipe_damage");
                    if self.claw(id, enemy, player, (amount, REACH), Swipe::Right) {
                        self.utter(id, HITS);
                    }
                }
                if self.now >= end {
                    lion.state = State::Runs;
                }
            }
            State::TakesOff => {
                if self.happens(id, enemy, &[JUMP_EVENT], TIMES.take_off) {
                    lion.jumps = self.now + steps(JUMPS_EVERY);
                    self.start_flight(id, enemy, lion, player);
                }
            }
            State::Flies(strikes) => self.fly_on(id, enemy, lion, strikes, player),
            State::Lands(end) => {
                if self.happens(id, enemy, &[FOLD_EVENT], TIMES.land / 2.0) || self.now >= end {
                    self.dress(id, None);
                }
                if self.now >= end {
                    lion.state = State::Runs;
                }
            }
            State::Lies(end) => {
                self.drift(id, enemy, falls, yaw, player);
                if self.now >= end {
                    lion.state = State::Runs;
                }
            }
            State::Rages(end) => {
                if self.now >= end {
                    lion.aside = (self.random() * 2.0 - 1.0) * WANDERS;
                    lion.state = State::Runs;
                }
            }
            State::Drowns(end) => {
                if self.now >= end {
                    self.drown(id, enemy);
                }
            }
        }
    }

    /// It does not run, jump or fly any more.
    fn leave_air(&mut self, id: Id, enemy: &mut Enemy) {
        self.halt(id);
        self.dress(id, None);
        self.hum(id, enemy, &[]);
    }

    /// Goes to somebody and strikes, or decides to do something else in place of that.
    fn close_in(&mut self, id: Id, enemy: &mut Enemy, lion: &mut Antlion, player: &mut Player) {
        if std::mem::take(&mut lion.is_new_to_it) {
            self.halt(id);
            self.show_anew(enemy, NOTICES);
            lion.state = State::Rages(self.now + steps(NOTICES_FOR));
            return;
        }
        let feet = self.objects[&id].place.translation;
        let errand = self.errand(id, lion, player);
        // Whoever has something to do for the player only fights near there.
        let target = self.target(enemy, player);
        let circles = self.circles_of_thumpers();
        let target = target.filter(|to| {
            errand.is_none_or(|errand| errand.around.distance(*to) < errand.fights_within)
        });
        lion.has_target = target.is_some();
        let foe = enemy.senses.foe.filter(|_| target.is_some());
        if let (Some(foe), Some(to)) = (foe, target)
            && foe.is_seen
            && self.strike_at(id, enemy, lion, (foe.id, to, &circles), player)
        {
            return;
        }
        if let Some(out) = way_out(&circles, feet) {
            let out = self.ground_below(out).unwrap_or(out);
            if !self.go(id, enemy, out, RUN, player) {
                self.keep_showing(enemy, "");
            }
            return;
        }
        let is_kept_off = |place: DVec3| way_out(&circles, place).is_some();
        // Whatever it has heard in there does not matter.
        enemy.senses.lead.take_if(|lead| is_kept_off(lead.place));
        let post = self.find(&lion.fights_at).first().copied();
        let post = post.map(|post| self.feet_of(post, player));
        let post = match errand {
            Some(errand)
                if target.is_none() && self.waits_there(id, enemy, lion, &errand, player) =>
            {
                return;
            }
            Some(errand) => Some(errand.place),
            None => post,
        };
        let Some(goal) = target.or(post) else {
            lion.cut_off = None;
            self.approach(id, enemy, RUN, player);
            return;
        };
        let far = goal.distance(feet);
        let is_cut_off = |since: u64| self.now >= since + steps(CUT_OFF_FOR);
        let is_away = |foe: Foe| self.feet_of(foe.id, player).distance(feet) > lion.eludes;
        let is_lost =
            target.is_some() && (lion.cut_off.is_some_and(is_cut_off) || foe.is_some_and(is_away));
        if lion.gives_up && is_lost && self.is_sand(feet) {
            self.halt(id);
            self.show_anew(enemy, DIGS_IN);
            lion.state = State::Goes(self.now + self.length_of(id, DIGS_IN, TIMES.leaves));
            return;
        }
        if is_kept_off(goal) {
            self.keep_off(id, enemy, lion, (goal, &circles), player);
            return;
        }
        let is_wanted = target.is_some() || matches!(lion.obeys, Obeys::Bait { .. });
        if is_wanted && !lion.stays_down && self.now >= lion.jumps {
            // Not so often: it is a long search.
            let is_due = (self.now + u64::from(id)).is_multiple_of(10);
            if is_due && self.place_to_land(id, enemy, lion, goal).is_some() {
                self.halt(id);
                if self.bearing(id, goal).abs() > STRIKE_ANGLE {
                    self.face(id, goal, player);
                } else {
                    self.show_anew(enemy, TAKES_OFF);
                    lion.state = State::TakesOff;
                }
                return;
            }
        }
        let side = foe.filter(|_| far > FAR && self.now >= lion.straight);
        let side = side.and_then(|foe| self.side_of(id, foe.id, goal));
        let side = side.filter(|side| !is_kept_off(*side));
        let goal = side.unwrap_or(goal);
        let next = past(&circles, feet, goal);
        let next = next.map_or(goal, |next| self.ground_below(next).unwrap_or(next));
        if self.go(id, enemy, next, RUN, player) {
            lion.cut_off = None;
        } else if side.is_some() {
            // No way leads to that side, but perhaps to the foe.
            lion.straight = self.now + steps(GOES_STRAIGHT_FOR);
            enemy.seeks = self.now;
        } else {
            self.keep_showing(enemy, "");
            self.face(id, goal, player);
            if far > FAR {
                lion.cut_off.get_or_insert(self.now);
            }
        }
    }

    /// What it has to do for the player.
    fn errand(&self, id: Id, lion: &Antlion, player: &Player) -> Option<Errand> {
        match lion.obeys {
            Obeys::Bait { place, .. } => Some(Errand {
                place,
                around: place,
                fights_within: FIGHTS_AT_BAIT,
                far: ARRIVES_AT_BAIT,
                arrives: ARRIVES_AT_BAIT,
            }),
            // Where the map sends it comes first.
            _ if !lion.fights_at.is_empty() && lion.fights_at != "!player" => None,
            Obeys::Follows if self.are_antlions_friends() => Some(Errand {
                place: self.place_beside_player(id, player),
                around: player.feet(),
                fights_within: if lion.has_target {
                    GOES_AFTER
                } else {
                    FIGHTS_BESIDE_PLAYER
                },
                far: STAYS_WITHIN,
                arrives: ARRIVES,
            }),
            _ => None,
        }
    }

    /// Nobody is there to fight. Returns whether it is where it should be, and stands there.
    fn waits_there(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        lion: &mut Antlion,
        errand: &Errand,
        player: &mut Player,
    ) -> bool {
        let feet = self.objects[&id].place.translation;
        let far = feet.distance(errand.around);
        if lion.obeys == Obeys::Follows
            && far > lion.eludes
            && self.goes_below(id, enemy, lion, player)
        {
            return true;
        }
        let has_arrived = feet.distance(errand.place) < errand.arrives;
        if !has_arrived && (far >= errand.far || self.own_goal(id).is_some()) {
            return false;
        }
        lion.cut_off = None;
        self.halt(id);
        if let Obeys::Bait { has_arrived, .. } = &mut lion.obeys
            && !std::mem::replace(has_arrived, true)
        {
            self.show_anew(enemy, SNIFFS);
            lion.state = State::Rages(self.now + self.length_of(id, SNIFFS, 1.53));
            return true;
        }
        self.keep_showing(enemy, "");
        if self.bearing(id, errand.around).abs() > LOOKS_ASIDE {
            self.face(id, errand.around, player);
        }
        true
    }

    /// The player is too far away to run after him: it digs itself in, and comes out near him.
    fn goes_below(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        lion: &mut Antlion,
        player: &Player,
    ) -> bool {
        let feet = self.objects[&id].place.translation;
        let is_look = (self.now + u64::from(id)).is_multiple_of(100);
        let is_seen = self.is_visible(player.eyes(), feet + DVec3::Z * BODY.height);
        if !is_look
            || is_seen
            || !self.is_sand(feet)
            || self.way_up_near(self.player_feet).is_none()
        {
            return false;
        }
        self.halt(id);
        self.show_anew(enemy, DIGS_IN);
        lion.state = State::Goes(self.now + self.length_of(id, DIGS_IN, TIMES.leaves));
        true
    }

    /// Strikes at somebody who is near enough. Returns whether it does, or waits for its turn.
    fn strike_at(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        lion: &mut Antlion,
        (foe, to, circles): (Id, DVec3, &[Circle]),
        player: &mut Player,
    ) -> bool {
        let way = to - self.objects[&id].place.translation;
        let far = way.truncate().length();
        // In there it only defends itself.
        let reach = if way_out(circles, to).is_some() {
            DEFENDS
        } else {
            FAR
        };
        if far >= reach || way.z.abs() > enemy.breed.body.height {
            return false;
        }
        // It hears somebody behind a wall too, but no blow gets there.
        let chest = self.objects[&id].place.translation + DVec3::Z * enemy.breed.body.height / 2.0;
        let [min, max] = self.box_around(foe, player);
        if !self.is_clear(chest, min.midpoint(max)) {
            return false;
        }
        if foe == PLAYER
            && self
                .lions(foe, |own| matches!(own, State::Strikes(_)))
                .len()
                >= STRIKE_AT_ONCE
        {
            // Until one of them is done.
            let arc = DVec2::from_angle(WAITS_IN_ARCS.to_radians());
            let next = arc.rotate(-way.truncate().normalize_or(DVec2::X)) * FAR;
            let next = to + next.extend(0.0);
            let next = self.ground_below(next).unwrap_or(next);
            if !self.go(id, enemy, next, RUN, player) {
                self.halt(id);
                self.keep_showing(enemy, "");
                self.face(id, to, player);
            }
            return true;
        }
        self.halt(id);
        if self.bearing(id, to).abs() > STRIKE_ANGLE {
            self.keep_showing(enemy, "");
            self.face(id, to, player);
            return true;
        }
        let strikes: &[&'static str] = if far >= NEAR {
            &FAR_STRIKES
        } else {
            &NEAR_STRIKES
        };
        let own = strikes[(self.random() * strikes.len() as f64) as usize];
        self.show_anew(enemy, own);
        lion.state = State::Strikes(self.now + self.length_of(id, own, TIMES.strike));
        true
    }

    /// The other antlions with this foe in one of these states, and where they are.
    fn lions(&self, foe: Id, is_meant: impl Fn(&State) -> bool) -> Vec<(Id, DVec3)> {
        let people = self.people.iter();
        let lions = people.filter_map(|id| {
            let object = &self.objects[id];
            let Kind::Enemy(enemy) = &object.kind else {
                return None;
            };
            let Mind::Antlion(lion) = &enemy.mind else {
                return None;
            };
            let is_one = enemy.senses.foe.is_some_and(|own| own.id == foe) && is_meant(&lion.state);
            is_one.then_some((*id, object.place.translation))
        });
        lions.collect()
    }

    /// Several of them come from three sides: where this one wants to be first. `None`: straight there.
    fn side_of(&self, id: Id, foe: Id, to: DVec3) -> Option<DVec3> {
        let mut lions = self.lions(foe, |state| !matches!(state, State::Buried));
        lions.push((id, self.objects[&id].place.translation));
        lions.sort_by_key(|(id, _)| *id);
        let rank = lions.iter().position(|(own, _)| *own == id)? % 3;
        let first = (lions[0].1 - to).truncate().try_normalize()?;
        let turn = DVec2::from_angle((rank as f64 * 120.0).to_radians());
        let way = first.rotate(turn);
        let own = (self.objects[&id].place.translation - to).truncate();
        if own.angle_to(way).to_degrees().abs() < IS_ASIDE {
            return None;
        }
        let there = to + (way * GATHERS_AT).extend(0.0);
        let there = self.ground_below(there).filter(|_| rank > 0)?;
        let up = DVec3::Z * TOO_DEEP;
        (!self.is_wet(there + up) && self.is_clear(to + up, there + up)).then_some(there)
    }

    /// Its foe is in the circle of a thumper: it goes to the edge, rages there and walks to and fro.
    fn keep_off(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        lion: &mut Antlion,
        (goal, circles): (DVec3, &[Circle]),
        player: &mut Player,
    ) {
        let feet = self.objects[&id].place.translation;
        let edge = circles.iter().fold(goal, |goal, circle| {
            if way_out(&[*circle], goal).is_none() {
                return goal;
            }
            let way = (goal - circle.0).truncate();
            let way = way.try_normalize().unwrap_or(DVec2::X);
            on_edge(*circle, way.to_angle().to_degrees() + lion.aside)
        });
        let edge = self.ground_below(edge).unwrap_or(edge);
        let next = past(circles, feet, edge);
        let next = next.map_or(edge, |next| self.ground_below(next).unwrap_or(next));
        let is_there = (edge - feet).truncate().length() < 2.0 * OUTSIDE;
        if is_there || !self.go(id, enemy, next, RUN, player) {
            self.halt(id);
            self.show_anew(enemy, RAGES);
            lion.state = State::Rages(self.now + self.length_of(id, RAGES, TIMES.rage));
        }
    }

    /// Where it can come down beside somebody, if nothing is in the way of its arc.
    fn landing(&mut self, id: Id, enemy: &Enemy, to: DVec3) -> Option<DVec3> {
        let from = self.objects[&id].place.translation;
        let body = enemy.breed.body;
        let middle = DVec3::Z * body.height / 2.0;
        let own = (from - to).truncate().try_normalize()?;
        let circles = self.circles_of_thumpers();
        self.without_people(|game| {
            let turns = [0.0, 60.0, -60.0, 120.0, -120.0, 180.0_f64];
            let mut places = turns.into_iter().filter_map(|turn| {
                let way = own.rotate(DVec2::from_angle(turn.to_radians())) * LANDS_WITHIN;
                let floor = game.ground_below(to + way.extend(0.0))?;
                let place = game.room_near(body, floor)?;
                let is_near = (place - to).truncate().length() < 1.5 * LANDS_WITHIN
                    && (place.z - to.z).abs() < body.height;
                (is_near && way_out(&circles, place).is_none()).then_some(place)
            });
            places.find(|place| {
                let (velocity, time) = arc(from, *place);
                let at = |n: usize| {
                    let t = time * n as f64 / 8.0;
                    from + middle + velocity * t - DVec3::Z * PLACEHOLDERS.gravity * t * t / 2.0
                };
                (0..8).all(|n| game.world.is_open(at(n), at(n + 1)))
            })
        })
    }

    /// Where a jump brings it now, if it wants to jump.
    fn place_to_land(
        &mut self,
        id: Id,
        enemy: &Enemy,
        lion: &Antlion,
        goal: DVec3,
    ) -> Option<DVec3> {
        let feet = self.objects[&id].place.translation;
        let way = goal - feet;
        let far = way.length();
        if JUMPS_FROM.contains(&far)
            && let Some(landing) = self.landing(id, enemy, goal)
        {
            return Some(landing);
        }
        lion.cut_off?;
        let most = way.normalize_or_zero() * far.min(JUMPS_FROM.end);
        PARTS_OF_WAY.into_iter().find_map(|share| {
            let there = self.ground_below(feet + most * share)?;
            let landing = self.landing(id, enemy, there)?;
            let is_nearer = landing.distance(goal) < far - BRINGS_NEARER;
            is_nearer.then_some(landing)
        })
    }

    /// Leaves the floor.
    fn start_flight(&mut self, id: Id, enemy: &mut Enemy, lion: &mut Antlion, player: &mut Player) {
        lion.state = State::Runs;
        let place = self.objects[&id].place;
        let Some(to) = self.target(enemy, player) else {
            return;
        };
        let Some(landing) = self.place_to_land(id, enemy, lion, to) else {
            return;
        };
        lion.was_far = place.translation.distance(to);
        let (velocity, _) = arc(place.translation, landing);
        let yaw = velocity.y.atan2(velocity.x).to_degrees();
        let jumps = (PLACEHOLDERS.gravity, Some(velocity));
        self.drift(id, enemy, jumps, yaw, player);
        if enemy.flyer.is_none() {
            // It has no room to spread its wings.
            return;
        }
        self.dress(id, Some(WINGS));
        self.hum(id, enemy, &FLUTTERS);
        self.show_anew(enemy, FLIES);
        lion.state = State::Flies(true);
    }

    fn fly_on(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        lion: &mut Antlion,
        strikes: bool,
        player: &mut Player,
    ) {
        let place = self.objects[&id].place;
        let falls = (PLACEHOLDERS.gravity, None);
        let way = self.drift(id, enemy, falls, yaw_of(&place), player);
        let own = self.objects[&id].place.translation;
        let around = box_of_body(enemy.breed.body, own);
        let foe = enemy.senses.foe.map(|foe| foe.id).filter(|_| strikes);
        let foe = foe.filter(|foe| *foe == PLAYER || self.can_be_fought(*foe));
        let met = foe.filter(|foe| {
            way == Way::Player && *foe == PLAYER
                || do_touch(around, self.box_around(*foe, player), BITE_REACH)
        });
        if let Some(met) = met {
            self.land_on(id, met, place.translation, player);
            lion.state = State::Flies(false);
        }
        if !self.slides_off(id, enemy, way, player)
            && enemy.flyer.as_ref().is_none_or(Player::is_on_floor)
        {
            self.hum(id, enemy, &[]);
            self.utter(id, LANDS);
            self.show_anew(enemy, LANDS_WITH);
            lion.state = State::Lands(self.now + self.length_of(id, LANDS_WITH, TIMES.land));
            let far = self.target(enemy, player).map(|to| to.distance(own));
            let is_nearer = far.is_none_or(|far| far <= lion.was_far - BRINGS_NEARER);
            if lion.cut_off.is_some() && is_nearer {
                (lion.jumps, lion.cut_off) = (self.now, Some(self.now));
            } else {
                lion.jumps = self.now + steps(JUMPS_EVERY);
            }
        }
    }

    /// Whoever has come down on the player or on one of the others slides off, or it would stay there.
    pub(super) fn slides_off(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        way: Way,
        player: &Player,
    ) -> bool {
        let place = self.objects[&id].place;
        let own = place.translation;
        let below = if way == Way::Player {
            player.feet()
        } else {
            let is_down = enemy.flyer.as_ref().is_some_and(Player::is_on_floor);
            if !is_down || self.without_people(|game| game.stands_at(own)) {
                return false;
            }
            let others = self.people.iter().filter(|other| **other != id);
            let others = others.map(|other| self.objects[other].place.translation);
            let far = |other: &DVec3| (own - other).truncate().length();
            let near = others.filter(|other| other.z < own.z && far(other) < 2.0 * BODY.width);
            let Some(nearest) = near.min_by(|a, b| far(a).total_cmp(&far(b))) else {
                return false;
            };
            nearest
        };
        let away = (own - below).with_z(0.0);
        let away = away.try_normalize().unwrap_or(DVec3::X) * SLIDES_WITH;
        // Not down in this step: that would lead into whoever is below, and it would stay there.
        let up = DVec3::Z * PLACEHOLDERS.gravity * TICK.as_secs_f64();
        let slides = (PLACEHOLDERS.gravity, Some(away + up));
        self.drift(id, enemy, slides, yaw_of(&place), player);
        true
    }

    /// Whether the floor is right below somebody.
    fn stands_at(&self, feet: DVec3) -> bool {
        let floor = self.floor_at(feet);
        floor.is_some_and(|floor| feet.z - floor.z < STEP_OF_PEOPLE)
    }

    /// Movements that carry it ahead know nothing of slopes. Returns whether there is a floor.
    pub(super) fn keep_on_floor(&mut self, id: Id, player: &Player) -> bool {
        let mut place = self.objects[&id].place;
        let feet = place.translation;
        let floor = self.without_people(|game| {
            let above = feet + DVec3::Z * STEP_OF_PEOPLE;
            game.floor_at(feet).or_else(|| game.floor_at(above))
        });
        let Some(floor) = floor.filter(|floor| feet.z - floor.z < STEP_OF_PEOPLE) else {
            return false;
        };
        place.translation = floor;
        if let Some(apart) = self.apart_from_others(id, floor) {
            place.translation = apart;
        }
        if place.translation.distance(feet) > 0.01 {
            self.shift_past(id, place, player);
        }
        true
    }

    /// Neither lunges nor jumps care for who else is there: it goes a little away from another antlion in
    /// which it stands.
    fn apart_from_others(&mut self, id: Id, feet: DVec3) -> Option<DVec3> {
        let is_lion = |own: &&Id| self.objects[*own].class == CLASS;
        let others = self.people.iter().filter(|other| **other != id);
        let others = others.filter(|other| is_lion(&&id) && is_lion(other));
        let ways = others.map(|other| (feet - self.objects[other].place.translation, *other));
        let near =
            ways.filter(|(way, _)| way.truncate().length() < APART && way.z.abs() < BODY.height);
        let (way, other) = near.min_by(|(a, _), (b, _)| a.length().total_cmp(&b.length()))?;
        // Two in the very same place go opposite ways.
        let aside = if id < other { DVec3::X } else { DVec3::NEG_X };
        let away = way.with_z(0.0).try_normalize().unwrap_or(aside);
        let apart = feet + away * PARTS_WITH * TICK.as_secs_f64();
        let floor = self.without_people(|game| game.floor_at(apart))?;
        let is_level = (floor.z - feet.z).abs() < STEP_OF_PEOPLE;
        (is_level && self.has_room(id, floor)).then_some(floor)
    }

    fn land_on(&mut self, id: Id, whom: Id, from: DVec3, player: &mut Player) {
        let blow = Blow {
            amount: number(&self.arms.skill, "sk_antlion_jump_damage"),
            kind: harm::CLAWS,
            from: Some(from),
            at: None,
            by: id,
        };
        self.hurt(whom, blow);
        self.utter(id, TOUCHES);
        if whom == PLAYER && !player.is_apart() {
            let away = (player.feet() - from).with_z(0.0).normalize_or_zero();
            player.set_speed(player.velocity() + away * JUMP_SHOVES);
        }
    }

    // It feels others, and does not see.

    /// Living foes within reach, whatever is between them, with their distances.
    pub(super) fn feels_others(&self, id: Id, enemy: &Enemy, reach: f64) -> Vec<(f64, Id)> {
        let own = self.objects[&id].place.translation;
        let others = self.people.iter().filter(|other| **other != id);
        let others = others.filter_map(|other| {
            let object = &self.objects[other];
            let far = object.place.translation.distance(own);
            let is_foe = far < reach && object.is_visible && self.hates(id, enemy, *other);
            is_foe.then_some((far, *other))
        });
        others.collect()
    }

    /// The same for the player.
    pub(super) fn feels_player(&self, id: Id, player: &Player, reach: f64) -> bool {
        let far = player.feet().distance(self.objects[&id].place.translation);
        !player.is_flying() && !self.is_dead() && far < reach
    }

    /// The floor somewhere, also if it is much higher or lower than expected.
    pub(super) fn ground_below(&self, place: DVec3) -> Option<DVec3> {
        self.ground(place).map(|(feet, _)| feet)
    }
}

/// How it has to leave the floor to come down there, and how long that takes.
fn arc(from: DVec3, to: DVec3) -> (DVec3, f64) {
    let [least, most] = FLIES_FOR;
    let time = (from.distance(to) / FLIES_WITH).clamp(least, most);
    let up = DVec3::Z * PLACEHOLDERS.gravity * time / 2.0;
    ((to - from) / time + up, time)
}

/// A place a little outside of a circle, in this direction from its middle, in degrees.
fn on_edge((middle, radius): Circle, angle: f64) -> DVec3 {
    let way = DVec2::from_angle(angle.to_radians()) * (radius + OUTSIDE);
    middle + way.extend(0.0)
}

/// The nearest way out of the circles for somebody who is in one.
fn way_out(circles: &[Circle], place: DVec3) -> Option<DVec3> {
    circles.iter().find_map(|circle| {
        let way = (place - circle.0).truncate();
        let is_in = way.length() < circle.1;
        let angle = way.try_normalize().unwrap_or(DVec2::X).to_angle();
        is_in.then(|| on_edge(*circle, angle.to_degrees()))
    })
}

/// If a straight way leads through a circle: the next place on the shorter way round it.
fn past(circles: &[Circle], from: DVec3, to: DVec3) -> Option<DVec3> {
    circles.iter().find_map(|circle| {
        let [a, b] = [from, to].map(|end| (end - circle.0).truncate());
        let way = b - a;
        let nearest = (-a.dot(way) / way.length_squared().max(1.0)).clamp(0.0, 1.0);
        if (a + way * nearest).length() >= circle.1 {
            return None;
        }
        let [a, b] = [a, b].map(|end| end.to_angle().to_degrees());
        Some(on_edge(*circle, a + shortest(b - a).clamp(-ARC, ARC)))
    })
}

/// Looks to somebody from a place on the floor.
pub fn looking(from: DVec3, to: DVec3) -> glam::DAffine3 {
    let way = to - from;
    standing(way.y.atan2(way.x).to_degrees(), from)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CIRCLE: Circle = (DVec3::new(100.0, 0.0, 0.0), 1000.0);

    #[test]
    fn a_way_past_a_circle_never_leads_into_it() {
        let circles = [CIRCLE];
        let to = DVec3::new(2000.0, 300.0, 0.0);
        let mut place = DVec3::new(-1500.0, 0.0, 0.0);
        let mut turns = 0;
        while let Some(next) = past(&circles, place, to) {
            for n in 0..=20 {
                let on_way = place.lerp(next, f64::from(n) / 20.0);
                assert!(way_out(&circles, on_way).is_none(), "{on_way}");
            }
            place = next;
            turns += 1;
            assert!(turns < 20);
        }
        assert!(turns > 3);
        // Nothing is in the way of who goes past it.
        assert_eq!(
            past(&circles, DVec3::Y * 1100.0, DVec3::new(900.0, 1100.0, 0.0)),
            None
        );
    }

    #[test]
    fn the_way_out_of_a_circle_is_the_shortest() {
        let out = way_out(&[CIRCLE], DVec3::new(600.0, 0.0, 5.0)).unwrap();
        assert!((out.x - 1148.0).abs() < 1e-9 && out.y.abs() < 1e-9);
        assert_eq!(way_out(&[CIRCLE], DVec3::X * 1101.0), None);
        // Also from its very middle.
        assert!(way_out(&[CIRCLE], CIRCLE.0).is_some());
    }

    #[test]
    fn a_jump_ends_where_it_should() {
        for to in [
            DVec3::X * 100.0,
            DVec3::new(400.0, 300.0, 50.0),
            DVec3::X * 1000.0,
        ] {
            let (velocity, time) = arc(DVec3::ZERO, to);
            let end = velocity * time - DVec3::Z * PLACEHOLDERS.gravity * time * time / 2.0;
            assert!(end.distance(to) < 1e-6);
            assert!((FLIES_FOR[0]..=FLIES_FOR[1]).contains(&time));
        }
    }
}
