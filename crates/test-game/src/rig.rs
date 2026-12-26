//! Bones and movements of models, in MDL and ANI files. Layout: `docs/formats/animation.md`.

use crate::model::{Blob, MeshFile, ModelFile, Point};

/// A model of the test game that follows bones: a body with an arm and a sleeve. It has a few hats
/// and a second, thicker body to choose from. In its first sequence the arm reaches along y.
pub const PUPPET: &str = "models/lantern/puppet.mdl";
/// The other movements of the puppet lie here, and those of one part in the ANI file next to it.
pub const PUPPET_MOVES: &str = "models/lantern/puppet_moves.mdl";

/// How long the puppet waves until it starts again, in seconds. It lifts the arm evenly from
/// hanging down to straight ahead in the first half and lets it down in the second.
pub const WAVE_SECONDS: f64 = 2.0;
/// Frames in a second, and the frame with the arm at the top.
const WAVE_RATE: f64 = 35.0;
const WAVE_TOP: usize = 35;
/// How far the puppet sinks in a second when it falls, and for how long.
pub const FALL_SPEED: f64 = 10.0;
pub const FALL_SECONDS: f64 = 0.8;

/// Boxes of the puppet in the space of the bone that they follow.
pub const TORSO: [Point; 2] = [[-8.0, -4.0, -20.0], [8.0, 4.0, 20.0]];
pub const ARM: [Point; 2] = [[-2.0, 0.0, -2.0], [2.0, 20.0, 2.0]];
const THICK_TORSO: [Point; 2] = [[-12.0, -4.0, -20.0], [12.0, 4.0, 20.0]];
const SLEEVE: [Point; 2] = [[-3.0, 0.0, -3.0], [3.0, 4.0, 3.0]];
const HATS: [[Point; 2]; 2] = [
    [[-3.0, -3.0, 20.0], [3.0, 3.0, 30.0]],
    [[-3.0, -3.0, 20.0], [3.0, 3.0, 40.0]],
];

/// A bone that only the file with the movements has. While the arm waves it turns by so many steps
/// in each frame on all axes at once, up to a frame from which on it holds still.
pub const TAIL_ANGLES: Point = [0.2, -0.3, 0.5];
pub const TAIL_STEPS: [i16; 3] = [400, -700, 300];
pub const TAIL_STOPS: usize = 5;
/// In radians.
pub const ANGLE_STEP: f64 = 1.0 / 4096.0;

const HIPS: Point = [0.0, 0.0, 20.0];
/// From the hips.
const SHOULDER: Point = [0.0, 4.0, 10.0];
const QUARTER: f64 = std::f64::consts::FRAC_PI_2;

/// The bones of a model and what moves them. Tests may change any part of it.
#[derive(Clone, Default)]
pub struct RigFile {
    pub bones: Vec<BoneFile>,
    /// For each box of all meshes the bones that it follows, and how much.
    pub follows: Vec<Vec<(usize, f64)>>,
    /// Name of a bone and boxes in its space.
    pub solids: Vec<(String, Vec<[Point; 2]>)>,
    /// More blocks for the text about the solids: how they hang together when somebody falls.
    pub ties: String,
    /// What the solids are made of, wood if it is empty.
    pub surface: String,
    /// Boxes for blows: a bone, the part of the body, and corners in the space of the bone.
    pub hit_boxes: Vec<(usize, u32, [Point; 2])>,
    pub animations: Vec<AnimationFile>,
    pub sequences: Vec<SequenceFile>,
    pub included: Vec<String>,
    /// Names of the parameters of sequences. `move_yaw` if there are none.
    pub parameters: Vec<String>,
    /// Name of a point, its bone and its place there. All look along x of the bone.
    pub points: Vec<(String, usize, Point)>,
}

#[derive(Clone)]
pub struct BoneFile {
    pub name: String,
    pub parent: Option<usize>,
    /// At rest, in the space of the parent.
    pub place: Point,
    /// Around x, then around y, then around z, in radians.
    pub angles: Point,
    /// What one step of a curve adds, on each axis.
    pub place_step: f64,
    pub angle_step: f64,
    pub helper: Option<HelperFile>,
}

/// Where a bone goes when another one is turned.
#[derive(Clone)]
pub struct HelperFile {
    pub control: usize,
    /// Angles of the other bone, then place and angles of the own one.
    pub samples: Vec<[Point; 3]>,
}

