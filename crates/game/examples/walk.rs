//! Plays a map by itself, on foot: looks for a way to everything that notices the player or can be
//! used, taken or broken, goes there with the ordinary controls, and stops at the exit or when there is
//! nowhere left to go. Light things on the way it pushes, and with a weapon it strikes enemies that come
//! near. With the gravity gun it takes what the map waits for, and pushes heavy things out of its way.
//! Only the see-saw of `d1_canals_02`, the car in `d1_town_01`, the cart in `d1_town_04` and the grenade over
//! the field of `d2_prison_06` it plays from memory. Nothing harms the player. Tells how far one gets and what one has then. Needs an installed game
//! and changes nothing in it.
//!
//! cargo run --release -p headwater-game --example walk -- <GAME_FOLDER> <GAME> <MAP> [NEXT]... [on]
//!     [X,Y,Z] [-CLASS, -NAME or -#NUMBER] [+CLASS] [straight] [signals] [#NUMBER.KEY=VALUE] [jump=HEIGHT]
//!     [suit=CHARGE] [way=FILE]...
//!     [picture=SECONDS:X,Y,Z:PITCH,YAW:FILE]...
//!
//! NEXT: the map that the exit has to lead to. The player goes on in it, with all that one has. One where
//!     the player has been before is as it was left.
//! on: whoever does not reach an exit is put into it.
//! rest=SECONDS: nobody walks, but is put into the exit after so long.
//! -CLASS, -NAME, -#NUMBER: things of this class or with this name are not there.
//! -fighters: leave out the fighters, including those in templates.
//! +CLASS: the player has this weapon from the start, and with `shoots` all the rounds that one can carry.
//! straight: only the exit is worth going to.
//! only=NUMBER,NUMBER...: only these things and the exit are.
//! signals: every signal is printed, and not only those that open doors.
//! #NUMBER.KEY=VALUE: another value for a key of an entity of the first map, to try out what is missing.
//! jump=HEIGHT: in place of the one in `PLACEHOLDERS`, which nobody has measured yet.
//! picture=...: what one would see from there so many seconds after the start, as a PNG file.
//! X,Y,Z: the place of the feet at the start.
//! via=X,Y,Z: goes there before anything else, to several of them one after another.
//! way=FILE: one X,Y,Z or X Y Z per line, before via. One file per map, in order.
//!     With one file less than maps, stops on arrival in the last map.
//! straight=X,Y,Z in that file: keep walking towards the point without stopping on the way down.
//! dry=X,Y,Z in that file: goes there without stepping into anything that harms.
//! hop=X,Y,Z in that file: runs there from where one stands and jumps as soon as that is far enough, or
//!     where the floor ends.
//! use=X,Y,Z in that file: looks there and presses the use key.
//! pull=X,Y,Z in that file: the gravity gun gets the thing nearest to that, or lets go there of what it holds.
//! hunt=SECONDS in that file: shoots at gunships for so long, with `+weapon_rpg` and `shoots`.
//! push=X,Y,Z in that file: the gravity gun pushes away the thing nearest to that, or throws there what it
//!     holds.
//! clear=X,Y,Z in that file: keeps walking there like straight, and throws away ahead what lies in the way.
//! do=NUMBER in that file: goes to this thing and does with it what one would without a file.
//! rest=SECONDS, near=NAME,SECONDS in that file: waits, or walks around this person until they have not gone
//! farther for so long.
//! take=NAME in that file: goes to this thing, wherever it is by then.
//! bring=NAME,X,Y,Z in that file: the same, and carries it there until something takes it, with the gravity gun if
//! the player has that.
//! bait=X,Y,Z in that file: throws bait for antlions there. bait: squeezes it.
//! suit=CHARGE: the player wears it from the start, with so much charge.
//! near=NAME: does nothing in the first map but walk around this person, until they are gone or go no
//! farther.
//! patience=SECONDS: gives up after so long without any news, and not after 150: lifts can take longer.
//! seed=NUMBER: other random numbers.
//! shoots: the player shoots at the nearest enemy in sight with what the map has given, about as well as
//! people do, and strikes only when no round is left. What has to break and can only be seen is shot at, too.
//! With `+weapon_rpg` the player also hunts gunships, and fetches rockets from the crates of the map.
//! mortal: harm counts, unlike in all other walks. The player goes for medicine when hurt, and after a death on
//! from where something was reached last, as from a save. After three deaths there no harm is the end until something
//! else is reached.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::Instant;

use glam::{DVec2, DVec3, Vec2};
use headwater_files::Game;
use headwater_formats::bsp::{Entity, Map};
use headwater_game::{Event, Game as Logic, Id, Luggage};
use headwater_movement::{Body, Collision, Controls, Numbers, PLACEHOLDERS, Player};
use headwater_world::items;
use headwater_world::models::Models;
use headwater_world::pieces;
use headwater_world::placement::{self, View};
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;
use headwater_world::toughness::Toughness;

#[path = "common/camera.rs"]
mod camera;
#[path = "common/change.rs"]
mod change;
use camera::Camera;

/// How to look around: with strides of this length, and with leaps or without. Gaps that are hardly
/// wider than the player are only found with short strides, but those take long.
const LOOKS: [(f64, bool); 3] = [(16.0, false), (16.0, true), (8.0, true)];
/// Only the first of them for as long as something can still happen by itself, in seconds: the
/// longest chain of scenes on the first maps takes 80.
const WAIT: f64 = 85.0;
/// Seconds that the slowest lift needs, on `d1_town_02`, and a little more.
const LIFT: f64 = 35.0;
// From the pier to the beach and off the road in d2_coast_03 (way-coast.md, 3.1–2).
const DROP: f64 = 400.0;
/// Into deep water one may fall from any height.
const PLUNGE: f64 = 1500.0;
const MOST_NODES: usize = 400_000;
const MOST_IN_THE_AIR: usize = 2_000_000;
/// The middle of the player.
const NARROW_BODY: Body = Body {
    width: 8.0,
    height: 36.0,
};
/// Before a leap, in units, and how far down it may go: the water tower of `d1_town_02` is 178 below
/// the roof.
const RUN_UP: f64 = 32.0;
const LEAP_DROP: f64 = 200.0;
/// The eyes are at least so much higher at the top of a jump.
const HOP: f64 = 40.0;
/// Enemies that are nearer than this are struck, in units.
const TOO_NEAR: f64 = 90.0;
/// How whoever plays shoots, our choice and not a measurement: a new error of the aim comes with every fifth
/// of a second, up to so many degrees aside and up or down, so that from 460 units every second shot passes
/// somebody 32 wide. From farther away than the first number, where two of three would, nobody shoots.
const SHOOTS_FROM: f64 = 700.0;
const AIM_IS_OFF: f32 = 4.0;
/// Only rockets hurt a gunship, and nothing hurts a dropship. The light of the launcher shows where it points, so
/// it is held steadier, by this share. Nobody hunts them more often than this: some maps go on without that.
const GUNSHIP: &str = "npc_combinegunship";
const DROPSHIP: &str = "npc_combinedropship";
const LAUNCHER: &str = "weapon_rpg";
const ROCKETS_FROM: f64 = 4000.0;
const IS_STEADY: f32 = 0.25;
const HUNTS: u32 = 60;
/// Half a turn takes half a second, and nobody takes another gun more often than that, in seconds.
const TURNS: f32 = 3.6;
const CHANGES_GUN: f64 = 2.0;
/// Up to here pellets are better than a bullet, as for soldiers (`docs/behaviour/enemies.md`, 14.3).
const PELLETS_FROM: f64 = 350.0;
/// The same if there is something to do there.
const SHORT_DIVE: f64 = 300.0;
const GRAVITY_GUN: &str = "weapon_physcannon";
/// The gravity gun takes a ball out of it.
const BALLS: &str = "func_combine_ball_spawner";
/// From how far that takes things, from how near it tears off what hangs on something, and from how
/// near it pushes, a little less than it can.
const PULLS_FROM: f64 = 450.0;
const TAKES_FROM: f64 = 130.0;
const PUSHES_FROM: f64 = 120.0;
/// The body of the player moves no more than this, in kilograms.
const HEAVY: f64 = 180.0;
/// In open water one looks around with strides of this length.
const STROKE: f64 = 32.0;
/// How far one goes below water without a breath, in units: two seconds of air are left then.
const LONGEST_DIVE: f64 = 1200.0;
/// Whoever finds fewer places than this is caught somewhere.
const NARROW: usize = 30;
/// Without anything new for so long, in seconds, the walk is over. Barney talks for two minutes.
const PATIENCE: f64 = 150.0;

/// So near to the middle of a blade on a motor somebody who stands is in danger: 83 for the blade, 21 for
/// a corner of the player, and time to crouch.
const BLADE_REACH: f64 = 140.0;
/// Number of the switch that lets the car in the yard of `d1_town_01` fall.
const CAR_SWITCH: usize = 299;
/// What lies over the plug on `d2_prison_06`.
const PLUG_COVER: usize = 1121;
/// The cart of the mine in `d1_town_04`, and the lever at its lower end.
const MINE_CART: usize = 24;
const MINE_LEVER: usize = 449;
/// So near one stays to somebody whom one follows, in units.
const COMPANY: f64 = 100.0;

/// The health of the player, so that no blow is the end.
const PLENTY: f64 = 1000.0;

/// Something worth going to.
struct Goal {
    name: String,
    /// Its number in the map.
    entity: usize,
    kind: Kind,
    /// It can fall and be pushed about.
    is_loose: bool,
    min: DVec3,
    max: DVec3,
    is_done: bool,
    /// It was locked, or did nothing. That can change.
    is_locked: bool,
    /// Of triggers, which can have any shape.
    volume: Option<Collision>,
    /// The box of a trigger that waits for this thing. The player carries it there.
    wanted_in: Option<[DVec3; 2]>,
    /// How often the way there ended beside it.
    misses: u32,
    /// How often the use key did nothing there.
    vain: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Via,
    Exit,
    Trigger,
    Use,
    /// Only with something in the hands.
    Strike,
    /// Only with the gravity gun. The second one only if there is nothing else to do.
    Take,
    Push,
    /// Somewhere else.
    Carry,
    /// No goal, but good to stand on.
    Cart,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    Walk,
    Crouch,
    Jump,
    /// Into an opening that is too low to stand in.
    CrouchedJump,
    /// The same with the legs drawn up in the air.
    Tuck,
    Climb(DVec3),
    /// Off to the side before the end.
    ClimbAndJump(DVec3),
    /// Through deep water, and whether the eyes are below it at the end.
    Swim(bool),
    /// Out of it onto an edge in this direction.
    PullOut(DVec2),
    /// Over a gap, in this direction: runs up to the place and jumps there. In the air one may have to
    /// crouch.
    Leap(DVec2, bool),
}

/// Places near one, and how to get there.
type Ways = Vec<(DVec3, Way)>;

struct Node {
    feet: DVec3,
    from: usize,
    way: Way,
    /// The way below water since the last breath.
    dive: f64,
    /// From the start, a climb counts as many as it is long.
    strides: usize,
}

/// The landmark by which the player came, and the map that the exit has to lead to. Other exits are
/// passed by.
#[derive(Clone, Default)]
struct Neighbours {
    came_by: Option<String>,
    next: Option<String>,
}

impl Neighbours {
    fn are_wrong(&self, map: &str, landmark: &str) -> bool {
        let is_other = |next: &String| next != map;
        let is_back = |came_by: &String| came_by.eq_ignore_ascii_case(landmark);
        self.next.as_ref().is_some_and(is_other) || self.came_by.as_ref().is_some_and(is_back)
    }
}

struct Walk {
    prints_all: bool,
    camera: Option<Camera>,
    logic: Logic,
    player: Player,
    look: [f32; 2],
    time: f64,
    /// Steps that did not work.
    banned: HashSet<([i64; 3], [i64; 3])>,
    /// Whether the last thing that it tried to carry was light enough.
    could_lift: bool,
    /// How often each ladder was climbed up, or a step failed, since the last news.
    climbs: HashMap<([i64; 3], [i64; 3]), u32>,
    /// Where one can go from each place, for as long as no door and no wall changes. For each stride.
    known: [HashMap<[i64; 3], Ways>; LOOKS.len()],
    doors: Vec<(usize, [i64; 6])>,
    /// From here nothing could be reached when the doors were like this.
    nothing_at: Option<(DVec3, usize)>,
    /// Loose things that did not give way. One has to go around them.
    stubborn: HashSet<usize>,
    /// Entities that can open or close a way.
    barriers: HashSet<usize>,
    numbers: Numbers,
    neighbours: Neighbours,
    /// Things that something has happened to since the last look, and whether they were locked.
    told: HashMap<usize, bool>,
    /// Health that harm has taken, and how often that was the end.
    lost: f64,
    deaths: u32,
    fights: bool,
    /// With `shoots`.
    shooter: Option<Shooter>,
    /// The last way ended at the end of a ladder.
    has_climbed: bool,
    /// The middle of each blade on a motor.
    blades: Vec<DVec3>,
    /// What harms whoever is inside, and whether the next way leads around it.
    harms: Vec<[DVec3; 2]>,
    stays_dry: bool,
    /// Enemies that it is no use to strike, until this time.
    beyond: HashMap<Id, f64>,
    /// Where something was reached, to go on from there.
    quiet: Vec<DVec3>,
    /// How often the player has hunted a gunship.
    hunts: u32,
    /// Where the player looks with something before the gravity gun.
    carries: Option<f32>,
    /// With `mortal`.
    life: Option<Life>,
}

/// What it takes to go on after a death, and how often that has happened since it was saved.
struct Life {
    map: Rc<Map>,
    solids: Solids,
    saved: Vec<u8>,
    times: u32,
    /// What the player has gone to already, whether it was of use or not.
    seen: HashSet<Id>,
}

/// Where the gun points, how far beside its goal it is meant to, and until when nobody takes another one.
#[derive(Default)]
struct Shooter {
    look: [f32; 2],
    error: [f32; 2],
    changed: f64,
    random: u64,
    /// Whom the last shot was for, with the health and the rounds before it.
    shot: Option<(Id, f64, u32)>,
}

fn key(feet: DVec3, stride: f64) -> [i64; 3] {
    let cell = (feet / DVec3::new(stride, stride, 12.0)).round();
    [cell.x as i64, cell.y as i64, cell.z as i64]
}

/// From one place to another, whatever the stride.
fn step_of(from: DVec3, to: DVec3) -> ([i64; 3], [i64; 3]) {
    (key(from, LOOKS[2].0), key(to, LOOKS[2].0))
}

/// Where a step begins that does not work: a jump off a ladder does so from everywhere around it.
fn begin(feet: DVec3, way: Way) -> DVec3 {
    match way {
        Way::ClimbAndJump(ladder) => ladder,
        _ => feet,
    }
}

fn body(height: f64) -> Body {
    Body {
        width: PLACEHOLDERS.width,
        height,
    }
}

/// Moves until something is in the way, then along it. Returns the place.
fn slide(world: &Collision, body: Body, feet: DVec3, way: DVec3) -> DVec3 {
    let (mut feet, mut way) = (feet, way);
    for _ in 0..2 {
        let Some(hit) = world.sweep(body, feet, way) else {
            return feet + way;
        };
        let made = (hit.share - 0.04 / way.length().max(0.04)).max(0.0);
        feet += way * made;
        let rest = way * (1.0 - hit.share);
        way = rest - hit.normal * rest.dot(hit.normal);
    }
    feet
}

/// The floor below a place.
fn floor(world: &Collision, body: Body, feet: DVec3, depth: f64) -> Option<DVec3> {
    let way = -DVec3::Z * depth;
    let hit = world.sweep(body, feet, way)?;
    let is_flat = hit.normal.z > PLACEHOLDERS.steepest_floor.to_radians().cos();
    is_flat.then(|| feet + way * hit.share + DVec3::Z * 0.04)
}

fn is_beyond(player: &Player, edge: DVec3, aside: DVec2) -> bool {
    (player.feet() - edge).truncate().dot(aside) >= 0.0
}

/// Runs and jumps at the edge.
fn leaping(player: &Player, edge: DVec3, aside: DVec2, is_low: bool) -> Controls {
    Controls {
        crouch: is_low && !player.is_on_floor(),
        walk: [1.0, 0.0],
        look: [0.0, aside.to_angle().to_degrees() as f32],
        is_fast: true,
        jump: is_beyond(player, edge, aside) && player.is_on_floor(),
        ..Controls::default()
    }
}

/// Jumps where one stands and draws up the legs.
fn tucking(player: &Player, aside: DVec2) -> Controls {
    Controls {
        crouch: !player.is_on_floor(),
        walk: [1.0, 0.0],
        look: [0.0, aside.to_angle().to_degrees() as f32],
        jump: player.is_on_floor(),
        ..Controls::default()
    }
}

/// Where that ends, if it is higher than any other jump gets.
fn tuck(world: &Collision, numbers: Numbers, feet: DVec3, aside: DVec2) -> Option<DVec3> {
    let mut player = Player::new(numbers, feet);
    player.stop_flying(world);
    for _ in 0..10 {
        player.tick(&Controls::default(), world);
    }
    player.tick(&tucking(&player, aside), world);
    for _ in 0..200 {
        if player.is_on_floor() {
            let there = player.feet();
            return (there.z > feet.z + numbers.jump_height - 1.0).then_some(there);
        }
        player.tick(&tucking(&player, aside), world);
    }
    None
}

/// Where a leap ends, if there is room for it. Found out with the movement of the player itself.
fn leap(
    world: &Collision,
    numbers: Numbers,
    edge: DVec3,
    aside: DVec2,
    is_low: bool,
) -> Option<DVec3> {
    let tall = body(numbers.standing_height);
    let back = -(aside * RUN_UP).extend(0.0);
    let start = slide(world, tall, edge, back);
    let start =
        floor(world, tall, start, 2.0).filter(|start| start.distance(edge) > RUN_UP - 1.0)?;
    let mut player = Player::new(numbers, start);
    player.stop_flying(world);
    let mut is_in_the_air = false;
    for _ in 0..200 {
        player.tick(&leaping(&player, edge, aside, is_low), world);
        is_in_the_air |= is_beyond(&player, edge, aside) && !player.is_on_floor();
        if is_in_the_air && player.is_on_floor() {
            let there = player.feet();
            let is_across = (there - edge).truncate().dot(aside) > RUN_UP;
            return (is_across && there.z > edge.z - LEAP_DROP).then_some(there);
        }
    }
    None
}

