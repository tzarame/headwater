//! What the files tell of the boat of the canals and of the buggy and the cranes of the coast:
//! `docs/behaviour/vehicles.md`, sections 2 to 4, 15.2 to 15.4 and 15.10. Where a file is missing or damaged, the numbers of that document are used.

use std::collections::BTreeMap;

use glam::{Affine3A, DVec3, Vec3};
use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::keyvalues::{self, Pair, Value, find_text};

use crate::acting::dialed;
use crate::models::{self, Model};
use crate::objects::Wish;
use crate::pose::Library;

pub const AIRBOAT: &str = "prop_vehicle_airboat";
/// The buggy, and armoured cars that nobody drives.
pub const JEEP: &str = "prop_vehicle_jeep";
/// Somebody sits in it and turns it, but it stands where it is.
pub const CRANE: &str = "prop_vehicle_crane";
/// What hangs on its cable.
pub const MAGNET: &str = "phys_magnet";
const BUGGY: &[u8] = b"models/buggy.mdl";
/// Walls that stop nothing else.
pub const WALL: &str = "func_vehicleclip";
const LARGEST_SCRIPT: u64 = 1 << 20;
/// Units a second in a mile an hour.
const MILE: f64 = 17.6;

/// How it can look: with and without its gun, and with a propeller that is seen or only a blur. The
/// number chooses the parts of the model.
pub const STILL: &str = "still";
pub const STILL_WITH_GUN: &str = "still with gun";
pub const FAST: &str = "fast";
pub const FAST_WITH_GUN: &str = "fast with gun";
const LOOKS: [(&str, usize); 4] = [
    (STILL, 2),
    (STILL_WITH_GUN, 3),
    (FAST, 4),
    (FAST_WITH_GUN, 5),
];

/// The driver looks from this point.
const EYES: &str = "vehicle_driver_eyes";
/// Its lamp.
const LAMPS: [&str; 2] = ["vehicle_headlight", "headlight"];
const SEAT: &str = "vehicle_feet_passenger0";
const ENGINE: &str = "vehicle_engine";
/// The points below its floats, two in front and two behind, left and right.
const SUPPORTS: [&str; 4] = ["raytrace_fl", "raytrace_fr", "raytrace_rl", "raytrace_rr"];
/// Below this point behind its stern there are rings on the water. They are seen from above in these pictures.
/// A third one of the game is a strip with foam at both sides, which these rings do without.
const WAKE: &str = "splash_pt";
const GUN: &str = "gun";
const MUZZLE: &str = "muzzle";
/// What is seen of its bullets, and of those of others like it.
pub(crate) const TRACE: &str = "effects/gunshiptracer";
pub(crate) const WAKES: [&str; 2] = ["effects/splashwake1", "effects/splashwake3"];

/// What turns or moves the parts of a buggy: its gun, the wheels in front, the needle, the height of each wheel
/// and how it is turned.
pub const DIALS_OF_BUGGY: [&str; 12] = [
    "vehicle_weapon_yaw",
    "vehicle_weapon_pitch",
    "vehicle_steer",
    "vehicle_guage",
    "vehicle_wheel_fl_height",
    "vehicle_wheel_fr_height",
    "vehicle_wheel_rl_height",
    "vehicle_wheel_rr_height",
    "vehicle_wheel_fl_spin",
    "vehicle_wheel_fr_spin",
    "vehicle_wheel_rl_spin",
    "vehicle_wheel_rr_spin",
];
/// The middle of each wheel, front and rear, left and right.
const WHEELS: [(&str, [f64; 3]); 4] = [
    ("wheel_fl", [-41.0, 43.0, 19.0]),
    ("wheel_fr", [41.0, 43.0, 19.0]),
    ("wheel_rl", [-42.0, -92.0, 21.0]),
    ("wheel_rr", [42.0, -92.0, 21.0]),
];
/// Where the ways into a buggy and out of it begin and end, as below.
const ENTERS_OF_BUGGY: [(&str, [f64; 3]); 4] = [
    ("enter1", [-64.0, -37.0, 54.0]),
    ("enter2", [64.0, -37.0, 54.0]),
    ("enter3", [-6.0, 42.0, 94.0]),
    ("enter4", [0.0, -141.0, 54.0]),
];
const EXITS_OF_BUGGY: [(&str, [f64; 3]); 4] = [
    ("exit1", [-69.0, -2.0, 54.0]),
    ("exit2", [69.0, -2.0, 54.0]),
    ("exit3", [-6.0, 22.0, 97.0]),
    ("exit4", [0.0, -141.0, 54.0]),
];
const EXITS_ON_ITS_BACK: [(&str, [f64; 3]); 4] = [
    ("exit7", [-67.0, -30.0, 19.0]),
    ("exit8", [67.0, -30.0, 19.0]),
    ("exit5", [0.0, -43.0, -38.0]),
    ("exit6", [0.0, -43.0, -38.0]),
];