#[derive(Clone)]
pub struct SequenceFile {
    pub name: String,
    pub activity: String,
    pub weight: i32,
    pub flags: u32,
    /// Numbers for the values of a parameter that go evenly through `range`.
    pub animations: Vec<u16>,
    pub range: [f64; 2],
    pub parameter: i32,
    /// Above 1: `animations` has so many rows one after another, for values of the parameter after
    /// the first one that go evenly through this range.
    pub rows: usize,
    pub row_range: [f64; 2],
    pub fades: [f64; 2],
    /// How much it counts for each bone. Empty: all of it for all.
    pub weights: Vec<f64>,
    pub layers: Vec<LayerFile>,
    pub events: Vec<EventFile>,
}

/// Something that happens while a sequence is shown.
#[derive(Clone)]
pub struct EventFile {
    /// Share of the length.
    pub time: f64,
    /// By number, or by name if that is 0.
    pub number: i32,
    pub name: String,
    pub words: String,
}

pub fn event(time: f64, number: i32, name: &str, words: &str) -> EventFile {
    EventFile {
        time,
        number,
        name: name.to_owned(),
        words: words.to_owned(),
    }
}

/// Another sequence as a part of one.
#[derive(Clone)]
pub struct LayerFile {
    pub sequence: i16,
    pub flags: u32,
    /// When it starts, is there, begins to go and is gone, as shares of the whole.
    pub window: [f64; 4],
}

#[derive(Clone)]
pub struct AnimationFile {
    pub rate: f64,
    pub flags: u32,
    pub frames: usize,
    /// Frames in a part, 0 for one piece.
    pub part: usize,
    /// Whether the data lie in the ANI file.
    pub is_apart: bool,
    /// Where the model stands at the end of each stretch of its way, all of the same length.
    pub way: Vec<Point>,
    /// How far the model has turned there, in degrees. Empty: not at all.
    pub turns: Vec<f64>,
    /// How fast it is at the start and at the end of all stretches.
    pub speeds: [f64; 2],
    pub tracks: Vec<Track>,
}

/// The movement of one bone.
#[derive(Clone)]
pub struct Track {
    pub bone: usize,
    pub turn: Turn,
    pub place: Place,
}

#[derive(Clone)]
pub enum Turn {
    None,
    /// Angles, stored in 6 or in 8 bytes.
    Short(Point),
    Long(Point),
    /// Steps for each frame.
    Curves(Vec<[i16; 3]>),
}

#[derive(Clone)]
pub enum Place {
    None,
    Short(Point),
    Curves(Vec<[i16; 3]>),
}

pub fn bone(name: &str, parent: Option<usize>, place: Point, angles: Point) -> BoneFile {
    BoneFile {
        name: name.to_owned(),
        parent,
        place,
        angles,
        place_step: 1.0 / 64.0,
        angle_step: ANGLE_STEP,
        helper: None,
    }
}

pub fn sequence(name: &str, activity: &str, weight: i32, animation: u16) -> SequenceFile {
    SequenceFile {
        name: name.to_owned(),
        activity: activity.to_owned(),
        weight,
        flags: 0,
        animations: vec![animation],
        range: [0.0; 2],
        parameter: 0,
        rows: 1,
        row_range: [0.0; 2],
        fades: [0.2; 2],
        weights: Vec::new(),
        layers: Vec::new(),
        events: Vec::new(),
    }
}

pub fn pose(tracks: Vec<Track>) -> AnimationFile {
    AnimationFile {
        rate: 30.0,
        flags: 0,
        frames: 1,
        part: 0,
        is_apart: false,
        way: Vec::new(),
        turns: Vec::new(),
        speeds: [1.0; 2],
        tracks,
    }
}

pub fn track(bone: usize, turn: Turn, place: Place) -> Track {
    Track { bone, turn, place }
}