/// How high the feet are at the surface, if one swims at this place.
fn swims_at(logic: &Logic, feet: DVec3) -> Option<f64> {
    let Numbers {
        wading_depth,
        crouched_eyes,
        dry_eyes,
        ..
    } = PLACEHOLDERS;
    let water = logic.water_at(feet + DVec3::Z)?;
    let left = wading_depth - (water.surface - feet.z);
    let small = body(PLACEHOLDERS.crouched_height);
    let down = DVec3::NEG_Z * (left + 1.0);
    let can_stand = left >= 0.0 && logic.world.sweep(small, feet, down).is_some();
    (!can_stand).then_some(water.surface - crouched_eyes + dry_eyes)
}

/// Where one ends up who goes down from a place: on a floor or at the surface of deep water.
fn landing(logic: &Logic, own: Body, from: DVec3, depth: f64) -> Option<DVec3> {
    let small = body(PLACEHOLDERS.crouched_height);
    let rises = |there: DVec3, top: f64| {
        slide(
            &logic.world,
            small,
            there,
            DVec3::Z * (top - there.z).max(0.0),
        )
    };
    if let Some(ground) = floor(&logic.world, own, from, depth) {
        return Some(swims_at(logic, ground).map_or(ground, |top| rises(ground, top)));
    }
    let depths = (0..(depth / 8.0) as u32).map(|n| from - DVec3::Z * f64::from(n) * 8.0);
    let below = depths
        .take_while(|there| logic.world.is_free(small, *there))
        .find_map(|there| {
            let there = there.with_z(swims_at(logic, there)?.min(there.z));
            logic.world.is_free(small, there).then_some(there)
        });
    below.or_else(|| {
        let ground = floor(&logic.world, own, from, PLUNGE)?;
        Some(rises(ground, swims_at(logic, ground)?))
    })
}

/// Every place one stroke away from somebody who swims, with `top` as in [`swims_at`].
fn strokes(logic: &Logic, feet: DVec3, top: f64, numbers: Numbers) -> Ways {
    let world = &logic.world;
    let small = body(PLACEHOLDERS.crouched_height);
    let sides = (0..8).map(|n| DVec2::from_angle(f64::from(n) * std::f64::consts::FRAC_PI_4));
    let sides: Vec<_> = sides.collect();
    let flat = sides.iter().map(|side| (*side * STROKE).extend(0.0));
    let all = flat.chain([DVec3::Z, DVec3::NEG_Z].map(|up| up * STROKE));
    let mut ways = Vec::new();
    for way in all {
        let mut there = slide(world, small, feet, way);
        there.z = there.z.min(top);
        if there.distance(feet) < 6.0 {
            continue;
        }
        if swims_at(logic, there).is_some() {
            ways.push((there, Way::Swim(there.z < top - 4.0)));
        } else if let Some(bank) = floor(world, small, there, PLACEHOLDERS.wading_depth) {
            ways.push((bank, Way::Swim(false)));
        }
    }
    climb(logic, feet, &mut ways);
    let at_top = feet.with_z(top);
    if feet.z < top - 12.0 || !world.is_free(small, at_top) {
        return ways;
    }
    let out = sides.into_iter().filter_map(|side| {
        let wall = world.sweep(small, at_top, (side * 28.0).extend(0.0))?;
        (wall.normal.z.abs() < 0.5).then_some(())?;
        let mut player = Player::new(numbers, at_top);
        for _ in 0..150 {
            player.water = logic.water_at(player.feet() + DVec3::Z);
            player.tick(&pulling_out(side), world);
            if player.is_on_floor() && !player.is_swimming() {
                return Some((player.feet(), Way::PullOut(side)));
            }
        }
        None
    });
    ways.extend(out);
    ways
}

/// Where one can go on the ladders beside a place: they can also pass it on their way.
fn climb(logic: &Logic, feet: DVec3, ways: &mut Ways) {
    for &[a, b] in &logic.world.ladders {
        // An inclined ladder can begin beyond reach of the point below its top.
        if a.z == b.z {
            continue;
        }
        let along = (feet.z - a.z) / (b.z - a.z);
        let near = a.lerp(b, along.clamp(0.0, 1.0));
        let is_beside = (near - feet).truncate().length() < 48.0
            && (near.z - feet.z).abs() < PLACEHOLDERS.step_height;
        for far in [a, b] {
            if is_beside && (far.z - near.z).abs() > 24.0 {
                climb_to(logic, feet, near, far, ways);
            }
        }
    }
}

fn climb_to(logic: &Logic, feet: DVec3, near: DVec3, far: DVec3, ways: &mut Ways) {
    let world = &logic.world;
    let tall = body(PLACEHOLDERS.standing_height);
    // Places to get off on the way. Off the upper end one gets without a jump.
    let exits = world.ladder_exits.iter().filter(|exit| {
        (**exit - near).truncate().length() < 80.0
            && exit.z > near.z.min(far.z) + 24.0
            && exit.z < near.z.max(far.z) - 24.0
            && (exit.z - feet.z).abs() > 24.0
    });
    ways.extend(exits.filter_map(|exit| {
        let there = floor(world, tall, *exit, 40.0)?;
        let is_free = world.is_free(tall, there);
        is_free.then_some((there, Way::ClimbAndJump(near)))
    }));
    // Or down into water.
    if let Some(top) = swims_at(logic, far).filter(|top| *top > far.z && *top < near.z - 24.0) {
        ways.push((far.with_z(top), Way::Climb(near)));
    }
    // Where one gets off is not known before; any floor near the end will do, but not behind a wall.
    let around = [36.0, 68.0].into_iter().flat_map(|far| {
        (0..16).map(move |n| DVec2::from_angle(f64::from(n) * std::f64::consts::FRAC_PI_8) * far)
    });
    ways.extend(around.filter_map(|aside| {
        let there = floor(world, tall, far + aside.extend(16.0), 40.0)?;
        let end = far + DVec3::Z * 16.0;
        let is_shut = world.sweep(NARROW_BODY, end, aside.extend(0.0)).is_some();
        (!is_shut && world.is_free(tall, there)).then_some((there, Way::Climb(near)))
    }));
}

fn pulling_out(side: DVec2) -> Controls {
    Controls {
        walk: [1.0, 0.0],
        up: 1.0,
        look: [0.0, side.to_angle().to_degrees() as f32],
        ..Controls::default()
    }
}

/// Every place one step away.
fn ways(logic: &Logic, feet: DVec3, numbers: Numbers, (stride, leaps): (f64, bool)) -> Ways {
    let world = &logic.world;
    let jump = numbers.jump_height;
    let tall = body(PLACEHOLDERS.standing_height);
    let small = body(PLACEHOLDERS.crouched_height);
    let tucks = (tall.height - small.height) / 2.0;
    let mut ways = Vec::new();
    let is_low = !world.is_free(tall, feet);
    for direction in 0..8 {
        let aside = DVec2::from_angle(f64::from(direction) * std::f64::consts::FRAC_PI_4);
        let aside = (aside * stride).extend(0.0);
        let try_from = |feet: DVec3, aside: DVec3, body: Body, height: f64| {
            let up = slide(world, body, feet, DVec3::Z * height);
            let over = slide(world, body, up, aside);
            let made = (over - feet).truncate().length();
            let there = landing(logic, body, over, height + DROP)?;
            let has_room = world.is_free(body, there) || swims_at(logic, there).is_some();
            (made > aside.length() / 2.0 && has_room).then_some(there)
        };
        // Nobody gets up under a low ceiling, not even through it.
        let try_way = |body: Body, height: f64| {
            let fits = body.height < tall.height || !is_low;
            fits.then(|| try_from(feet, aside, body, height)).flatten()
        };
        let step = PLACEHOLDERS.step_height - 1.0;
        // Lifting the body first makes strides under low ceilings too short to be noticed.
        let is_whole = |there: &DVec3| (there - feet).truncate().length() > stride - 0.1;
        let straight = try_way(tall, 0.0).filter(is_whole);
        // One stride can lead over several steps of steep stairs, and there may be a ceiling above.
        let bits = || (0..4).try_fold(feet, |feet, _| try_from(feet, aside / 4.0, tall, step));
        let bit_by_bit = || (!is_low).then(bits).flatten();
        // A part of a stride is only good if there is nothing better: it often ends where it began.
        let over = straight.or_else(|| try_way(tall, step));
        if let Some(there) = over.filter(is_whole).or_else(bit_by_bit).or(over) {
            ways.push((there, Way::Walk));
            // Half a stride up to a low opening is not all that can be done.
            if !is_whole(&there) {
                let below = try_way(small, 0.0).filter(is_whole);
                ways.extend(below.map(|there| (there, Way::Crouch)));
            }
        } else if let Some(there) = try_way(tall, jump - 0.5) {
            ways.push((there, Way::Jump));
        } else if let Some(there) = try_way(small, 0.0)
            .filter(is_whole)
            .or_else(|| try_way(small, step))
        {
            ways.push((there, Way::Crouch));
        } else if let Some(there) = try_way(small, jump - 0.5) {
            ways.push((there, Way::CrouchedJump));
        } else if !is_low
            && try_way(small, jump + tucks - 0.5).is_some()
            && let Some(there) = tuck(world, numbers, feet, aside.truncate())
        {
            ways.push((there, Way::Tuck));
        }
        // The floor ends here.
        if leaps
            && is_whole(&slide(world, tall, feet, aside))
            && floor(world, tall, feet + aside, numbers.step_height).is_none()
        {
            let aside = aside.truncate().normalize();
            let there = [false, true].into_iter().find_map(|is_low| {
                let there = leap(world, numbers, feet, aside, is_low)?;
                Some((there, Way::Leap(aside, is_low)))
            });
            ways.extend(there);
        }
    }
    climb(logic, feet, &mut ways);
    ways
}

/// Whether whoever stands there stands on something that drives.
fn is_carried(logic: &Logic, goals: &[Goal], feet: DVec3) -> bool {
    let tall = body(PLACEHOLDERS.standing_height);
    let below = logic.world.sweep(tall, feet, DVec3::NEG_Z * 2.0);
    let below = below.and_then(|hit| logic.entity_of(hit.mover?));
    let mut carts = goals.iter().filter(|goal| goal.kind == Kind::Cart);
    carts.any(|cart| Some(cart.entity) == below)
}

/// All places that can be reached, and the nearest goal among them with its place.
fn search(
    logic: &Logic,
    start: DVec3,
    goals: &[Goal],
    numbers: Numbers,
    (look, blades, harms): ((f64, bool), &[DVec3], &[[DVec3; 2]]),
    known: &mut HashMap<[i64; 3], Ways>,
    banned: &HashSet<([i64; 3], [i64; 3])>,
) -> (Vec<Node>, Option<(usize, usize)>) {
    // On a long road look towards the next point first. Keep the same steps and their costs.
    let target = match goals {
        [goal] if goal.kind == Kind::Via => Some(goal.min.midpoint(goal.max)),
        _ => None,
    };
    let on_foot = |feet| key(feet, look.0);
    let in_water = |feet: DVec3, is_below: bool| {
        let [x, y, z] = (feet / STROKE).round().to_array();
        // No place on foot has such a number. Only at the surface one gets out.
        let kind = if is_below { 1 << 40 } else { 1 << 41 };
        [x as i64 + kind, y as i64, z as i64]
    };
    let place = |feet, way| match way {
        Way::Swim(is_below) => in_water(feet, is_below),
        _ => on_foot(feet),
    };
    let world = &logic.world;
    let is_by_ladder = |place: DVec3| {
        let mut ladders = world.ladders.iter();
        ladders.any(|[a, _]| (*a - place).truncate().length() < 48.0)
    };
    let is_armed = logic.weapon().is_some();
    let mut nodes = vec![Node {
        feet: start,
        from: 0,
        way: Way::Walk,
        dive: 0.0,
        strides: 0,
    }];
    let mut seen = HashMap::from([(on_foot(start), 0.0)]);
    let mut queue = VecDeque::from([0]);
    // Climbs and edges, by the strides after which one is there: nobody takes a ladder to get a little
    // aside.
    let mut later: BTreeMap<usize, Vec<Node>> = BTreeMap::new();
    let (mut usable, mut movable, mut rides) = (None, None, false);
    let has_gun = logic.kit.weapons.contains_key(GRAVITY_GUN);
    loop {
        let next = queue.front().map(|number| nodes[*number].strides);
        if let Some(entry) = later.first_entry()
            && next.is_none_or(|next| target.is_none() && *entry.key() <= next)
        {
            for node in entry.remove() {
                let cell = place(node.feet, node.way);
                if seen
                    .get(&cell)
                    .is_none_or(|before| node.dive + 100.0 < *before)
                {
                    seen.insert(cell, node.dive);
                    queue.push_back(nodes.len());
                    nodes.push(node);
                }
            }
            continue;
        }
        let Some(number) = queue.pop_front() else {
            break;
        };
        let feet = nodes[number].feet;
        let is_open = |(_, goal): &(usize, &Goal)| !goal.is_done && goal.is_reached(world, feet);
        for (goal, Goal { kind, .. }) in goals.iter().enumerate().filter(is_open) {
            match kind {
                Kind::Strike if !is_armed => {}
                Kind::Take | Kind::Push if !has_gun => {}
                Kind::Push => movable = movable.or(Some((goal, number))),
                // There has to be air for the work and for the way back.
                Kind::Strike | Kind::Use | Kind::Carry if nodes[number].dive > SHORT_DIVE => {}
                // The button of a lift or a cart is pressed by whoever stands in it.
                Kind::Use
                    if usable.is_some_and(|(own, _)| own == goal)
                        && !rides
                        && is_carried(logic, goals, feet) =>
                {
                    (usable, rides) = (Some((goal, number)), true);
                }
                Kind::Strike | Kind::Use | Kind::Carry | Kind::Take => {
                    usable = usable.or(Some((goal, number)));
                }
                _ => return (nodes, Some((goal, number))),
            }
        }
        // An unreachable point should cost a local detour, not a search of the whole coast.
        if target.is_some() && nodes.len() > 6000 {
            break;
        }
        if nodes.len() > MOST_NODES {
            println!("the map is too large to look at all of it");
            break;
        }
        let ways = known
            .entry(place(feet, nodes[number].way))
            .or_insert_with(|| {
                swims_at(logic, feet).map_or_else(
                    || ways(logic, feet, numbers, look),
                    |top| strokes(logic, feet, top, numbers),
                )
            });
        let dive = nodes[number].dive;
        for &(to, way) in &*ways {
            // Below a blade one creeps.
            let is_below =
                |place: DVec3| blades.iter().any(|own| place.distance(*own) < BLADE_REACH);
            let way = match way {
                Way::Walk | Way::Crouch if is_below(to) || is_below(feet) => Way::Crouch,
                _ if is_below(to) => continue,
                _ => way,
            };
            let dive = if way == Way::Swim(true) {
                dive + to.distance(feet)
            } else {
                0.0
            };
            // Whoever has more air left can still get farther from there.
            let cell = place(to, way);
            let is_new = seen.get(&cell).is_none_or(|before| dive + 100.0 < *before);
            let own = body(PLACEHOLDERS.standing_height);
            let half = DVec3::new(own.width / 2.0, own.width / 2.0, 0.0);
            let is_harmed = harms
                .iter()
                .any(|[min, max]| (to + half).cmpgt(*min).all() && (to - half).cmplt(*max).all());
            if is_harmed {
                continue;
            }
            let is_banned = [feet, begin(feet, way)]
                .into_iter()
                .any(|from| banned.contains(&step_of(from, to)));
            if dive < LONGEST_DIVE && is_new && !is_banned {
                let more = match way {
                    Way::Climb(_) | Way::ClimbAndJump(_) => {
                        ((to.z - feet.z).abs() / look.0) as usize
                    }
                    Way::Swim(_) | Way::PullOut(_) => 0,
                    // Whoever wants to fall beside a ladder is caught by it.
                    _ if feet.z - to.z > 64.0 && is_by_ladder(to) => 100,
                    // On the edge of something one falls easily.
                    _ if floor(world, NARROW_BODY, to, PLACEHOLDERS.step_height).is_none() => 6,
                    _ => 0,
                };
                let strides = nodes[number].strides + 1 + more;
                let node = Node {
                    feet: to,
                    from: number,
                    way,
                    dive,
                    strides,
                };
                if more > 0 || target.is_some() {
                    let left = target.map_or(0.0, |goal| goal.distance(to) / look.0);
                    let priority = strides.saturating_add((2.0 * left) as usize);
                    later.entry(priority).or_default().push(node);
                    continue;
                }
                seen.insert(cell, dive);
                queue.push_back(nodes.len());
                nodes.push(node);
            }
        }
    }
    (nodes, usable.or(movable))
}