/// The end of the boom of a crane, and what moves it from 0, as far up as it gets, to 2.
const TIP: &str = "cable_tip";
/// From here a second cable goes there.
const MAST: &str = "armcable_base";
pub const BOOM: &str = "armextensionpose";
pub const BOOM_IS_OUT: f64 = 2.0;
const ENTERS_CRANE: [(&str, [f64; 3]); 1] = [("enter", [125.0, 85.0, -23.0])];
const EXITS_CRANE: [(&str, [f64; 3]); 1] = [("exit", [125.0, 85.0, -23.0])];

/// Where it is entered, and where it is left while it stands upright and while it lies on its back, in
/// the order in which these places are tried.
const ENTERS: [(&str, [f64; 3]); 8] = [
    ("enter1", [-64.0, 3.0, 64.0]),
    ("enter2", [64.0, 3.0, 64.0]),
    ("enter3", [0.0, 76.0, 64.0]),
    ("enter4", [-64.0, 3.0, 18.0]),
    ("enter5", [64.0, 3.0, 18.0]),
    ("enter6", [0.0, 76.0, 19.0]),
    ("enter7", [0.0, -145.0, 16.0]),
    ("enter8", [0.0, -145.0, 64.0]),
];
const EXITS: [(&str, [f64; 3]); 7] = [
    ("exit1", [-64.0, 20.0, 64.0]),
    ("exit2", [64.0, 20.0, 64.0]),
    ("exit3", [0.0, 90.0, 64.0]),
    ("exit8", [-64.0, 64.0, 64.0]),
    ("exit9", [64.0, 64.0, 64.0]),
    ("exit10", [0.0, -120.0, 64.0]),
    ("exit4", [0.0, -8.0, -66.0]),
];
const EXITS_ON_THE_BACK: [(&str, [f64; 3]); 4] = [
    ("exit5", [0.0, -8.0, -66.0]),
    ("exit6", [-64.0, 0.0, -7.0]),
    ("exit7", [64.0, 0.0, -7.0]),
    ("exit4", [0.0, -8.0, -66.0]),
];
/// For a movement that the model does not have, in seconds.
const USUAL_TIME: f64 = 1.0;

/// All places are in its own space: x to the right, y ahead.
#[derive(Clone, Debug, PartialEq)]
pub struct Vehicle {
    pub mass: f64,
    /// The centre of its mass.
    pub middle: DVec3,
    /// Ahead and back, in units a second.
    pub top_speed: [f64; 2],
    /// How fast the rudder goes aside while it stands and at its top speed, and back, as shares of the
    /// whole way in a second.
    pub steering: [f64; 3],
    pub eyes: DVec3,
    pub lamp: DVec3,
    /// Of the feet of the driver.
    pub seat: DVec3,
    pub supports: [DVec3; 4],
    pub wake: DVec3,
    /// What the gun turns around, and the end of its barrel while it points ahead.
    pub gun: DVec3,
    pub muzzle: DVec3,
    pub enters: Vec<Way>,
    pub exits: Vec<Way>,
    pub exits_on_the_back: Vec<Way>,
    /// `None` for all but a buggy.
    pub wheels: Option<Wheels>,
    /// Only a crane has one, and the upper end of the cable that holds it.
    pub boom: Option<Boom>,
    pub mast: DVec3,
}