/// It is stored turned by a quarter and with the arm to the front.
pub fn puppet() -> ModelFile {
    let mesh = |slot, boxes| MeshFile {
        slot,
        boxes,
        far: 1,
        eye: None,
    };
    let sleeve = HelperFile {
        control: 1,
        // The sleeve turns half as far as the arm.
        samples: vec![
            [[0.0; 3], SHOULDER, [0.0; 3]],
            [[-QUARTER, 0.0, 0.0], SHOULDER, [-QUARTER / 2.0, 0.0, 0.0]],
        ],
    };
    let hips = |place| vec![track(0, Turn::Long([0.0; 3]), place)];
    let mut addition = sequence("Nod", "ACT_IDLE", 9, 0);
    addition.flags = 0x4;
    ModelFile {
        checksum: 0x0bad_cafe,
        middle: [500.0, 0.0, 0.0],
        materials: vec!["crate".into(), "crate_painted".into()],
        folders: vec!["models/lantern/".into()],
        skins: vec![vec![0, 1], vec![1, 0]],
        meshes: vec![
            mesh(1, vec![HATS[0]]),
            mesh(1, vec![HATS[1]]),
            mesh(0, vec![TORSO, ARM, SLEEVE]),
            mesh(0, vec![THICK_TORSO]),
        ],
        parts: vec![vec![0..0, 0..1, 1..2], vec![2..3, 3..4]],
        bodies: Vec::new(),
        matter: None,
        rig: Some(RigFile {
            bones: vec![
                bone("Hips", None, HIPS, [0.0, 0.0, QUARTER]),
                bone("Arm", Some(0), SHOULDER, [0.0, 0.0, -QUARTER]),
                BoneFile {
                    helper: Some(sleeve),
                    ..bone("Sleeve", Some(0), SHOULDER, [0.0; 3])
                },
            ],
            follows: [0, 0, 0, 1, 2, 0].map(|bone| vec![(bone, 1.0)]).into(),
            solids: vec![("hips".into(), vec![TORSO]), ("Arm".into(), vec![ARM])],
            ties: String::new(),
            surface: String::new(),
            hit_boxes: vec![(1, 5, ARM), (0, 2, TORSO)],
            animations: vec![
                AnimationFile {
                    flags: 0x4,
                    ..pose(Vec::new())
                },
                pose(
                    [
                        hips(Place::None),
                        vec![track(1, Turn::Short([0.0; 3]), Place::None)],
                    ]
                    .concat(),
                ),
            ],
            sequences: vec![sequence("Spread", "", 0, 1), addition],
            included: vec![PUPPET_MOVES.into()],
            ..RigFile::default()
        }),
    }
}

/// Has no meshes. Its bones come in another order, and it includes the puppet again.
pub fn puppet_moves() -> ModelFile {
    // Along the way of the arm in steps of a curve, first up, then down.
    let steps = (0..=2 * WAVE_TOP).map(|frame| {
        let share = 1.0 - (frame as f64 / WAVE_TOP as f64 - 1.0).abs();
        [((share - 1.0) * QUARTER * 4096.0).round() as i16, 0, 0]
    });
    let tail = (0..=2 * WAVE_TOP)
        .map(|frame| TAIL_STEPS.map(|steps| steps * frame.min(TAIL_STOPS) as i16));
    let last = (FALL_SECONDS * 10.0).round() as usize;
    let sinking =
        (0..=last).map(|frame| [0, 0, (-(frame as f64) * 64.0 * FALL_SPEED / 10.0) as i16]);
    let hips = |place| track(0, Turn::Short([0.0; 3]), place);
    let hanging = || track(2, Turn::Long([-QUARTER, 0.0, 0.0]), Place::Short(SHOULDER));
    let away = |place| pose(vec![hips(Place::Short(place)), hanging()]);
    ModelFile {
        checksum: 0x5555_aaaa,
        middle: [0.0; 3],
        materials: Vec::new(),
        folders: Vec::new(),
        skins: vec![Vec::new()],
        meshes: Vec::new(),
        parts: Vec::new(),
        bodies: Vec::new(),
        matter: None,
        rig: Some(RigFile {
            bones: vec![
                bone("HIPS", None, HIPS, [0.0; 3]),
                bone("Tail", Some(0), [9.0; 3], TAIL_ANGLES),
                bone("arm", Some(0), SHOULDER, [0.0; 3]),
            ],
            animations: vec![
                AnimationFile {
                    rate: WAVE_RATE,
                    flags: 0x1,
                    frames: 2 * WAVE_TOP + 1,
                    part: 30,
                    is_apart: true,
                    way: Vec::new(),
                    turns: Vec::new(),
                    speeds: [1.0; 2],
                    tracks: vec![
                        hips(Place::None),
                        track(1, Turn::Curves(tail.collect()), Place::None),
                        track(2, Turn::Curves(steps.collect()), Place::None),
                    ],
                },
                AnimationFile {
                    rate: 10.0,
                    frames: last + 1,
                    is_apart: true,
                    ..pose(vec![
                        track(
                            0,
                            Turn::Curves(vec![[0; 3]; last + 1]),
                            Place::Curves(sinking.collect()),
                        ),
                        track(1, Turn::Long([1.0; 3]), Place::None),
                        hanging(),
                    ])
                },
                pose(vec![hips(Place::None), hanging()]),
                away([-1.0, 0.0, 20.0]),
                away([1.0, 0.0, 20.0]),
            ],
            sequences: vec![
                // Not meant to be chosen by the activity.
                sequence("rare", "ACT_IDLE", 0, 3),
                sequence("idle", "ACT_Idle", 1, 2),
                SequenceFile {
                    flags: 0x1,
                    ..sequence("wave", "", 0, 0)
                },
                sequence("fall", "", 0, 1),
                // Backwards, forwards and backwards again.
                SequenceFile {
                    animations: vec![3, 4, 3],
                    range: [-180.0, 180.0],
                    ..sequence("walk", "ACT_WALK", 1, 0)
                },
            ],
            included: vec![PUPPET.into()],
            ..RigFile::default()
        }),
    }
}