impl Walk {
    fn step(&mut self, mut controls: Controls, is_using: bool) {
        if !is_using && let Some(mut shooter) = self.shooter.take() {
            controls = self.shoot(&mut shooter, controls);
            self.shooter = Some(shooter);
        }
        if self.carries.is_some() && !self.logic.is_holding() {
            println!("{:7.1} s  lost at {:.0}", self.time, self.player.feet());
            self.carries = None;
        }
        if let Some(before) = &mut self.carries {
            // It is lost if one turns around faster than it can follow. One still goes where one wants to.
            let turn = (controls.look[1] - *before + 180.0).rem_euclid(360.0) - 180.0;
            let rest = turn - turn.clamp(-2.0, 2.0);
            let way = Vec2::from_angle(rest.to_radians()).rotate(Vec2::from(controls.walk));
            controls.walk = way.to_array();
            controls.look[1] -= rest;
            *before = controls.look[1];
        }
        if let Some(jump) = self.logic.tick(&mut self.player, &controls, is_using) {
            println!("{:7.1} s  carried to {:.0}", self.time, self.player.feet());
            self.look = jump.look.unwrap_or(self.look);
        }
        for note in std::mem::take(&mut self.logic.notes) {
            let Some((_, signal)) = note.split_once(" -> ") else {
                // People who did not get where the story needs them.
                if note.contains(" is put ") || note.contains("temporary stand-in") {
                    println!("{:7.1} s  {note}", self.time);
                }
                continue;
            };
            let signal = signal.split('(').next().unwrap_or_default();
            if self.prints_all
                || [".open", ".unlock", ".lock"]
                    .iter()
                    .any(|end| signal.ends_with(end))
            {
                println!("{:7.1} s  {note}", self.time);
            }
        }
        let is_wrong =
            |exit: &headwater_game::Exit| self.neighbours.are_wrong(&exit.map, &exit.landmark);
        if let Some(exit) = self.logic.exit.take_if(|exit| is_wrong(exit)) {
            println!("{:7.1} s  not to {}", self.time, exit.map);
        }
        let (body, feet) = (self.player.body(), self.player.feet());
        assert!(!self.player.is_flying(), "nobody asked for wings");
        assert!(
            self.player.is_seated() || self.logic.world.is_free(body, feet),
            "inside of something at {feet}"
        );
        self.time += 0.01;
        if self.life.is_none() {
            // Signals of the map can change it too.
            self.logic.kit.health = PLENTY;
        }
        let mut lost = 0.0;
        for (id, event) in self.logic.events() {
            if let Some(there) = self.logic.whereabouts(*id) {
                *self.told.entry(there.entity).or_default() |= *event == Event::Refused;
            }
            match event {
                Event::Took { class, amount, .. } => {
                    println!("{:7.1} s  takes {amount} of {class}", self.time);
                }
                // It leaves one point, and that comes back.
                Event::Hurt(blow) if blow.kind == headwater_game::harm::POISON => {
                    println!("{:7.1} s  is poisoned", self.time);
                }
                Event::Hurt(blow) => {
                    lost += blow.amount;
                    let by = self.logic.whereabouts(blow.by).map(|there| there.entity);
                    println!("{:7.1} s  loses {:.0} to {by:?}", self.time, blow.amount);
                }
                _ => {}
            }
        }
        if let Some(camera) = &mut self.camera {
            let [pitch, yaw] = self.look;
            let eyes = View {
                position: self.player.eyes().as_vec3(),
                angles: [pitch, yaw, 0.0],
            };
            camera.look(&self.logic, self.time, &eyes);
        }
        self.lost += lost;
        if self.logic.is_dead() {
            self.begin_again();
        } else if self.life.is_none() && lost >= 100.0 {
            // Whoever dies goes on from the last quiet place, only that the map does not begin anew.
            let feet = self.quiet.pop().unwrap_or(feet);
            self.player.teleport(feet, DVec3::ZERO, &self.logic.world);
            self.deaths += 1;
            println!("{:7.1} s  dies, goes on from {feet:.0}", self.time);
        }
    }

    /// Saves the game, but not when the next blow could be the end.
    fn keep(&mut self) {
        let life = self.life.as_mut();
        if life.is_some() {
            self.logic.kit.health = self.logic.kit.health.min(100.0);
        }
        let is_well = self.logic.kit.health >= 50.0;
        let Some(life) = life.filter(|life| is_well || life.saved.is_empty()) else {
            return;
        };
        // Not everything can be saved at any time. Then the last one stays.
        if let Ok(saved) = self.logic.save(&self.player) {
            (life.saved, life.times) = (saved, 0);
        }
    }

    /// Goes to the things that lie near. What crates and enemies leave is no goal of the map.
    fn gather(&mut self) {
        while let Some(life) = &self.life {
            let (feet, entities) = (self.player.feet(), &self.logic.map().entities);
            let is_new = |own: &headwater_game::Placed| {
                let class = entities.get(own.entity).map(Entity::class);
                let is_item =
                    class.is_some_and(|class| items::is_item(&String::from_utf8_lossy(class)));
                let way = own.origin - feet;
                is_item
                    && !life.seen.contains(&own.id)
                    && way.length() < 160.0
                    && way.z.abs() < 40.0
            };
            let near = self.logic.placed(1.0).filter(is_new);
            let near = near.map(|own| (own.id, own.origin));
            let near = near.min_by(|a, b| a.1.distance(feet).total_cmp(&b.1.distance(feet)));
            let Some((id, there)) = near else {
                return;
            };
            self.life.as_mut().map(|life| life.seen.insert(id));
            if self
                .logic
                .world
                .is_open(self.player.eyes(), there + DVec3::Z * 4.0)
            {
                self.go_straight([there.x, there.y], 8.0);
            }
        }
    }

    fn begin_again(&mut self) {
        self.deaths += 1;
        let life = self.life.as_mut().expect("nobody else can die");
        life.times += 1;
        life.seen.clear();
        let (timing, arms) = (
            std::mem::take(&mut self.logic.timing),
            self.logic.arms.clone(),
        );
        println!("{:7.1} s  dies with {:?}", self.time, self.logic.kit);
        (self.logic, self.player) = Logic::restore(
            life.map.clone(),
            life.solids.clone(),
            timing,
            arms,
            &life.saved,
        )
        .unwrap();
        self.logic.is_traced = true;
        if life.times > 3 {
            println!("{:7.1} s  gets help, or there is no end", self.time);
            self.logic.kit.health = PLENTY;
        }
        self.carries = None;
        let feet = self.player.feet();
        println!("{:7.1} s  goes on from {feet:.0}", self.time);
    }

    fn rest(&mut self, seconds: f64) {
        for _ in 0..(seconds * 100.0) as usize {
            self.fight();
            let look = self.look;
            self.step(
                Controls {
                    // Nobody drowns while waiting.
                    up: f32::from(self.player.is_swimming()),
                    look,
                    ..Controls::default()
                },
                false,
            );
        }
    }

    /// Goes where one sees somebody and looks at them: scenes can wait for that.
    fn visit(&mut self, person: usize, nodes: &[Node]) {
        let Some(head) = self.logic.placed(1.0).find(|thing| thing.entity == person) else {
            return;
        };
        let head = head.origin + DVec3::Z * PLACEHOLDERS.standing_eyes;
        let eyes = |feet: DVec3| feet + DVec3::Z * PLACEHOLDERS.standing_eyes;
        let node = self.logic.without_people(|logic| {
            nodes.iter().position(|node| {
                let eyes = eyes(node.feet);
                eyes.distance(head) < 500.0 && logic.world.is_open(eyes, head)
            })
        });
        let Some(node) = node else {
            return;
        };
        self.follow(nodes, node);
        self.look_at(head);
    }

    /// Goes to a place, whatever is on the way.
    fn visit_place(&mut self, place: DVec3) -> bool {
        let goal = Goal {
            kind: Kind::Via,
            ..Goal::within(place, 4.0)
        };
        self.nothing_at = None;
        for _ in 0..30 {
            if self.logic.exit.is_some() || goal.is_reached(&self.logic.world, self.player.feet()) {
                return true;
            }
            if self.player.is_on_ladder() {
                self.let_go();
            }
            let (nodes, found) = self.explore(std::slice::from_ref(&goal), LOOKS.len());
            let Some((_, node)) = found else {
                if let Some(near) = nodes
                    .iter()
                    .min_by(|a, b| a.feet.distance(place).total_cmp(&b.feet.distance(place)))
                {
                    println!(
                        "closest to {place:.0}: {:.0} in {} places",
                        near.feet,
                        nodes.len()
                    );
                }
                return false;
            };
            self.follow(&nodes, node);
        }
        false
    }

    /// Walks around somebody, and does nothing else.
    fn stay_near(&mut self, name: &str, patience: f64) {
        // Some come from a template.
        self.rest(1.0);
        let (mut last, mut since) = (DVec3::INFINITY, self.time);
        for turn in 0.. {
            // He guards the longest of his places for more than two minutes.
            if self.logic.exit.is_some() || self.time - since > patience {
                break;
            }
            let person = self.logic.find(name).into_iter().next();
            let Some(there) = person.and_then(|person| self.logic.whereabouts(person)) else {
                println!("{:7.1} s  {name} is gone, last at {last:.0}", self.time);
                return;
            };
            let [min, max] = there.bounds;
            let feet = min.midpoint(max).with_z(min.z);
            if feet.distance(last) > COMPANY {
                (last, since) = (feet, self.time);
            }
            let own = self.player.feet();
            let is_beside = feet.distance(own) < 2.0 * COMPANY
                && (feet.z - own.z).abs() < PLACEHOLDERS.step_height
                && self
                    .logic
                    .world
                    .is_open(self.player.eyes(), min.midpoint(max));
            if is_beside {
                // Always somewhere else, a third of a circle and a little farther.
                let aside = DVec2::from_angle(f64::from(turn) * 2.4) * COMPANY;
                self.go_straight((feet.truncate() + aside).to_array(), 16.0);
                if self.player.feet().distance(own) < 1.0 {
                    // Nobody stays on a narrow stone, and in the way of everybody.
                    self.wriggle();
                }
                self.rest(1.0);
                continue;
            }
            let goal = Goal::within(feet, COMPANY / 2.0);
            // Whoever was out of reach may have come nearer.
            self.nothing_at = None;
            if let (nodes, Some((_, node))) = self.explore(&[goal], 2) {
                self.follow(&nodes, node);
            } else {
                self.banned.clear();
                self.climbs.clear();
                self.shift();
            }
            self.rest(0.2);
        }
        println!("{:7.1} s  {name} stays at {last:.0}", self.time);
    }

    /// Goes a little aside. All strides are counted from the player, and narrow ways can lie between
    /// them.
    fn shift(&mut self) {
        self.look[1] += 80.0;
        let aside = Controls {
            walk: [1.0, 0.0],
            look: self.look,
            ..Controls::default()
        };
        (0..10).for_each(|_| self.step(aside, false));
        self.known.iter_mut().for_each(HashMap::clear);
    }

    /// Where doors and walls are now.
    fn find_doors(&self) -> Vec<(usize, [i64; 6])> {
        let placed = self.logic.placed(1.0);
        let placed = placed.filter(|thing| self.barriers.contains(&thing.entity));
        let round = |v: DVec3, scale: f64| (v * scale).round().to_array().map(|v| v as i64);
        placed
            .map(|thing| {
                let [x, y, z] = round(thing.origin, 1.0);
                let [a, b, c] = round(thing.turn * DVec3::X, 50.0);
                (thing.entity, [x, y, z, a, b, c])
            })
            .collect()
    }

    /// Looks for the nearest goal that can be reached: its number, and the node where one is there.
    /// What needs a key comes last: many doors are only for show.
    /// `looks`: how many of [`LOOKS`] are worth it.
    fn explore(&mut self, goals: &[Goal], looks: usize) -> (Vec<Node>, Option<(usize, usize)>) {
        let doors = self.find_doors();
        let place = self.player.feet();
        if doors != self.doors {
            self.doors = doors;
            self.known.iter_mut().for_each(HashMap::clear);
        } else if let Some((at, before)) = self.nothing_at
            && at.distance(place) < 1.0
            && before >= looks
            && !goals.is_empty()
        {
            return (Vec::new(), None);
        }
        self.nothing_at = None;
        let mut found = self.look_around(goals, looks);
        if found.1.is_none() && !self.stubborn.is_empty() {
            // Perhaps they do from another side.
            self.stubborn.clear();
            self.known.iter_mut().for_each(HashMap::clear);
            found = self.look_around(goals, looks);
        }
        if found.1.is_none() && looks == LOOKS.len() {
            // Or they are there to stand on.
            self.stubborn.extend(self.logic.yielding());
            self.known.iter_mut().for_each(HashMap::clear);
            let above = self.look_around(goals, looks);
            if above.1.is_some() {
                return above;
            }
            self.stubborn.clear();
            self.known.iter_mut().for_each(HashMap::clear);
        }
        if found.1.is_none() {
            self.nothing_at = Some((place, looks));
        }
        found
    }

    /// Jumps off a ladder: nothing leads on from there.
    fn let_go(&mut self) {
        self.look = [0.0, self.look[1] + 180.0];
        for step in 0..100 {
            let controls = Controls {
                walk: [f32::from(step < 20), 0.0],
                look: self.look,
                jump: self.player.is_on_ladder(),
                ..Controls::default()
            };
            self.step(controls, false);
        }
    }

    /// Tries to get out of a place that is too narrow for whole strides: crawls, then jumps with the legs drawn up.
    fn wriggle(&mut self) {
        for turn in 0..32 {
            let look = [0.0, turn as f32 * 67.5];
            let tucks = turn >= 16;
            for step in 0..if tucks { 90 } else { 40 } {
                let controls = Controls {
                    walk: [1.0, 0.0],
                    look,
                    crouch: !tucks || !self.player.is_on_floor(),
                    jump: step < 5,
                    ..Controls::default()
                };
                self.step(controls, false);
            }
        }
    }

    fn look_around(&mut self, goals: &[Goal], looks: usize) -> (Vec<Node>, Option<(usize, usize)>) {
        // The way leads through what gives way.
        let mut yielding = self.logic.yielding();
        yielding.retain(|mover| !self.stubborn.contains(mover));
        yielding
            .iter()
            .for_each(|n| self.logic.world.set_solid(*n, false));
        let start = self.player.feet();
        let (known, banned, numbers) = (&mut self.known, &self.banned, self.numbers);
        let blades = &self.blades;
        let harms = &self.harms[..if self.stays_dry { self.harms.len() } else { 0 }];
        // They let the player pass after a while.
        let found = self.logic.without_people(|logic| {
            let (mut found, mut pushed) = ((Vec::new(), None), None);
            for (look, known) in LOOKS.into_iter().zip(known).take(looks) {
                found = search(
                    logic,
                    start,
                    goals,
                    numbers,
                    (look, blades, harms),
                    known,
                    banned,
                );
                match found.1 {
                    // Heavy things are only in the way if no leap leads on either.
                    Some((goal, _)) if goals[goal].kind == Kind::Push => {
                        let push = found.1.take();
                        if looks == LOOKS.len() && pushed.is_none() {
                            pushed = Some((std::mem::take(&mut found.0), push));
                        }
                    }
                    Some(_) => return found,
                    None => {}
                }
            }
            pushed.unwrap_or(found)
        });
        yielding
            .iter()
            .for_each(|n| self.logic.world.set_solid(*n, true));
        found
    }

    /// What the player presses against now is stubborn.
    fn learn(&mut self) {
        let (body, feet) = (self.player.body(), self.player.feet());
        let touches = self.logic.world.touches(body, feet, 2.0);
        let yielding = self.logic.yielding();
        let touched = touches.iter().map(|touch| touch.mover);
        self.stubborn
            .extend(touched.filter(|mover| yielding.contains(mover)));
        self.known.iter_mut().for_each(HashMap::clear);
    }

    /// That step does not work.
    fn ban(&mut self, from: &Node, to: &Node) {
        if self.prints_all {
            let feet = self.player.feet();
            let [a, b] = [from.feet, to.feet];
            println!(
                "{:7.1} s  stuck at {feet:.0}: {:?} from {a:.0} to {b:.0}",
                self.time, to.way
            );
        }
        self.banned.insert(step_of(from.feet, to.feet));
        // It works from nowhere else either.
        let from = begin(from.feet, to.way);
        let count = self.climbs.entry(step_of(from, to.feet)).or_default();
        *count += 1;
        if *count > 2 {
            self.banned.insert(step_of(from, to.feet));
        }
    }

    /// Waits at the surface until there is enough air for a dive.
    fn breathe(&mut self) {
        let up = Controls {
            up: 1.0,
            look: self.look,
            ..Controls::default()
        };
        for _ in 0..1500 {
            if self.logic.air() > 0.99 {
                return;
            }
            self.step(up, false);
        }
    }

    /// Swims straight to a place near by. Returns `false` if it is not reached.
    fn stroke(&mut self, there: DVec3) -> bool {
        for _ in 0..250 {
            self.fight();
            let way = there - self.player.feet();
            let aside = way.truncate();
            // At the surface the engine decides about the height.
            if aside.length() < 6.0 && way.z.abs() < 8.0 {
                return true;
            }
            if aside.length() > 1.0 {
                self.look[1] = aside.to_angle().to_degrees() as f32;
            }
            let pitch = -way.z.atan2(aside.length()).to_degrees() as f32;
            let is_swimming = self.player.is_swimming();
            self.look[0] = if is_swimming {
                pitch.clamp(-85.0, 85.0)
            } else {
                0.0
            };
            let controls = Controls {
                walk: [1.0, 0.0],
                // Lets go of a ladder.
                jump: self.player.is_on_ladder(),
                look: self.look,
                ..Controls::default()
            };
            self.step(controls, false);
        }
        false
    }