/// Where the end of a boom is, evenly from 0 to [`BOOM_IS_OUT`]. The farther it is out, the farther from the axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Boom([DVec3; 9]);

impl Default for Boom {
    /// Both ends as the document has them, and a circle between them.
    fn default() -> Self {
        Self(std::array::from_fn(|n| {
            let (sin, cos) = (28.2 + 43.1 * n as f64 / 8.0).to_radians().sin_cos();
            DVec3::new(0.0, 102.0 + 1271.0 * sin, 71.0 + 1271.0 * cos)
        }))
    }
}

impl Boom {
    pub fn end(&self, out: f64) -> DVec3 {
        between(&self.0, out / BOOM_IS_OUT)
    }

    /// How far it has to be out to reach so far from the axis.
    pub fn out_for(&self, reach: f64) -> f64 {
        let far = |n: usize| self.0[n].truncate().length();
        let last = self.0.len() - 1;
        let next = (1..last).find(|n| far(*n) >= reach).unwrap_or(last);
        let share = (reach - far(next - 1)) / (far(next) - far(next - 1));
        (next as f64 - 1.0 + share.clamp(0.0, 1.0)) / last as f64 * BOOM_IS_OUT
    }

    /// As the model has it.
    fn of_model(name: &GamePath, model: &Model, library: &mut Library) -> Option<Self> {
        let motion = model.motion.as_ref()?;
        let dials = library.dials(name);
        dials.iter().find(|dial| dial.parameter == BOOM)?;
        let mut ends = [DVec3::ZERO; 9];
        for (n, end) in ends.iter_mut().enumerate() {
            let out = BOOM_IS_OUT * n as f64 / 8.0;
            let pose = dialed(motion, Affine3A::IDENTITY, 0.0, &dials, &[(BOOM, out)]);
            let tip = model.point(Affine3A::IDENTITY, TIP, Some(&pose))?;
            *end = Vec3::from(tip.translation).as_dvec3();
        }
        let far = ends.map(|end| end.truncate().length());
        far.is_sorted_by(|a, b| a < b).then_some(Self(ends))
    }
}

/// What a buggy rolls on. All of them in the order front left, front right, rear left, rear right.
#[derive(Clone, Debug, PartialEq)]
pub struct Wheels {
    /// Their middles, with the height while the body is lifted, and how far they go up from there.
    pub places: [DVec3; 4],
    pub travels: [f64; 4],
    pub radii: [f64; 4],
    /// The top speed while it is boosted, for how many seconds that lasts, and how long the rest after it.
    pub boost: [f64; 3],
    /// How far the front wheels turn, in degrees, up to the first of these speeds, from the second one on, and
    /// while it is boosted.
    pub turns: [f64; 3],
    pub paces: [f64; 2],
    /// The more the driver turns, the faster they do: this power of it.
    pub bend: f64,
    /// Where the engine is. Under water it dies.
    pub engine: DVec3,
}

/// How somebody gets in or out.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// Where the eyes are at its outer end.
    pub place: DVec3,
    pub seconds: f64,
    /// Where they are meanwhile, evenly. Never empty.
    pub eyes: Vec<DVec3>,
    /// The same for the direction in which they look. In the end that is along the nose.
    pub looks: Vec<DVec3>,
}

impl Way {
    /// Where the eyes are when this share of the time has passed.
    pub fn at(&self, share: f64) -> DVec3 {
        between(&self.eyes, share)
    }

    /// Where they look then: pitch and yaw in degrees, seen from the vehicle.
    pub fn look_at(&self, share: f64) -> [f64; 2] {
        let look = between(&self.looks, share);
        let pitch = -look.z.atan2(look.truncate().length());
        [pitch, look.y.atan2(look.x)].map(f64::to_degrees)
    }
}

fn between(all: &[DVec3], share: f64) -> DVec3 {
    let last = all.len() - 1;
    let place = share.clamp(0.0, 1.0) * last as f64;
    let first = (place as usize).min(last);
    all[first].lerp(all[(first + 1).min(last)], place - first as f64)
}