type Matrix = [Point; 3];

fn times(a: Matrix, b: Matrix) -> Matrix {
    a.map(|row| [0, 1, 2].map(|n| (0..3).map(|m| row[m] * b[m][n]).sum()))
}

fn turned(a: Matrix, point: Point) -> Point {
    a.map(|row| (0..3).map(|n| row[n] * point[n]).sum())
}

fn plus(a: Point, b: Point) -> Point {
    [0, 1, 2].map(|n| a[n] + b[n])
}

/// Turns around x, then around y, then around z.
fn matrix([a, b, c]: Point) -> Matrix {
    let [(sa, ca), (sb, cb), (sc, cc)] = [a, b, c].map(f64::sin_cos);
    let x = [[1.0, 0.0, 0.0], [0.0, ca, -sa], [0.0, sa, ca]];
    let y = [[cb, 0.0, sb], [0.0, 1.0, 0.0], [-sb, 0.0, cb]];
    let z = [[cc, -sc, 0.0], [sc, cc, 0.0], [0.0, 0.0, 1.0]];
    times(z, times(y, x))
}

/// The quaternion of a matrix whose turn is less than half a circle: x, y, z, w.
fn quaternion(m: Matrix) -> [f64; 4] {
    let w = (1.0 + m[0][0] + m[1][1] + m[2][2]).sqrt() / 2.0;
    let part = |a: f64, b: f64| (a - b) / (4.0 * w);
    [
        part(m[2][1], m[1][2]),
        part(m[0][2], m[2][0]),
        part(m[1][0], m[0][1]),
        w,
    ]
}

/// 5 bits of exponent and 10 of fraction, for numbers that are not tiny.
pub(crate) fn half(value: f64) -> u16 {
    if value == 0.0 {
        return 0;
    }
    let exponent = value.abs().log2().floor();
    let fraction = (value.abs() / exponent.exp2() - 1.0) * 1024.0;
    let sign = if value < 0.0 { 0x8000 } else { 0 };
    sign | ((exponent as i32 + 15) as u16) << 10 | fraction.round() as u16
}

impl RigFile {
    /// Turn and place of a bone in the space of the model at rest.
    fn rest(&self, number: usize) -> (Matrix, Point) {
        let bone = &self.bones[number];
        let own = matrix(bone.angles);
        match bone.parent {
            None => (own, bone.place),
            Some(parent) => {
                let (turn, place) = self.rest(parent);
                (times(turn, own), plus(place, turned(turn, bone.place)))
            }
        }
    }

    /// Where the file has a point of a bone, and which way it has a normal.
    pub fn at_rest(&self, bone: usize, point: Point, normal: Point) -> (Point, Point) {
        let (turn, place) = self.rest(bone);
        (plus(place, turned(turn, point)), turned(turn, normal))
    }