    /// Goes along a path that `explore` found. Returns `false` if it got stuck.
    fn follow(&mut self, nodes: &[Node], goal: usize) -> bool {
        let mut path = vec![goal];
        while path[path.len() - 1] != 0 {
            path.push(nodes[path[path.len() - 1]].from);
        }
        path.reverse();
        for pair in path.windows(2) {
            let (from, to) = (&nodes[pair[0]], &nodes[pair[1]]);
            if let Way::Leap(aside, is_low) = to.way {
                if !self.leap(from.feet, (aside, is_low), to.feet) {
                    self.ban(from, to);
                    return false;
                }
                continue;
            }
            if to.way == Way::Tuck {
                let aside = (to.feet - self.player.feet()).truncate();
                let is_up = |walk: &Self| walk.player.feet().z > to.feet.z - 4.0;
                for _ in 0..200 {
                    if self.player.is_on_floor() && is_up(self) {
                        break;
                    }
                    let controls = tucking(&self.player, aside);
                    self.look = controls.look;
                    self.step(controls, false);
                }
                if !is_up(self) {
                    self.ban(from, to);
                    return false;
                }
                continue;
            }
            if from.dive == 0.0 && to.dive > 0.0 {
                self.breathe();
            }
            if let Way::PullOut(side) = to.way {
                for _ in 0..200 {
                    self.step(pulling_out(side), false);
                    if self.player.is_on_floor() && !self.player.is_swimming() {
                        break;
                    }
                }
                let feet = self.player.feet();
                if feet.distance(to.feet) > 24.0 {
                    // Out is out, also a little farther along the edge.
                    if (feet.z - to.feet.z).abs() > 24.0 {
                        self.ban(from, to);
                    }
                    return self.player.is_on_floor();
                }
                continue;
            }
            if matches!(to.way, Way::Swim(_)) {
                if !self.stroke(to.feet) {
                    self.ban(from, to);
                    return false;
                }
                continue;
            }
            let climbs = matches!(to.way, Way::Climb(_) | Way::ClimbAndJump(_));
            // People take a second to give way.
            let mut patience: i32 = match to.way {
                Way::Climb(_) => 3000,
                Way::ClimbAndJump(_) => 1000,
                _ => 250,
            };
            loop {
                self.fight();
                // Whoever has jumped into deep water swims the rest.
                if self.player.is_swimming() && !climbs {
                    if self.stroke(to.feet) {
                        break;
                    }
                    self.ban(from, to);
                    return false;
                }
                let feet = self.player.feet();
                let aside = (to.feet - feet).truncate();
                let is_there = if climbs {
                    // A ladder can also end below water.
                    let is_wet = self.logic.is_wet(feet + DVec3::Z);
                    let is_off = self.player.is_on_floor() || self.player.is_swimming() || is_wet;
                    is_off && (to.feet.z - feet.z).abs() < 24.0
                } else {
                    aside.length() < 2.0 && (to.feet.z - feet.z).abs() < 24.0
                };
                if is_there {
                    break;
                }
                patience -= 1;
                if patience < 0 {
                    self.learn();
                    self.ban(from, to);
                    return false;
                }
                let towards = match to.way {
                    Way::Climb(ladder) | Way::ClimbAndJump(ladder) => (ladder - feet).truncate(),
                    _ => aside,
                };
                let pitch = match to.way {
                    Way::Climb(ladder) | Way::ClimbAndJump(ladder) if to.feet.z < ladder.z => 60.0,
                    Way::Climb(_) | Way::ClimbAndJump(_) => -40.0,
                    // Not onto a ladder that is only passed: neither up from its foot nor down.
                    _ => {
                        let is_low = |[a, b]: &[DVec3; 2]| {
                            let middle = a.midpoint(*b);
                            (middle - feet).truncate().length() < 60.0 && feet.z < middle.z
                        };
                        let is_low = self.logic.world.ladders.iter().any(is_low);
                        if is_low { 30.0 } else { 0.0 }
                    }
                };
                // On a ladder one looks where one wants to get off.
                let ahead = if climbs && self.player.is_on_ladder() {
                    aside
                } else {
                    towards
                };
                self.look = [pitch, ahead.to_angle().to_degrees() as f32];
                let controls = Controls {
                    walk: [(aside.length() / 4.0).min(1.0) as f32, 0.0],
                    look: self.look,
                    crouch: [from.way, to.way]
                        .iter()
                        .any(|way| matches!(way, Way::Crouch | Way::CrouchedJump)),
                    jump: if climbs {
                        matches!(to.way, Way::ClimbAndJump(_))
                            && self.player.is_on_ladder()
                            && (feet.z - to.feet.z).abs() < 8.0
                    } else {
                        // Or off a ladder that it has caught in passing.
                        self.player.is_on_ladder()
                            // Or up a bank that is too steep to walk.
                            || (matches!(to.way, Way::Jump | Way::CrouchedJump) || patience < 150)
                                && self.player.is_on_floor()
                                && feet.z < to.feet.z - 4.0
                    },
                    ..Controls::default()
                };
                let before = self.player.feet();
                self.step(controls, false);
                if climbs && before.distance(self.player.feet()) < 0.01 {
                    patience -= 9;
                }
                if before.distance(self.player.feet()) > 50.0 {
                    // Carried away, the rest of the path means nothing.
                    return true;
                }
            }
            if climbs {
                self.has_climbed = true;
                // The way looks different from above and from below. Not up and down for ever.
                let step = step_of(from.feet, to.feet);
                if to.feet.z > from.feet.z {
                    let count = self.climbs.entry(step).or_default();
                    *count += 1;
                    if *count > 3 {
                        self.banned.insert(step);
                    }
                }
                return true;
            }
        }
        true
    }

    /// Returns `false` if it ends somewhere else than it should.
    fn leap(&mut self, edge: DVec3, (aside, is_low): (DVec2, bool), there: DVec3) -> bool {
        let start = edge - (aside * RUN_UP).extend(0.0);
        for _ in 0..200 {
            let way = (start - self.player.feet()).truncate();
            self.look = [0.0, way.to_angle().to_degrees() as f32];
            let controls = Controls {
                walk: [(way.length() / 8.0).min(1.0) as f32, 0.0],
                look: self.look,
                ..Controls::default()
            };
            self.step(controls, false);
        }
        let mut is_in_the_air = false;
        for _ in 0..200 {
            let controls = leaping(&self.player, edge, aside, is_low);
            self.look = controls.look;
            self.step(controls, false);
            is_in_the_air |= is_beyond(&self.player, edge, aside) && !self.player.is_on_floor();
            if is_in_the_air && self.player.is_on_floor() {
                break;
            }
        }
        self.player.feet().distance(there) < 24.0
    }

    /// From something too narrow for a run-up to something that no stride leads to.
    fn hop(&mut self, there: DVec3) -> bool {
        let tall = body(PLACEHOLDERS.standing_height);
        let gravity = PLACEHOLDERS.gravity;
        let mut has_jumped = false;
        let mut pace = (0.0, false);
        for step in 0..300 {
            let feet = self.player.feet();
            let way = (there - feet).truncate();
            let is_on_floor = self.player.is_on_floor();
            if has_jumped && is_on_floor {
                break;
            }
            let ahead = feet + (way.normalize_or_zero() * 8.0).extend(0.0);
            let is_at_edge = floor(&self.logic.world, tall, ahead, 20.0).is_none();
            let is_below = there.z - feet.z > PLACEHOLDERS.step_height && way.length() < 40.0;
            // As long as the way up takes, and the way down to there.
            let falls = (PLACEHOLDERS.jump_height - (there.z - feet.z)).max(1.0);
            let time =
                (2.0 * PLACEHOLDERS.jump_height / gravity).sqrt() + (2.0 * falls / gravity).sqrt();
            let speed = way.length() / time;
            let now = self.player.velocity().truncate().length();
            // Something light can be in the way.
            let is_ready = now >= speed || step > 50 && now < 20.0;
            let is_fast = speed > PLACEHOLDERS.walk_speed;
            let most = if is_fast {
                PLACEHOLDERS.run_speed
            } else {
                PLACEHOLDERS.walk_speed
            };
            if !has_jumped {
                self.look = [0.0, way.to_angle().to_degrees() as f32];
                pace = ((speed / most).min(1.0) as f32, is_fast);
            }
            let controls = Controls {
                walk: [if has_jumped { pace.0 } else { 1.0 }, 0.0],
                look: self.look,
                is_fast: !has_jumped || pace.1,
                jump: is_on_floor && (is_at_edge || is_below || is_ready),
                // Drawn up legs take the speed, so only shortly before they are needed.
                crouch: !is_on_floor && self.player.velocity().z < 40.0,
                ..Controls::default()
            };
            if controls.jump {
                has_jumped = true;
                let fast = self.player.velocity().length();
                println!("{:7.1} s  jumps at {feet:.0}, {fast:.0} fast", self.time);
            }
            self.step(controls, false);
        }
        if !has_jumped {
            let down = self
                .logic
                .world
                .sweep(tall, self.player.feet(), DVec3::NEG_Z * 4.0);
            let normal = down.map(|hit| hit.normal);
            println!(
                "{:7.1} s  no jump, the floor looks to {normal:.2?}",
                self.time
            );
        }
        self.player.feet().distance(there) < 32.0
    }

    /// What keeps the player from a goal: goes there without any weight and tells where feet cannot
    /// follow, or what is closed.
    fn obstacle(&self, goal: &Goal, walked: &[Node], names: &[String]) -> String {
        let world = &self.logic.world;
        let small = body(PLACEHOLDERS.crouched_height);
        let mut nodes: Vec<(DVec3, usize)> = walked.iter().map(|node| (node.feet, 0)).collect();
        let first = nodes.len();
        // Larger steps than on foot: outside there is a lot of air.
        let cell = |feet: DVec3| key(feet / 2.0, LOOKS[0].0);
        let mut seen: HashSet<_> = nodes.iter().map(|(feet, _)| cell(*feet)).collect();
        let mut closed: BTreeMap<usize, usize> = BTreeMap::new();
        let mut number = 0;
        while number < nodes.len() && nodes.len() < MOST_IN_THE_AIR {
            let feet = nodes[number].0;
            if goal.is_reached(world, feet) {
                let mut path = vec![number];
                while path[path.len() - 1] >= first {
                    path.push(nodes[path[path.len() - 1]].1);
                }
                path.reverse();
                let from = nodes[path[0]].0;
                // The first place on the way where one could stand again.
                let next = path[1..].iter().find_map(|number| {
                    let there = floor(world, small, nodes[*number].0, 24.0)?;
                    (there.distance(from) > 24.0).then_some(there)
                });
                return format!(
                    "free, but feet cannot go on from {from:.0}; the next floor: {:.0}",
                    next.unwrap_or_default()
                );
            }
            for way in [DVec3::X, DVec3::Y, DVec3::Z]
                .into_iter()
                .flat_map(|axis| [axis, -axis])
            {
                let way = way * DVec3::new(LOOKS[0].0, LOOKS[0].0, 12.0) * 2.0;
                let there = slide(world, small, feet, way);
                if let Some(mover) = world.sweep(small, feet, way).and_then(|hit| hit.mover) {
                    *closed.entry(mover).or_default() += 1;
                }
                if (there - feet).length() > 6.0 && seen.insert(cell(there)) {
                    nodes.push((there, number));
                }
            }
            number += 1;
        }
        if number < nodes.len() {
            return format!("no way through the first {MOST_IN_THE_AIR} places in the air");
        }
        let closed = closed.keys().map(|mover| names[*mover].as_str());
        format!(
            "closed after {} places, beside: {}",
            nodes.len(),
            closed.collect::<Vec<_>>().join(", ")
        )
    }

    /// Whoever stands beside the places that can be reached.
    fn people_in_the_way(&self, nodes: &[Node], map: &Map) -> Vec<String> {
        let is_beside = |person: &DVec3| {
            let is_near = |node: &Node| {
                let way = node.feet - *person;
                way.truncate().length() < 48.0 && way.z.abs() < 40.0
            };
            nodes.iter().any(is_near)
        };
        let placed = self.logic.placed(1.0);
        let people = placed.filter(|thing| map.entities.get(thing.entity).is_some_and(is_person));
        let people = people.filter(|thing| is_beside(&thing.origin));
        let people = people.map(|thing| {
            let text = |key| {
                String::from_utf8_lossy(map.entities[thing.entity].get(key).unwrap_or_default())
            };
            let (class, name) = (text("classname"), text("targetname"));
            format!("{class} #{} {name} at {:.0}", thing.entity, thing.origin)
        });
        people.collect()
    }

    /// Looks at the middle of something and presses the key. Returns whether that was all.
    /// Where a thing is now, `None` if it is gone.
    fn bounds(&self, entity: usize) -> Option<[DVec3; 2]> {
        let (id, _) = self.logic.things().find(|(_, other)| *other == entity)?;
        Some(self.logic.whereabouts(id)?.bounds)
    }

    /// Strikes until it breaks, and goes after it: blows push light things away.
    fn strike(&mut self, goal: &Goal) -> bool {
        // Rounds would soon be gone.
        self.logic.wants.slot = Some(0);
        self.rest(0.1);
        self.logic.wants.attack = true;
        self.rest(1.5);
        let mut struck = BTreeMap::new();
        for step in 0..300 {
            let Some([min, max]) = self.bounds(goal.entity) else {
                println!("{:7.1} s  broken", self.time);
                return true;
            };
            let eyes = self.player.eyes();
            let near = eyes.clamp(min, max);
            // The middle of a long board may be out of reach, and nothing may be at the nearest corner
            // of the box around a slanting one.
            let middle = near + (min.midpoint(max) - near) * f64::from(step / 60 % 4) / 3.0;
            self.look_at(middle);
            let is_far = near.distance(eyes) > 40.0 || !struck.contains_key(&Some(goal.entity));
            let controls = Controls {
                walk: [f32::from(is_far), 0.0],
                look: self.look,
                ..Controls::default()
            };
            self.logic.wants.attack = true;
            self.step(controls, false);
            for (_, event) in self.logic.events() {
                if let Event::Struck(strike) = event {
                    let entity = strike.thing.map(|(_, entity)| entity);
                    *struck.entry(entity).or_insert(0) += 1;
                }
            }
        }
        // Panes that break cell by cell only have holes by then.
        let mut panes = self.logic.panes();
        let has_holes = panes.any(|(entity, ..)| entity == goal.entity);
        let what = if has_holes {
            "has holes"
        } else {
            "does not break"
        };
        println!("{:7.1} s  it {what}, struck: {struck:?}", self.time);
        has_holes
    }

    /// Takes something with the gravity gun and throws it away, or pushes it a few times.
    fn use_gun(&mut self, goal: &Goal) -> bool {
        self.draw_gun();
        let mut was_held = false;
        for step in 0..400 {
            let Some([min, max]) = self.bounds(goal.entity) else {
                // It broke, or something else came of it.
                was_held = true;
                break;
            };
            let eyes = self.player.eyes();
            self.look_at(if goal.kind == Kind::Take {
                min.midpoint(max)
            } else {
                eyes.clamp(min, max)
            });
            let holds = self.logic.is_holding();
            was_held |= holds;
            if holds || goal.kind == Kind::Push {
                self.logic.wants.attack = step % 100 == 50;
            } else if was_held {
                break;
            } else {
                self.logic.wants.attack2 = true;
            }
            let look = self.look;
            let still = Controls {
                look,
                ..Controls::default()
            };
            self.step(still, false);
        }
        // Back to what one strikes with.
        self.logic.wants.swap = true;
        self.rest(1.0);
        if goal.kind == Kind::Take {
            println!("{:7.1} s  taken: {was_held}", self.time);
        }
        was_held
    }

    fn draw_gun(&mut self) {
        let now = self.logic.weapon();
        if !now.is_some_and(|(own, _)| own.class == GRAVITY_GUN) {
            self.logic.wants.swap = true;
            self.rest(1.0);
        }
    }

    /// The loose thing nearest to a point, if there is one beside it, and its middle.
    fn nearest(&self, aim: DVec3, map: &Map) -> Option<(Id, DVec3)> {
        let things = self.logic.things().filter_map(|(id, entity)| {
            let class = map.entities.get(entity)?.class();
            let is_one = class.starts_with(b"prop_physics") || class == b"func_physbox";
            let [min, max] = self.logic.whereabouts(id).filter(|_| is_one)?.bounds;
            Some((id, min.midpoint(max)))
        });
        let nearest = things.min_by(|a, b| a.1.distance(aim).total_cmp(&b.1.distance(aim)));
        nearest.filter(|(_, middle)| middle.distance(aim) < 100.0)
    }

    /// With the gravity gun gets the thing at this point, or lets go there of what it holds.
    fn pull(&mut self, aim: DVec3, thing: Option<Id>) {
        self.draw_gun();
        let held = self.logic.is_holding();
        let middle = |walk: &Self| {
            let [min, max] = walk.logic.whereabouts(thing?)?.bounds;
            Some(min.midpoint(max))
        };
        for step in 0..300 {
            if self.logic.is_holding() != held {
                break;
            }
            let seen = middle(self).filter(|_| !held);
            self.look_at(seen.unwrap_or(aim));
            // What is held needs a moment to get there.
            self.logic.wants.attack2 = !held || step > 200;
            let still = Controls {
                look: self.look,
                ..Controls::default()
            };
            self.step(still, false);
        }
        let there = middle(self).map(|there| there.round());
        let holds = self.logic.is_holding();
        self.carries = holds.then_some(self.look[1]);
        println!("{:7.1} s  holds: {holds}, {there:?}", self.time);
    }

    /// Goes to a thing with this name that lies loose somewhere, and carries it to a place.
    fn bring(&mut self, name: &str, there: DVec3) -> bool {
        // Whatever lies around it can be in the way: that is blown away before the next try.
        for _ in 0..4 {
            let thing = self.logic.find(name).first().copied();
            let thing = thing.and_then(|thing| self.logic.whereabouts(thing));
            let Some(thing) = thing else {
                return false;
            };
            let [min, max] = thing.bounds;
            let goal = Goal {
                entity: thing.entity,
                kind: Kind::Use,
                min,
                max,
                ..Goal::within(there, 0.0)
            };
            // Right beside it: what lies at the feet is hidden by itself.
            let beside = Goal {
                kind: Kind::Via,
                ..Goal::within(min.midpoint(max), 24.0)
            };
            self.nothing_at = None;
            let (nodes, found) = self.explore(&[beside], LOOKS.len());
            let Some((_, node)) = found else {
                return false;
            };
            self.follow(&nodes, node);
            if self.carry(&goal, [there - 4.0, there + 4.0]) {
                // The hands can also have lost it on the way.
                let own = self.origin(thing.entity);
                if own.is_some_and(|own| own.distance(there) < 32.0) {
                    return true;
                }
                continue;
            }
            if self.could_lift || !self.logic.kit.weapons.contains_key(GRAVITY_GUN) {
                return false;
            }
            let look = Controls {
                look: self.look,
                ..Controls::default()
            };
            for step in 0..200 {
                self.logic.wants.attack = step < 5;
                self.step(look, false);
            }
        }
        false
    }