impl Default for Vehicle {
    fn default() -> Self {
        let inside = DVec3::new(0.0, -8.0, 58.0);
        let enter = |(_, place): (&str, [f64; 3])| Way {
            place: place.into(),
            seconds: USUAL_TIME,
            eyes: vec![place.into(), inside],
            looks: vec![DVec3::Y],
        };
        let exit = |(_, place): (&str, [f64; 3])| Way {
            place: place.into(),
            seconds: USUAL_TIME,
            eyes: vec![inside, place.into()],
            looks: vec![DVec3::Y],
        };
        Self {
            mass: 500.0,
            middle: DVec3::new(0.0, 5.0, -10.0),
            top_speed: [34.0 * MILE; 2],
            steering: [8.0, 3.0, 8.0],
            eyes: DVec3::new(0.0, -11.0, 62.0),
            lamp: DVec3::new(0.0, 40.0, 40.0),
            seat: DVec3::new(0.0, -11.0, 34.0),
            supports: [[-35.0, 63.0], [35.0, 63.0], [-29.0, -57.0], [29.0, -57.0]]
                .map(|[x, y]| DVec3::new(x, y, 0.0)),
            wake: DVec3::new(0.0, -110.0, 0.0),
            gun: DVec3::new(30.0, 32.0, 39.0),
            muzzle: DVec3::new(30.0, 67.0, 39.0),
            enters: ENTERS.map(enter).into(),
            exits: EXITS.map(exit).into(),
            exits_on_the_back: EXITS_ON_THE_BACK.map(exit).into(),
            wheels: None,
            boom: None,
            mast: DVec3::new(0.0, -53.0, 476.0),
        }
    }
}

/// Whether the player can sit in it: in all that is driven, and in cranes.
pub fn has_seat(entity: &Entity) -> bool {
    is_driven(entity) || entity.class() == CRANE.as_bytes()
}

/// Whether the player can drive it.
pub fn is_driven(entity: &Entity) -> bool {
    let is_buggy = || {
        let model = entity.get("model").unwrap_or_default();
        entity.class() == JEEP.as_bytes() && model.eq_ignore_ascii_case(BUGGY)
    };
    entity.class() == AIRBOAT.as_bytes() || is_buggy()
}

/// The pictures that a map with a boat needs later.
pub(crate) fn pictures(map: &Map) -> impl Iterator<Item = &'static str> {
    let mut all = map.entities.iter();
    let has_boat = all.any(|own| own.class() == AIRBOAT.as_bytes());
    let names = WAKES.into_iter().chain([TRACE]);
    names.filter(move |_| has_boat)
}

/// The looks that are loaded besides the first one.
pub(crate) fn wishes(class: &[u8]) -> impl Iterator<Item = Wish> + use<> {
    let is_it = class == AIRBOAT.as_bytes();
    let looks = LOOKS.into_iter().filter(move |_| is_it);
    looks.map(|(name, body)| Wish::Body(name.to_owned(), body))
}

/// The parts of the model that are seen at first.
pub(crate) fn body(class: &[u8]) -> Option<usize> {
    (class == AIRBOAT.as_bytes()).then_some(LOOKS[0].1)
}

/// Reads what the map puts there. What is wrong with its files is added to `warnings`.
pub(crate) fn load(
    game: &Game,
    entity: &Entity,
    name: &GamePath,
    model: &Model,
    library: &mut Library,
    warnings: &mut Vec<String>,
) -> Vehicle {
    if entity.class() == CRANE.as_bytes() {
        // Its script is about nothing that is here.
        let mut crane = Vehicle::crane();
        crane.take_points(name, model, library);
        crane.boom = Boom::of_model(name, model, library).or(crane.boom);
        return crane;
    }
    let is_boat = entity.class() == AIRBOAT.as_bytes();
    let mut vehicle = if is_boat {
        Vehicle::default()
    } else {
        Vehicle::buggy()
    };
    if let Err(reason) = vehicle.read_script(game, entity) {
        let class = String::from_utf8_lossy(entity.class());
        let warning = format!("{reason}; {class} drives with the usual numbers");
        if !warnings.contains(&warning) {
            warnings.push(warning);
        }
    }
    vehicle.take_points(name, model, library);
    vehicle
}

