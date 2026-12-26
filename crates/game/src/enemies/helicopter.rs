//! The helicopter of the canals: it flies along the points of the map, hunts whom it hates and shoots at them.
//! `docs/behaviour/helicopter.md`, sections 1 to 4. How it flies before a boat is in `leading`, its bombs in `bombs`,
//! its health and its end in `downing`.
//!
//! What these leave open is decided here:
//! - Free to choose its place, it takes the farthest one, as `ChooseFarthestPathPoint` wants it.
//! - Its guns go on shooting at where somebody has just hidden: that breaks what is in between (3.1).
//! - At a player of whom it only knows it shoots if boards, crates or panes hide them, and not at walls.
//! - It leans aside in a curve just like it leans ahead.

use std::collections::VecDeque;

use glam::{DAffine3, DQuat, DVec3, EulerRot};
use headwater_formats::bsp::Entity;
use headwater_movement::{Player, TICK};
use headwater_world::keep;

use super::downing::Harm;
use super::senses::Foe;
use super::{Enemy, bombs, box_of_body, crosses, downing};
use crate::Game;
use crate::kit::number;
use crate::object::{Id, Keys, Kind, PLAYER, number as read};
use crate::people::{shortest, yaw_of};
use crate::signals::steps;

pub const CLASS: &str = "npc_helicopter";

const ROTORS: [&str; 1] = ["NPC_AttackHelicopter.Rotors"];
const LOUD_ROTORS: [&str; 1] = ["NPC_AttackHelicopter.RotorsLoud"];
const SHOOTS: &str = "NPC_AttackHelicopter.FireGun";
const CHARGES: &str = "NPC_AttackHelicopter.ChargeGun";
const FLIES_AND_SHOOTS: [&str; 2] = [ROTORS[0], SHOOTS];
const LOUD_AND_SHOOTS: [&str; 2] = [LOUD_ROTORS[0], SHOOTS];
const ONLY_SHOOTS: [&str; 1] = [SHOOTS];
pub const SOUNDS: [&str; 10] = [
    ROTORS[0],
    LOUD_ROTORS[0],
    SHOOTS,
    CHARGES,
    bombs::SOUNDS[0],
    bombs::SOUNDS[1],
    downing::SOUNDS[0],
    downing::SOUNDS[1],
    downing::SOUNDS[2],
    downing::SOUNDS[3],
];

/// Bits of `spawnflags`: it waits for `Activate`, its rotors are loud, and it always knows where the player is.
const WAITS: u32 = 64;
const IS_LOUD: u32 = 65_536;
pub const KNOWS_PLAYER: u32 = 1_048_576;

/// How something flies: its speed at most and what it gains of it in a second, the degrees that it turns in a
/// second, and how far it leans ahead and aside with all its power (2.3, 12.3).
#[derive(Clone, Copy)]
pub struct Frame {
    pub speed: f64,
    pub gains: f64,
    pub turns: f64,
    pub leans: [f64; 2],
}
keep!(struct Frame { speed, gains, turns, leans });

pub const FRAME: Frame = Frame {
    speed: 900.0,
    gains: 450.0,
    turns: 90.0,
    leans: [20.0, 20.0],
};
const LEANS_BY: f64 = 40.0;
/// A point counts as reached from so far away, if the map names no other distance.
pub const NEAR_POINT: f64 = 100.0;
/// It never chooses a place nearer to the player than this: its model reaches 410 from its middle.
const CLEAR_OF_PLAYER: f64 = 425.0;
/// After so many seconds without a sight of its foe it goes back to the order of its points, like everybody.
const GIVES_UP: f64 = 10.0;
/// It thinks again of the best place so often. Our own: it cannot get far in less.
const CHOOSES_EVERY: f64 = 0.5;
/// No path of the maps has more than 34 points.
const MOST_POINTS: usize = 1024;