    /// Lifts what is before the eyes with the gravity gun, if the player has one.
    fn lift_with_gun(&mut self) -> bool {
        if !self.logic.kit.weapons.contains_key(GRAVITY_GUN) {
            return false;
        }
        let look = Controls {
            look: self.look,
            ..Controls::default()
        };
        self.take_out(GRAVITY_GUN);
        for _ in 0..200 {
            self.logic.wants.attack2 = !self.logic.is_holding();
            self.step(look, false);
        }
        self.logic.is_holding()
    }

    /// Takes a thing and holds it where somebody waits for it. Returns whether it is there then.
    fn carry(&mut self, thing: &Goal, [min, max]: [DVec3; 2]) -> bool {
        let press = |walk: &mut Self| {
            let look = Controls {
                look: walk.look,
                ..Controls::default()
            };
            walk.step(look, true);
            walk.step(look, false);
        };
        self.look_at(thing.min.midpoint(thing.max));
        press(self);
        self.could_lift = self.logic.is_holding() || self.lift_with_gun();
        if !self.could_lift {
            println!("{:7.1} s  it cannot be lifted", self.time);
            return false;
        }
        let there = Goal {
            name: String::new(),
            kind: Kind::Use,
            is_loose: false,
            min,
            max,
            wanted_in: None,
            volume: None,
            ..*thing
        };
        if let (nodes, Some((_, node))) = self.explore(&[there], LOOKS.len()) {
            self.follow(&nodes, node);
        }
        for step in 0..300 {
            if !self.logic.is_holding() {
                println!("{:7.1} s  it is there", self.time);
                return true;
            }
            self.look_at(min.midpoint(max));
            let look = Controls {
                look: self.look,
                // The arms are not always long enough from there.
                walk: [f32::from(u8::from(step >= 100)), 0.0],
                ..Controls::default()
            };
            self.step(look, false);
        }
        press(self);
        println!("{:7.1} s  nobody wants it there", self.time);
        false
    }

    /// The best gun for this distance that has rounds left: its number and class.
    fn gun_for(&self, far: f64) -> Option<(usize, &str)> {
        let own = self.logic.own_weapons().into_iter();
        let guns = own.filter_map(|number| {
            let weapon = &self.logic.arms.weapons[number];
            let kind = weapon.script.ammo[0].as_ref()?;
            weapon.script.clip?;
            let kit = &self.logic.kit;
            let is_empty = kit.weapons[&weapon.class] == 0;
            let has_none = kit.ammo.get(kind).is_none_or(|left| *left == 0);
            (!is_empty || !has_none).then_some((number, weapon))
        });
        let best = guns.max_by_key(|(_, weapon)| {
            let has_pellets = weapon.class == "weapon_shotgun";
            (has_pellets == (far < PELLETS_FROM), weapon.script.weight)
        });
        best.map(|(number, weapon)| (number, &weapon.class[..]))
    }

    /// Points the gun at the nearest enemy in sight and fires. The player goes on the same way meanwhile.
    fn shoot(&mut self, own: &mut Shooter, mut controls: Controls) -> Controls {
        let rounds = self.logic.weapon().and_then(|(_, rounds)| rounds);
        if let Some((id, health, before)) = own.shot.take()
            && rounds.is_some_and(|rounds| rounds < before)
        {
            let hits = self.logic.health_left(id).unwrap_or_default() < health;
            println!("{:7.1} s  shoots: {hits}", self.time);
        }
        let eyes = self.player.eyes();
        let foes = self.logic.enemies();
        let foes = foes.filter(|own| ![GUNSHIP, DROPSHIP].contains(&own.1));
        let foes = foes.filter_map(|(id, ..)| {
            let [min, max] = self.logic.whereabouts(id)?.bounds;
            let chest = min.midpoint(max);
            Some((chest.distance(eyes), id, chest))
        });
        let seen = foes
            .filter(|(far, _, chest)| *far < SHOOTS_FROM && self.logic.world.is_open(eyes, *chest));
        let nearest = seen.min_by(|a, b| a.0.total_cmp(&b.0));
        let is_busy = self.player.is_on_ladder() || self.player.is_swimming();
        let goal = nearest.filter(|_| !is_busy).and_then(|(far, id, chest)| {
            let (gun, class) = self.gun_for(far)?;
            Some((id, chest, gun, class.to_owned()))
        });
        let goal = goal.or_else(|| self.ship_to_shoot().filter(|_| !is_busy));
        let Some((id, chest, gun, class)) = goal else {
            own.look = controls.look;
            self.logic.wants.reload = true;
            return controls;
        };
        let held = self.logic.weapon().map(|(own, _)| own.class.clone());
        if held.as_ref() != Some(&class) && self.time >= own.changed {
            if self
                .logic
                .choice()
                .is_some_and(|choice| choice.weapon == gun)
            {
                self.logic.wants.attack = true;
                own.changed = self.time + CHANGES_GUN;
            } else {
                self.logic.wants.scroll = 1;
            }
            return controls;
        }
        if ((self.time * 100.0).round() as u64).is_multiple_of(20) {
            own.error = [0; 2].map(|_| {
                // The numbers of the game stay as they are.
                own.random ^= own.random << 13;
                own.random ^= own.random >> 7;
                own.random ^= own.random << 17;
                ((own.random >> 40) as f32 / (1 << 23) as f32 - 1.0) * AIM_IS_OFF
            });
        }
        let way = chest - eyes;
        let pitch = -way.z.atan2(way.truncate().length()).to_degrees() as f32;
        let yaw = way.truncate().to_angle().to_degrees() as f32;
        let turn = |now: f32, goal: f32| {
            let left = (goal - now + 180.0).rem_euclid(360.0) - 180.0;
            (now + left.clamp(-TURNS, TURNS), left.abs() <= TURNS)
        };
        let steady = if class == LAUNCHER { IS_STEADY } else { 1.0 };
        let (pitch, is_level) = turn(own.look[0], pitch + own.error[0] * steady);
        let (yaw, is_ahead) = turn(own.look[1], yaw + own.error[1] * steady);
        own.look = [pitch, yaw];
        self.logic.wants.attack = is_level && is_ahead;
        own.shot = self
            .logic
            .health_left(id)
            .zip(rounds)
            .map(|(health, rounds)| (id, health, rounds));
        let aside = f64::from(controls.look[1] - yaw).to_radians();
        let walk = DVec2::from_angle(aside).rotate(DVec2::from(controls.walk.map(f64::from)));
        controls.walk = [walk.x as f32, walk.y as f32];
        controls.look = own.look;
        controls
    }

    /// Strikes at the nearest enemy, as long as one is near. Whoever holds the player is, too.
    fn fight(&mut self) {
        let shoots = self.shooter.is_some() && self.gun_for(0.0).is_some();
        if self.logic.weapon().is_none() || self.fights || shoots {
            return;
        }
        self.fights = true;
        let mut blows = BTreeMap::new();
        loop {
            let eyes = self.player.eyes();
            let foes = self.logic.enemies().map(|(id, _, feet, body)| {
                let low = feet + DVec3::Z * 4.0;
                let high = feet + DVec3::Z * (body.height - 4.0).max(4.0);
                (id, eyes.clamp(low.min(high), high))
            });
            let near = foes.filter(|(id, there)| {
                there.distance(eyes) < TOO_NEAR
                    && self.beyond.get(id).is_none_or(|until| *until < self.time)
                    && self.logic.world.is_open(eyes, *there)
            });
            let near = near.min_by(|a, b| a.1.distance(eyes).total_cmp(&b.1.distance(eyes)));
            let Some((id, there)) = near else {
                break;
            };
            // Some hang too high.
            let count = blows.entry(id).or_insert(0);
            *count += 1;
            if *count > 300 {
                self.beyond.insert(id, self.time + 20.0);
                continue;
            }
            self.look_at(there);
            // The key for it only opens the choice, and a blow confirms that.
            let has_club = self
                .logic
                .weapon()
                .is_some_and(|(own, _)| own.class == "weapon_crowbar");
            if !has_club && *count % 100 == 1 {
                self.logic.wants.slot = Some(0);
            } else {
                self.logic.wants.attack = true;
            }
            let is_far = there.distance(eyes) > 40.0 && !self.player.is_on_ladder();
            let controls = Controls {
                walk: [f32::from(is_far), 0.0],
                look: self.look,
                up: f32::from(self.player.is_swimming()),
                ..Controls::default()
            };
            self.step(controls, false);
        }
        self.fights = false;
    }

    /// Takes this weapon into the hands.
    fn take_out(&mut self, class: &str) -> bool {
        for _ in 0..40 {
            let is_it = |own: &str| own == class;
            if self
                .logic
                .weapon()
                .is_some_and(|(own, _)| is_it(&own.class))
            {
                return true;
            }
            let choice = self.logic.choice();
            if choice.is_some_and(|own| is_it(&self.logic.arms.weapons[own.weapon].class)) {
                self.logic.wants.attack = true;
            } else {
                self.logic.wants.scroll = 1;
            }
            self.rest(0.3);
        }
        false
    }

    /// Has bait in the hand if the player owns any. Returns whether it is there, and can be used.
    fn take_bait(&mut self) -> bool {
        // Friends are near, and nobody strikes at them.
        let fights = std::mem::replace(&mut self.fights, true);
        let is_there = self.take_out("weapon_bugbait");
        // An open choice of a weapon lets nothing be done with it.
        self.rest(3.5);
        self.fights = fights;
        is_there
    }

    /// Squeezes the bait. Returns whether that was heard.
    fn squeeze(&mut self) -> bool {
        let shooter = self.shooter.take();
        let mut is_heard = false;
        if self.take_bait() {
            for step in 0..100 {
                self.logic.wants.attack2 = step < 20;
                let look = self.look;
                let still = Controls {
                    look,
                    ..Controls::default()
                };
                self.step(still, false);
                let mut events = self.logic.events().iter();
                is_heard |= events.any(|(_, event)| {
                    matches!(event, Event::Plays(name) if name == "Weapon_Bugbait.Splat")
                });
            }
        }
        self.shooter = shooter;
        is_heard
    }

    /// Throws bait higher and higher until some comes down there. Returns how near it came.
    fn toss(&mut self, there: DVec3) -> f64 {
        let shooter = self.shooter.take();
        let mut best = f64::INFINITY;
        if self.take_bait() {
            self.look_at(there);
            let level = self.look[0];
            for up in 0..10 {
                self.look[0] = (level + 10.0 - 5.0 * up as f32).clamp(-80.0, 80.0);
                let look = self.look;
                let still = Controls {
                    look,
                    ..Controls::default()
                };
                let mut nearest = f64::INFINITY;
                for step in 0..400 {
                    self.logic.wants.attack = step < 30;
                    self.step(still, false);
                    for id in self.logic.find(items::BAIT) {
                        let own = self.logic.whereabouts(id).map(|own| own.bounds[0]);
                        nearest = nearest.min(own.map_or(f64::INFINITY, |own| own.distance(there)));
                    }
                }
                best = best.min(nearest);
                if best < 100.0 {
                    break;
                }
            }
        }
        self.shooter = shooter;
        best
    }

    /// The plug of the last field of `d2_prison_06` is in a room behind it, and nobody sees it from this side:
    /// a grenade through the door of that room frees it. Returns whether one was thrown.
    fn throw_over_field(&mut self, nodes: &[Node]) -> bool {
        const FROM: DVec3 = DVec3::new(1080.0, -3290.0, -240.0);
        const DOOR: DVec3 = DVec3::new(985.0, -3050.0, -180.0);
        let node = nodes
            .iter()
            .position(|node| node.feet.distance(FROM) < 40.0);
        let Some(node) = node.filter(|_| self.bounds(PLUG_COVER).is_some()) else {
            return false;
        };
        self.follow(nodes, node);
        self.go_straight([FROM.x, FROM.y], 8.0);
        let shooter = self.shooter.take();
        let is_thrown = self.take_out("weapon_frag");
        // Until it is in the hand.
        self.rest(1.5);
        self.look_at(DOOR);
        self.logic.wants.attack = is_thrown;
        let mut bursts = Vec::new();
        for _ in 0..500 {
            self.rest(0.01);
            let places = self
                .logic
                .events()
                .iter()
                .filter_map(|(_, event)| match event {
                    Event::Exploded { place, .. } => Some(place.round()),
                    _ => None,
                });
            bursts.extend(places);
        }
        self.shooter = shooter;
        let is_free = self.bounds(PLUG_COVER).is_none();
        println!(
            "{:7.1} s  throws a grenade over the field, explosions at {bursts:?}, the plug is free: {is_free}",
            self.time
        );
        is_thrown
    }

    /// Shoots at something that has to break, if the player can see it from somewhere but not get there. At each
    /// only once. Returns whether there was one.
    fn shoot_from_afar(&mut self, goals: &mut [Goal], nodes: &[Node]) -> bool {
        let Some((_, class)) = self.gun_for(SHOOTS_FROM) else {
            return false;
        };
        let class = class.to_owned();
        let left = |goal: &Goal| goal.kind == Kind::Strike && !goal.is_done && goal.min.is_finite();
        let eyes = DVec3::Z * PLACEHOLDERS.standing_eyes;
        let seen = goals.iter_mut().filter(|goal| left(goal)).find_map(|goal| {
            let middle = goal.min.midpoint(goal.max);
            let node = nodes.iter().position(|node| {
                let from = node.feet + eyes;
                // It can lie in a hole of a wall.
                let half = (goal.max - goal.min).max_element() / 2.0;
                let front = middle + (from - middle).clamp_length_max(half + 1.0);
                from.distance(middle) < SHOOTS_FROM && self.logic.world.is_open(from, front)
            })?;
            Some((goal, middle, node))
        });
        let Some((goal, middle, node)) = seen else {
            return false;
        };
        goal.is_done = true;
        self.follow(nodes, node);
        // Nobody turns the gun elsewhere meanwhile.
        let shooter = self.shooter.take();
        self.take_out(&class);
        let mut struck = BTreeMap::new();
        for _ in 0..100 {
            if self.bounds(goal.entity).is_none() {
                break;
            }
            self.look_at(middle);
            self.logic.wants.attack = true;
            self.rest(0.01);
            for (_, event) in self.logic.events() {
                if let Event::Struck(strike) = event {
                    let entity = strike.thing.map(|(_, entity)| entity);
                    *struck.entry(entity).or_insert(0) += 1;
                }
            }
            self.rest(0.14);
        }
        self.shooter = shooter;
        let is_broken = self.bounds(goal.entity).is_none();
        println!(
            "{:7.1} s  shoots from afar at {}, broken: {is_broken}, struck: {struck:?}",
            self.time, goal.name
        );
        true
    }

    fn look_at(&mut self, there: DVec3) {
        let way = there - self.player.eyes();
        let pitch = -way.z.atan2(way.truncate().length());
        self.look = [
            pitch.to_degrees() as f32,
            way.truncate().to_angle().to_degrees() as f32,
        ];
    }

    fn press(&mut self, goal: &Goal) -> bool {
        match goal.kind {
            Kind::Strike => return self.strike(goal),
            Kind::Take | Kind::Push => return self.use_gun(goal),
            _ => {}
        }
        if let Some(there) = goal.wanted_in {
            return self.carry(goal, there);
        }
        let middle = goal.min.midpoint(goal.max);
        self.look_at(middle);
        self.use_ahead();
        // The street lever of `d1_town_03` is only free for whoever stands right before it.
        if self.told.get(&goal.entity) == Some(&true) {
            self.told.clear();
            for _ in 0..50 {
                self.look_at(middle);
                let nearer = Controls {
                    walk: [1.0, 0.0],
                    look: self.look,
                    ..Controls::default()
                };
                self.step(nearer, false);
            }
            self.use_ahead();
        }
        // It may be over the edge of something: then again in a jump.
        for step in 0..60 {
            if self.told.contains_key(&goal.entity) || goal.kind != Kind::Use {
                break;
            }
            self.look_at(middle);
            let controls = Controls {
                walk: [f32::from(step < 25), 0.0],
                look: self.look,
                jump: step == 0,
                ..Controls::default()
            };
            self.step(controls, step % 4 == 2);
        }
        true
    }
}

/// Gunships, with `+weapon_rpg`.
impl Walk {
    /// The nearest one in sight: which, where, and the launcher for it.
    fn ship_to_shoot(&self) -> Option<(Id, DVec3, usize, String)> {
        let eyes = self.player.eyes();
        let ships = self.logic.enemies().filter(|own| own.1 == GUNSHIP);
        let ships = ships.filter_map(|(id, ..)| {
            let [min, max] = self.logic.whereabouts(id)?.bounds;
            Some((id, min.midpoint(max)))
        });
        let far = |place: DVec3| place.distance(eyes);
        let seen = ships.filter(|(_, place)| {
            far(*place) < ROCKETS_FROM && self.logic.world.is_open(eyes, *place)
        });
        let (id, place) = seen.min_by(|a, b| far(a.1).total_cmp(&far(b.1)))?;
        Some((id, place, self.launcher()?, LAUNCHER.to_owned()))
    }

    /// Its number, if the player has it and rockets for it.
    fn launcher(&self) -> Option<usize> {
        let kit = &self.logic.kit;
        let has_any = kit.ammo.get("rpg_round").is_some_and(|left| *left > 0);
        let weapons = &self.logic.arms.weapons;
        let mut own = self.logic.own_weapons().into_iter();
        own.find(|number| has_any && weapons[*number].class == LAUNCHER)
    }