impl Vehicle {
    /// The cranes of the coast (15.10).
    pub fn crane() -> Self {
        let inside = DVec3::new(84.0, 147.0, 126.0);
        let way = |(_, place): (&str, [f64; 3])| Way {
            place: place.into(),
            seconds: 3.0,
            eyes: vec![place.into(), inside],
            looks: vec![DVec3::Y],
        };
        let back = |way: Way| Way {
            eyes: way.eyes.into_iter().rev().collect(),
            ..way
        };
        Self {
            eyes: inside,
            seat: inside - DVec3::Z * 56.0,
            enters: ENTERS_CRANE.map(way).into(),
            exits: EXITS_CRANE.map(way).map(back).into(),
            exits_on_the_back: EXITS_CRANE.map(way).map(back).into(),
            boom: Some(Boom::default()),
            ..Self::default()
        }
    }

    /// The buggy of the coast (15.2 to 15.4).
    pub fn buggy() -> Self {
        let inside = DVec3::new(-9.0, -42.0, 55.0);
        let way = |ends: [DVec3; 2], place: [f64; 3]| Way {
            place: place.into(),
            seconds: USUAL_TIME,
            eyes: ends.into(),
            looks: vec![DVec3::Y],
        };
        let enter = |(_, place): (&str, [f64; 3])| way([place.into(), inside], place);
        let exit = |(_, place): (&str, [f64; 3])| way([inside, place.into()], place);
        // The parameters of the model let them down to here and up to there.
        let [front, rear] = [[11.0, 25.6], [13.3, 27.1]];
        let heights = [front, front, rear, rear];
        let mut places = WHEELS.map(|(_, place)| DVec3::from(place));
        for (place, [low, _]) in places.iter_mut().zip(heights) {
            place.z = low;
        }
        Self {
            mass: 1000.0,
            middle: DVec3::new(0.0, -30.0, 12.0),
            top_speed: [35.0 * MILE, 14.0 * MILE],
            steering: [4.0, 2.0, 4.0],
            eyes: inside,
            seat: DVec3::new(-9.0, -47.0, 23.0),
            gun: DVec3::new(17.0, 17.0, 50.0),
            muzzle: DVec3::new(17.0, 30.0, 50.0),
            enters: ENTERS_OF_BUGGY.map(enter).into(),
            exits: EXITS_OF_BUGGY.map(exit).into(),
            exits_on_the_back: EXITS_ON_ITS_BACK.map(exit).into(),
            wheels: Some(Wheels {
                places,
                travels: heights.map(|[low, high]| high - low),
                radii: [18.0, 18.0, 22.0, 22.0],
                boost: [50.0 * MILE, 3.0, 3.0],
                turns: [50.0, 18.0, 11.0],
                paces: [14.0 * MILE, 20.0 * MILE],
                bend: 1.4,
                engine: DVec3::new(0.0, -75.0, 34.0),
            }),
            ..Self::default()
        }
    }

    fn read_script(&mut self, game: &Game, entity: &Entity) -> Result<(), String> {
        let name = String::from_utf8_lossy(entity.get("vehiclescript").unwrap_or_default());
        let path = GamePath::new(&*name)?;
        if !path.lowercase().starts_with(b"scripts/") {
            return Err(format!("{path}: no script lies there"));
        }
        let file = models::read(game, &path, LARGEST_SCRIPT)?;
        let file = file.ok_or_else(|| format!("{path}: the file is not found"))?;
        let document =
            keyvalues::parse(&file.data).map_err(|reason| format!("{path}: {reason}"))?;
        self.take_script(&document.pairs);
        Ok(())
    }

