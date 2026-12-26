//! Fire, smoke, blood and splashes as the particle files of the game describe them. What the actions in
//! these files mean: `docs/formats/particles.md`, sections 2 to 7. An action that is not described there is
//! left out.
//!
//! The logic of the game only tells where such a thing is and since when. Everything here is for the eyes
//! and in no save: something that has gone on for a while is brought to where it would be now.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use glam::{Affine3A, DAffine3, Quat, Vec2, Vec3};
use headwater_files::Game;
use headwater_formats::bsp::{Entity, Map};
use headwater_formats::keyvalues::{self, Pair, Value};
use headwater_formats::particles::{self as file, Action, Values};
use headwater_formats::{vmt, vtf};

use crate::effects::{Eyes, Strip, Strips};
use crate::geometry::{NO_LIGHT, Vertex};
use crate::materials::{Kind, Materials};

const MANIFEST: &str = "particles/particles_manifest.txt";
/// The list does not name this one, but the sparks and the dust in it are what we want (section 5.1).
const IMPACTS: &str = "particles/impact_fx.pcf";
const LARGEST_LIST: u64 = 1 << 20;

// Section 7. shortcut: every ARM machine counts as a handheld console. Ask the player once such a machine
// is faster than that.
const IS_CONSOLE: bool = cfg!(target_arch = "aarch64");
/// This share of most particles is there, and each covers so much more.
const SHARE: f32 = if IS_CONSOLE { 0.5 } else { 1.0 };
/// The smoke of a rocket is thicker, and fewer of its particles are enough (section 4).
const SHARE_OF_TRAIL: f32 = if IS_CONSOLE { 0.25 } else { 1.0 };
const SMOKE_OF_TRAIL: &str = "rocket_smoke_trail";
/// Of a whole map at once.
const MOST: usize = if IS_CONSOLE { 512 } else { 2048 };
/// Farther away there is half of them, and beyond the second one only the flames.
const FAR: f32 = 1000.0;
const VERY_FAR: f32 = 3000.0;

/// Blood and splashes send out particles for so many seconds at most: 0.7 is the longest in the files.
const BURST_LASTS: f64 = 1.0;
/// Added to their numbers: those of the logic are smaller.
const BURSTS: u64 = 1 << 63;

/// Steps are no longer than this, in seconds, as all systems of the game ask for it.
const LONGEST_STEP: f64 = 0.1;
/// So long, in seconds, something is followed that has gone on before anybody looked: the smoke of the
/// fires lives for four at most.
const LONGEST_PAST: f64 = 6.0;
/// The most that a file can ask for, each far above those of the game: seconds of a life, particles in a
/// second and at once, units.
const LONGEST_LIFE: f32 = 60.0;
const MOST_IN_A_SECOND: f32 = 2000.0;
const FARTHEST: f32 = 4096.0;

/// Materials tell the radius of a particle as a share of the width of the picture: of one of 4:3 with the
/// usual 75 degrees, whatever the player looks through (section 5.2). This is its width at a distance of 1.
const PICTURE_WIDTH: f32 = 1.535;

/// The seconds that `drag` is told for: with these the smoke of the game fills the boxes of its systems.
const DRAG_TIME: f32 = 1.0 / 40.0;

/// What burns: a thing, and somebody.
pub const THING: &str = "env_fire_tiny";
pub const SOMEBODY: &str = "burning_character";
/// A rocket leaves fire and smoke behind it.
pub const ROCKET: &str = "rocket_smoke";

/// What is shot down leaves a tail of smoke, and pieces burn where they lie.
pub const ENGINE: &str = "burning_engine_01";
pub const PIECE: &str = "burning_gib_01";
/// A vehicle that is left where it was shot.
pub const WRECK: &str = "env_fire_large_smoke";
/// An antlion bursts.
pub const BURST: &str = "antliongib";
/// Somebody is torn in two, and a barnacle dies.
pub const TORN: &str = "blood_zombie_split";
pub const VOMIT: &str = "vomit_barnacle";

const BLOOD: [&str; 5] = [
    "blood_impact_red_01",
    "blood_impact_zombie_01",
    "blood_impact_green_01",
    "blood_impact_antlion_01",
    "blood_impact_synth_01",
];
/// Into water and into slime.
const SPLASHES: [&str; 2] = ["water_splash_01", "slime_splash_01"];
/// The same without drops, for bullets: only the column and the ring, which have these materials.
const SMALL_SPLASHES: [&str; 2] = ["water_splash_01 small", "slime_splash_01 small"];
const OF_SMALL: [&str; 2] = ["splash01", "splashwake3"];

/// The light of a spark: one picture for a moment (section 5.5).
pub const FLARE: &str = "flare of a spark";
const FLARE_PICTURE: &str = "effects/yellowflare";
const FLARE_RADIUS: f32 = 16.0;
const FLARE_TIME: f32 = 0.1;

/// From metal that meets metal, and from metal that is shot.
pub const SPARKS: &str = "ricochet_sparks";
const METAL: &str = "impact_metal";
/// A cloud that stays for seconds, and a small puff.
pub const DUST: [&str; 2] = ["impact_concrete_child_smoke", "impact_concrete_child_base"];
/// The smoke of an explosion.
pub const SMOKE: &str = "impact_generic_smoke";

/// Crumbs of a wall, with the pictures that they have. No file of the game describes them, so all numbers
/// are our own, within what the description allows: 4 to 6 for half a second.
const CRUMBS: [(&str, [&str; 2]); 4] = [
    (
        "crumbs of stone",
        ["effects/fleck_cement1", "effects/fleck_cement2"],
    ),
    (
        "crumbs of wood",
        ["effects/fleck_wood1", "effects/fleck_wood2"],
    ),
    (
        "crumbs of tiles",
        ["effects/fleck_tile1", "effects/fleck_tile2"],
    ),
    (
        "crumbs of glass",
        ["effects/fleck_glass1", "effects/fleck_glass2"],
    ),
];

/// Clouds that no file of the game describes. Their numbers are in `docs/behaviour/enemies.md`, 13.9.
struct Cloud {
    name: &'static str,
    /// So many at once, or so many in a second for so many seconds.
    count: f32,
    flow: [f32; 2],
    /// They appear so far around the place, and how much of that is up and down.
    around: f32,
    height: f32,
    /// How wide they are first and last.
    width: [f32; 2],
    alpha: f32,
    life: f32,
    /// How fast they go apart and up.
    speed: [f32; 2],
}

/// An antlion comes out of the ground and goes into it, the guard of the antlions comes, and bait falls.
pub const LION_COMES: &str = "dust of an antlion that comes";
pub const LION_GOES: &str = "dust of an antlion that goes";
pub const GUARD_COMES: &str = "dust of the antlion guard";
pub const BAIT_FALLS: &str = "spores of bait";
/// One of the clouds around the hammer of a thumper that is felt 256 units away. It goes along X.
pub const THUMPS: &str = "dust of a thumper";
const THUMPER_REACH: f32 = 256.0;
/// `env_dustpuff` with a scale of 100. A size changes the speed as well, so there is one for those of the maps
/// that move by a part of their size, and one for those that move by several times that.
pub const PUFFS: [&str; 2] = ["slow puff of dust", "fast puff of dust"];

const CLOUD_PICTURE: &str = "particle/particle_smokegrenade";
const CLOUDS: [Cloud; 6] = [
    Cloud {
        name: LION_COMES,
        count: 8.0,
        flow: [0.0; 2],
        around: 30.0,
        height: 0.0,
        width: [24.0, 80.0],
        alpha: 128.0,
        life: 1.3,
        speed: [40.0, 30.0],
    },
    Cloud {
        name: LION_GOES,
        count: 0.0,
        flow: [10.0, 0.63],
        around: 30.0,
        height: 0.0,
        width: [24.0, 64.0],
        alpha: 128.0,
        life: 1.0,
        speed: [40.0, 30.0],
    },
    Cloud {
        name: GUARD_COMES,
        count: 16.0,
        flow: [0.0; 2],
        around: 60.0,
        height: 0.0,
        width: [48.0, 160.0],
        alpha: 128.0,
        life: 2.0,
        speed: [80.0, 60.0],
    },
    Cloud {
        name: BAIT_FALLS,
        count: 12.0,
        flow: [0.0; 2],
        around: 8.0,
        height: 1.0,
        width: [8.0, 48.0],
        alpha: 160.0,
        life: 1.5,
        speed: [40.0, 0.0],
    },
    Cloud {
        name: PUFFS[0],
        count: 8.0,
        flow: [0.0; 2],
        around: 12.5,
        height: 1.0,
        width: [25.0, 100.0],
        alpha: 64.0,
        life: 2.0,
        speed: [15.0, 0.0],
    },
    Cloud {
        name: PUFFS[1],
        count: 8.0,
        flow: [0.0; 2],
        around: 12.5,
        height: 1.0,
        width: [25.0, 100.0],
        alpha: 64.0,
        life: 2.0,
        speed: [200.0, 0.0],
    },
];