    /// Adds everything about bones to a MDL file whose header is there already.
    pub fn add_to(&self, file: &mut Blob) {
        let bones = file.table(0, 156, self.bones.len(), 216);
        for (n, bone) in self.bones.iter().enumerate() {
            let at = bones + 216 * n;
            let name = file.text(&bone.name);
            file.int(at, name - at);
            let parent = bone.parent.map_or(-1, |parent| parent as i32);
            file.put(at + 4, &parent.to_le_bytes());
            file.floats(at + 32, &bone.place);
            file.floats(at + 44, &quaternion(matrix(bone.angles)));
            file.floats(at + 60, &bone.angles);
            file.floats(at + 72, &[bone.place_step; 3]);
            file.floats(at + 84, &[bone.angle_step; 3]);
            let (turn, place) = self.rest(n);
            // The inverse of a turn has its columns as rows.
            let inverse = [0, 1, 2].map(|row| turn.map(|own| own[row]));
            for (row, inverse) in inverse.iter().enumerate() {
                let shift = -(0..3).map(|n| inverse[n] * place[n]).sum::<f64>();
                file.floats(at + 96 + 16 * row, inverse);
                file.floats(at + 96 + 16 * row + 12, &[shift]);
            }
            file.int(at + 164, if bone.helper.is_some() { 2 } else { 0 });
            if let Some(helper) = &bone.helper {
                let rule = file.reserve(12);
                file.int(at + 168, rule - at);
                file.int(rule, helper.control);
                let samples = file.table(rule, 4, helper.samples.len(), 48);
                for (n, [control, place, own]) in helper.samples.iter().enumerate() {
                    let at = samples + 48 * n;
                    file.floats(at, &[1.0 / QUARTER]);
                    file.floats(at + 4, &quaternion(matrix(*control)));
                    file.floats(at + 20, place);
                    file.floats(at + 32, &quaternion(matrix(*own)));
                }
            }
        }

        let set = file.table(0, 172, 1, 12);
        let name = file.text("default");
        file.int(set, name - set);
        let boxes = file.table(set, 4, self.hit_boxes.len(), 68);
        for (n, (bone, part, [min, max])) in self.hit_boxes.iter().enumerate() {
            let at = boxes + 68 * n;
            file.int(at, *bone);
            file.int(at + 4, *part as usize);
            file.floats(at + 8, min);
            file.floats(at + 20, max);
        }

        let table = file.table(0, 336, self.included.len(), 8);
        for (n, name) in self.included.iter().enumerate() {
            let name = file.text(name);
            file.int(table + 8 * n + 4, name - table - 8 * n);
        }

        let usual = [String::from("move_yaw")];
        let parameters = if self.parameters.is_empty() {
            &usual[..]
        } else {
            &self.parameters
        };
        let table = file.table(0, 300, parameters.len(), 20);
        for (n, name) in parameters.iter().enumerate() {
            let name = file.text(name);
            file.int(table + 20 * n, name - table - 20 * n);
        }
        let table = file.table(0, 240, self.points.len(), 92);
        for (n, (name, bone, place)) in self.points.iter().enumerate() {
            let at = table + 92 * n;
            let name = file.text(name);
            file.int(at, name - at);
            file.int(at + 8, *bone);
            for (row, shift) in place.iter().enumerate() {
                let mut own = [0.0, 0.0, 0.0, *shift];
                own[row] = 1.0;
                file.floats(at + 12 + 16 * row, &own);
            }
        }

        let blocks = self.blocks();
        file.int(348, 0);
        let table = file.table(0, 352, blocks.len(), 8);
        for (n, [start, end]) in blocks.iter().enumerate() {
            file.int(table + 8 * n, *start);
            file.int(table + 8 * n + 4, *end);
        }

        let mut block = 0;
        let animations = file.table(0, 180, self.animations.len(), 100);
        for (n, animation) in self.animations.iter().enumerate() {
            let at = animations + 100 * n;
            file.put(at, &(-(at as i32)).to_le_bytes());
            let name = file.text("@movement");
            file.int(at + 4, name - at);
            file.floats(at + 8, &[animation.rate]);
            file.int(at + 12, animation.flags as usize);
            file.int(at + 16, animation.frames);
            let stretches = file.table(at, 20, animation.way.len(), 44);
            for (n, end) in animation.way.iter().enumerate() {
                let stretch = stretches + 44 * n;
                file.int(
                    stretch,
                    (n + 1) * (animation.frames - 1) / animation.way.len(),
                );
                file.floats(stretch + 8, &animation.speeds);
                let turn = animation.turns.get(n).copied().unwrap_or(0.0);
                file.floats(stretch + 16, &[turn]);
                file.floats(stretch + 32, end);
            }
            file.int(at + 84, animation.part);
            let mut places = Vec::new();
            for data in animation.parts() {
                if animation.is_apart {
                    block += 1;
                    places.push((block, 0));
                } else {
                    let place = file.0.len();
                    file.0.extend(data);
                    places.push((0, place - at));
                }
            }
            if let Some(whole) = animation.frames.checked_div(animation.part) {
                let table = file.reserve(8 * (whole + 2));
                file.int(at + 80, table - at);
                for (n, (block, start)) in places.into_iter().enumerate() {
                    file.int(table + 8 * n, block);
                    file.int(table + 8 * n + 4, start);
                }
            } else {
                file.int(at + 52, places[0].0);
                file.int(at + 56, places[0].1);
            }
        }

        let sequences = file.table(0, 188, self.sequences.len(), 212);
        for (n, sequence) in self.sequences.iter().enumerate() {
            let at = sequences + 212 * n;
            file.put(at, &(-(at as i32)).to_le_bytes());
            for (field, text) in [(4, &sequence.name), (8, &sequence.activity)] {
                let place = file.text(text);
                file.int(at + field, place - at);
            }
            file.int(at + 12, sequence.flags as usize);
            file.put(at + 20, &sequence.weight.to_le_bytes());
            let columns = sequence.animations.len() / sequence.rows;
            file.int(at + 56, sequence.animations.len());
            let table = file.reserve(2 * sequence.animations.len());
            file.int(at + 60, table - at);
            for (n, number) in sequence.animations.iter().enumerate() {
                file.put(table + 2 * n, &number.to_le_bytes());
            }
            file.int(at + 68, columns);
            file.int(at + 72, sequence.rows);
            let parameter = if columns > 1 { sequence.parameter } else { -1 };
            file.put(at + 76, &parameter.to_le_bytes());
            let other = if sequence.rows > 1 {
                sequence.parameter + 1
            } else {
                -1
            };
            file.put(at + 80, &other.to_le_bytes());
            file.floats(at + 84, &[sequence.range[0], sequence.row_range[0]]);
            file.floats(at + 92, &[sequence.range[1], sequence.row_range[1]]);
            file.floats(at + 104, &sequence.fades);
            let weights = file.reserve(4 * self.bones.len());
            file.int(at + 156, weights - at);
            for n in 0..self.bones.len() {
                let weight = sequence.weights.get(n).copied();
                file.floats(weights + 4 * n, &[weight.unwrap_or(1.0)]);
            }
            let events = file.table(at, 24, sequence.events.len(), 80);
            for (n, event) in sequence.events.iter().enumerate() {
                let at = events + 80 * n;
                file.floats(at, &[event.time]);
                file.int(at + 4, event.number as usize);
                file.int(at + 8, if event.number == 0 { 0x400 } else { 0 });
                file.put(at + 12, &[0; 64]);
                file.put(at + 12, event.words.as_bytes());
                let name = file.text(&event.name);
                file.int(at + 76, name - at);
            }
            let layers = file.table(at, 148, sequence.layers.len(), 24);
            for (n, layer) in sequence.layers.iter().enumerate() {
                let at = layers + 24 * n;
                file.put(at, &layer.sequence.to_le_bytes());
                file.put(at + 2, &[0; 2]);
                file.int(at + 4, layer.flags as usize);
                file.floats(at + 8, &layer.window);
            }
        }
    }