/// The gun (3.1): the seconds that it charges, shoots, shoots after `StartLongCycleShooting`, and rests. The sound
/// of its gun goes around once in a burst, or three times, and so many shots are heard in it.
const CHARGES_FOR: f64 = 1.6;
const SHOOTS_FOR: f64 = 1.94;
const SHOOTS_LONG: f64 = 3.0 * SHOOTS_FOR;
const RESTS_FOR: f64 = 2.0;
const SHOTS: f64 = 26.0;
/// From the farthest place on its circles that the player sees it still reaches them.
pub const RANGE: f64 = 3000.0;
/// In degrees, and with `EnableDeadlyShooting` against somebody on foot.
const SPREAD: f64 = 1.5;
const DEADLY_SPREAD: f64 = 1.0;
/// While the sound goes around once no more bullets hit the player on foot and in a vehicle. The others pass so
/// far beside.
const MOST_HITS: [u32; 2] = [8, 2];
const PASSES_BESIDE: [f64; 2] = [30.0, 60.0];
/// At first the bullets run over the ground to whom they are meant for, from so far away. The distance is
/// our own: at 1250 a second they are as fast as they look in the air.
const RUNS_FOR: f64 = 0.4;
const RUNS_FROM: f64 = 500.0;
/// Degrees that the barrel turns aside, up and down.
const BARREL: [f64; 3] = [40.0, 20.0, 90.0];
/// Its axis and its length, in the space of the model, if that does not name the points.
const GUN: DVec3 = DVec3::new(131.0, 4.0, -85.0);
const GUN_LENGTH: f64 = 74.0;
/// How fast the barrel turns, in degrees in a second. Our own: as fast as it needs for a runner below it.
const BARREL_TURNS: f64 = 180.0;

/// Where its bombs fall from, in the space of the model.
pub const BAY: DVec3 = DVec3::new(-63.0, 0.0, -21.0);

/// Names of the parameters of its model, in the order of [`Chopper::dials`].
const DIALS: [&str; 3] = ["weapon_yaw", "weapon_pitch", "rudder"];

/// The points that it follows.
#[derive(Default)]
pub struct Route {
    pub points: Vec<Id>,
    /// The last one leads to the first one.
    pub is_round: bool,
    /// Which one it flies to, and at which one it stays.
    pub at: usize,
    ends: Option<usize>,
    is_back: bool,
    /// It has reached the one where it flies to, and has nowhere to go.
    pub is_there: bool,
    /// How far away that one was when it set out, and a step ago.
    leg: f64,
    before: f64,
}
keep!(struct Route { points, is_round, at, ends, is_back, is_there, leg, before });

/// What it does with somebody in a boat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Manner {
    /// Nothing else than with somebody on foot.
    Shoots,
    /// It stays before the boat and drops bombs, or does not even shoot.
    Bombs,
    Leads,
    /// It drops many of them at once, wherever it is.
    Rushes,
}
keep!(
    enum Manner {
        Shoots,
        Bombs,
        Leads,
        Rushes,
    }
);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Gun {
    /// Since this step it looks at somebody.
    Looks(Option<u64>),
    /// Until this step.
    Charges(u64),
    /// Since when, until when, and how many bullets have hit.
    Shoots(u64, u64, u32),
    Rests(u64),
}
keep!(
    enum Gun {
        Looks(since),
        Charges(end),
        Shoots(since, end, hits),
        Rests(end),
    }
);

pub struct Chopper {
    /// The name of the first point of its path, until it has found it.
    starts: String,
    pub frame: Frame,
    pub velocity: DVec3,
    /// Ahead and to the right, in degrees.
    pub lean: [f64; 2],
    pub is_awake: bool,
    pub route: Route,
    patrols: bool,
    /// It chooses its place by itself, the nearest one to its foe and not the farthest, and only those from which
    /// it sees somebody.
    is_free: bool,
    is_nearest: bool,
    needs_sight: bool,
    /// From this step on it thinks of that again.
    chooses: u64,
    gun: Gun,
    pub has_gun: bool,
    /// How long it looks at somebody before it shoots, in seconds.
    grace: f64,
    is_long: bool,
    is_deadly: bool,
    pub manner: Manner,
    /// From this step on it can drop a bomb.
    pub bombs: u64,
    /// Places on which it shall drop one now, and whether it does so whoever is there.
    pub targets: Vec<(DVec3, bool)>,
    /// The point of its path that it has passed last.
    pub passed: Option<Id>,
    pub is_silent: bool,
    pub is_indestructible: bool,
    pub harm: Harm,
    /// Of the parts of its model, a step ago and now.
    pub dials: [[f64; DIALS.len()]; 2],
}
keep!(struct Chopper {
    starts, frame, velocity, lean, is_awake, route, patrols, is_free, is_nearest, needs_sight, chooses, gun, has_gun,
    grace, is_long, is_deadly, manner, bombs, targets, passed, is_silent, is_indestructible, harm, dials,
});