/// The clouds that something of this class raises.
fn clouds_of(class: &[u8]) -> &'static [&'static str] {
    match &class.to_ascii_lowercase()[..] {
        b"npc_antlion" => &[LION_COMES, LION_GOES],
        b"npc_antlionguard" => &[GUARD_COMES],
        b"prop_thumper" => &[THUMPS],
        b"env_dustpuff" => &PUFFS,
        _ => &[],
    }
}

/// The dust of a bullet: the cloud with less of everything, its size, its way and its time. The whole one
/// would hide who stands at the wall, and 30 of them would hang there from one gun (section 5.4).
const BULLET_DUST: &str = "impact_concrete_child_smoke of a bullet";
const DUST_SHARE: f32 = 0.3;

/// What flies away from a surface that a bullet meets, by the letter of its kind: effects with their
/// sizes, and how much of the color of the surface is in them.
pub fn of_bullet(letter: &str) -> (&'static [(&'static str, f32)], f32) {
    const CLOUD: (&str, f32) = (BULLET_DUST, DUST_SHARE);
    const PUFF: (&str, f32) = (DUST[1], 1.0);
    let (effects, share): (&[_], _) = match letter {
        "M" | "G" | "V" | "P" => (&[(METAL, 1.0)], 1.0),
        "C" => (&[CLOUD, PUFF, (CRUMBS[0].0, 1.0)], 1.0),
        "D" | "N" => (&[CLOUD, PUFF], 0.7),
        "T" => (&[PUFF, (CRUMBS[2].0, 1.0)], 1.0),
        "W" => (&[(CRUMBS[1].0, 1.0)], 1.0),
        "Y" => (&[(CRUMBS[3].0, 1.0)], 1.0),
        _ => (&[], 1.0),
    };
    (effects, share)
}

/// What flies out of somebody with this surface who is struck.
pub fn of_blow(surface: &str) -> Option<&'static str> {
    let number = match &surface.to_ascii_lowercase()[..] {
        "flesh" | "bloodyflesh" | "armorflesh" => 0,
        "zombieflesh" => 1,
        "alienflesh" => 2,
        "antlion" => 3,
        "strider" | "gunship" => 4,
        _ => return None,
    };
    Some(BLOOD[number])
}

/// What is seen where something falls into water.
pub fn of_splash(is_slime: bool, is_bullet: bool) -> &'static str {
    let all = if is_bullet { SMALL_SPLASHES } else { SPLASHES };
    all[usize::from(is_slime)]
}

/// Fire that spreads over many points of the map (section 5.6).
const FIELD: &str = "env_fire_small_coverage";

/// The effect of an `info_particle_system`. shortcut: `None` for the smoke of `background06`, the only other
/// ones: they stand in the room of the sky, where no particles are drawn. Needed once somebody misses it.
pub fn of_system(entity: &Entity) -> Option<&'static str> {
    let name = entity.get("effect_name")?;
    name.eq_ignore_ascii_case(FIELD.as_bytes()).then_some(FIELD)
}

/// The name of the system for an `env_fire`.
pub fn of_fire(entity: &Entity) -> &'static str {
    let number = |key: &str| entity.numbers::<1>(key).map_or(0.0, |[number]| number);
    let has_smoke = number("spawnflags") as u32 & 2 == 0;
    match (number("firesize"), has_smoke) {
        (..60.0, false) => "env_fire_tiny",
        (..60.0, true) => "env_fire_tiny_smoke",
        (..85.0, false) => "env_fire_small",
        (..85.0, true) => "env_fire_small_smoke",
        (..125.0, false) => "env_fire_medium",
        (..125.0, true) => "env_fire_medium_smoke",
        (_, false) => "env_fire_large",
        (_, true) => "env_fire_large_smoke",
    }
}

/// Something that sends out particles now.
#[derive(Clone, Debug, PartialEq)]
pub struct Source<'a> {
    /// The same for as long as it goes on, and no other one has it.
    pub id: u64,
    /// The name of the system in lower case.
    pub effect: &'a str,
    pub place: DAffine3,
    /// In seconds after the start of the map.
    pub since: f64,
    /// How many of its particles come, 1 for all: a fire that grows has few at first.
    pub strength: f32,
    /// How large it is, 1 for what the file says.
    pub size: f32,
    /// Multiplies the colors.
    pub tint: Vec3,
    /// How long the tails are, 1 for what the file says.
    pub stretch: f32,
    /// The thing on whose body they appear.
    pub body: Option<u32>,
    /// Those that want to appear at any of many points.
    pub points: Rc<[Vec3]>,
}

impl<'a> Source<'a> {
    /// As the file describes it. The number is still missing, but [`Particles::burst`] gives one.
    pub fn new(effect: &'a str, place: DAffine3, since: f64) -> Self {
        Self {
            id: 0,
            effect,
            place,
            since,
            strength: 1.0,
            size: 1.0,
            tint: Vec3::ONE,
            stretch: 1.0,
            body: None,
            points: Rc::default(),
        }
    }
}

/// Where each box for blows of a body is, and its corners there.
pub(crate) type Boxes = Vec<(Affine3A, [Vec3; 2])>;

/// Between two numbers, more often near the first one if the third is above 1.
#[derive(Clone, Copy, Debug)]
struct Between(f32, f32, f32);

impl Between {
    fn read(values: &Values, [min, max, exponent]: [&str; 3]) -> Self {
        let [min, max] = [min, max].map(|name| values.number(name));
        let exponent = values.number(exponent);
        Self(min, max, if exponent > 0.0 { exponent } else { 1.0 })
    }

    fn pick(self, chance: &mut Chance) -> f32 {
        self.0 + (self.1 - self.0) * chance.next().powf(self.2)
    }
}

fn apart(ends: [Vec3; 2], chance: &mut Chance) -> Vec3 {
    let share = Vec3::new(chance.next(), chance.next(), chance.next());
    ends[0] + (ends[1] - ends[0]) * share
}

fn vectors(values: &Values, names: [&str; 2]) -> [Vec3; 2] {
    names.map(|name| Vec3::from(values.vector(name)).clamp_length_max(FARTHEST))
}

/// The parts of a particle that an action can name by a number.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Radius,
    Roll,
    Alpha,
}

impl Field {
    fn new(number: f32) -> Option<Self> {
        match number as i32 {
            3 => Some(Self::Radius),
            4 => Some(Self::Roll),
            7 => Some(Self::Alpha),
            _ => None,
        }
    }
}

/// What tells a new particle how it is.
#[derive(Clone, Debug)]
enum Start {
    Life(Between),
    /// As long as its pictures take at so many in a second.
    LifeOfPictures(f32),
    /// It is this much of its life old already, once the system has lived for so many seconds.
    Age(f32, f32),
    Alpha(Between),
    Radius(Between),
    /// Two colors, and how much of the light of the place is in them.
    Color([Vec3; 2], f32),
    Roll(Between),
    Yaw(Between),
    /// How often it is mirrored.
    Mirror(f32),
    Pictures(Between),
    Sphere {
        distance: Between,
        bias: Vec3,
        /// Where this is not 0 only what is above counts.
        above: Vec3,
        speed: Between,
        own_speed: [Vec3; 2],
    },
    Shift {
        by: [Vec3; 2],
        is_turned: bool,
        /// Counts in radii.
        is_relative: bool,
    },
    Speed([Vec3; 2], bool),
    OnBody(f32),
    Tail(Between),
    Number(Field, Between),
    /// Goes with the seconds that the system has lived.
    ByTime {
        field: Field,
        time: [f32; 2],
        number: [f32; 2],
        /// It multiplies what is there.
        is_share: bool,
    },
}

