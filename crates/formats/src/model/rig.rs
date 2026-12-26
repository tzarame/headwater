//! The bones of a model and the list of its movements. `docs/formats/animation.md`, sections 2 to 4.
//!
//! Damage here never costs the model itself: a sequence or an animation that cannot be used is left
//! out, and the bones stay at rest.

use std::ops::Range;

use super::events::{Attachment, Event, attachments, events_of};
use super::{count, header, placed, point, records, text};
use crate::record::Record;
use crate::warnings::Warnings;

const HEADER: usize = 360;
pub const MAX_BONES: usize = 256;
const MAX_MOVEMENTS: usize = 4096;
const MAX_FRAMES: usize = 65_536;
const MAX_INCLUDED: usize = 32;
const MAX_BLOCKS: usize = 1024;
const MAX_SAMPLES: usize = 64;
const MAX_STRETCHES: usize = 1024;
const MAX_LAYERS: usize = 256;
const MAX_PARAMETERS: usize = 256;

/// Flags of sequences and of animations alike.
const LOOPS: u32 = 0x1;
const IS_ADDITION: u32 = 0x4;
/// Flag of sequences: it lies on every pose.
const IS_ALWAYS: u32 = 0x8;
/// Flag of animations: all bones stay at rest.
const IS_EMPTY: u32 = 0x20;
/// Flags of layers.
const IS_SMOOTH: u32 = 0x40;
const IS_CROSSING: u32 = 0x80;

/// Of sequences with several animations for how large a gesture is, the one in the middle is used
/// (4.7). Names of their parameters start like this.
const SIZE_OF_GESTURE: &[u8] = b"gesture_";

/// The kind of rule for bones that no animation moves which is described.
const FOLLOWS_BONE: i32 = 2;

/// Where a bone is in the space of its parent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub place: [f32; 3],
    /// A quaternion of length 1: x, y, z, w.
    pub turn: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct Bone {
    /// Raw, in lower case.
    pub name: Vec<u8>,
    /// Always a smaller number than its own.
    pub parent: Option<usize>,
    pub rest: Joint,
    /// Rows of the matrix from the space of the model at rest to that of the bone.
    pub to_bone: [[f32; 4]; 3],
    pub helper: Option<Helper>,
    /// The turn at rest as angles around x, y and z, and what one step of a curve adds.
    pub(super) angles: [f32; 3],
    pub(super) place_step: [f32; 3],
    pub(super) angle_step: [f32; 3],
}

/// A rule for a bone that no animation moves: it goes where the turn of another bone says.
#[derive(Clone, Debug)]
pub struct Helper {
    /// Number of the other bone.
    pub control: usize,
    /// Never empty.
    pub samples: Vec<Sample>,
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// 1 divided by the angle, in radians, from which on the sample does not count.
    pub sharpness: f32,
    /// The turn of the other bone that calls for this sample.
    pub control: [f32; 4],
    pub joint: Joint,
}

/// A movement or a pose with a name.
#[derive(Clone, Debug)]
pub struct Sequence {
    /// Raw, in lower case, like the name of the activity.
    pub name: Vec<u8>,
    pub activity: Vec<u8>,
    /// Above 0 only with an activity.
    pub weight: i32,
    pub loops: bool,
    /// Number for [`Rig::frames`]. Of a sequence that mixes several animations the one for
    /// parameters that are 0, for example walking straight ahead.
    pub animation: usize,
    /// The animations for all values of its first parameter, evenly from the first one of `range`
    /// to the last one. The number of any that is damaged leads nowhere.
    pub row: Vec<usize>,
    pub range: [f32; 2],
    /// The name of that parameter in lower case, empty if there is none.
    pub parameter: Vec<u8>,
    /// Set if it lets somebody aim (4.11).
    pub aim: Option<AimGrid>,
    /// It lies on every pose, whatever else somebody does.
    pub is_always: bool,
    /// How long it takes to appear and to go, in seconds.
    pub fades: [f32; 2],
    /// How much it counts for each bone, from 0 to 1.
    pub weights: Vec<f32>,
    /// In their order.
    pub layers: Vec<Layer>,
    /// What happens on the way, in the order of time (4.9).
    pub events: Vec<Event>,
}

/// The animations of a sequence by where a weapon points to, in degrees against the body.
#[derive(Clone, Debug, PartialEq)]
pub struct AimGrid {
    /// From the lowest `down` to the highest, each like [`Sequence::row`] with angles to the left.
    pub rows: Vec<Vec<usize>>,
    /// The angles down of the first and of the last row.
    pub down: [f32; 2],
}