impl Chopper {
    pub fn new(entity: &Entity) -> Self {
        Self::with_frame(entity, FRAME)
    }

    pub fn with_frame(entity: &Entity, frame: Frame) -> Self {
        Self {
            starts: entity.name("target"),
            frame,
            velocity: DVec3::ZERO,
            lean: [0.0; 2],
            is_awake: entity.flags() & WAITS == 0,
            route: Route::default(),
            patrols: false,
            is_free: false,
            is_nearest: false,
            needs_sight: false,
            chooses: 0,
            gun: Gun::Looks(None),
            has_gun: true,
            grace: entity.number("GracePeriod").unwrap_or_default().max(0.0),
            is_long: false,
            is_deadly: false,
            manner: Manner::Shoots,
            bombs: 0,
            targets: Vec::new(),
            passed: None,
            is_silent: false,
            is_indestructible: false,
            harm: Harm::default(),
            dials: [[0.0; DIALS.len()]; 2],
        }
    }

    /// How its parts are turned, this share of a step after the last one.
    pub fn dials(&self, share: f64) -> Vec<(&'static str, f64)> {
        let [before, now] = self.dials;
        let dials = DIALS.iter().enumerate();
        dials
            .map(|(n, name)| (*name, before[n] + (now[n] - before[n]) * share))
            .collect()
    }

    /// The place of its gun and where that points, in the space of the map.
    fn gun(&self, place: &DAffine3) -> (DVec3, DVec3) {
        let [yaw, pitch, _] = self.dials[1].map(f64::to_radians);
        let way = DQuat::from_euler(EulerRot::ZYX, yaw, pitch, 0.0) * DVec3::X;
        (place.transform_point3(GUN), place.transform_vector3(way))
    }
}

impl Game {
    pub(super) fn tell_chopper(
        &mut self,
        id: Id,
        chopper: &mut Chopper,
        input: &str,
        parameter: &str,
    ) -> bool {
        let point = |game: &Self| {
            let found = game.find(parameter.trim());
            let is_point = |id: &&Id| matches!(game.objects[id].kind, Kind::Stop(_));
            found.iter().find(is_point).copied()
        };
        match input {
            "activate" => chopper.is_awake = true,
            "flytospecifictrackviapath" => {
                if let Some(point) = point(self) {
                    self.take_route(id, chopper, point, true);
                }
            }
            "settrack" => {
                // On its own path it goes on.
                if let Some(point) = point(self).filter(|own| !chopper.route.points.contains(own)) {
                    self.take_route(id, chopper, point, false);
                }
            }
            "startpatrol" => chopper.patrols = true,
            "stoppatrol" => chopper.patrols = false,
            "startbreakablemovement" => chopper.is_free = true,
            "stopbreakablemovement" => chopper.is_free = false,
            "choosenearestpathpoint" => chopper.is_nearest = true,
            "choosefarthestpathpoint" => chopper.is_nearest = false,
            "enablepathvisibilitytests" => chopper.needs_sight = true,
            "disablepathvisibilitytests" => chopper.needs_sight = false,
            "movetopspeed" => {
                if let Some(goal) = self.point_of(chopper) {
                    let way = goal - self.objects[&id].place.translation;
                    chopper.velocity = way.normalize_or_zero() * chopper.frame.speed;
                }
            }
            "startlongcycleshooting" => chopper.is_long = true,
            "startnormalshooting" => chopper.is_long = false,
            "startdefaultbehavior" => (chopper.manner, chopper.is_long) = (Manner::Shoots, false),
            "startbombingvehicle" => chopper.manner = Manner::Bombs,
            "startbullrushbehavior" => chopper.manner = Manner::Rushes,
            "startalwaysleadingvehicle" => chopper.manner = Manner::Leads,
            "dropbombdelay" => {
                let seconds = read(parameter).unwrap_or_default().max(0.0);
                chopper.bombs = self.now + steps(seconds);
            }
            // It does so in its next step: only there it is known where the player is.
            "dropbombattarget" | "dropbombattargetalways" => {
                if let Some(target) = self.find(parameter.trim()).first() {
                    let place = self.objects[target].place.translation;
                    let is_ruthless = input == "dropbombattargetalways";
                    chopper.targets.push((place, is_ruthless));
                }
            }
            "enabledeadlyshooting" => chopper.is_deadly = true,
            "disabledeadlyshooting" => chopper.is_deadly = false,
            "resetidletime" => {
                if !matches!(chopper.gun, Gun::Charges(_) | Gun::Shoots(..)) {
                    chopper.gun = Gun::Looks(Some(0));
                }
            }
            "gunoff" => chopper.has_gun = false,
            "gunon" => chopper.has_gun = true,
            "becomeindestructible" => chopper.is_indestructible = true,
            "disablerotorsound" => chopper.is_silent = true,
            "enablerotorsound" => chopper.is_silent = false,
            // The wind of its rotors moves nothing yet, and it has no missiles.
            "disablerotorwash" | "enablerotorwash" | "missileon" | "missileoff" => {}
            _ => return false,
        }
        true
    }