/// What happens to a particle.
#[derive(Clone, Debug)]
enum Change {
    Move {
        gravity: Vec3,
        /// What is left of the speed after a second.
        left: f32,
    },
    /// Around an axis through the place of the system.
    Twist(Vec3, f32),
    Appear(Between, bool),
    Fade(Between, bool),
    /// The alpha at the start, then the ends of appearing, staying and going, as shares of the life.
    Pass(f32, [f32; 3]),
    Grow {
        time: [f32; 2],
        size: [f32; 2],
    },
    Tint(Vec3, [f32; 2]),
    Spin(f32),
    /// It goes with the place of the system until its life has come from the first share to the second one.
    Follow([f32; 2]),
    /// The same with the part of the body where it appeared.
    FollowBody([f32; 2]),
    /// It is gone below that place.
    EndBelow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    /// Turned to the eyes, upright, and flat on the ground.
    Facing,
    Upright,
    Flat,
    /// A line behind it, no longer than this.
    Tail(f32),
}

/// How the pictures of a particle follow each other.
#[derive(Clone, Copy, Debug)]
enum Film {
    /// In a second.
    Rate(f32),
    /// All of them in the time that it lives.
    Life,
}

/// How a material wants its particles.
#[derive(Clone, Debug)]
struct Look {
    /// Number in [`Materials::materials`].
    material: usize,
    pictures: Rc<[vtf::Sequence]>,
    /// Only light, which hides nothing. All others cover what is behind them by their alpha.
    is_added: bool,
    /// How much of its color comes on top of that: fire hides what is behind it and shines too.
    adds_itself: f32,
    brightness: f32,
    /// A particle that takes the first share of the picture begins to fade, and at the second one it is gone.
    fades: Option<[f32; 2]>,
    /// None takes less of the picture than the first one, nor more than the second one.
    limits: [f32; 2],
}

/// One system of an effect.
#[derive(Clone, Debug)]
struct Part {
    material: String,
    /// `None`: nothing of it is seen.
    look: Option<Look>,
    /// Seconds after the start of the effect.
    delay: f32,
    /// This share of its particles is there, and each covers so much more.
    share: f32,
    most: usize,
    radius: f32,
    color: Vec3,
    /// So many at once, and so many in a second for so many seconds, 0 without an end.
    bursts: f32,
    flows: Vec<[f32; 2]>,
    /// How long it takes until they come as fast as that.
    rises: [f32; 2],
    /// So many for each point of the source.
    is_for_each: bool,
    /// They appear at any of these points, and after so many seconds at the last ones too.
    spreads: Option<f32>,
    starts: Vec<Start>,
    changes: Vec<Change>,
    shown: Shown,
    film: Film,
}

/// All effects that a map may need, by their names in lower case.
#[derive(Clone, Debug, Default)]
pub struct Systems(HashMap<String, Rc<Vec<Part>>>);

fn color(color: [u8; 4]) -> Vec3 {
    let [r, g, b, _] = color.map(f32::from);
    Vec3::new(r, g, b) / 255.0
}

impl Part {
    fn new(file: &file::Particles, number: usize, delay: f32) -> Self {
        let system = &file.systems[number];
        let values = &system.values;
        let mut part = Self {
            material: values.text("material").to_owned(),
            look: None,
            delay,
            share: if system.name == SMOKE_OF_TRAIL {
                SHARE_OF_TRAIL
            } else {
                SHARE
            },
            most: (values.number("max_particles").max(0.0) as usize).min(MOST),
            radius: values.number("radius"),
            color: values.color("color").map_or(Vec3::ONE, color),
            bursts: 0.0,
            flows: Vec::new(),
            rises: [0.0; 2],
            is_for_each: false,
            spreads: None,
            starts: Vec::new(),
            changes: Vec::new(),
            shown: Shown::Facing,
            film: Film::Life,
        };
        let [emitters, starts, changes, forces, renderers] = &system.actions;
        for number in emitters {
            part.add_emitter(file.action(*number));
        }
        let starts = starts.iter().map(|number| file.action(*number));
        let spreading = starts
            .clone()
            .map(|action| &action.values)
            .find(|values| values.is_on("randomly distribute to highest supplied Control Point"));
        part.spreads = spreading.map(|own| own.number("randomly distribution growth time"));
        part.starts = starts.filter_map(Start::read).collect();
        let mut force = Vec3::ZERO;
        for action in forces.iter().map(|number| file.action(*number)) {
            match &*action.name {
                // What is random in it adds up to nothing.
                "random force" => {
                    let [min, max] = vectors(&action.values, ["min force", "max force"]);
                    force += min.midpoint(max);
                }
                "twist around axis" => {
                    let axis = Vec3::from(action.values.vector("twist axis"));
                    let amount = action.values.number("amount of force");
                    let twist = Change::Twist(axis.normalize_or_zero(), amount);
                    part.changes.push(twist);
                }
                _ => {}
            }
        }
        let changes = changes.iter().map(|number| file.action(*number));
        let changes = changes.filter_map(|action| Change::read(action, force));
        part.changes.extend(changes);
        part.look_for_renderer(renderers.iter().map(|number| file.action(*number)));
        part
    }

    /// Its particles live only for this share of their time.
    fn shorten(&mut self, share: f32) {
        for start in &mut self.starts {
            if let Start::Life(Between(least, most, _)) = start {
                *least *= share;
                *most *= share;
            }
        }
    }

    fn flare() -> Self {
        Self {
            most: 1,
            radius: FLARE_RADIUS,
            bursts: 1.0,
            starts: vec![Start::Life(Between(FLARE_TIME, FLARE_TIME, 1.0))],
            changes: Vec::new(),
            // One of one, on a console too.
            share: 1.0,
            ..Self::of_crumbs(FLARE_PICTURE)
        }
    }

    fn of_cloud(cloud: &Cloud) -> Self {
        let [out, up] = cloud.speed;
        let even = |number| Between(number, number, 1.0);
        Self {
            most: 16,
            radius: cloud.width[0] / 2.0,
            bursts: cloud.count,
            flows: [cloud.flow]
                .into_iter()
                .filter(|flow| flow[0] > 0.0)
                .collect(),
            starts: vec![
                Start::Life(even(cloud.life)),
                Start::Alpha(even(cloud.alpha / 255.0)),
                Start::Roll(Between(0.0, 360.0, 1.0)),
                Start::Color([Vec3::ONE; 2], 1.0),
                Start::Sphere {
                    distance: Between(0.0, cloud.around, 1.0),
                    bias: Vec3::new(1.0, 1.0, cloud.height),
                    above: Vec3::ZERO,
                    speed: even(out),
                    own_speed: [Vec3::Z * up; 2],
                },
            ],
            changes: vec![
                Change::Move {
                    gravity: Vec3::ZERO,
                    left: 1.0,
                },
                Change::Fade(even(1.0), true),
                Change::Grow {
                    time: [0.0, 1.0],
                    size: [1.0, cloud.width[1] / cloud.width[0]],
                },
            ],
            ..Self::of_crumbs(CLOUD_PICTURE)
        }
    }

    /// It starts a quarter of the reach away from the hammer, is at the end of the reach after a second, and
    /// stays there, an eighth of that higher.
    fn of_thumper() -> Self {
        /// What is left of its speed after a second, and how far it gets with a speed of 1.
        const LEFT: f32 = 0.02;
        const WAY: f32 = 1.0 / 3.912;
        let start = THUMPER_REACH / 4.0;
        let way = Vec3::new(THUMPER_REACH - start, 0.0, THUMPER_REACH / 8.0);
        let mut own = Self::of_cloud(&Cloud {
            name: THUMPS,
            count: 1.0,
            flow: [0.0; 2],
            around: 0.0,
            height: 0.0,
            width: [THUMPER_REACH / 4.0, THUMPER_REACH * 3.0 / 8.0],
            alpha: 128.0,
            life: 2.5,
            speed: [0.0; 2],
        });
        own.starts.push(Start::Shift {
            by: [Vec3::X * start; 2],
            is_turned: true,
            is_relative: false,
        });
        own.starts.push(Start::Speed([way / WAY; 2], true));
        own.changes[0] = Change::Move {
            gravity: Vec3::ZERO,
            left: LEFT,
        };
        own
    }