/// Another sequence of the same file as a part of one.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// Its number in the file. Not checked.
    pub sequence: usize,
    /// When it appears, is there, begins to go and is gone, as shares of the whole. `None`: always.
    pub window: Option<[f32; 4]>,
    /// It appears and goes gently.
    pub is_smooth: bool,
    /// While it goes the next one appears, and nothing below shows through.
    pub is_crossing: bool,
}

/// A part of the way of an animation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    /// The last frame of it.
    pub frame: usize,
    /// At its start and at its end.
    pub speeds: [f32; 2],
    /// Where the model stands at its end, and how far it has turned to the left, in degrees.
    pub place: [f32; 3],
    pub turn: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Animation {
    /// Where its record starts in the file.
    pub place: i64,
    pub rate: f32,
    pub frames: usize,
    pub is_empty: bool,
    pub is_addition: bool,
    pub way: Vec<Stretch>,
    /// Block and start of the data; start of the table of parts and frames in each, 0 for one piece.
    pub data: (i32, i32),
    pub parts: (i32, usize),
}

/// What a MDL file tells about movement.
#[derive(Debug, Default)]
pub struct Rig {
    pub bones: Vec<Bone>,
    /// Without damaged ones and those that only add to another pose, in the order of the file. The
    /// first number is the one in the file.
    pub sequences: Vec<(usize, Sequence)>,
    /// Those that only add to another pose, the same way.
    pub additions: Vec<(usize, Sequence)>,
    /// Only with bones that are there.
    pub points: Vec<Attachment>,
    pub(super) animations: Vec<Option<Animation>>,
    /// Full names of other models whose sequences this one has too, raw.
    pub included: Vec<Vec<u8>>,
    /// Places of the blocks in the ANI file. Empty: there is no such file.
    pub(super) blocks: Vec<Range<usize>>,
    pub warnings: Vec<String>,
}