    // The way.

    /// All points of the path to which one belongs, in their order, and whether they make a circle.
    fn path_through(&self, point: Id) -> (Vec<Id>, bool) {
        let stops = self.objects.iter().filter_map(|(id, own)| match &own.kind {
            Kind::Stop(stop) => Some((*id, &own.name[..], stop.next())),
            _ => None,
        });
        let stops: Vec<_> = stops.collect();
        let of = |id: Id| stops.iter().find(|own| own.0 == id);
        let after = |id: Id| {
            let next = of(id)?.2;
            let is_next = |own: &&(Id, &str, &str)| own.1 == next && !next.is_empty();
            stops.iter().find(is_next).map(|own| own.0)
        };
        let before = |id: Id| {
            let name = of(id)?.1;
            let is_before = |own: &&(Id, &str, &str)| own.2 == name && !name.is_empty();
            stops.iter().find(is_before).map(|own| own.0)
        };
        let mut points = VecDeque::from([point]);
        while points.len() < MOST_POINTS
            && let Some(next) = after(points[points.len() - 1])
        {
            if points.contains(&next) {
                let is_round = points.len() > 1 && next == point;
                return (points.into(), is_round);
            }
            points.push_back(next);
        }
        while points.len() < MOST_POINTS
            && let Some(last) = before(points[0]).filter(|own| !points.contains(own))
        {
            points.push_front(last);
        }
        (points.into(), false)
    }