    /// Half of the crumbs that a bullet breaks out of a wall.
    fn of_crumbs(material: &str) -> Self {
        let even = |min, max| Between(min, max, 1.0);
        Self {
            material: material.to_owned(),
            look: None,
            delay: 0.0,
            share: SHARE,
            most: 3,
            radius: 1.0,
            color: Vec3::ONE,
            bursts: 2.0,
            flows: Vec::new(),
            rises: [0.0; 2],
            is_for_each: false,
            spreads: None,
            starts: vec![
                Start::Life(even(0.4, 0.5)),
                Start::Radius(even(0.5, 1.5)),
                Start::Roll(even(0.0, 360.0)),
                Start::Color([Vec3::ONE; 2], 1.0),
                // Away from the wall, and a little aside.
                Start::Speed(
                    [Vec3::new(-60.0, -60.0, 40.0), Vec3::new(60.0, 60.0, 160.0)],
                    true,
                ),
            ],
            changes: vec![
                // They fall as the drops of a splash do.
                Change::Move {
                    gravity: Vec3::NEG_Z * 600.0,
                    left: 1.0,
                },
                Change::Fade(even(0.3, 0.3), true),
            ],
            shown: Shown::Facing,
            film: Film::Life,
        }
    }

    fn add_emitter(&mut self, Action { name, values }: &Action) {
        match &**name {
            "emit_instantaneously" => {
                self.bursts += values.number("num_to_emit").clamp(0.0, self.most as f32);
            }
            "emit_continuously" => {
                let rate = values.number("emission_rate").clamp(0.0, MOST_IN_A_SECOND);
                self.flows.push([rate, values.number("emission_duration")]);
                self.is_for_each = values.is_on("scale emission to used control points");
                self.rises = ["operator start fadein", "operator end fadein"]
                    .map(|name| values.number(name));
            }
            _ => {}
        }
    }

    fn look_for_renderer<'a>(&mut self, all: impl Iterator<Item = &'a Action>) {
        let mut is_there = false;
        for Action { name, values } in all {
            match &**name {
                "render_animated_sprites" => {
                    self.shown = match values.number("orientation_type") as i32 {
                        1 => Shown::Upright,
                        2 => Shown::Flat,
                        _ => Shown::Facing,
                    };
                    let is_rate = values.is_on("use animation rate as FPS")
                        && !values.is_on("animation_fit_lifetime");
                    if is_rate {
                        self.film = Film::Rate(values.number("animation rate").max(0.0));
                    }
                }
                "render_sprite_trail" => {
                    self.shown = Shown::Tail(values.number("max length").clamp(0.0, FARTHEST));
                }
                // Ropes are another work.
                _ => continue,
            }
            is_there = true;
        }
        if !is_there {
            self.material.clear();
        }
    }

    /// How long one of its particles lives at most.
    fn longest(&self) -> f32 {
        let lives = self.starts.iter().filter_map(|start| match start {
            Start::Life(life) => Some(life.0.max(life.1)),
            Start::LifeOfPictures(rate) => Some(self.time_of_pictures(None, *rate)),
            _ => None,
        });
        lives.fold(1.0, f32::max).min(LONGEST_LIFE)
    }

    /// Of one of the sequences, or of the longest one.
    fn time_of_pictures(&self, own: Option<usize>, rate: f32) -> f32 {
        let all = self.look.as_ref().map_or(&[][..], |look| &look.pictures);
        let count = match own {
            Some(own) => all.get(own).map(|own| own.pictures.len()),
            None => all.iter().map(|own| own.pictures.len()).max(),
        };
        count.unwrap_or(1) as f32 / rate.max(0.1)
    }

    fn paint(&mut self, materials: &Materials) {
        // Without its material nothing of it is seen, but its children are.
        let Some(number) = materials.named(self.material.as_bytes()) else {
            return;
        };
        let material = &materials.materials[number];
        let source = material.source.as_ref();
        let value = |name: &str| source.and_then(|vmt| vmt.value(name, vmt::number).ok()?);
        let is_added = matches!(
            material.kind,
            Kind::Transparent {
                is_additive: true,
                ..
            }
        );
        // From a share of the picture to a radius at a distance of 1.
        let size = |name: &str| value(name).map(|share| share * PICTURE_WIDTH);
        let fades = size("$startfadesize").zip(size("$endfadesize"));
        let base = material.base.map(|base| &materials.textures[base]);
        self.look = Some(Look {
            material: number,
            pictures: base.map_or_else(Rc::default, |base| base.sequences.clone().into()),
            is_added,
            adds_itself: value("$addself").unwrap_or(0.0).clamp(0.0, 16.0),
            // It multiplies the light, and all colors here are as the screen shows them.
            brightness: value("$overbrightfactor")
                .unwrap_or(1.0)
                .clamp(0.0, 16.0)
                .powf(1.0 / 2.2),
            fades: fades
                .filter(|(start, end)| end > start)
                .map(|(start, end)| [start, end]),
            limits: [
                size("$minsize").unwrap_or(0.0).max(0.0),
                size("$maxsize")
                    .filter(|size| *size > 0.0)
                    .unwrap_or(f32::INFINITY),
            ],
        });
    }
}

impl Start {
    fn read(Action { name, values }: &Action) -> Option<Self> {
        let between = |names: [&str; 3]| Between::read(values, names);
        Some(match &**name {
            "lifetime random" => Self::Life(between([
                "lifetime_min",
                "lifetime_max",
                "lifetime_random_exponent",
            ])),
            "lifetime from sequence" => Self::LifeOfPictures(values.number("Frames Per Second")),
            "lifetime pre-age noise" => Self::Age(
                values.number("start age maximum").clamp(0.0, 1.0),
                values.number("operator end fadein"),
            ),
            "alpha random" => {
                let Between(min, max, exponent) =
                    between(["alpha_min", "alpha_max", "alpha_random_exponent"]);
                Self::Alpha(Between(min / 255.0, max / 255.0, exponent))
            }
            "radius random" => Self::Radius(between([
                "radius_min",
                "radius_max",
                "radius_random_exponent",
            ])),
            "color random" => Self::Color(
                ["color1", "color2"].map(|name| values.color(name).map_or(Vec3::ONE, color)),
                values.number("tint_perc").clamp(0.0, 1.0),
            ),
            "rotation random" => {
                let mut roll = between([
                    "rotation_offset_min",
                    "rotation_offset_max",
                    "rotation_random_exponent",
                ]);
                let first = values.number("rotation_initial");
                (roll.0, roll.1) = (roll.0 + first, roll.1 + first);
                Self::Roll(roll)
            }
            "rotation yaw random" => {
                let mut yaw = between(["yaw_offset_min", "yaw_offset_max", "yaw_random_exponent"]);
                let first = values.number("yaw_initial");
                (yaw.0, yaw.1) = (yaw.0 + first, yaw.1 + first);
                Self::Yaw(yaw)
            }
            "rotation yaw flip random" => Self::Mirror(values.number("Flip Percentage")),
            "sequence random" => Self::Pictures(Between(
                values.number("sequence_min"),
                values.number("sequence_max"),
                1.0,
            )),
            "position within sphere random" => Self::Sphere {
                distance: Between(
                    values.number("distance_min"),
                    values.number("distance_max"),
                    1.0,
                ),
                bias: values.vector("distance_bias").into(),
                above: values.vector("distance_bias_absolute_value").into(),
                speed: between(["speed_min", "speed_max", "speed_random_exponent"]),
                own_speed: vectors(
                    values,
                    [
                        "speed_in_local_coordinate_system_min",
                        "speed_in_local_coordinate_system_max",
                    ],
                ),
            },
            "position modify offset random" => Self::Shift {
                by: vectors(values, ["offset min", "offset max"]),
                is_turned: values.is_on("offset in local space 0/1"),
                is_relative: values.is_on("offset proportional to radius 0/1"),
            },
            "velocity noise" => Self::Speed(
                vectors(values, ["output minimum", "output maximum"]),
                values.is_on("Apply Velocity in Local Space (0/1)"),
            ),
            "position on model random" => Self::OnBody(values.number("hitbox scale").max(0.0)),
            "trail length random" => Self::Tail(between([
                "length_min",
                "length_max",
                "length_random_exponent",
            ])),
            "remap noise to scalar" => Self::Number(
                Field::new(values.number("output field"))?,
                Between(
                    values.number("output minimum"),
                    values.number("output maximum"),
                    1.0,
                ),
            ),
            // Of all others it is not described what they start from.
            "remap initial scalar" if values.number("input field") as i32 == 8 => Self::ByTime {
                field: Field::new(values.number("output field"))?,
                time: ["input minimum", "input maximum"].map(|name| values.number(name)),
                number: ["output minimum", "output maximum"].map(|name| values.number(name)),
                is_share: values.is_on("output is scalar of initial random range"),
            },
            _ => return None,
        })
    }
}