    /// The data of all animations that lie apart, one block for each part.
    fn apart(&self) -> Vec<Vec<u8>> {
        let apart = self.animations.iter().filter(|a| a.is_apart);
        apart.flat_map(AnimationFile::parts).collect()
    }

    /// Start and end of each block in the ANI file.
    fn blocks(&self) -> Vec<[usize; 2]> {
        let mut blocks = vec![[0; 2]];
        let mut end = ANI_HEADER;
        for data in self.apart() {
            blocks.push([end, end + data.len()]);
            end += data.len();
        }
        if blocks.len() == 1 {
            blocks.clear();
        }
        blocks
    }

    /// `None` if no animation lies apart.
    pub fn ani(&self) -> Option<Vec<u8>> {
        let data = self.apart().concat();
        if data.is_empty() {
            return None;
        }
        let mut file = Blob(Vec::new());
        file.reserve(ANI_HEADER);
        file.put(0, b"IDAG");
        file.int(4, 48);
        file.int(8, 0);
        file.0.extend(data);
        file.int(76, file.0.len());
        Some(file.0)
    }
}

const ANI_HEADER: usize = 96;

impl AnimationFile {
    fn parts(&self) -> Vec<Vec<u8>> {
        if self.part == 0 {
            return vec![self.data(0..self.frames)];
        }
        let starts = (0..self.frames).step_by(self.part);
        // The first frame of the next part comes again.
        let end = |start: usize| (start + self.part + 1).min(self.frames);
        starts.map(|start| self.data(start..end(start))).collect()
    }