    /// It follows the path of this point from now on: to that point over all in between, or from that point on.
    fn take_route(&mut self, id: Id, chopper: &mut Chopper, point: Id, is_end: bool) {
        let own = self.objects[&id].place.translation;
        let (points, is_round) = self.path_through(point);
        let place = points.iter().position(|own| *own == point).unwrap_or(0);
        let far = |n: &usize| self.objects[&points[*n]].place.translation.distance(own);
        let nearest = (0..points.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
        let mut at = nearest.filter(|_| is_end).unwrap_or(place);
        // The maps lead a gunship around by such an order from the point where it is: then it goes on from there.
        let is_near = far(&at) <= self.radius_of(points[at]);
        let is_here = is_end && (is_near || chopper.passed == Some(points[at]));
        let is_there = is_here && at == place;
        if is_here && !is_there {
            at = match at {
                _ if is_round => (at + 1) % points.len(),
                _ if at > place => at - 1,
                _ => at + 1,
            };
        }
        chopper.route = Route {
            at,
            ends: is_end.then_some(place),
            is_back: is_end && !is_round && at > place,
            is_round,
            points,
            ..Route::default()
        };
        self.set_out_to(id, chopper, at);
        chopper.route.is_there = is_there;
    }

    /// From so far away a point counts as reached.
    pub(super) fn radius_of(&self, point: Id) -> f64 {
        let own = self.objects.get(&point).map(|own| &own.kind);
        match own {
            Some(Kind::Stop(stop)) if stop.radius > 0.0 => stop.radius,
            _ => NEAR_POINT,
        }
    }

    fn set_out_to(&self, id: Id, chopper: &mut Chopper, at: usize) {
        chopper.route.at = at;
        chopper.route.is_there = false;
        if let Some(goal) = self.point_of(chopper) {
            let far = goal.distance(self.objects[&id].place.translation);
            (chopper.route.leg, chopper.route.before) = (far, far);
        }
    }

    /// Where it flies to. `None` if it has no path, or if the map has taken the point away.
    fn point_of(&self, chopper: &Chopper) -> Option<DVec3> {
        let point = chopper.route.points.get(chopper.route.at)?;
        Some(self.objects.get(point)?.place.translation)
    }

    /// The point after this one, if there is any.
    fn next_point(chopper: &mut Chopper) -> Option<usize> {
        let route = &mut chopper.route;
        let last = route.points.len().checked_sub(1)?;
        if route.ends == Some(route.at) {
            route.ends = None;
            if !chopper.patrols {
                return None;
            }
        }
        if route.is_round && !chopper.patrols {
            return Some((route.at + 1) % (last + 1));
        }
        if chopper.patrols && last > 0 {
            route.is_back = match route.at {
                0 => false,
                at if at == last => true,
                _ => route.is_back,
            };
        }
        if route.is_back {
            route.at.checked_sub(1)
        } else {
            Some(route.at + 1).filter(|next| *next <= last)
        }
    }

    /// The point of its path from which it can hunt its foe best. `None` if none of them is any good.
    fn best_point(&self, chopper: &Chopper, foe: DVec3) -> Option<usize> {
        let points = chopper.route.points.iter().enumerate();
        let points = points.filter_map(|(n, id)| {
            let place = self.objects.get(id)?.place.translation;
            let far = place.distance(foe);
            let is_good = (CLEAR_OF_PLAYER..RANGE).contains(&far)
                && (!chopper.needs_sight || self.is_visible(place, foe));
            is_good.then_some((far, n))
        });
        let by_distance = |a: &(f64, usize), b: &(f64, usize)| a.0.total_cmp(&b.0);
        let best = if chopper.is_nearest {
            points.min_by(by_distance)
        } else {
            points.max_by(by_distance)
        };
        best.map(|(_, n)| n)
    }

    /// One step of a helicopter.
    pub(super) fn fly_chopper(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        chopper: &mut Chopper,
        player: &Player,
    ) {
        if let Some(since) = chopper.harm.falls {
            self.fall_down(id, enemy, chopper, (&downing::FALL, since), player);
            return;
        }
        self.tell_of_wounds(id, chopper);
        chopper.dials[0] = chopper.dials[1];
        if !chopper.is_awake {
            return;
        }
        if enemy.shows != "idle" {
            // That is its first step in the air.
            self.show_anew(enemy, "idle");
            self.give_sensor(id);
            self.take_first_route(id, chopper);
        }
        let prey = self.prey(id, enemy, player);
        let boat = self.boat_of_prey(id, enemy, chopper);
        let before = boat.and_then(|boat| self.place_before(chopper, boat));
        if before.is_some() {
            self.pass_on_the_way(id, chopper);
        } else {
            self.follow_route(id, chopper, prey);
        }
        self.move_chopper(id, enemy, chopper, (before, player));
        self.bomb(id, chopper, boat, player);
        self.warn_of_chopper(id, enemy, chopper, prey);
        self.hunt_from_above(id, enemy, chopper, player);
        let is_shooting = matches!(chopper.gun, Gun::Shoots(..));
        let sounds: &'static [&'static str] = match (chopper.is_silent, is_shooting) {
            (true, false) => &[],
            (true, true) => &ONLY_SHOOTS,
            (_, false) if enemy.flags & IS_LOUD != 0 => &LOUD_ROTORS,
            (_, true) if enemy.flags & IS_LOUD != 0 => &LOUD_AND_SHOOTS,
            (_, false) => &ROTORS,
            (_, true) => &FLIES_AND_SHOOTS,
        };
        self.hum(id, enemy, sounds);
    }