impl Change {
    /// `force` is what all forces of the system do together.
    fn read(Action { name, values }: &Action, force: Vec3) -> Option<Self> {
        let between = |names: [&str; 3]| Between::read(values, names);
        let two = |names: [&str; 2]| names.map(|name| values.number(name));
        let is_share = values.is_on("proportional 0/1");
        Some(match &**name {
            "movement basic" => Self::Move {
                gravity: Vec3::from(values.vector("gravity")).clamp_length_max(FARTHEST) + force,
                left: (1.0 - values.number("drag").clamp(0.0, 1.0)).powf(1.0 / DRAG_TIME),
            },
            "alpha fade in random" => Self::Appear(
                between([
                    "fade in time min",
                    "fade in time max",
                    "fade in time exponent",
                ]),
                is_share,
            ),
            "alpha fade out random" => Self::Fade(
                between([
                    "fade out time min",
                    "fade out time max",
                    "fade out time exponent",
                ]),
                is_share,
            ),
            "alpha fade and decay" => {
                let [end, last] = two(["start_fade_out_time", "end_fade_out_time"]);
                let first = values.number("end_fade_in_time");
                Self::Pass(values.number("start_alpha"), [first, end, last])
            }
            "radius scale" => Self::Grow {
                time: two(["start_time", "end_time"]),
                size: two(["radius_start_scale", "radius_end_scale"]),
            },
            "color fade" => Self::Tint(
                values.color("color_fade").map_or(Vec3::ONE, color),
                two(["fade_start_time", "fade_end_time"]),
            ),
            "rotation spin roll" => Self::Spin(values.number("spin_rate_degrees")),
            "movement lock to control point" => {
                Self::Follow(two(["start_fadeout_min", "end_fadeout_min"]))
            }
            "movement lock to bone" => {
                Self::FollowBody(two(["lifetime fade start", "lifetime fade end"]))
            }
            "cull when crossing plane" => Self::EndBelow,
            _ => return None,
        })
    }
}

impl Systems {
    /// Reads those of these effects that the game has.
    pub(crate) fn load(game: &Game, wanted: &HashSet<&str>, warnings: &mut Vec<String>) -> Self {
        let mut systems = Self::default();
        if wanted.is_empty() {
            return systems;
        }
        // A game without the list has no particles.
        let Ok(list) = game.load(MANIFEST, LARGEST_LIST) else {
            return systems;
        };
        let list = match keyvalues::parse(&list) {
            Ok(list) => list.pairs,
            Err(reason) => {
                warnings.push(format!("{MANIFEST}: {reason}"));
                return systems;
            }
        };
        let names = list.iter().flat_map(Pair::inside);
        let names = names.filter_map(|Pair { value, .. }| match value {
            Value::Text(name) => Some(&**name),
            Value::Block(_) => None,
        });
        for name in names.chain([IMPACTS]) {
            let data = game.load(name, file::MAX_FILE);
            // Nobody has promised that it is there.
            if name == IMPACTS && data.is_err() {
                continue;
            }
            let file = match data.and_then(|data| file::Particles::read(&data)) {
                Ok(file) => file,
                Err(reason) => {
                    warnings.push(format!("{name}: {reason}; its particles are not seen"));
                    continue;
                }
            };
            for name in wanted {
                // Of two files with the same system the first one counts.
                if systems.0.contains_key(*name) {
                    continue;
                }
                let tree = file.tree(name).into_iter();
                let parts = tree.map(|(number, delay)| Part::new(&file, number, delay));
                let parts: Vec<_> = parts.collect();
                if parts.is_empty() {
                    continue;
                }
                if let Some(number) = SPLASHES.iter().position(|own| own == name) {
                    let is_small = |part: &&Part| {
                        let name = part.material.to_ascii_lowercase();
                        let name = name.trim_end_matches(".vmt");
                        OF_SMALL.iter().any(|own| name.ends_with(own))
                    };
                    let small: Vec<_> = parts.iter().filter(is_small).cloned().collect();
                    let name = SMALL_SPLASHES[number].to_owned();
                    systems.0.insert(name, small.into());
                }
                if *name == DUST[0] {
                    let mut short = parts.clone();
                    short.iter_mut().for_each(|part| part.shorten(DUST_SHARE));
                    systems.0.insert(BULLET_DUST.to_owned(), short.into());
                }
                systems.0.insert((*name).to_owned(), parts.into());
            }
        }
        if wanted.contains(FLARE) {
            systems
                .0
                .insert(FLARE.to_owned(), vec![Part::flare()].into());
        }
        for (name, materials) in CRUMBS.iter().filter(|(name, _)| wanted.contains(name)) {
            let parts = materials.map(Part::of_crumbs);
            systems.0.insert((*name).to_owned(), parts.to_vec().into());
        }
        for cloud in CLOUDS.iter().filter(|cloud| wanted.contains(cloud.name)) {
            let part = Part::of_cloud(cloud);
            systems.0.insert(cloud.name.to_owned(), vec![part].into());
        }
        if wanted.contains(THUMPS) {
            let part = Part::of_thumper();
            systems.0.insert(THUMPS.to_owned(), vec![part].into());
        }
        let is_missing = |name: &&&str| !systems.0.contains_key(**name);
        let mut missing: Vec<_> = wanted.iter().filter(is_missing).collect();
        missing.sort_unstable();
        let missing = missing.into_iter();
        warnings.extend(
            missing
                .map(|name| format!("no file describes the particles {name}; they are not seen")),
        );
        systems
    }

    /// Those of which nobody would see anything, once they are [`Self::painted`]: no part has its picture.
    pub(crate) fn unseen(&self) -> Vec<&str> {
        let is_unseen = |parts: &Rc<Vec<Part>>| parts.iter().all(|part| part.look.is_none());
        let unseen = self.0.iter().filter(|(_, parts)| is_unseen(parts));
        let mut unseen: Vec<_> = unseen.map(|(name, _)| &**name).collect();
        unseen.sort_unstable();
        unseen
    }

    /// Names of the materials that they need.
    pub(crate) fn materials(&self) -> impl Iterator<Item = &str> {
        let parts = self.0.values().flat_map(|parts| parts.iter());
        let names = parts.map(|part| &*part.material);
        names.filter(|name| !name.is_empty())
    }

    /// The same with the pictures of these materials. Also returns the numbers of the materials.
    pub(crate) fn painted(&self, materials: &Materials) -> (Self, Vec<usize>) {
        let mut own = self.clone();
        let parts = own.0.values_mut().flat_map(Rc::make_mut);
        let mut numbers = Vec::new();
        for part in parts {
            part.paint(materials);
            numbers.extend(part.look.as_ref().map(|look| look.material));
        }
        (own, numbers)
    }
}