impl Rig {
    /// Fails only if the bones cannot be used.
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let file = header(data, HEADER, b"IDST", 44..=48)?;
        let number = count(file.i32(156), MAX_BONES, "bones")? as i32;
        if number == 0 {
            return Err("it has no bones".to_owned());
        }
        let bones = placed(data, file.i32(160).into(), number, 216)?
            .enumerate()
            .map(|(number, (place, record))| read_bone(data, number, place, record))
            .collect::<Result<Vec<_>, _>>()?;
        let mut rig = Self {
            bones,
            ..Self::default()
        };
        let mut warnings = Warnings::default();
        if let Err(reason) = rig.read_movements(data, file, &mut warnings) {
            warnings.add("movements are not used", || reason);
        }
        rig.read_helpers(data, file, &mut warnings);
        if let Err(reason) = rig.read_points(data) {
            warnings.add("points of the model are not used", || reason);
        }
        rig.warnings = warnings.into_lines();
        Ok(rig)
    }

    fn read_movements(
        &mut self,
        data: &[u8],
        file: Record,
        warnings: &mut Warnings,
    ) -> Result<(), String> {
        let table = |at: usize, limit: usize, size: usize, what: &str| {
            count(file.i32(at), limit, what)?;
            placed(data, file.i32(at + 4).into(), file.i32(at), size)
        };
        let blocks = table(352, MAX_BLOCKS, 8, "blocks of animations")?;
        let mut previous = 0;
        for (number, (_, block)) in blocks.enumerate() {
            // The first block is empty, the others lie one after another.
            let range = [block.i32(0), block.i32(4)].map(usize::try_from);
            match range {
                _ if number == 0 => self.blocks.push(0..0),
                [Ok(start), Ok(end)] if previous <= start && start <= end => {
                    self.blocks.push(start..end);
                    previous = end;
                }
                _ => return Err(format!("block {number} of its animations is out of line")),
            }
        }
        for (place, record) in table(336, MAX_INCLUDED, 8, "included models")? {
            match text(data, place + i64::from(record.i32(4))) {
                Ok(name) => self.included.push(name),
                Err(reason) => warnings.add("skipped included models", || reason),
            }
        }
        for (number, (place, record)) in table(180, MAX_MOVEMENTS, 100, "animations")?.enumerate() {
            let mut animation = read_animation(place, record);
            if let Ok(animation) = &mut animation {
                match read_way(data, place, record) {
                    Ok(way) => animation.way = way,
                    Err(reason) => {
                        warnings.add("animations without their way forward", || {
                            format!("{number}: {reason}")
                        });
                    }
                }
            }
            if let Err(reason) = &animation {
                warnings.add("skipped animations", || format!("{number}: {reason}"));
            }
            self.animations.push(animation.ok());
        }
        let parameters: Vec<_> = table(300, MAX_PARAMETERS, 20, "parameters")?
            .map(|(place, record)| {
                text(data, place + i64::from(record.i32(0))).map(|name| name.to_ascii_lowercase())
            })
            .collect::<Result<_, _>>()?;
        for (number, (place, record)) in table(188, MAX_MOVEMENTS, 212, "sequences")?.enumerate() {
            match self.read_sequence(data, place, record, &parameters, warnings) {
                Ok(Some((true, sequence))) => self.additions.push((number, sequence)),
                Ok(Some((false, sequence))) => self.sequences.push((number, sequence)),
                Ok(None) => {}
                Err(reason) => {
                    warnings.add("skipped sequences", || format!("{number}: {reason}"));
                }
            }
        }
        Ok(())
    }

    /// Also whether it only adds to another pose. `None` for what shows nothing.
    fn read_sequence(
        &self,
        data: &[u8],
        place: i64,
        record: Record,
        parameters: &[Vec<u8>],
        warnings: &mut Warnings,
    ) -> Result<Option<(bool, Sequence)>, String> {
        if i64::from(record.i32(0)) != -place {
            return Err("it is not where it says".to_owned());
        }
        let flags = record.u32(12);
        let [columns, rows] = [68, 72].map(|at| i64::from(record.i32(at)));
        if (columns, rows) == (0, 0) {
            return Ok(None);
        }
        let numbers = count(record.i32(56), MAX_MOVEMENTS, "animations")? as i64;
        if columns < 1 || rows < 1 || Some(numbers) != columns.checked_mul(rows) {
            return Err(format!(
                "{numbers} animations do not make {columns} x {rows}"
            ));
        }
        let numbers = records(data, place + i64::from(record.i32(60)), record.i32(56), 2)?;
        let nearest = |axis: usize, count: i64| {
            let [start, end] = [84, 92].map(|at| record.f32(at + 4 * axis));
            let share = (0.0 - start) / (end - start);
            let parameter = record.i32(76 + 4 * axis);
            let name = usize::try_from(parameter)
                .ok()
                .and_then(|n| parameters.get(n));
            if name.is_some_and(|name| name.starts_with(SIZE_OF_GESTURE)) {
                (count - 1) / 2
            } else if parameter >= 0 && share.is_finite() {
                (share.clamp(0.0, 1.0) * (count - 1) as f32).round() as i64
            } else {
                0
            }
        };
        let numbers: Vec<_> = numbers.iter().map(|n| usize::from(n.u16(0))).collect();
        let grid = numbers.chunks(columns as usize).map(<[_]>::to_vec);
        let grid: Vec<_> = grid.collect();
        let row = grid[nearest(1, rows) as usize].clone();
        let animation = row[nearest(0, columns) as usize];
        let is_parameter = |axis: usize, name: &[u8]| {
            let own = usize::try_from(record.i32(76 + 4 * axis)).ok();
            own.and_then(|own| parameters.get(own))
                .is_some_and(|own| own == name)
        };
        let parameter = usize::try_from(record.i32(76)).ok();
        let parameter = parameter.and_then(|own| parameters.get(own));
        let is_aim = columns > 1 && rows > 1;
        let is_aim = is_aim && is_parameter(0, b"aim_yaw") && is_parameter(1, b"aim_pitch");
        let aim = is_aim.then(|| AimGrid {
            rows: grid,
            down: [88, 96].map(|at| record.f32(at)),
        });
        let is_addition = match self.animations.get(animation) {
            None => return Err(format!("there is no animation {animation}")),
            // Already reported.
            Some(None) => return Ok(None),
            Some(Some(animation)) => animation.is_addition || flags & IS_ADDITION != 0,
        };
        let weights = place + i64::from(record.i32(156));
        let weights = records(data, weights, self.bones.len() as i32, 4)?;
        let weights = weights.iter().map(|weight| match weight.f32(0) {
            weight if (0.0..=1.0).contains(&weight) => Ok(weight),
            weight => Err(format!("a bone counts {weight} times")),
        });
        let weights = weights.collect::<Result<_, _>>()?;
        count(record.i32(148), MAX_LAYERS, "layers")?;
        let layers = place + i64::from(record.i32(152));
        let layers = records(data, layers, record.i32(148), 24)?.into_iter();
        let layers = layers.filter_map(|layer| {
            let read = read_layer(layer);
            if read.is_none() {
                warnings.add("skipped layers", || format!("in the sequence at {place}"));
            }
            read
        });
        let layers = layers.collect();
        let events = events_of(data, place, record).unwrap_or_else(|reason| {
            warnings.add("sequences without their events", || reason);
            Vec::new()
        });
        let fade = |at: usize| Some(record.f32(at)).filter(|fade| (0.0..=60.0).contains(fade));
        let name = |at: usize| {
            let name = text(data, place + i64::from(record.i32(at)))?;
            Ok::<_, String>(name.to_ascii_lowercase())
        };
        let sequence = Sequence {
            name: name(4)?,
            activity: name(8)?,
            weight: record.i32(20),
            loops: flags & LOOPS != 0,
            animation,
            row,
            range: [84, 92].map(|at| record.f32(at)),
            parameter: parameter.map_or(Vec::new(), |name| name.to_ascii_lowercase()),
            aim,
            is_always: flags & IS_ALWAYS != 0,
            fades: [104, 108].map(|at| fade(at).unwrap_or(0.0)),
            weights,
            layers,
            events,
        };
        Ok(Some((is_addition, sequence)))
    }

    fn read_points(&mut self, data: &[u8]) -> Result<(), String> {
        for point in attachments(data)? {
            if point.bone >= self.bones.len() {
                return Err(format!("a point hangs on bone {}", point.bone));
            }
            self.points.push(point);
        }
        Ok(())
    }

    fn read_helpers(&mut self, data: &[u8], file: Record, warnings: &mut Warnings) {
        let bones = placed(data, file.i32(160).into(), file.i32(156), 216);
        for (number, (place, record)) in bones.into_iter().flatten().enumerate() {
            if record.i32(164) != FOLLOWS_BONE {
                continue;
            }
            match read_helper(data, place + i64::from(record.i32(168)), self.bones.len()) {
                Ok(helper) => self.bones[number].helper = Some(helper),
                Err(reason) => {
                    warnings.add("rules for bones that are not used", || {
                        format!("{number}: {reason}")
                    });
                }
            }
        }
    }

    /// The number of frames of an animation and how many of them pass in a second.
    pub fn pace(&self, animation: usize) -> (usize, f32) {
        let animation = self.animations.get(animation).and_then(Option::as_ref);
        animation.map_or((1, 0.0), |animation| (animation.frames, animation.rate))
    }

    /// How far a model that shows an animation from its first to its last frame gets, in its own
    /// space. Its bones stay where they are meanwhile: whoever shows it has to move it (4.5).
    pub fn way(&self, animation: usize) -> [f32; 3] {
        let last = self.stretches(animation).last();
        last.map_or([0.0; 3], |last| last.place)
    }

    /// The parts of that way. Empty if the model stays where it is.
    pub fn stretches(&self, animation: usize) -> &[Stretch] {
        let animation = self.animations.get(animation).and_then(Option::as_ref);
        animation.map_or(&[], |animation| &animation.way)
    }

    /// Whether [`Self::frames`] needs the ANI file for this animation.
    pub fn needs_ani(&self, animation: usize) -> bool {
        let animation = self.animations.get(animation).and_then(Option::as_ref);
        animation.is_some_and(|a| !a.is_empty && (a.parts.1 != 0 || a.data.0 != 0))
    }

    /// Whether an ANI file is the one that this model was made with. It has no checksum, so the
    /// end of its last block has to do.
    pub fn check_ani(&self, ani: &[u8]) -> Result<(), String> {
        if !ani.starts_with(b"IDAG") {
            return Err("it is not such a file, the signature is wrong".to_owned());
        }
        let end = self.blocks.last().map_or(0, |block| block.end);
        if end != ani.len() {
            let length = ani.len();
            return Err(format!("it has {length} bytes, but the model needs {end}"));
        }
        Ok(())
    }
}