    /// The path that its text names, if no signal was quicker.
    pub(super) fn take_first_route(&mut self, id: Id, chopper: &mut Chopper) {
        let is_point = |id: &&Id| matches!(self.objects[id].kind, Kind::Stop(_));
        let first = std::mem::take(&mut chopper.starts);
        let first = self.find(&first).iter().find(is_point).copied();
        if let Some(first) = first.filter(|_| chopper.route.points.is_empty()) {
            self.take_route(id, chopper, first, false);
        }
    }

    /// Whom it has seen lately.
    pub(super) fn seen_lately(&self, enemy: &Enemy) -> Option<Foe> {
        let foe = enemy.senses.foe;
        foe.filter(|foe| self.now < foe.seen + steps(GIVES_UP))
    }

    /// Whom it hunts, if it has seen them lately or knows of them anyway: where that is.
    pub(super) fn prey(&self, id: Id, enemy: &Enemy, player: &Player) -> Option<DVec3> {
        let foe = self.seen_lately(enemy);
        let knows = enemy.flags & KNOWS_PLAYER != 0
            && foe.is_none_or(|foe| foe.id == PLAYER)
            && !player.is_flying()
            && !self.is_dead()
            && self.hates(id, enemy, PLAYER);
        let whom = match foe {
            _ if knows => PLAYER,
            Some(foe) if foe.is_seen => foe.id,
            foe => return Some(foe?.place + DVec3::Z * player.body().height / 2.0),
        };
        let [min, max] = self.box_around(whom, player);
        Some(min.midpoint(max))
    }

    /// Chooses the next point if it is time for that.
    pub(super) fn follow_route(&mut self, id: Id, chopper: &mut Chopper, prey: Option<DVec3>) {
        if chopper.is_free
            && let Some(prey) = prey
            // First to where a signal has sent it.
            && chopper.route.ends.is_none()
        {
            if self.now >= chopper.chooses {
                chopper.chooses = self.now + steps(CHOOSES_EVERY);
                let best = self.best_point(chopper, prey);
                if let Some(best) = best.filter(|best| *best != chopper.route.at) {
                    self.set_out_to(id, chopper, best);
                }
            }
            self.pass_point(id, chopper);
            return;
        }
        if (self.pass_point(id, chopper) || chopper.route.is_there)
            && let Some(next) = Self::next_point(chopper)
        {
            self.set_out_to(id, chopper, next);
        }
    }

    /// Tells the map if it gets to its point in this step.
    fn pass_point(&mut self, id: Id, chopper: &mut Chopper) -> bool {
        let Some(goal) = self.point_of(chopper).filter(|_| !chopper.route.is_there) else {
            return false;
        };
        let point = chopper.route.points[chopper.route.at];
        let radius = self.radius_of(point);
        let far = goal.distance(self.objects[&id].place.translation);
        // At full speed its circles are greater than that.
        let is_past = far > chopper.route.before && far < chopper.route.leg / 2.0;
        chopper.route.before = far;
        if far > radius && !is_past {
            return false;
        }
        chopper.route.is_there = true;
        chopper.passed = Some(point);
        self.fire(point, "OnPass", "", id);
        true
    }