    /// Fetches rockets if none are left, and goes where a gunship is in sight. Returns `false` if there is nothing
    /// to hunt, or no way to do that.
    fn hunt_ship(&mut self, crates: &[usize]) -> bool {
        let ship = self.logic.enemies().find(|own| own.1 == GUNSHIP);
        let has_launcher = self.logic.kit.weapons.contains_key(LAUNCHER);
        let Some((ship, ..)) = ship.filter(|_| has_launcher && self.hunts < HUNTS) else {
            return false;
        };
        if self.shooter.is_none() {
            return false;
        }
        self.hunts += 1;
        let (nodes, _) = self.explore(&[], 1);
        let own = self.player.feet();
        if self.launcher().is_none() {
            let far = |node: &Node, there: DVec3| node.feet.distance(there);
            let crates = crates.iter().filter_map(|number| self.origin(*number));
            let near = crates.filter_map(|there| {
                let node = (0..nodes.len())
                    .min_by(|a, b| far(&nodes[*a], there).total_cmp(&far(&nodes[*b], there)))?;
                (far(&nodes[node], there) < 64.0).then_some((node, there))
            });
            let Some((node, there)) = near.min_by(|a, b| {
                let far = |own: &(usize, DVec3)| own.1.distance(self.player.feet());
                far(a).total_cmp(&far(b))
            }) else {
                return false;
            };
            self.follow(&nodes, node);
            self.look_at(there + DVec3::Z * 8.0);
            self.use_ahead();
            self.rest(1.5);
            let has_some = self.launcher().is_some();
            println!("{:7.1} s  fetches rockets: {has_some}", self.time);
            return has_some;
        }
        let Some([min, max]) = self.logic.whereabouts(ship).map(|there| there.bounds) else {
            return false;
        };
        let ship = min.midpoint(max);
        let eyes = |node: &Node| node.feet + DVec3::Z * PLACEHOLDERS.standing_eyes;
        let sees = |node: &Node| {
            eyes(node).distance(ship) < ROCKETS_FROM && self.logic.world.is_open(eyes(node), ship)
        };
        let seen = nodes.iter().enumerate().filter(|(_, node)| sees(node));
        let far = |node: &Node| node.feet.distance(own);
        let nearest = seen.min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
        if let Some((node, _)) = nearest {
            self.follow(&nodes, node);
        }
        self.rest(4.0);
        true
    }
}

/// The see-saw of `d1_canals_02`: `docs/behaviour/map-physics.md`, 3.5, step by step.
impl Walk {
    fn origin(&self, entity: usize) -> Option<DVec3> {
        let mut placed = self.logic.placed(1.0);
        Some(placed.find(|thing| thing.entity == entity)?.origin)
    }

    /// Straight ahead until this near to a place. Returns `false` if something is in the way.
    fn go_straight(&mut self, [x, y]: [f64; 2], near: f64) -> bool {
        let mut still = 0;
        for _ in 0..600 {
            let way = (DVec3::new(x, y, 0.0) - self.player.feet()).truncate();
            if way.length() < near {
                return true;
            }
            let is_still = self.player.velocity().truncate().length() < 5.0;
            still = if is_still { still + 1 } else { 0 };
            self.look[1] = way.to_angle().to_degrees() as f32;
            let controls = Controls {
                walk: [(way.length() / 10.0).min(1.0) as f32, 0.0],
                look: self.look,
                // Perhaps it is only too low.
                crouch: still > 20 || self.player.is_crouched(),
                ..Controls::default()
            };
            self.step(controls, false);
        }
        false
    }

    fn use_ahead(&mut self) {
        for is_using in [true, false] {
            let controls = Controls {
                look: self.look,
                ..Controls::default()
            };
            self.step(controls, is_using);
        }
    }

    /// Lifts a block, carries it along a way and puts it down with this look.
    /// Blocks on the floor of the pit, the nearest to where the way up begins first. Those that came along
    /// from the map before have other numbers than those of the map.
    fn blocks_in_the_pit(&self) -> Vec<usize> {
        let things = self.logic.things().map(|(_, entity)| entity);
        let there = things.filter_map(|entity| Some((self.origin(entity)?, entity)));
        // Not what lies below the plank.
        let there = there.filter(|(place, _)| {
            (-735.0..-715.0).contains(&place.z) && !(2920.0..3060.0).contains(&place.x)
        });
        let far = |place: DVec3| (place.truncate() - DVec2::new(3100.0, -2385.0)).length();
        let mut there: Vec<_> = there.collect();
        there.sort_by(|a, b| far(a.0).total_cmp(&far(b.0)));
        there.into_iter().map(|(_, entity)| entity).collect()
    }

    fn put_block(&mut self, block: usize, way: &[[f64; 2]], look: [f32; 2]) -> bool {
        let Some(place) = self.origin(block) else {
            return false;
        };
        self.go_straight([place.x, place.y], 45.0);
        self.look_at(self.origin(block).unwrap_or(place));
        self.use_ahead();
        let is_held = self.logic.is_holding();
        self.look[0] = 0.0;
        let is_there = way.iter().all(|place| self.go_straight(*place, 6.0));
        self.look = look;
        self.rest(0.8);
        if self.logic.is_holding() {
            self.use_ahead();
        }
        self.rest(2.0);
        is_held && is_there
    }

    /// Returns whether the player got out of the pit.
    fn play_see_saw(&mut self) -> bool {
        println!("{:7.1} s  plays the see-saw from memory", self.time);
        const LOW_END: [f64; 2] = [3008.0, -2385.0];
        const BESIDE: [f64; 2] = [3100.0, -2385.0];
        const BEHIND: [f64; 2] = [3120.0, -2805.0];
        // Over the plank, whose near end is too high from the floor. Three bring it down, side by side: from
        // a heap they slide off.
        let mut placed: Vec<usize> = Vec::new();
        for turn in 0..6 {
            let there = placed.iter().filter_map(|block| self.origin(*block));
            if there.filter(|place| place.z > -715.0).count() > 2 {
                break;
            }
            let Some(block) = self.blocks_in_the_pit().first().copied() else {
                break;
            };
            self.go_straight(BESIDE, 8.0);
            let x = 3008.0 + [-24.0, 24.0, 0.0][turn % 3];
            let is_put = self.put_block(block, &[BESIDE, LOW_END, [x, -2670.0]], [39.0, 270.0]);
            println!("{:7.1} s  #{block} is put down: {is_put}", self.time);
            self.look[0] = 0.0;
            self.go_straight([3008.0, -2480.0], 8.0);
            self.go_straight(LOW_END, 8.0);
            self.go_straight(BESIDE, 8.0);
            self.rest(2.0);
            placed.push(block);
        }
        // Up, and over to the ledge.
        self.go_straight([3120.0, -2400.0], 10.0);
        self.go_straight(BEHIND, 10.0);
        self.go_straight([2985.0, -2795.0], 5.0);
        self.go_straight([2985.0, -2500.0], 5.0);
        self.look = [0.0, 90.0];
        for step in 0..175 {
            let controls = Controls {
                walk: [1.0, 0.0],
                look: self.look,
                jump: step == 45,
                ..Controls::default()
            };
            self.step(controls, false);
        }
        println!("{:7.1} s  at {:.0}", self.time, self.player.feet());
        self.player.feet().z > -650.0
    }
}

/// The car in the yard of `d1_town_01`: `docs/behaviour/way-eli-town.md`, 4, step 11.
impl Walk {
    /// Runs there, and jumps at whatever is in the way. Returns whether it is that high then.
    fn scramble(&mut self, there: DVec3) -> bool {
        let mut before = DVec3::INFINITY;
        for _ in 0..300 {
            let feet = self.player.feet();
            let way = (there - feet).truncate();
            if way.length() < 8.0 && feet.z > there.z {
                return true;
            }
            self.look = [0.0, way.to_angle().to_degrees() as f32];
            let is_stopped = (feet - before).truncate().length() < 0.2;
            before = feet;
            let controls = Controls {
                walk: [1.0, 0.0],
                look: self.look,
                is_fast: true,
                jump: is_stopped && self.player.is_on_floor(),
                ..Controls::default()
            };
            self.step(controls, false);
        }
        false
    }

    /// The blade of the cart sweeps over all of it but the upper end, and there only over who crouches
    /// (`docs/behaviour/way-ravenholm.md`, 2.6). So the player waits beside the rail until it has come down
    /// again, gets on from above, crouches right at that end, and gets off when it stands at the top.
    fn ride_mine_cart(&mut self) {
        let bounds = |walk: &Self| walk.bounds(MINE_CART).unwrap_or_default();
        let crouch = |walk: [f32; 2], yaw: f32| Controls {
            walk,
            look: [0.0, yaw],
            crouch: true,
            ..Controls::default()
        };
        let since = self.time;
        while bounds(self)[0].x > 500.0 && self.time < since + 60.0 {
            self.rest(0.1);
        }
        // Between the posts beside the rail.
        self.go_straight([1100.0, 1100.0], 8.0);
        self.scramble(DVec3::new(980.0, 1100.0, -5900.0));
        self.go_straight([900.0, 1100.0], 8.0);
        // Right at the wall, where not even a corner of the blade gets.
        let since = self.time;
        while bounds(self)[0].x < 930.0 && self.time < since + 60.0 {
            if bounds(self)[0].x < 500.0 {
                self.fight();
            }
            self.step(crouch([1.0, 0.0], -90.0), false);
        }
        // The rope along the rail is solid (`func_brush` #23) and goes with the cart: 42 above the floor and
        // 8 below the cart. From beside it one jumps onto it, and rides there right before the edge.
        self.go_straight([920.0, 1128.0], 2.0);
        let (since, mut jumped) = (self.time, 0.0);
        loop {
            let [min, max] = bounds(self);
            let own = self.player.feet();
            if min.x < -2000.0 || self.time > since + 90.0 {
                break;
            }
            let is_down = self.player.is_on_floor();
            let is_up = is_down && own.z > max.z - 14.0;
            let ahead = ((min.x - 11.0 - own.x) / 8.0).clamp(-1.0, 1.0);
            let aside = ((1151.0 - own.y) / 8.0).clamp(-1.0, 1.0);
            let jumps = is_down && !is_up;
            if jumps {
                jumped = self.time;
            }
            let controls = Controls {
                jump: jumps,
                crouch: is_up || !is_down && self.time > jumped + 0.12,
                ..crouch([ahead as f32, aside as f32], 0.0)
            };
            self.step(controls, false);
        }
        println!("{:7.1} s  at the top {:.0}", self.time, self.player.feet());
        // Off the rope to the side. Whoever stands up too early is hit.
        for _ in 0..400 {
            let way = DVec2::new(-2090.0, 1105.0) - self.player.feet().truncate();
            if way.length() < 16.0 {
                break;
            }
            let yaw = way.to_angle().to_degrees() as f32;
            self.step(crouch([1.0, 0.0], yaw), false);
        }
    }

    /// Lets the car fall, gets onto it over its bonnet, rides up and jumps over to the ledge.
    fn ride_car(&mut self, switch: &Goal) -> bool {
        let (nodes, Some((_, node))) = self.explore(std::slice::from_ref(switch), LOOKS.len())
        else {
            return false;
        };
        if !self.follow(&nodes, node) {
            return false;
        }
        self.press(switch);
        // Not under it before it is down.
        let is_on_it = self.scramble(DVec3::new(1250.0, -36.0, -3650.0))
            && self.scramble(DVec3::new(1180.0, -36.0, -3612.0))
            && self.scramble(DVec3::new(1158.0, 20.0, -3592.0));
        println!("{:7.1} s  on the car: {is_on_it}", self.time);
        if !is_on_it {
            return false;
        }
        self.rest(5.0);
        let (edge, ledge) = (
            DVec3::new(1134.0, 0.0, -3429.0),
            DVec3::new(1084.0, -10.0, -3388.0),
        );
        let aside = (ledge - edge).truncate().normalize();
        let is_there = self.leap(edge, (aside, false), ledge);
        println!("{:7.1} s  at {:.0}", self.time, self.player.feet());
        is_there
    }
}

fn is_person(entity: &Entity) -> bool {
    headwater_world::objects::is_person(&entity.class().to_ascii_lowercase())
}

fn goals(
    map: &Map,
    solids: &Solids,
    toughness: &HashMap<usize, Toughness>,
    neighbours: &Neighbours,
) -> Vec<Goal> {
    let goal = |shape: &headwater_world::solid::EntityShape| {
        let entity = &map.entities[shape.entity];
        let text = |key: &str| String::from_utf8_lossy(entity.get(key).unwrap_or_default());
        let flags: u32 = text("spawnflags").trim().parse().unwrap_or_default();
        let kind = match &*text("classname") {
            "trigger_changelevel" if flags & 2 == 0 => {
                if neighbours.are_wrong(&text("map"), &text("landmark")) {
                    return None;
                }
                Kind::Exit
            }
            "trigger_once" | "trigger_multiple" | "trigger_teleport" if flags & 1 != 0 => {
                Kind::Trigger
            }
            // Handles never open.
            "func_door" if flags & 256 != 0 && flags & 8 == 0 => Kind::Use,
            "func_door_rotating" if flags & 256 != 0 => Kind::Use,
            "prop_door_rotating" if flags & 32768 == 0 => Kind::Use,
            "func_button" => Kind::Use,
            "func_rot_button" if flags & 1024 != 0 => Kind::Use,
            "func_tracktrain" => Kind::Cart,
            BALLS => Kind::Take,
            "func_breakable" if flags & 1 != 0 => return None,
            "func_physbox" | "prop_physics"
                if entity.get("OnPhysGunPickup").is_some()
                    || entity.get("OnMotionEnabled").is_some() =>
            {
                Kind::Take
            }
            _ if toughness.contains_key(&shape.entity) => Kind::Strike,
            _ if solids
                .matter
                .get(&shape.entity)
                .is_some_and(|own| own.mass > HEAVY) =>
            {
                Kind::Push
            }
            class if items::is_item(class) && !items::is_pattern(entity) => Kind::Trigger,
            _ => return None,
        };
        // Some things for the player have no body.
        let here = placement::exact(entity).translation;
        let around = [-12.0, 12.0].map(|far| here + DVec3::splat(far));
        let around = around
            .into_iter()
            .filter(|_| items::is_item(&text("classname")) && shape.pieces.is_empty());
        let corners = || {
            let own = shape.pieces.iter().flatten();
            let own = own.map(|c| shape.place.transform_point3(*c));
            own.chain(around.clone())
        };
        Some(Goal {
            name: format!(
                "{} #{} {}{}",
                text("classname"),
                shape.entity,
                text("targetname"),
                text("map")
            ),
            entity: shape.entity,
            kind,
            is_loose: matches!(kind, Kind::Strike | Kind::Take | Kind::Push)
                || items::is_item(&text("classname")),
            min: corners().reduce(DVec3::min)?,
            max: corners().reduce(DVec3::max)?,
            is_done: kind == Kind::Cart,
            is_locked: false,
            volume: (text("classname").starts_with("trigger_")).then(|| {
                let pieces = shape.pieces.iter().map(|piece| {
                    let corners = piece.iter();
                    corners.map(|c| shape.place.transform_point3(*c)).collect()
                });
                Collision::new(pieces.collect())
            }),
            wanted_in: None,
            misses: 0,
            vain: 0,
        })
    };
    let mut goals: Vec<_> = solids.entities.iter().filter_map(goal).collect();
    let text = |entity: usize, key: &str| {
        let text = map.entities[entity].get(key).unwrap_or_default();
        String::from_utf8_lossy(text).to_ascii_lowercase()
    };
    for shape in &solids.entities {
        let flags: u32 = text(shape.entity, "spawnflags").parse().unwrap_or_default();
        let sees_things = text(shape.entity, "classname").starts_with("trigger_") && flags & 8 != 0;
        let named = |name: &str| {
            let mut all = 0..map.entities.len();
            all.find(|own| !name.is_empty() && text(*own, "targetname") == name)
        };
        let filter = named(&text(shape.entity, "filtername")).filter(|_| sees_things);
        let thing = filter.and_then(|filter| {
            let is_it = text(filter, "classname") == "filter_activator_name";
            named(&text(filter, "filtername")).filter(|_| is_it)
        });
        let corners = shape.pieces.iter().flatten();
        let corners = corners.map(|corner| shape.place.transform_point3(*corner));
        let bounds = corners.map(|corner| [corner, corner]);
        let bounds = bounds.reduce(|[a, b], [min, max]| [a.min(min), b.max(max)]);
        if let (Some(entity), Some(bounds)) = (thing, bounds) {
            goals.push(Goal {
                name: format!(
                    "{} #{entity} to trigger #{}",
                    text(entity, "targetname"),
                    shape.entity
                ),
                entity,
                kind: Kind::Carry,
                is_loose: true,
                min: bounds[0],
                max: bounds[1],
                is_done: false,
                is_locked: false,
                volume: None,
                wanted_in: Some(bounds),
                misses: 0,
                vain: 0,
            });
        }
    }
    goals
}

impl Goal {
    /// Any place that is not farther than this from there.
    fn within(place: DVec3, far: f64) -> Self {
        Self {
            name: String::new(),
            entity: 0,
            kind: Kind::Trigger,
            is_loose: false,
            min: place - DVec3::splat(far),
            max: place + DVec3::splat(far),
            is_done: false,
            is_locked: false,
            volume: None,
            wanted_in: None,
            misses: 0,
            vain: 0,
        }
    }