fn read_bone(data: &[u8], number: usize, place: i64, record: Record) -> Result<Bone, String> {
    let fail = |reason: String| format!("bone {number}: {reason}");
    let parent = match record.i32(4) {
        -1 => None,
        parent => match usize::try_from(parent) {
            Ok(parent) if parent < number => Some(parent),
            _ => return Err(fail(format!("its parent is {parent}"))),
        },
    };
    let vector = |at: usize| point(record.vec3(at)).map_err(fail);
    let rest = Joint {
        place: vector(32)?,
        turn: turn(record, 44).map_err(fail)?,
    };
    let row = |row: usize| [0, 4, 8, 12].map(|at| record.f32(96 + 16 * row + at));
    let to_bone = [0, 1, 2].map(row);
    for [x, y, z, shift] in to_bone {
        point([x, y, z]).and(point([shift; 3])).map_err(fail)?;
    }
    Ok(Bone {
        name: text(data, place + i64::from(record.i32(0)))
            .map_err(fail)?
            .to_ascii_lowercase(),
        parent,
        rest,
        to_bone,
        helper: None,
        angles: vector(60)?,
        place_step: vector(72)?,
        angle_step: vector(84)?,
    })
}

/// A quaternion of length 1.
fn turn(record: Record, at: usize) -> Result<[f32; 4], String> {
    let turn = [0, 4, 8, 12].map(|offset| record.f32(at + offset));
    let length = turn.iter().map(|value| value * value).sum::<f32>().sqrt();
    // False for what is not a number too.
    let is_turn = (length - 1.0).abs() < 0.01;
    if !is_turn {
        return Err(format!("{turn:?} is not a turn"));
    }
    Ok(turn.map(|value| value / length))
}