    pub(super) fn move_chopper(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        chopper: &mut Chopper,
        (before, player): (Option<DVec3>, &Player),
    ) {
        let time = TICK.as_secs_f64();
        let place = self.objects[&id].place;
        let middle = place.translation;
        let goal = before.or_else(|| self.point_of(chopper));
        let way = goal.map_or(DVec3::ZERO, |goal| goal - middle);
        // A dropship has other things to do.
        let hunts = enemy.breed.class != super::dropship::CLASS;
        let prey = self.prey(id, enemy, player).filter(|_| hunts);
        // It stops where it has nowhere to go from. Everywhere else it flies through, and also over the end of
        // its path if it hunts nobody: there the maps take it away.
        let route = &chopper.route;
        let is_end = route.ends == Some(route.at)
            || prey.is_some() && !route.is_round && route.at + 1 == route.points.len();
        let is_last =
            before.is_some() || route.is_there || chopper.is_free || is_end && !chopper.patrols;
        let Frame {
            speed: most,
            gains,
            turns,
            leans,
        } = chopper.frame;
        let speed = if is_last {
            most.min((2.0 * gains * way.length()).sqrt())
        } else {
            most
        };
        let path = self.places_of(chopper);
        let wanted = way.normalize_or_zero() * speed;
        let wanted = self.past_spheres(enemy, &path, middle, wanted, most);
        let change = (wanted - chopper.velocity).clamp_length_max(gains * time);
        chopper.velocity += change;
        // Our own: a curve or a sphere does not take it below all points of its path, where ground or water is.
        // It brakes for that whatever else it does.
        if let Some(lowest) = path.iter().map(|own| own.z).reduce(f64::min) {
            let most = (2.0 * gains * (middle.z - lowest).max(0.0)).sqrt();
            let sinks = &mut chopper.velocity.z;
            *sinks = sinks.max((-most).min(*sinks + 2.0 * gains * time));
        }

        let yaw = yaw_of(&place);
        let foe = prey.map(|foe| foe - middle);
        let looks = foe.unwrap_or(chopper.velocity).truncate();
        let aside = if looks.length() > 1.0 {
            shortest(looks.to_angle().to_degrees() - yaw)
        } else {
            0.0
        };
        let turn = aside.clamp(-turns * time, turns * time);
        let yaw = yaw + turn;
        let own = DQuat::from_rotation_z(-yaw.to_radians()) * change / (gains * time);
        let wanted = [own.x * leans[0], -own.y * leans[1]];
        for (lean, wanted) in chopper.lean.iter_mut().zip(wanted) {
            *lean += (wanted - *lean).clamp(-LEANS_BY * time, LEANS_BY * time);
        }
        chopper.dials[1][2] = turn / time / turns * 45.0;

        let [ahead, right] = chopper.lean.map(f64::to_radians);
        let turn = DQuat::from_euler(EulerRot::ZYX, yaw.to_radians(), ahead, right);
        let there = middle + chopper.velocity * time;
        let there = DAffine3::from_rotation_translation(turn, there);
        if !self.shift_past(id, there, player) {
            chopper.velocity = DVec3::ZERO;
        }
    }

    // The gun.