    fn take_script(&mut self, pairs: &[Pair]) {
        let vehicle = block(pairs, "vehicle");
        let numbers = |name: &str, key: &str| -> Option<Vec<f64>> {
            let text = find_text(block(vehicle, name), key)?;
            let numbers = text.split_whitespace().map(|word| word.parse().ok());
            let numbers: Option<Vec<f64>> = numbers.collect();
            numbers.filter(|all| all.iter().all(|n| n.is_finite()))
        };
        // Damaged files can ask for anything.
        let number = |name: &str, key: &str, usual: f64, [least, most]: [f64; 2]| {
            let own = numbers(name, key).and_then(|all| all.first().copied());
            own.filter(|n| (least..=most).contains(n)).unwrap_or(usual)
        };
        self.mass = number("body", "massoverride", self.mass, [50.0, 5000.0]);
        if let Some([x, y, z]) = numbers("body", "masscenteroverride").as_deref()
            && [x, y, z].iter().all(|n| n.abs() <= 100.0)
        {
            self.middle = DVec3::new(*x, *y, *z);
        }
        let speed =
            |key: &str, usual: f64| number("engine", key, usual / MILE, [1.0, 200.0]) * MILE;
        let [ahead, back] = self.top_speed;
        self.top_speed = [speed("maxspeed", ahead), speed("maxreversespeed", back)];
        let rate = |key: &str, usual: f64| number("steering", key, usual, [0.1, 100.0]);
        let [slow, fast, rest] = self.steering;
        self.steering = [
            rate("slowsteeringrate", slow),
            rate("faststeeringrate", fast),
            rate("steeringrestrateslow", rest),
        ];
        let Some(wheels) = &mut self.wheels else {
            return;
        };
        let boost = block(block(vehicle, "engine"), "boost");
        let of_boost = |key: &str, usual: f64, [least, most]: [f64; 2]| {
            let own = find_text(boost, key).and_then(|text| text.trim().parse().ok());
            own.filter(|n: &f64| (least..=most).contains(n))
                .unwrap_or(usual)
        };
        let [fastest, lasts, rests] = wheels.boost;
        wheels.boost = [
            of_boost("maxspeed", fastest / MILE, [1.0, 200.0]) * MILE,
            of_boost("duration", lasts, [0.0, 60.0]),
            of_boost("delay", rests, [0.0, 60.0]),
        ];
        let turn = |key: &str, usual: f64| number("steering", key, usual, [1.0, 80.0]);
        let [slow, fast, boosted] = wheels.turns;
        wheels.turns = [
            turn("degreesslow", slow),
            turn("degreesfast", fast),
            turn("degreesboost", boosted),
        ];
        let pace =
            |key: &str, usual: f64| number("steering", key, usual / MILE, [0.0, 200.0]) * MILE;
        let [slow, fast] = wheels.paces;
        let paces = [pace("slowcarspeed", slow), pace("fastcarspeed", fast)];
        if paces[0] < paces[1] {
            wheels.paces = paces;
        }
        wheels.bend = number("steering", "steeringexponent", wheels.bend, [0.5, 4.0]);
        // One block for each axle.
        let is_axle = |pair: &&Pair| pair.key.eq_ignore_ascii_case("axle");
        for (n, axle) in vehicle.iter().filter(is_axle).take(2).enumerate() {
            let Value::Block(axle) = &axle.value else {
                continue;
            };
            let radius = find_text(block(axle, "wheel"), "radius");
            let radius = radius.and_then(|text| text.trim().parse().ok());
            if let Some(radius) = radius.filter(|n: &f64| (5.0..=50.0).contains(n)) {
                wheels.radii[2 * n] = radius;
                wheels.radii[2 * n + 1] = radius;
            }
        }
    }