fn read_helper(data: &[u8], place: i64, bones: usize) -> Result<Helper, String> {
    let rule = records(data, place, 1, 12)?[0];
    let control = count(rule.i32(0), bones - 1, "as the bone to follow")?;
    if count(rule.i32(4), MAX_SAMPLES, "samples")? == 0 {
        return Err("it has no samples".to_owned());
    }
    let samples = records(data, place + i64::from(rule.i32(8)), rule.i32(4), 48)?;
    let sample = |record: Record| {
        let sharpness = record.f32(0);
        point([sharpness; 3])?;
        Ok(Sample {
            sharpness,
            control: turn(record, 4)?,
            joint: Joint {
                place: point(record.vec3(20))?,
                turn: turn(record, 32)?,
            },
        })
    };
    Ok(Helper {
        control,
        samples: samples
            .into_iter()
            .map(sample)
            .collect::<Result<_, String>>()?,
    })
}

/// `None` if its numbers are damaged.
fn read_layer(record: Record) -> Option<Layer> {
    let window = [8, 12, 16, 20].map(|at| record.f32(at));
    let is_usable = window.iter().all(|value| value.is_finite()) && window.is_sorted();
    let flags = record.u32(4);
    let layer = Layer {
        sequence: usize::try_from(record.i16(0)).ok()?,
        window: (window != [0.0; 4]).then_some(window),
        is_smooth: flags & IS_SMOOTH != 0,
        is_crossing: flags & IS_CROSSING != 0,
    };
    is_usable.then_some(layer)
}

fn read_animation(place: i64, record: Record) -> Result<Animation, String> {
    if i64::from(record.i32(0)) != -place {
        return Err("it is not where it says".to_owned());
    }
    let flags = record.u32(12);
    let frames = count(record.i32(16), MAX_FRAMES, "frames")?;
    let rate = record.f32(8);
    if frames == 0 || !(0.0..=1000.0).contains(&rate) {
        return Err(format!("{frames} frames at {rate} in a second"));
    }
    Ok(Animation {
        place,
        rate,
        frames,
        is_empty: flags & IS_EMPTY != 0,
        is_addition: flags & IS_ADDITION != 0,
        way: Vec::new(),
        data: (record.i32(52), record.i32(56)),
        parts: (
            record.i32(80),
            count(record.i32(84), MAX_FRAMES, "frames in a part")?,
        ),
    })
}

fn read_way(data: &[u8], place: i64, record: Record) -> Result<Vec<Stretch>, String> {
    let stretches = count(record.i32(20), MAX_STRETCHES, "stretches")? as i32;
    let stretches = records(data, place + i64::from(record.i32(24)), stretches, 44)?;
    let stretch = |record: &Record| {
        let [start, end, turn] = point([8, 12, 16].map(|at| record.f32(at)))?;
        Ok(Stretch {
            frame: count(record.i32(0), MAX_FRAMES, "as the last frame of a stretch")?,
            speeds: [start, end],
            place: point(record.vec3(32))?,
            turn,
        })
    };
    stretches.iter().map(stretch).collect()
}