/// The effects that a map can need: those of its fires, and of what may catch fire.
pub(crate) fn wanted(map: &Map, is_armed: bool) -> HashSet<&'static str> {
    let is_fire = |own: &&Entity| own.class().eq_ignore_ascii_case(b"env_fire");
    let mut wanted: HashSet<_> = map.entities.iter().filter(is_fire).map(of_fire).collect();
    if is_armed || !wanted.is_empty() {
        wanted.extend([THING, SOMEBODY]);
    }
    let is_spark = |own: &Entity| own.class().eq_ignore_ascii_case(b"env_spark");
    if map.entities.iter().any(is_spark) {
        wanted.extend([SPARKS, FLARE]);
    }
    wanted.extend(map.entities.iter().filter_map(of_system));
    let throws = |own: &Entity| own.class().eq_ignore_ascii_case(b"env_shooter");
    if is_armed || map.entities.iter().any(throws) {
        wanted.insert(PIECE);
    }
    let raised = map.entities.iter().flat_map(|own| clouds_of(own.class()));
    wanted.extend(raised);
    if is_armed {
        wanted.extend([ROCKET, TORN, VOMIT, ENGINE, BURST, WRECK, BAIT_FALLS]);
        wanted.extend(BLOOD);
        wanted.extend(SPLASHES);
        wanted.extend([SPARKS, METAL, SMOKE]);
        wanted.extend(DUST);
        wanted.extend(CRUMBS.map(|(name, _)| name));
    }
    wanted
}

/// Numbers from 0 to 1 that look random. The same source always has the same ones.
#[derive(Clone, Debug)]
struct Chance(u64);

impl Chance {
    fn new(id: u64) -> Self {
        Self((id ^ 0x9e37_79b9_7f4a_7c15).wrapping_mul(0xbf58_476d_1ce4_e5b9) | 1)
    }

    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1 << 24) as f32
    }
}

#[derive(Clone, Debug)]
struct Particle {
    place: Vec3,
    speed: Vec3,
    age: f32,
    life: f32,
    radius: f32,
    alpha: f32,
    color: Vec3,
    /// In degrees, like the next one.
    roll: f32,
    yaw: f32,
    is_mirrored: bool,
    /// Place in [`Look::pictures`].
    pictures: Option<usize>,
    /// Seconds of its way that are seen behind it.
    tail: f32,
    /// How much longer than usual that may be.
    stretch: f32,
    /// Where between the shortest and the longest time it appears and fades.
    chances: [f32; 2],
    /// Number of the box on which it appeared.
    limb: Option<usize>,
}

/// An effect that goes on, or whose last particles are still there.
struct Running {
    effect: Rc<Vec<Part>>,
    /// Of each part.
    particles: Vec<Vec<Particle>>,
    /// Parts of particles that are still to come.
    owed: Vec<f32>,
    place: Affine3A,
    boxes: Boxes,
    size: f32,
    tint: Vec3,
    stretch: f32,
    points: Rc<[Vec3]>,
    /// For how many seconds it goes on.
    age: f64,
    chance: Chance,
    /// How bright white is there, as the screen shows it.
    light: Vec3,
    is_over: bool,
}

/// All particles of a map.
#[derive(Default)]
pub struct Particles {
    systems: Systems,
    running: BTreeMap<u64, Running>,
    /// Bodies on which particles appear, from the last frame. Whoever knows where they are puts them there.
    bodies: HashMap<u32, Boxes>,
    /// What has happened a moment ago, and how many of them there were.
    bursts: Vec<Source<'static>>,
    count: u64,
    now: f64,
}

/// Goes evenly from 0 at the first number to 1 at the second one.
fn way(value: f32, [first, last]: [f32; 2]) -> f32 {
    if value >= last {
        1.0
    } else if value <= first {
        0.0
    } else {
        (value - first) / (last - first)
    }
}

impl Particles {
    pub(crate) fn new(systems: Systems) -> Self {
        Self {
            systems,
            ..Self::default()
        }
    }

    /// How many are there.
    pub fn len(&self) -> usize {
        let all = self.running.values().flat_map(|own| &own.particles);
        all.map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Something happens once: blood, a splash.
    pub fn burst(&mut self, source: Source<'static>) {
        self.count += 1;
        let id = BURSTS | self.count;
        self.bursts.push(Source { id, ..source });
    }

    /// Whether [`Self::know_body`] wants to hear of this thing.
    pub(crate) fn asks_for(&self, body: u32) -> bool {
        self.bodies.contains_key(&body)
    }

    pub(crate) fn know_body(&mut self, body: u32, boxes: Boxes) {
        self.bodies.insert(body, boxes);
    }

    /// Goes on until `now`, in seconds after the start of the map. `light` tells how bright white is at a
    /// place, as the screen shows it.
    pub(crate) fn advance<'a>(
        &mut self,
        sources: impl Iterator<Item = Source<'a>>,
        eyes: Vec3,
        now: f64,
        light: impl Fn(Vec3) -> Vec3,
    ) {
        // Another moment of the map, for example that of a save.
        if !(0.0..LONGEST_PAST).contains(&(now - self.now)) {
            self.running.clear();
        }
        let passed = now - self.now;
        self.now = now;
        let far = |source: &Source| source.place.translation.as_vec3().distance(eyes);
        self.bursts.retain(|own| now - own.since < BURST_LASTS);
        let sources = sources.chain(self.bursts.iter().cloned());
        let mut sources: Vec<_> = sources.map(|source| (far(&source), source)).collect();
        sources.sort_by(|a, b| a.0.total_cmp(&b.0));

        let known = std::mem::take(&mut self.bodies);
        let mut count = self.len();
        for own in self.running.values_mut() {
            own.is_over = true;
        }
        for (far, source) in sources {
            let Some(effect) = self.systems.0.get(source.effect) else {
                continue;
            };
            // Of a body that is not in the picture nobody knows where it is, and then it stays there.
            let boxes = source.body.and_then(|body| {
                self.bodies.insert(body, Boxes::new());
                known.get(&body).filter(|own| !own.is_empty()).cloned()
            });
            let place = source.place.as_affine3a();
            let is_new = !self.running.contains_key(&source.id);
            let has_place = source.body.is_none() || boxes.is_some();
            if is_new && (!has_place || count >= MOST && far > FAR) {
                continue;
            }
            let running = self.running.entry(source.id).or_insert_with(|| Running {
                effect: effect.clone(),
                particles: vec![Vec::new(); effect.len()],
                owed: vec![0.0; effect.len()],
                place,
                boxes: Boxes::new(),
                age: 0.0,
                size: source.size,
                tint: source.tint,
                stretch: source.stretch,
                points: source.points.clone(),
                chance: Chance::new(source.id),
                light: light(source.place.translation.as_vec3()),
                is_over: false,
            });
            running.is_over = false;
            let mut left = passed;
            if is_new {
                // Whoever comes later sees what would be there by now.
                let longest = effect.iter().map(Part::longest).fold(0.0, f32::max);
                let age = (now - source.since).max(0.0);
                left = age.min(f64::from(longest).min(LONGEST_PAST));
                running.age = age - left;
                running.boxes = boxes.clone().unwrap_or_default();
            }
            let share = source.strength * if far > FAR { 0.5 } else { 1.0 };
            let before = running.len();
            running.advance(left, place, boxes, [share, far], MOST.saturating_sub(count));
            count = count - before + running.len();
        }
        for own in self.running.values_mut().filter(|own| own.is_over) {
            let place = own.place;
            own.advance(passed, place, None, [0.0; 2], 0);
        }
        self.running.retain(|_, own| !own.is_over || own.len() > 0);
    }

    /// Adds all that can be seen: `is_seen` tells it of a ball.
    pub(crate) fn draw(
        &self,
        strips: &mut Strips,
        eyes: &Eyes,
        is_seen: impl Fn(Vec3, f32) -> bool,
    ) {
        for own in self.running.values() {
            for (part, particles) in own.effect.iter().zip(&own.particles) {
                if let Some(look) = &part.look {
                    part.draw(look, particles, strips, eyes, &is_seen);
                }
            }
        }
    }
}

impl Running {
    fn len(&self) -> usize {
        self.particles.iter().map(Vec::len).sum()
    }