    /// Whether one is there at this node.
    fn is_reached(&self, world: &Collision, feet: DVec3) -> bool {
        let half = PLACEHOLDERS.width / 2.0;
        if matches!(self.kind, Kind::Exit | Kind::Trigger | Kind::Via) {
            let (min, max) = (
                feet - DVec3::new(half, half, 0.0),
                feet + DVec3::new(half, half, PLACEHOLDERS.standing_height),
            );
            let volume = self.volume.as_ref();
            return min.cmplt(self.max).all()
                && max.cmpgt(self.min).all()
                && volume.is_none_or(|v| !v.is_free(body(PLACEHOLDERS.standing_height), feet));
        }
        let is_low = !world.is_free(body(PLACEHOLDERS.standing_height), feet);
        let eyes = if is_low {
            PLACEHOLDERS.crouched_eyes
        } else {
            PLACEHOLDERS.standing_eyes
        };
        let eyes = feet + DVec3::Z * eyes;
        let middle = self.min.midpoint(self.max);
        let near = eyes.clamp(self.min, self.max);
        match self.kind {
            Kind::Take => {
                let from = if self.misses.is_multiple_of(2) {
                    PULLS_FROM
                } else {
                    TAKES_FROM
                };
                return near.distance(eyes) < from && world.is_open(eyes, middle);
            }
            Kind::Push => return near.distance(eyes) < PUSHES_FROM && world.is_open(eyes, near),
            _ => {}
        }
        // Not so near that a door could hit the player.
        let far = match self.kind {
            // A grate below the feet is farther away, and the crowbar still gets there.
            Kind::Strike if near.z < feet.z + 1.0 => 68.0,
            Kind::Strike => 45.0,
            _ => 60.0,
        };
        let is_near = near.distance(eyes) < far && middle.distance(eyes) < 90.0;
        if is_near && world.is_open(eyes, middle) {
            return true;
        }
        // Over the edge of something, at the top of a jump.
        let above = eyes + DVec3::Z * HOP;
        // If that was in vain, next time from where one sees it.
        self.kind == Kind::Use
            && self.vain.is_multiple_of(2)
            && !is_low
            && middle.distance(above) < 80.0
            && world.is_open(eyes, above)
            // It can be sunk into its wall.
            && world.is_open(above, middle + (above - middle).clamp_length_max(8.0))
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, name, first, rest @ ..] = &args[..] else {
        panic!("see the first lines of this file");
    };
    let is_map = |text: &&String| {
        !text.contains(['=', ',', '#'])
            && !text.starts_with(['-', '+'])
            && !["on", "signals", "straight", "shoots", "mortal"].contains(&text.as_str())
    };
    let route: Vec<_> = [first]
        .into_iter()
        .chain(rest.iter().filter(is_map))
        .collect();
    let mut game = Game::open(folder.as_ref(), name).unwrap();
    let open = |game: &mut Game, name: &str| {
        let mut map = game.open_map(name.as_ref()).unwrap();
        if rest.iter().any(|text| text == "-fighters") {
            for own in &mut map.entities {
                if headwater_world::enemies::is_fighter(own) {
                    own.pairs.clear();
                }
            }
        }
        items::add_patterns(&mut map);
        pieces::add_patterns(game, &mut map);
        map
    };
    let mut map = open(&mut game, first);
    change::change(&mut map, rest);
    let mut files = rest.iter().filter_map(|text| text.strip_prefix("way="));
    let stops_on_arrival = route.len() > 1
        && files.clone().count() + 1 == route.len()
        && rest.iter().any(|s| s.starts_with("way="));
    let (mut arrival, mut came_by, mut table) = (None, None, Vec::new());
    // Who has come along into the map, and into those that were left with their states.
    let mut company = Vec::new();
    let mut left = HashMap::<String, _>::new();
    for (number, name) in route.iter().enumerate() {
        println!("== {name}");
        let begin = Instant::now();
        let next = route.get(number + 1).copied();
        // A route can lead back through the same landmark (d2_coast_08).
        // When exploring without directions, still avoid going straight back.
        let file = files.next();
        let neighbours = Neighbours {
            came_by: came_by.take().filter(|_| file.is_none() || next.is_none()),
            next: next.cloned(),
        };
        let mut stage = Stage::new(&game, map, rest, neighbours, arrival.take());
        if stops_on_arrival && next.is_none() {
            println!("ARRIVED at {:.0}", stage.walk.player.feet());
            break;
        }
        if let Some(file) = file {
            stage.read_way(file.as_ref());
        }
        let start = stage.walk.player.feet();
        match stage.walk.life {
            Some(_) => stage.walk.keep(),
            None => stage.walk.logic.kit.health = PLENTY,
        }
        if let Some(person) = rest.iter().find_map(|text| text.strip_prefix("near=")) {
            stage.walk.stay_near(person, 2.0 * PATIENCE);
            return;
        }
        let rests = rest.iter().find_map(|text| text.strip_prefix("rest="));
        let mut is_there = match rests {
            Some(seconds) => {
                stage.walk.rest(seconds.parse().unwrap());
                next.is_some() && stage.jump_to_exit()
            }
            None => stage.go(),
        };
        let (time, feet) = (stage.walk.time, stage.walk.player.feet());
        let result = if is_there { "exit" } else { "STOPPED" };
        if !is_there && next.is_some() && rest.iter().any(|text| text == "on") {
            is_there = stage.jump_to_exit();
        }
        if stage.walk.life.is_none() {
            stage.walk.logic.kit.health = 100.0;
        }
        table.push(format!(
            "{name:<20} {start:>22.0} {result:<8} {feet:>22.0} {time:>6.0} s  took {:.0} s\n    {:?}, \
             harm {:.0}, deaths {}",
            begin.elapsed().as_secs_f64(),
            stage.walk.logic.kit,
            stage.walk.lost,
            stage.walk.deaths,
        ));
        let Some(next) = next else {
            break;
        };
        let Some(exit) = stage.walk.logic.exit.take().filter(|_| is_there) else {
            break;
        };
        assert_eq!(exit.map, **next);
        map = open(&mut game, next);
        let count = map.entities.len();
        let (before, back) = left.remove(next.as_str()).unzip();
        map.entities.extend(before.unwrap_or_default());
        let logic = &mut stage.walk.logic;
        let luggage = match &back {
            Some(_) => logic.pack_again(&exit, &mut map).unwrap(),
            None => logic.pack(&exit, &mut map).unwrap(),
        };
        let told: Vec<_> = map.entities[map.entities.len() - luggage.count()..]
            .iter()
            .map(|own| String::from_utf8_lossy(own.class()))
            .collect();
        println!(
            "left with things: {:?}, along come {told:?}",
            logic.counts()
        );
        let came = std::mem::replace(&mut company, map.entities[count..].to_vec());
        left.insert(
            (*name).clone(),
            (came, logic.leave_behind(&luggage).unwrap()),
        );
        arrival = Some((luggage, stage.walk.player, back));
        came_by = Some(exit.landmark);
    }
    println!("== map, start, how it ended, where, time in the game, time it took");
    for line in table {
        println!("{line}");
    }
}

fn point(line: &str) -> DVec3 {
    let numbers: Vec<f64> = line
        .split([',', ' '])
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().unwrap())
        .collect();
    DVec3::from(<[f64; 3]>::try_from(numbers).expect("X,Y,Z"))
}

enum Step {
    Straight(DVec3),
    Via(DVec3),
    Dry(DVec3),
    Hop(DVec3),
    Use(DVec3),
    Pull(DVec3),
    Push(DVec3),
    Clear(DVec3),
    Do(usize),
    Hunt(f64),
    Rest(f64),
    Near(String, f64),
    Take(String),
    Bring(String, DVec3),
    Toss(DVec3),
    Squeeze,
}

/// A map with the player on the way through it.
struct Stage {
    walk: Walk,
    map: Rc<Map>,
    goals: Vec<Goal>,
    /// What only a file can send the player to.
    spare: Vec<Goal>,
    names: Vec<String>,
    /// Where it goes first.
    places: Vec<Step>,
    /// Seconds without any news until it gives up.
    patience: f64,
}