    fn hunt_from_above(
        &mut self,
        id: Id,
        enemy: &mut Enemy,
        chopper: &mut Chopper,
        player: &Player,
    ) {
        let place = self.objects[&id].place;
        let (gun, _) = chopper.gun(&place);
        let prey = self
            .prey(id, enemy, player)
            .filter(|_| chopper.has_gun && chopper.manner != Manner::Leads);
        let prey = prey.filter(|prey| prey.distance(gun) < RANGE);
        // Where it points to.
        let goal = prey.map(|prey| match chopper.gun {
            Gun::Shoots(since, ..) => {
                let left = 1.0 - crate::seconds(self.now - since) / RUNS_FOR;
                let back = (gun - prey).with_z(0.0).normalize_or_zero();
                let below = DVec3::NEG_Z * player.body().height / 2.0;
                prey + (back * RUNS_FROM + below) * left.max(0.0)
            }
            _ => prey,
        });
        let own = goal.map(|goal| place.inverse().transform_vector3(goal - gun));
        let wanted = own.map(|own| {
            let yaw = own.y.atan2(own.x).to_degrees();
            let pitch = -own.z.atan2(own.truncate().length()).to_degrees();
            [yaw, pitch]
        });
        let [aside, up, down] = BARREL;
        let reaches =
            wanted.is_some_and(|[yaw, pitch]| yaw.abs() <= aside && (-up..=down).contains(&pitch));
        let [yaw, pitch] = wanted.unwrap_or_default();
        let wanted = [yaw.clamp(-aside, aside), pitch.clamp(-up, down)];
        for (dial, wanted) in chopper.dials[1].iter_mut().zip(wanted) {
            let most = BARREL_TURNS * TICK.as_secs_f64();
            *dial += (wanted - *dial).clamp(-most, most);
        }

        let now = self.now;
        let is_hidden =
            |prey| self.seen_lately(enemy).is_none() && !self.is_clear_for_bullets(gun, prey);
        chopper.gun = match chopper.gun {
            Gun::Looks(_) if !reaches || prey.is_some_and(is_hidden) => Gun::Looks(None),
            Gun::Looks(None) => Gun::Looks(Some(now)),
            Gun::Looks(Some(since)) if now >= since + steps(chopper.grace) => {
                self.utter(id, CHARGES);
                Gun::Charges(now + steps(CHARGES_FOR))
            }
            Gun::Charges(end) if now >= end => {
                let time = if chopper.is_long {
                    SHOOTS_LONG
                } else {
                    SHOOTS_FOR
                };
                Gun::Shoots(now, now + steps(time), 0)
            }
            Gun::Shoots(_, end, _) if now >= end || prey.is_none() => {
                Gun::Rests(now + steps(RESTS_FOR))
            }
            Gun::Rests(end) if now >= end => Gun::Looks(Some(0)),
            other => other,
        };
        let Gun::Shoots(since, end, hits) = chopper.gun else {
            return;
        };
        let shots = |step: u64| (crate::seconds(step) * SHOTS / SHOOTS_FOR) as u64;
        let is_shot = now == since || shots(now - since) > shots(now - since - 1);
        if reaches && is_shot {
            // The bullets that may hit are counted anew each time that the sound goes around.
            let round = |step: u64| (crate::seconds(step) / SHOOTS_FOR) as u64;
            let is_new = now > since && round(now - since) > round(now - since - 1);
            let hits = if is_new { 0 } else { hits };
            let hurts = self.shoot_from_above(id, enemy, chopper, hits, player);
            chopper.gun = Gun::Shoots(since, end, hits + u32::from(hurts));
        }
    }

    /// One bullet. `hits`: how many have hit the player since the sound of the gun began to go around. Returns
    /// whether this one does so too.
    fn shoot_from_above(
        &mut self,
        id: Id,
        enemy: &Enemy,
        chopper: &Chopper,
        hits: u32,
        player: &Player,
    ) -> bool {
        let (gun, ahead) = chopper.gun(&self.objects[&id].place);
        let muzzle = gun + ahead * GUN_LENGTH;
        let is_seated = player.is_seated();
        let is_deadly = chopper.is_deadly && !is_seated;
        let mut way = self.scatter(ahead, if is_deadly { DEADLY_SPREAD } else { SPREAD });
        let own = box_of_body(player.body(), player.feet());
        let mut hurts = crosses(own, muzzle, way).is_some_and(|share| {
            self.without(id, |game| {
                game.is_clear_for_bullets(muzzle, muzzle + way * share)
            })
        });
        if hurts && !is_deadly && hits >= MOST_HITS[usize::from(is_seated)] {
            let side = way.cross(DVec3::Z).normalize_or(DVec3::X);
            let side = if self.random() < 0.5 { side } else { -side };
            let goal = player.feet() + side * self.between(PASSES_BESIDE);
            way = (goal - muzzle).normalize_or_zero() * way.length();
            hurts = false;
        }
        let name = if hurts {
            "sk_npc_dmg_helicopter_to_plr"
        } else {
            "sk_npc_dmg_helicopter"
        };
        let amount = number(&self.arms.skill, name);
        let now = crate::seconds(self.now);
        if let Some(object) = self.objects.get_mut(&id) {
            object.told.shot = Some(now);
        }
        self.fly_bullet(id, enemy, [muzzle, way], amount, player);
        hurts
    }
}