    /// `share` of the particles are sent out to somebody so `far` away, and no more than `room` of them.
    fn advance(
        &mut self,
        passed: f64,
        place: Affine3A,
        boxes: Option<Boxes>,
        [share, far]: [f32; 2],
        mut room: usize,
    ) {
        let steps = (passed / LONGEST_STEP).ceil().max(1.0) as usize;
        let step = passed / steps as f64;
        let boxes = boxes.unwrap_or_else(|| self.boxes.clone());
        for n in 1..=steps {
            // Of a way that it has made since the last picture each step gets a part.
            let start = self.place.translation;
            let along = 1.0 / (steps + 1 - n) as f32;
            let mut now = place;
            now.translation = start.lerp(place.translation, along);
            let shift = now * self.place.inverse();
            let effect = self.effect.clone();
            for (number, part) in effect.iter().enumerate() {
                let own = &mut self.particles[number];
                part.age(own, step as f32, shift, now, [&self.boxes, &boxes]);
                let clock = [self.age, self.age + step].map(|age| age as f32 - part.delay);
                if share == 0.0 || clock[1] <= 0.0 || !part.is_wanted(far, &effect[0]) {
                    continue;
                }
                let owed = &mut self.owed[number];
                let points = if part.is_for_each {
                    self.points.len().max(1)
                } else {
                    1
                };
                *owed += part.sent(clock) * part.share * share * points as f32;
                let is_first = clock[0] <= 0.0 && part.bursts > 0.0;
                let count = if is_first { owed.max(1.0) } else { *owed } as usize;
                *owed = (*owed - count as f32).max(0.0);
                // Who sends out more may have more.
                let most = (part.most as f32 * share.max(1.0)) as usize;
                let count = count.min(most.saturating_sub(own.len())).min(room);
                room -= count;
                for number in 0..count {
                    // Evenly over the step, or fast things would leave heaps.
                    let gone = (number as f32 + 1.0) / count as f32;
                    let mut from = now;
                    from.translation = start.lerp(now.translation, gone);
                    let stage = Stage {
                        place: from,
                        boxes: &boxes,
                        clock: clock[1],
                        size: self.size,
                        tint: self.tint,
                        stretch: self.stretch,
                        points: &self.points,
                        light: self.light,
                    };
                    if let Some(particle) = part.send(&stage, &mut self.chance) {
                        own.push(particle);
                        let last = own.len() - 1;
                        let left = step as f32 * (1.0 - gone);
                        let still = Affine3A::IDENTITY;
                        part.age_one(&mut own[last], left, still, now, [&boxes, &boxes]);
                    }
                }
            }
            self.place = now;
            self.boxes.clone_from(&boxes);
            self.age += step;
        }
        self.place = place;
    }
}

/// Where and when a particle appears.
struct Stage<'a> {
    place: Affine3A,
    boxes: &'a Boxes,
    /// For how many seconds its system has lived.
    clock: f32,
    size: f32,
    tint: Vec3,
    stretch: f32,
    points: &'a [Vec3],
    light: Vec3,
}

impl Part {
    /// Whether somebody so far away sees it. `first` is the main part of its effect.
    fn is_wanted(&self, far: f32, first: &Self) -> bool {
        self.look.is_some() && (far < VERY_FAR || self.material == first.material)
    }

    /// How many appear between two moments.
    fn sent(&self, clock: [f32; 2]) -> f32 {
        let burst = if clock[0] <= 0.0 { self.bursts } else { 0.0 };
        let step = clock[1] - clock[0].max(0.0);
        let strength = way(clock[1], self.rises);
        let flows = self.flows.iter().map(|[rate, lasts]| {
            let is_on = *lasts <= 0.0 || clock[0] < *lasts;
            if is_on { rate * step * strength } else { 0.0 }
        });
        burst + flows.sum::<f32>()
    }

    /// `None` if there is no body for one that needs it.
    fn send(&self, stage: &Stage, chance: &mut Chance) -> Option<Particle> {
        let look = self.look.as_ref()?;
        let turn = Quat::from_mat3a(&stage.place.matrix3).normalize();
        let mut from = Vec3::from(stage.place.translation);
        if let Some(time) = self.spreads.filter(|_| !stage.points.is_empty()) {
            let all = stage.points.len();
            let reached = way(stage.clock, [0.0, time]) * all as f32;
            let reached = (reached.ceil() as usize).clamp(1, all);
            let number = (chance.next() * reached as f32) as usize;
            from = stage.points[number.min(reached - 1)];
        }
        let mut own = Particle {
            place: from,
            speed: Vec3::ZERO,
            age: 0.0,
            life: 1.0,
            radius: self.radius,
            alpha: 1.0,
            color: self.color,
            roll: 0.0,
            yaw: 0.0,
            is_mirrored: false,
            pictures: (!look.pictures.is_empty()).then_some(0),
            // Without a time its tail is as long as it may be.
            tail: 1.0,
            stretch: stage.stretch,
            chances: [chance.next(), chance.next()],
            limb: None,
        };
        let (mut rate, mut older) = (None, 0.0);
        for start in &self.starts {
            match start {
                Start::Life(life) => own.life = life.pick(chance),
                Start::LifeOfPictures(pictures) => rate = Some(*pictures),
                Start::Age(most, since) if stage.clock >= *since => older = most * chance.next(),
                Start::Age(..) => {}
                Start::Alpha(alpha) => own.alpha = alpha.pick(chance),
                Start::Radius(radius) => own.radius = radius.pick(chance),
                Start::Color([a, b], tint) => {
                    let color = a.lerp(*b, chance.next());
                    own.color = color.lerp(color * stage.light, *tint);
                }
                Start::Roll(roll) => own.roll = roll.pick(chance),
                Start::Yaw(yaw) => own.yaw = yaw.pick(chance),
                Start::Mirror(share) => own.is_mirrored = chance.next() < *share,
                Start::Pictures(Between(first, last, _)) => {
                    let number = first + (last - first + 1.0) * chance.next();
                    let number = number.min(*last).max(0.0) as u32;
                    let found = look.pictures.iter().position(|own| own.number == number);
                    own.pictures = found.or(own.pictures);
                }
                Start::Sphere {
                    distance,
                    bias,
                    above,
                    speed,
                    own_speed,
                } => {
                    let up = 2.0 * chance.next() - 1.0;
                    let (sin, cos) = (std::f32::consts::TAU * chance.next()).sin_cos();
                    let flat = (1.0 - up * up).sqrt();
                    let mut way = Vec3::new(flat * cos, flat * sin, up) * *bias;
                    for axis in 0..3 {
                        if above[axis] != 0.0 {
                            way[axis] = way[axis].abs();
                        }
                    }
                    own.place += way * distance.pick(chance);
                    own.speed += way * speed.pick(chance) + turn * apart(*own_speed, chance);
                }
                Start::Shift {
                    by,
                    is_turned,
                    is_relative,
                } => {
                    let mut by = apart(*by, chance);
                    if *is_relative {
                        by *= own.radius;
                    }
                    own.place += if *is_turned { turn * by } else { by };
                }
                Start::Speed(between, is_turned) => {
                    let speed = apart(*between, chance);
                    own.speed += if *is_turned { turn * speed } else { speed };
                }
                Start::OnBody(scale) => {
                    let limb = (chance.next() * stage.boxes.len() as f32) as usize;
                    let (place, corners) = stage.boxes.get(limb)?;
                    let middle = corners[0].midpoint(corners[1]);
                    let point = middle + (apart(*corners, chance) - middle) * *scale;
                    own.place = place.transform_point3(point);
                    own.limb = Some(limb);
                }
                Start::Tail(tail) => own.tail = tail.pick(chance),
                Start::Number(field, between) => *own.field(*field) = between.pick(chance),
                Start::ByTime {
                    field,
                    time,
                    number: [first, last],
                    is_share,
                } => {
                    let number = first + (last - first) * way(stage.clock, *time);
                    let field = own.field(*field);
                    *field = if *is_share { *field * number } else { number };
                }
            }
        }
        if let Some(rate) = rate {
            own.life = self.time_of_pictures(own.pictures, rate);
        }
        own.life = own.life.clamp(0.01, LONGEST_LIFE);
        own.place = from + (own.place - from) * stage.size;
        own.speed *= stage.size;
        own.color *= stage.tint;
        own.radius = (own.radius * stage.size).clamp(0.0, FARTHEST);
        own.age = own.life * older;
        Some(own)
    }

    /// `shift` is how the place of the system has moved to `now`, and `boxes` are the parts of the body
    /// before and now.
    fn age(
        &self,
        particles: &mut Vec<Particle>,
        step: f32,
        shift: Affine3A,
        now: Affine3A,
        boxes: [&Boxes; 2],
    ) {
        particles.retain_mut(|own| self.age_one(own, step, shift, now, boxes));
    }