impl Stage {
    fn read_way(&mut self, file: &std::path::Path) {
        let text = std::fs::read_to_string(file).unwrap();
        let points = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| match line.split_once('=') {
                Some(("dry", place)) => Step::Dry(point(place)),
                Some(("hop", place)) => Step::Hop(point(place)),
                Some(("use", aim)) => Step::Use(point(aim)),
                Some(("pull", aim)) => Step::Pull(point(aim)),
                Some(("hunt", seconds)) => Step::Hunt(seconds.trim().parse().unwrap()),
                Some(("push", aim)) => Step::Push(point(aim)),
                Some(("clear", place)) => Step::Clear(point(place)),
                Some(("do", number)) => Step::Do(number.trim().parse().unwrap()),
                Some(("straight", place)) => Step::Straight(point(place)),
                Some(("rest", seconds)) => Step::Rest(seconds.trim().parse().unwrap()),
                Some(("near", near)) => {
                    let (name, seconds) = near.split_once(',').expect("near=NAME,SECONDS");
                    Step::Near(name.to_owned(), seconds.trim().parse().unwrap())
                }
                Some(("bring", what)) => {
                    let (name, there) = what.split_once(',').expect("bring=NAME,X,Y,Z");
                    Step::Bring(name.trim().to_owned(), point(there))
                }
                Some(("take", name)) => Step::Take(name.trim().to_owned()),
                Some(("bait", there)) => Step::Toss(point(there)),
                None if line.trim() == "bait" => Step::Squeeze,
                _ => Step::Via(point(line)),
            });
        self.places.splice(..0, points);
    }

    fn new(
        game: &Game,
        map: Map,
        rest: &[String],
        neighbours: Neighbours,
        arrival: Option<(Luggage, Player, Option<Vec<u8>>)>,
    ) -> Self {
        let models = Models::load(game, &map);
        let timing = Timing::load(game, &map, &models);
        let mut solids = Solids::new(&map, &models);
        let is_left_out = |entity: &Entity| {
            let mut named = rest.iter().filter_map(|text| text.strip_prefix('-'));
            named.any(|name| {
                [Some(entity.class()), entity.get("targetname")].contains(&Some(name.as_bytes()))
            })
        };
        let numbered = |number: usize| rest.contains(&format!("-#{number}"));
        let shapes = &mut solids.entities;
        shapes.retain(|shape| !is_left_out(&map.entities[shape.entity]) && !numbered(shape.entity));
        let mut goals = goals(&map, &solids, &models.arsenal.toughness, &neighbours);
        let mut spare = Vec::new();
        let only = rest.iter().find_map(|text| text.strip_prefix("only="));
        let only = only.or(rest.iter().find(|text| *text == "straight").map(|_| ""));
        if let Some(only) = only {
            let only: Vec<usize> = only.split(',').filter_map(|n| n.parse().ok()).collect();
            (goals, spare) = goals.into_iter().partition(|goal| {
                matches!(goal.kind, Kind::Exit | Kind::Cart) || only.contains(&goal.entity)
            });
        }
        let barriers = map.entities.iter().enumerate().filter(|(_, entity)| {
            let class = String::from_utf8_lossy(entity.class());
            [
                "func_door",
                "npc_furniture",
                "prop_",
                "func_br",
                "func_physbox",
                "func_tracktrain",
                "func_water",
            ]
            .iter()
            .any(|start| class.starts_with(start))
        });
        let barriers = barriers.map(|(number, _)| number).collect();
        let place = rest.iter().find_map(|text| {
            let numbers: Option<Vec<f64>> = text.split(',').map(|n| n.parse().ok()).collect();
            <[f64; 3]>::try_from(numbers?).ok().map(DVec3::from)
        });
        let start = place.unwrap_or_else(|| placement::start(&map).unwrap().0.as_dvec3());
        // The numbers of things in the collision world, unless templates changed them.
        let names = solids.entities.iter().map(|shape| {
            let entity = &map.entities[shape.entity];
            let text = |key: &str| String::from_utf8_lossy(entity.get(key).unwrap_or_default());
            format!(
                "{} #{} {}",
                text("classname"),
                shape.entity,
                text("targetname")
            )
        });
        let names: Vec<String> = names.collect();
        let harms = solids
            .entities
            .iter()
            .filter(|shape| map.entities[shape.entity].get("classname") == Some(b"trigger_hurt"));
        let harms = harms.filter_map(|shape| {
            let own = shape.pieces.iter().flatten();
            let own = own.map(|corner| shape.place.transform_point3(*corner));
            Some([own.clone().reduce(DVec3::min)?, own.reduce(DVec3::max)?])
        });
        let harms = harms.collect();
        let map = Rc::new(map);
        let camera = arrival
            .is_none()
            .then(|| Camera::new(game, &map, rest))
            .flatten();
        let jump = rest.iter().find_map(|text| text.strip_prefix("jump="));
        let jump = jump.map_or(PLACEHOLDERS.jump_height, |height| height.parse().unwrap());
        let numbers = Numbers {
            jump_height: jump,
            ..PLACEHOLDERS
        };
        let mut timing = Some(timing);
        let life = rest.iter().any(|text| text == "mortal").then(|| Life {
            map: map.clone(),
            solids: solids.clone(),
            saved: Vec::new(),
            times: 0,
            seen: HashSet::new(),
        });
        let (mut logic, player) = if let Some((luggage, player, Some(back))) = &arrival {
            let (timing, arms) = (timing.take().unwrap(), models.arsenal.clone());
            Logic::come_back(map.clone(), solids, timing, arms, back, luggage, player).unwrap()
        } else if let Some((luggage, mut player, _)) = arrival {
            let logic = Logic::arrive(map.clone(), solids, &luggage, &mut player);
            (logic, player)
        } else {
            let logic = Logic::new(map.clone(), solids, place.is_none());
            let mut player = Player::new(numbers, start);
            println!("{:?}", player.stop_flying(&logic.world));
            (logic, player)
        };
        logic.is_traced = true;
        if let Some(seed) = rest.iter().find_map(|text| text.strip_prefix("seed=")) {
            let seed: u64 = seed.parse().expect("seed=NUMBER");
            logic.random ^= seed;
        }
        if let Some(charge) = rest.iter().find_map(|text| text.strip_prefix("suit=")) {
            logic.kit.has_suit = true;
            logic.kit.armor = charge.parse().unwrap();
        }
        if let Some(timing) = timing {
            logic.learn(timing);
            logic.arms = models.arsenal.clone();
        }
        for class in rest.iter().filter_map(|text| text.strip_prefix('+')) {
            logic.kit.weapons.insert(class.to_owned(), 0);
            logic.kit.in_hands = Some(class.to_owned());
            let arms = logic.arms.clone();
            let kind = arms
                .weapon(class)
                .and_then(|own| own.script.ammo[0].as_deref());
            if let Some(kind) = kind.filter(|_| rest.iter().any(|text| text == "shoots")) {
                logic.kit.add_ammo(&arms, kind, u32::MAX);
            }
        }
        println!(
            "start at {:.0} after {:.1} s of the map, things: {:?}, {:?}",
            player.feet(),
            logic.time(1.0),
            logic.counts(),
            logic.warnings
        );
        // What can be pushed aside need not be broken, unless there is something in it, or one blow is
        // enough and the map waits for it.
        let yielding = logic.yielding();
        let yielding: HashSet<_> = yielding
            .into_iter()
            .filter_map(|mover| logic.entity_of(mover))
            .collect();
        let is_awaited = |entity: usize| {
            let toughness = models.arsenal.toughness.get(&entity);
            toughness.is_some_and(|own| own.health <= 10.0)
                && map.entities[entity].get("OnBreak").is_some()
        };
        goals.retain(|goal| {
            goal.kind != Kind::Strike
                || !yielding.contains(&goal.entity)
                || goal.name.starts_with("item_item_crate")
                || is_awaited(goal.entity)
        });
        let blades = map.entities.iter().filter(|own| {
            let is_one = |model: &[u8]| {
                model
                    .to_ascii_lowercase()
                    .ends_with(b"trappropeller_blade.mdl")
            };
            own.get("Damagetype") == Some(b"1") && own.get("model").is_some_and(is_one)
        });
        let blades = blades.map(|own| placement::exact(own).translation);
        let shooter = rest.iter().any(|text| text == "shoots");
        let shooter = shooter.then(|| Shooter {
            random: logic.random | 1,
            ..Shooter::default()
        });
        let walk = Walk {
            prints_all: rest.iter().any(|text| text == "signals"),
            camera,
            logic,
            player,
            look: [0.0; 2],
            time: 0.0,
            banned: HashSet::new(),
            could_lift: true,
            climbs: HashMap::new(),
            known: Default::default(),
            doors: Vec::new(),
            nothing_at: None,
            stubborn: HashSet::new(),
            barriers,
            numbers,
            neighbours,
            told: HashMap::new(),
            lost: 0.0,
            deaths: 0,
            fights: false,
            shooter,
            has_climbed: false,
            blades: blades.collect(),
            harms,
            stays_dry: false,
            beyond: HashMap::new(),
            quiet: Vec::new(),
            hunts: 0,
            carries: None,
            life,
        };
        let places = rest
            .iter()
            .filter_map(|text| text.strip_prefix("via="))
            .map(|line| Step::Via(point(line)));
        let patience = rest.iter().find_map(|text| text.strip_prefix("patience="));
        Self {
            walk,
            map,
            goals,
            spare,
            names,
            places: places.collect(),
            patience: patience.map_or(PATIENCE, |seconds| seconds.parse().unwrap()),
        }
    }

    /// Puts the player into the exit.
    fn jump_to_exit(&mut self) -> bool {
        let exit = self
            .goals
            .iter()
            .find(|goal| goal.kind == Kind::Exit)
            .expect("there is an exit");
        let middle = exit.min.midpoint(exit.max);
        let Self { walk, .. } = self;
        let feet = floor(
            &walk.logic.world,
            body(PLACEHOLDERS.standing_height),
            middle,
            1000.0,
        );
        walk.player
            .teleport(feet.unwrap_or(middle), DVec3::ZERO, &walk.logic.world);
        println!("put into the exit at {:.0}", walk.player.feet());
        walk.rest(0.5);
        walk.logic.exit.is_some()
    }

    /// Walks until the exit, `false` if there is nowhere left to go.
    fn go(&mut self) -> bool {
        let Self {
            walk,
            map,
            goals,
            spare,
            names,
            ..
        } = self;
        let shut = walk.find_doors();
        // The first things may lie there a little later.
        walk.rest(6.0);
        let conditions = map.entities.iter();
        let conditions = conditions.filter(|own| own.class() == b"ai_script_conditions");
        let watched: HashSet<_> = conditions.filter_map(|own| own.get("actor")).collect();
        let people = map.entities.iter().enumerate();
        let people = people.filter(|(_, own)| {
            is_person(own)
                && own
                    .get("targetname")
                    .is_some_and(|name| watched.contains(name))
        });
        let watched: Vec<_> = people.map(|(number, _)| number).collect();

        let has_rockets =
            |own: &Entity| own.class() == b"item_ammo_crate" && own.get("AmmoType") == Some(b"3");
        let crates = map.entities.iter().enumerate();
        let crates = crates.filter(|(_, own)| has_rockets(own));
        let crates: Vec<_> = crates.map(|(number, _)| number).collect();

        for step in std::mem::take(&mut self.places) {
            let (place, is_there) = match step {
                Step::Via(place) => (place, walk.visit_place(place)),
                Step::Hop(place) => {
                    // The next one follows with the speed of this one.
                    (place, walk.hop(place))
                }
                Step::Dry(place) => {
                    walk.stays_dry = true;
                    let is_there = walk.visit_place(place);
                    walk.stays_dry = false;
                    // Whoever has fallen in wades on.
                    (place, is_there || walk.visit_place(place))
                }
                Step::Straight(place) => {
                    let arrived = walk.go_straight([place.x, place.y], 6.0);
                    if !arrived {
                        let feet = walk.player.feet();
                        let near = walk.logic.things().filter_map(|(id, entity)| {
                            let [min, max] = walk.logic.whereabouts(id)?.bounds;
                            let far = (feet.clamp(min, max) - feet).length();
                            (far < 40.0 && (max - min).max_element() < 200.0)
                                .then(|| (entity, min.round(), max.round()))
                        });
                        let near: Vec<_> = near.collect();
                        println!("{:7.1} s  held at {feet:.0}, near: {near:?}", walk.time);
                    }
                    walk.rest(0.5);
                    (
                        place,
                        // Something light can lie on the very spot.
                        (arrived || (walk.player.feet() - place).truncate().length() < 16.0)
                            && (walk.player.feet().z - place.z).abs() < 60.0,
                    )
                }
                Step::Use(aim) => {
                    walk.look_at(aim);
                    walk.use_ahead();
                    walk.rest(1.5);
                    continue;
                }
                Step::Pull(aim) => {
                    let nearest = walk.nearest(aim, map).map(|(id, _)| id);
                    walk.pull(aim, nearest);
                    walk.rest(1.5);
                    continue;
                }
                Step::Push(aim) => {
                    walk.draw_gun();
                    let thing = walk.nearest(aim, map);
                    let thing = thing.filter(|_| !walk.logic.is_holding());
                    walk.look_at(thing.map_or(aim, |(_, middle)| middle));
                    walk.logic.wants.attack = true;
                    walk.rest(1.0);
                    continue;
                }
                Step::Clear(place) => {
                    let mut is_there = false;
                    for turn in 0..20 {
                        is_there = walk.go_straight([place.x, place.y], 6.0);
                        if is_there {
                            break;
                        }
                        let feet = walk.player.feet();
                        let ahead = (place - feet).with_z(0.0).normalize_or_zero();
                        let aim = feet + ahead * 40.0 + DVec3::Z * 8.0;
                        let thing = walk.nearest(aim, map);
                        // What is too large to be held goes away by itself.
                        if turn % 2 == 0 {
                            walk.draw_gun();
                            walk.look_at(thing.map_or(aim, |(_, middle)| middle));
                        } else {
                            walk.pull(aim, thing.map(|(id, _)| id));
                            walk.look_at(place + ahead * 100.0 + DVec3::Z * 30.0);
                        }
                        walk.logic.wants.attack = true;
                        walk.rest(1.0);
                    }
                    (place, is_there)
                }
                Step::Do(entity) => {
                    let own = goals.iter_mut().chain(spare.iter_mut());
                    let mut own = own.filter(|goal| goal.entity == entity);
                    let goal = own.next().expect("nothing to do with that");
                    goal.is_done = false;
                    for turn in 0..10 {
                        walk.nothing_at = None;
                        // Most ways need no leaps, and those take long to find.
                        let looks = if turn == 0 { 1 } else { LOOKS.len() };
                        let (nodes, found) = walk.explore(std::slice::from_ref(goal), looks);
                        let Some((_, node)) = found else {
                            if turn == 0 {
                                continue;
                            }
                            break;
                        };
                        walk.follow(&nodes, node);
                        if goal.is_reached(&walk.logic.world, walk.player.feet()) {
                            goal.is_done = goal.kind == Kind::Trigger || walk.press(goal);
                            walk.rest(1.5);
                        }
                        if goal.is_done {
                            break;
                        }
                    }
                    println!("{:7.1} s  {}: {}", walk.time, goal.name, goal.is_done);
                    continue;
                }
                Step::Hunt(seconds) => {
                    let end = walk.time + seconds;
                    while walk.time < end {
                        if !walk.hunt_ship(&crates) {
                            walk.rest(5.0);
                        }
                    }
                    continue;
                }
                Step::Rest(seconds) => {
                    walk.rest(seconds);
                    continue;
                }
                Step::Near(name, patience) => {
                    walk.stay_near(&name, patience);
                    continue;
                }
                Step::Take(name) => {
                    let thing = walk.logic.find(&name).first().copied();
                    let there = thing.and_then(|thing| walk.logic.whereabouts(thing));
                    let Some([min, max]) = there.map(|there| there.bounds) else {
                        // Perhaps the player has it already.
                        println!("{:7.1} s  there is no {name}", walk.time);
                        continue;
                    };
                    let place = min.midpoint(max).with_z(min.z);
                    (place, walk.visit_place(place))
                }
                Step::Bring(name, there) => {
                    let is_there = walk.bring(&name, there);
                    println!("{:7.1} s  brings {name}: {is_there}", walk.time);
                    if !is_there {
                        return false;
                    }
                    continue;
                }
                Step::Toss(there) => {
                    let near = walk.toss(there);
                    println!("{:7.1} s  bait falls {near:.0} from {there:.0}", walk.time);
                    continue;
                }
                Step::Squeeze => {
                    let is_done = walk.squeeze();
                    println!("{:7.1} s  squeezes the bait: {is_done}", walk.time);
                    continue;
                }
            };

            let feet = walk.player.feet();
            println!(
                "{:7.1} s  via {place:.0}: {is_there}, at {feet:.0}",
                walk.time
            );
            if walk.logic.exit.is_some() {
                return true;
            }
            if !is_there {
                return false;
            }
        }

        let mut last_news = walk.time;
        let mut largest = 0;
        let mut is_played = false;
        let mut rides = 0;
        let mut has_tried = false;
        loop {
            let is_quiet = walk.time - last_news > WAIT;
            let looks = if is_quiet { LOOKS.len() } else { 1 };
            for goal in goals.iter_mut().filter(|goal| goal.is_loose) {
                // What is gone, or not there yet, is nowhere.
                let bounds = walk.bounds(goal.entity);
                // What is where it should be is no goal either.
                let bounds = bounds.filter(|[min, max]| {
                    let is_in = |[a, b]: [DVec3; 2]| min.cmplt(b).all() && max.cmpgt(a).all();
                    !goal.wanted_in.is_some_and(is_in)
                });
                [goal.min, goal.max] = bounds.unwrap_or([DVec3::INFINITY; 2]);
            }
            if walk.player.is_on_ladder() {
                walk.let_go();
            }
            // Nobody steps off while it drives.
            let feet = walk.player.feet();
            if is_carried(&walk.logic, goals, feet) {
                walk.rest(0.5);
                if walk.player.feet().distance(feet) > 1.0 {
                    continue;
                }
            }
            // Some exits are opened by a signal, wherever the player is.
            if walk.logic.exit.is_some() {
                println!("REACHED the exit after {:.0} s", walk.time);
                return true;
            }
            let lever = goals.iter().find(|goal| goal.entity == MINE_LEVER);
            if map.name == "d1_town_04"
                && lever.is_some_and(|lever| lever.is_done)
                && !std::mem::replace(&mut is_played, true)
            {
                walk.ride_mine_cart();
                // Below there is nothing left to do, and the blade goes up and down for ever.
                let others = goals.iter_mut().filter(|goal| goal.kind != Kind::Exit);
                others.for_each(|goal| goal.is_done = true);
                last_news = walk.time;
                continue;
            }
            if walk.hunt_ship(&crates) {
                last_news = walk.time;
                continue;
            }
            walk.gather();
            if walk.life.is_some() && walk.logic.kit.health < 50.0 {
                let is_there: HashSet<_> = walk.logic.placed(1.0).map(|own| own.entity).collect();
                for goal in goals.iter_mut() {
                    let heals = ["item_healthkit", "item_healthvial"];
                    if heals.iter().any(|class| goal.name.starts_with(class)) {
                        goal.is_done = !is_there.contains(&goal.entity);
                    }
                }
            }
            let (nodes, best) = walk.explore(goals, looks);
            if nodes.len() > largest + 200 {
                println!("{:7.1} s  {} places can be reached", walk.time, nodes.len());
                largest = nodes.len();
            }
            let Some((number, node)) = best else {
                if map.name == "d1_canals_02" && !std::mem::replace(&mut is_played, true) {
                    walk.play_see_saw();
                    last_news = walk.time;
                    continue;
                }
                if map.name == "d2_prison_06" && rides < 5 && walk.throw_over_field(&nodes) {
                    rides += 1;
                    last_news = walk.time;
                    continue;
                }
                let car = goals.iter_mut().find(|goal| goal.entity == CAR_SWITCH);
                if let Some(switch) =
                    car.filter(|goal| map.name == "d1_town_01" && goal.is_done && rides < 5)
                {
                    rides += 1;
                    switch.is_done = false;
                    let is_up = walk.ride_car(switch);
                    switch.is_done = true;
                    if is_up {
                        last_news = walk.time;
                    }
                    continue;
                }
                if is_quiet && walk.shooter.is_some() && walk.shoot_from_afar(goals, &nodes) {
                    // The next one can be shot at once.
                    last_news = walk.time - WAIT - 1.0;
                    continue;
                }
                if walk.time - last_news > self.patience {
                    if walk.banned.is_empty() || std::mem::replace(&mut has_tried, true) {
                        break;
                    }
                    // Perhaps one of the steps that did not work does so now.
                    println!("{:7.1} s  tries again what did not work", walk.time);
                    walk.banned.clear();
                    walk.climbs.clear();
                    walk.nothing_at = None;
                    last_news = walk.time - WAIT;
                }
                if walk.prints_all {
                    let (time, feet) = (walk.time, walk.player.feet());
                    println!("{time:7.1} s  waits at {feet:.0}, {} places", nodes.len());
                }
                if (1..NARROW).contains(&nodes.len()) {
                    walk.wriggle();
                }
                // Looking at a whole landscape takes long, and nothing in it is a goal.
                let is_wide = nodes.len() > MOST_NODES;
                if walk.time - last_news > LIFT {
                    watched
                        .iter()
                        .for_each(|person| walk.visit(*person, &nodes));
                }
                walk.rest(if is_wide { PATIENCE / 2.0 } else { 5.0 });
                // Not while something goes on: it would have to be looked at anew.
                if !is_quiet {
                    walk.shift();
                }
                // What notices only once is still there if no scene had switched it on yet.
                let things = walk.logic.things().map(|(_, entity)| entity);
                let things: HashSet<_> = things.collect();
                let early = goals.iter_mut().filter(|goal| {
                    let is_early = goal.name.starts_with("trigger_once") && goal.misses < 9;
                    // Some doors close behind one.
                    let is_shut = goal.name.starts_with("prop_door")
                        && goal.misses < 6
                        && walk
                            .doors
                            .iter()
                            .any(|now| now.0 == goal.entity && shut.contains(now));
                    let waits = is_early || is_shut || goal.is_locked && goal.misses < 15;
                    goal.is_done && waits && things.contains(&goal.entity)
                });
                for goal in early {
                    goal.is_done = false;
                    goal.misses += 1;
                }
                continue;
            };
            let goal = &mut goals[number];
            let before = walk.banned.len();
            let is_there = walk.follow(&nodes, node);
            let feet = walk.player.feet();
            if !goal.is_reached(&walk.logic.world, feet) {
                // Another way will be tried next, or the same one goes on from the end of a ladder.
                let goes_on = std::mem::take(&mut walk.has_climbed) || walk.banned.len() > before;
                goal.misses += u32::from(!goes_on);
                if goal.misses > 20 {
                    println!("{:7.1} s  gave up {} at {feet:.0}", walk.time, goal.name);
                    goal.is_done = true;
                } else if goal.kind == Kind::Strike && goal.misses % 5 == 0 {
                    // Perhaps it is a hair too far away.
                    walk.shift();
                }
                if !is_there && walk.banned.len() > 400 {
                    println!("stuck too often");
                    break;
                }
                continue;
            }
            println!(
                "{:7.1} s  {:?} {} at {feet:.0}",
                walk.time, goal.kind, goal.name
            );
            goal.is_done = true;
            // Nor is it any news to be there once more.
            if !goal.is_locked && goal.kind != Kind::Push && goal.misses == 0 {
                last_news = walk.time;
                has_tried = false;
                walk.climbs.clear();
            }
            walk.quiet.push(feet);
            walk.keep();
            let (kind, min, max) = (goal.kind, goal.min, goal.max);
            // What was in the way before can be gone now.
            for exit in goals.iter_mut().filter(|goal| goal.kind == Kind::Exit) {
                (exit.is_done, exit.misses) = (kind == Kind::Exit, 0);
            }
            // Its box is larger than the thing itself.
            let into = (min.midpoint(max) - feet).truncate();
            let onwards = Controls {
                walk: [1.0, 0.0],
                look: [0.0, into.to_angle().to_degrees() as f32],
                ..Controls::default()
            };
            if kind == Kind::Exit {
                walk.look = onwards.look;
                for _ in 0..200 {
                    if walk.logic.exit.is_some() {
                        println!("REACHED the exit after {:.0} s", walk.time);
                        return true;
                    }
                    walk.step(onwards, false);
                }
                println!("the exit does not react");
                return false;
            }
            let goal = &mut goals[number];
            if !matches!(goal.kind, Kind::Trigger | Kind::Exit) {
                walk.told.clear();
                goal.is_done = walk.press(goal);
                // What is locked was not missed.
                goal.misses += u32::from(!goal.is_done);
                goal.is_done |= goal.misses > 4;
                // Something can be in front of it, too.
                goal.is_locked = walk.told.get(&goal.entity).is_none_or(|refused| *refused);
                goal.vain += u32::from(!walk.told.contains_key(&goal.entity));
                // The ball is behind shells that open by the clock: on `d3_c17_07` after more than four minutes.
                if goal.name.starts_with(BALLS) && !goal.is_done && goal.vain < 60 {
                    // From afar and from nearby in turn.
                    goal.misses %= 2;
                    last_news = walk.time;
                }
                // What the gun has held once has told the map.
                goal.is_locked &= goal.kind != Kind::Take || !goal.is_done;
                // What is too heavy stays so.
                if goal.kind == Kind::Carry && goal.misses > 2 && !walk.could_lift {
                    (goal.is_done, goal.is_locked) = (true, false);
                }
                if !goal.is_locked {
                    last_news = walk.time;
                }
                walk.rest(1.5);
            }
            // Where nothing happens somebody else may have to come first, for whom one waits 15 seconds.
            if goals[number].misses > 3 && kind == Kind::Trigger {
                for _ in 0..50 {
                    walk.step(onwards, false);
                }
                walk.rest(16.0);
            }
            walk.rest(0.2);
        }
        let (nodes, _) = walk.explore(&[], LOOKS.len());
        println!(
            "STOPPED at {:.0} after {:.0} s, nowhere left to go, {} places can be reached",
            walk.player.feet(),
            walk.time,
            nodes.len()
        );
        for person in walk.people_in_the_way(&nodes, map) {
            println!("  beside: {person}");
        }
        for goal in goals.iter().filter(|goal| goal.kind == Kind::Exit) {
            println!("  {}: {}", goal.name, walk.obstacle(goal, &nodes, names));
        }
        for goal in goals
            .iter()
            .filter(|goal| !goal.is_done && goal.min.is_finite())
        {
            println!(
                "  not reached: {:?} {} at {:.0}",
                goal.kind,
                goal.name,
                goal.min.midpoint(goal.max)
            );
        }
        false
    }
}

#[test]
fn the_way_leads_around_a_wall_to_the_key_before_the_exit() {
    use headwater_test_game::{GAME, TempDir, map_of_boxes, write};

    let root = TempDir::new();
    write(root.path());
    let game = Game::open(root.path(), GAME).unwrap();
    let floor = [[-400.0, -400.0, -16.0], [400.0, 400.0, 0.0]];
    let wall = [[80.0, -60.0, 0.0], [90.0, 60.0, 120.0]];
    let key = [[250.0, -16.0, 40.0], [258.0, 16.0, 80.0]];
    let exit = [[-220.0, -80.0, 0.0], [-180.0, 80.0, 100.0]];
    let text = r#"
{ "classname" "worldspawn" }
{ "classname" "info_player_start" "origin" "0 0 2" }
{ "classname" "func_button" "model" "*1" "spawnflags" "1025" "OnPressed" "exit,Enable,,0,1" }
{ "classname" "trigger_changelevel" "model" "*2" "targetname" "exit" "map" "out" "StartDisabled" "1" }
"#;
    let file = map_of_boxes(&[vec![floor, wall], vec![key], vec![exit]], text);
    let map = Map::read(&file.encode()).unwrap();
    let mut stage = Stage::new(
        &game,
        map,
        &["straight".into()],
        Neighbours::default(),
        None,
    );
    let path = root.path().join("way");
    std::fs::write(&path, "200 0 8\nuse=254,0,60\n-200,0,8\n").unwrap();
    stage.read_way(&path);
    assert!(stage.go());
    assert_eq!(stage.walk.logic.exit.unwrap().map, "out");
}

#[test]
fn the_walk_aims_for_the_foot_of_an_inclined_ladder() {
    let deck = [[-100.0, -100.0, 298.0], [-20.0, 100.0, 314.0]];
    let text = r#"
{ "classname" "worldspawn" }
{ "classname" "func_useableladder" "point0" "0 0 314" "point1" "28 0 0" "origin" "14 0 157" }
"#;
    let file = headwater_test_game::map_of_boxes(&[vec![deck]], text);
    let map = Map::read(&file.encode()).unwrap();
    let solids = Solids::new(&map, &Models::default());
    let mut logic = Logic::new(map.into(), solids, true);
    let mut player = Player::new(PLACEHOLDERS, DVec3::ZERO);
    logic.tick(&mut player, &Controls::default(), false);
    let mut ways = Vec::new();
    let foot = DVec3::new(28.0, 0.0, 0.0);
    climb(&logic, foot + DVec3::X * 32.0, &mut ways);
    assert!(
        ways.iter()
            .any(|(_, way)| matches!(way, Way::Climb(near) if *near == foot))
    );
}