    fn take_points(&mut self, name: &GamePath, model: &Model, library: &mut Library) {
        let point = |name: &str| {
            let place = model.point(Affine3A::IDENTITY, name, None)?;
            let place = Vec3::from(place.translation).as_dvec3();
            place.is_finite().then_some(place)
        };
        self.eyes = point(EYES).unwrap_or(self.eyes);
        self.lamp = LAMPS.into_iter().find_map(point).unwrap_or(self.lamp);
        self.seat = point(SEAT).unwrap_or(self.seat);
        if let Some(wheels) = &mut self.wheels {
            wheels.engine = point(ENGINE).unwrap_or(wheels.engine);
        }
        self.wake = point(WAKE).unwrap_or(self.wake);
        self.gun = point(GUN).unwrap_or(self.gun);
        self.muzzle = point(MUZZLE).unwrap_or(self.muzzle);
        for (support, name) in self.supports.iter_mut().zip(SUPPORTS) {
            // They are felt for from above, and it stands on what is below them.
            *support = point(name).map_or(*support, |place| place.with_z(0.0));
        }
        let mut read = |ways: &mut Vec<Way>, names: &[(&str, [f64; 3])]| {
            for (way, (sequence, _)) in ways.iter_mut().zip(names) {
                way.place = point(sequence).unwrap_or(way.place);
                if let Some((seconds, places)) = library.way_of(name, sequence, EYES) {
                    way.seconds = seconds;
                    let eyes = places.iter().map(|place| place.translation);
                    way.eyes = eyes.map(|place| place.as_dvec3()).collect();
                    let looks = places.iter().map(|place| place.matrix3.x_axis);
                    way.looks = looks.map(|look| look.as_dvec3()).collect();
                }
            }
        };
        self.mast = point(MAST).unwrap_or(self.mast);
        if self.boom.is_some() {
            read(&mut self.enters, &ENTERS_CRANE);
            read(&mut self.exits, &EXITS_CRANE);
            return;
        }
        let Some(wheels) = &mut self.wheels else {
            read(&mut self.enters, &ENTERS);
            read(&mut self.exits, &EXITS);
            read(&mut self.exits_on_the_back, &EXITS_ON_THE_BACK);
            return;
        };
        read(&mut self.enters, &ENTERS_OF_BUGGY);
        read(&mut self.exits, &EXITS_OF_BUGGY);
        read(&mut self.exits_on_the_back, &EXITS_ON_ITS_BACK);
        for (wheel, (name, _)) in wheels.places.iter_mut().zip(WHEELS) {
            // The height there is that of a wheel that is pressed in.
            *wheel = point(name).map_or(*wheel, |place| place.with_z(wheel.z));
        }
    }
}

fn block<'a>(pairs: &'a [Pair], name: &str) -> &'a [Pair] {
    let found = pairs
        .iter()
        .find(|pair| pair.key.eq_ignore_ascii_case(name));
    match found.map(|pair| &pair.value) {
        Some(Value::Block(block)) => block,
        _ => &[],
    }
}

/// By number of the entity.
pub type Vehicles = BTreeMap<usize, std::rc::Rc<Vehicle>>;

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vehicle {
        let mut vehicle = Vehicle::default();
        vehicle.take_script(&keyvalues::parse(text.as_bytes()).unwrap().pairs);
        vehicle
    }

    /// `docs/behaviour/vehicles.md`, section 13, the last but one check.
    #[test]
    fn a_damaged_script_leaves_the_usual_numbers() {
        let usual = Vehicle::default();
        assert_eq!(usual.top_speed[0].round(), 598.0);
        let own = read(
            r#""Vehicle" {
                "Body" { "massOverride" "700" "massCenterOverride" "1 2 3" }
                "engine" { "maxspeed" "20" "maxReverseSpeed" "10" }
                "steering" { "slowSteeringRate" "4" "fastSteeringRate" "2" "steeringRestRateSlow" "6" }
            }"#,
        );
        assert_eq!((own.mass, own.middle), (700.0, DVec3::new(1.0, 2.0, 3.0)));
        assert_eq!(own.top_speed, [352.0, 176.0]);
        assert_eq!(own.steering, [4.0, 2.0, 6.0]);
        for bad in ["0", "1e9", "nan", "inf", "-5", "x", ""] {
            let text = format!(
                r#""vehicle" {{ "body" {{ "massoverride" "{bad}" "masscenteroverride" "0 {bad}" }}
                "engine" {{ "maxspeed" "{bad}" "maxreversespeed" "{bad}" }}
                "steering" {{ "slowsteeringrate" "{bad}" "faststeeringrate" "{bad}" }} }}"#
            );
            assert_eq!(read(&text), usual, "{bad}");
        }
        assert_eq!(
            read(r#""vehicle" "none" "engine" { "maxspeed" "20" }"#),
            usual
        );
        // Half of the way, and never past its ends.
        let way = &usual.enters[0];
        assert_eq!(way.at(0.5), DVec3::new(-32.0, -2.5, 61.0));
        assert_eq!([way.at(-1.0), way.at(9.0)], [way.eyes[0], way.eyes[1]]);
    }
}