    /// Whether it is still there.
    fn age_one(
        &self,
        own: &mut Particle,
        step: f32,
        shift: Affine3A,
        now: Affine3A,
        boxes: [&Boxes; 2],
    ) -> bool {
        let share = own.age / own.life;
        let mut is_there = true;
        for change in &self.changes {
            match change {
                Change::Move { gravity, left } => {
                    own.speed = (own.speed + *gravity * step) * left.powf(step);
                    own.place += own.speed * step;
                }
                Change::Twist(axis, amount) => {
                    let out = own.place - Vec3::from(now.translation);
                    own.speed += axis.cross(out).normalize_or_zero() * *amount * step;
                }
                Change::Spin(degrees) => own.roll += degrees * step,
                Change::Follow(until) => {
                    let there = shift.transform_point3(own.place);
                    own.place = there.lerp(own.place, way(share, *until));
                }
                Change::FollowBody(until) => {
                    let limb = |all: &Boxes| all.get(own.limb?).map(|(place, _)| *place);
                    if let Some((before, now)) = limb(boxes[0]).zip(limb(boxes[1])) {
                        let there = (now * before.inverse()).transform_point3(own.place);
                        own.place = there.lerp(own.place, way(share, *until));
                    }
                }
                Change::EndBelow => is_there &= own.place.z >= now.translation.z,
                Change::Appear(..)
                | Change::Fade(..)
                | Change::Pass(..)
                | Change::Grow { .. }
                | Change::Tint(..) => {}
            }
        }
        own.age += step;
        is_there && own.age < own.life && own.place.is_finite()
    }

    /// Radius, alpha and color now.
    fn shape(&self, own: &Particle) -> (f32, f32, Vec3) {
        let (mut radius, mut alpha, mut color) = (own.radius, own.alpha, own.color);
        let share = own.age / own.life;
        let time = |between: &Between, chance: f32, is_share: bool| {
            let time = between.0 + (between.1 - between.0) * chance.powf(between.2);
            if is_share { time } else { time / own.life }
        };
        for change in &self.changes {
            match change {
                Change::Appear(between, is_share) => {
                    alpha *= way(share, [0.0, time(between, own.chances[0], *is_share)]);
                }
                Change::Fade(between, is_share) => {
                    alpha *= way(1.0 - share, [0.0, time(between, own.chances[1], *is_share)]);
                }
                Change::Pass(first, [there, end, gone]) => {
                    alpha *= first + (1.0 - first) * way(share, [0.0, *there]);
                    alpha *= 1.0 - way(share, [*end, *gone]);
                }
                Change::Grow { time, size: [a, b] } => radius *= a + (b - a) * way(share, *time),
                Change::Tint(other, time) => color = color.lerp(*other, way(share, *time)),
                _ => {}
            }
        }
        (radius.max(0.0), alpha.clamp(0.0, 1.0), color)
    }

    fn draw(
        &self,
        look: &Look,
        particles: &[Particle],
        strips: &mut Strips,
        eyes: &Eyes,
        is_seen: &impl Fn(Vec3, f32) -> bool,
    ) {
        if particles.is_empty() {
            return;
        }
        let shapes: Vec<_> = particles.iter().map(|own| self.shape(own)).collect();
        let nothing = [Vec3::INFINITY, Vec3::NEG_INFINITY];
        let around = particles.iter().zip(&shapes);
        let [min, max] = around.fold(nothing, |[min, max], (own, (radius, ..))| {
            let reach = Vec3::splat(*radius + own.tail * own.speed.length());
            [min.min(own.place - reach), max.max(own.place + reach)]
        });
        let center = min.midpoint(max);
        if !is_seen(center, min.distance(max) / 2.0) {
            return;
        }
        // Those that cover each other have to come from far to near.
        let far = |n: &usize| (particles[*n].place - eyes.place).dot(eyes.ahead);
        let mut order: Vec<_> = (0..particles.len()).collect();
        if !look.is_added {
            order.sort_by(|a, b| far(b).total_cmp(&far(a)));
        }
        for n in order {
            let (own, (mut radius, mut alpha, color)) = (&particles[n], shapes[n]);
            let distance = own.place.distance(eyes.place).max(1.0);
            let [least, most] = look.limits.map(|limit| limit * distance);
            radius = radius.max(least).min(most);
            if let Some(fades) = look.fades {
                alpha *= 1.0 - way(radius / distance, fades);
            }
            if alpha <= 0.0 || radius <= 0.0 || far(&n) < -radius {
                continue;
            }
            let mut color = color * look.brightness;
            // Fewer particles cover as much as all of them together.
            if look.is_added {
                color /= self.share;
            } else {
                color *= 1.0 + look.adds_itself;
                alpha = 1.0 - (1.0 - alpha).powf(1.0 / self.share);
            }
            let picture = own.picture(look, self.film);
            let corners = self.corners(own, radius, eyes);
            strips.piece(corners, picture, color, alpha);
        }
        strips.close(Strip {
            is_added: look.is_added,
            has_alpha: true,
            ..Strip::new(look.material, center)
        });
    }

    /// The upper left corner of its picture and the next ones clockwise.
    fn corners(&self, own: &Particle, radius: f32, eyes: &Eyes) -> [Vec3; 4] {
        let flat = |way: Vec3| way.with_z(0.0).normalize_or(Vec3::X);
        let (right, up) = match self.shown {
            Shown::Facing => (eyes.right, eyes.up),
            Shown::Upright => {
                let right = flat((own.place - eyes.place).cross(Vec3::Z));
                (Quat::from_rotation_z(own.yaw.to_radians()) * right, Vec3::Z)
            }
            Shown::Flat => {
                let (sin, cos) = own.yaw.to_radians().sin_cos();
                (Vec3::new(cos, sin, 0.0), Vec3::new(-sin, cos, 0.0))
            }
            Shown::Tail(most) => {
                let length = (own.speed.length() * own.tail).min(most * own.stretch);
                let way = own.speed.normalize_or(Vec3::Z);
                let side = way.cross(own.place - eyes.place).normalize_or(eyes.right) * radius;
                let end = own.place - way * length.max(radius);
                return [own.place - side, own.place + side, end + side, end - side];
            }
        };
        let (sin, cos) = own.roll.to_radians().sin_cos();
        let mirrored = if own.is_mirrored { -1.0 } else { 1.0 };
        let corner = |at: Vec2| {
            let at = Vec2::new(at.x * mirrored, at.y) * radius;
            let at = Vec2::new(cos * at.x - sin * at.y, sin * at.x + cos * at.y);
            own.place + right * at.x + up * at.y
        };
        [[-1.0, 1.0], [1.0, 1.0], [1.0, -1.0], [-1.0, -1.0]].map(|at| corner(at.into()))
    }
}

impl Particle {
    fn field(&mut self, field: Field) -> &mut f32 {
        match field {
            Field::Radius => &mut self.radius,
            Field::Roll => &mut self.roll,
            Field::Alpha => &mut self.alpha,
        }
    }

    /// Left, top, right and bottom of the picture that it shows now.
    fn picture(&self, look: &Look, film: Film) -> [f32; 4] {
        let Some(own) = self.pictures.and_then(|own| look.pictures.get(own)) else {
            return [0.0, 0.0, 1.0, 1.0];
        };
        let count = own.pictures.len();
        let number = match film {
            Film::Rate(rate) => (self.age * rate) as usize,
            Film::Life => (self.age / self.life * count as f32) as usize,
        };
        let number = if own.stops || matches!(film, Film::Life) {
            number.min(count - 1)
        } else {
            number % count
        };
        own.pictures[number]
    }
}

impl Strips {
    /// A picture between four corners, clockwise from the upper left one.
    fn piece(&mut self, corners: [Vec3; 4], picture: [f32; 4], color: Vec3, alpha: f32) {
        let [left, top, right, bottom] = picture;
        let uvs = [[left, top], [right, top], [right, bottom], [left, bottom]];
        let vertex = |n: usize| Vertex {
            position: corners[n].into(),
            normal: color.into(),
            uv: uvs[n],
            normal_uv: uvs[n],
            light: NO_LIGHT,
            light_step: 0.0,
            blend: 1.0 - alpha,
        };
        self.vertices.extend([0, 1, 2, 0, 2, 3].map(vertex));
    }
}