    /// The records of all bones for some of the frames.
    fn data(&self, frames: std::ops::Range<usize>) -> Vec<u8> {
        let mut file = Blob(Vec::new());
        for (n, track) in self.tracks.iter().enumerate() {
            let start = file.reserve(4);
            let turn = match &track.turn {
                Turn::None => 0,
                Turn::Short(angles) => {
                    let [x, y, z, w] = quaternion(matrix(*angles));
                    let [x, y] = [x, y].map(|v| ((v + 1.0) * 32_768.0).round() as u16);
                    let z = ((z + 1.0) * 16_384.0).round() as u16;
                    let z = z | if w < 0.0 { 0x8000 } else { 0 };
                    let numbers = [x, y, z].map(u16::to_le_bytes);
                    file.0.extend(numbers.as_flattened());
                    0x02
                }
                Turn::Long(angles) => {
                    let [x, y, z, _] = quaternion(matrix(*angles));
                    let number =
                        |v: f64| ((v * 1_048_576.0 + 1_048_576.0).round() as u64).min(0x1f_ffff);
                    let bits = number(x) | number(y) << 21 | number(z) << 42;
                    file.0.extend(bits.to_le_bytes());
                    0x20
                }
                Turn::Curves(_) => {
                    file.reserve(6);
                    0x08
                }
            };
            let after_turn = file.0.len();
            let place = match &track.place {
                Place::None => 0,
                Place::Short(place) => {
                    let numbers = place.map(|value| half(value).to_le_bytes());
                    file.0.extend(numbers.as_flattened());
                    0x01
                }
                Place::Curves(_) => {
                    file.reserve(6);
                    0x04
                }
            };
            if let Turn::Curves(steps) = &track.turn {
                add_curves(&mut file, start + 4, &steps[frames.clone()]);
            }
            if let Place::Curves(steps) = &track.place {
                add_curves(&mut file, after_turn, &steps[frames.clone()]);
            }
            let next = if n + 1 < self.tracks.len() {
                (file.0.len() - start) as u16
            } else {
                0
            };
            let addition = if self.flags & 0x4 != 0 { 0x10 } else { 0 };
            file.put(start, &[track.bone as u8, turn | place | addition]);
            file.put(start + 2, &next.to_le_bytes());
        }
        if self.tracks.is_empty() {
            file.0.push(u8::MAX);
            file.0.resize(4, 0);
        }
        file.0
    }
}

/// Adds three curves and writes their places to `start`. Values that repeat are stored once.
fn add_curves(file: &mut Blob, start: usize, steps: &[[i16; 3]]) {
    /// Short enough that every curve has several runs.
    const RUN: usize = 12;
    for axis in 0..3 {
        let values: Vec<_> = steps.iter().map(|step| step[axis]).collect();
        if values.iter().all(|value| *value == 0) {
            file.put(start + 2 * axis, &[0; 2]);
            continue;
        }
        let place = (file.0.len() - start) as u16;
        file.put(start + 2 * axis, &place.to_le_bytes());
        for run in values.chunks(RUN) {
            let last = run[run.len() - 1];
            let repeated = run.iter().rev().take_while(|value| **value == last).count();
            let count = run.len() - repeated + 1;
            file.0.extend([count as u8, run.len() as u8]);
            run[..count]
                .iter()
                .for_each(|value| file.0.extend(value.to_le_bytes()));
        }
    }
}
