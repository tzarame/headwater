//! The movements themselves: where each bone is in each frame. `docs/formats/animation.md`, 4.2
//! and 4.3.

use super::rig::{Animation, Bone, Joint, Rig};
use super::{point, records};
use crate::record::Record;
use crate::warnings::Warnings;

/// A part has one frame more than it stands for: the first one of the next part.
const SHARED_FRAME: usize = 1;

const TURN_6: u8 = 0x02;
const TURN_8: u8 = 0x20;
const TURN_CURVES: u8 = 0x08;
const PLACE_6: u8 = 0x01;
const PLACE_CURVES: u8 = 0x04;
/// All data of an addition have it, and none of a pose.
const IS_ADDITION: u8 = 0x10;
/// The only kinds that occur. In which order the fields of others lie is unknown.
const KINDS: [u8; 7] = [1, 2, 3, 8, 12, 32, 33];
/// Where a bone is that an addition leaves alone.
const NOTHING: Joint = Joint {
    place: [0.0; 3],
    turn: [0.0, 0.0, 0.0, 1.0],
};

/// How many joints one animation may have, in all frames together.
const MAX_JOINTS: usize = 1 << 20;

impl Rig {
    /// Where the bones are in the first `wanted` frames of an animation, or in all if there are
    /// fewer: the joints of the first frame, then those of the second and so on. `mdl` is the file
    /// that this was read from, `ani` the one that goes with it.
    ///
    /// Bones that nothing usable is known about stay at rest. Of an addition these are not places
    /// but what is added to them.
    pub fn frames(
        &self,
        mdl: &[u8],
        ani: Option<&[u8]>,
        animation: usize,
        wanted: usize,
    ) -> Result<(Vec<Joint>, Vec<String>), String> {
        let animation = self.animations.get(animation).and_then(Option::as_ref);
        let animation = animation.ok_or("there is no such animation")?;
        let wanted = wanted.clamp(1, animation.frames);
        if wanted * self.bones.len() > MAX_JOINTS {
            return Err(format!("{wanted} frames are too many"));
        }
        let rest = |bone: &Bone| {
            if animation.is_addition {
                NOTHING
            } else {
                bone.rest
            }
        };
        let rest: Vec<_> = self.bones.iter().map(rest).collect();
        let mut joints = rest.repeat(wanted);
        let mut warnings = Warnings::default();
        if !animation.is_empty {
            let step = match animation.parts.1 {
                0 => wanted,
                step => step,
            };
            let parts = joints.chunks_mut(step * self.bones.len());
            for (part, joints) in parts.enumerate() {
                let data = self.part(mdl, ani, animation, part);
                let length = match animation.parts.1 {
                    0 => animation.frames,
                    step => (animation.frames - part * step).min(step + SHARED_FRAME),
                };
                let read = data.and_then(|data| {
                    self.read_part(data, animation.is_addition, length, joints, &mut warnings)
                });
                if let Err(reason) = read {
                    warnings.add("bones that stay at rest from some frame on", || reason);
                }
            }
        }
        Ok((joints, warnings.into_lines()))
    }

    /// Everything from the start of a part to the end of what it lies in.
    fn part<'a>(
        &self,
        mdl: &'a [u8],
        ani: Option<&'a [u8]>,
        animation: &Animation,
        part: usize,
    ) -> Result<&'a [u8], String> {
        let (block, start) = match animation.parts {
            (_, 0) => animation.data,
            (table, _) => {
                let place = animation.place + i64::from(table) + 8 * part as i64;
                let row = records(mdl, place, 1, 8)?[0];
                (row.i32(0), row.i32(4))
            }
        };
        let (data, start) = if block == 0 {
            (mdl, animation.place + i64::from(start))
        } else {
            let range = usize::try_from(block).ok().and_then(|n| self.blocks.get(n));
            let range = range.ok_or_else(|| format!("there is no block {block}"))?;
            let ani = ani.ok_or("there is no usable .ani file")?;
            let data = ani.get(range.clone());
            (data.ok_or("a block is cut")?, i64::from(start))
        };
        let part = usize::try_from(start).ok().and_then(|at| data.get(at..));
        part.ok_or_else(|| format!("its data at {start} is outside of the file"))
    }

    /// Fills whole frames of a part that has `length` of them.
    fn read_part(
        &self,
        data: &[u8],
        is_addition: bool,
        length: usize,
        joints: &mut [Joint],
        warnings: &mut Warnings,
    ) -> Result<(), String> {
        let mut at = 0;
        let mut previous = None;
        loop {
            let bytes = data.get(at..).unwrap_or_default();
            let [bone, kind, next, back] = bytes.first_chunk().copied().ok_or("its data is cut")?;
            if bone == u8::MAX {
                return Ok(());
            }
            let number = usize::from(bone);
            if number >= self.bones.len() || previous.is_some_and(|previous| previous >= bone) {
                return Err(format!("bone {bone} follows {previous:?}"));
            }
            previous = Some(bone);
            let known = if is_addition { IS_ADDITION } else { 0 };
            if !KINDS.contains(&(kind ^ known)) {
                return Err(format!("data of kind {kind} is unknown"));
            }
            let frames = joints.chunks_exact_mut(self.bones.len());
            let zero;
            let mut own = &self.bones[number];
            if is_addition {
                zero = Bone {
                    rest: NOTHING,
                    angles: [0.0; 3],
                    ..own.clone()
                };
                own = &zero;
            }
            match read_bone(&bytes[4..], kind, own, length, frames.len()) {
                Ok(own) => frames.zip(own).for_each(|(frame, own)| frame[number] = own),
                Err(reason) => {
                    let name = || format!("{number}, {reason}");
                    warnings.add("bones that stay at rest", name);
                }
            }
            match i16::from_le_bytes([next, back]) {
                0 => return Ok(()),
                next if next > 0 => at += next as usize,
                next => return Err(format!("its data goes back by {next}")),
            }
        }
    }
}

/// The joints of one bone in the first `wanted` of `length` frames.
fn read_bone(
    data: &[u8],
    kind: u8,
    bone: &Bone,
    length: usize,
    wanted: usize,
) -> Result<Vec<Joint>, String> {
    let mut joints = vec![bone.rest; wanted];
    // The turn comes first.
    let turn_size = if kind & TURN_8 != 0 {
        8
    } else if kind & (TURN_6 | TURN_CURVES) != 0 {
        6
    } else {
        0
    };
    let turn = field(data, turn_size)?;
    if kind & TURN_CURVES != 0 {
        for (joint, steps) in joints.iter_mut().zip(curves(data, length, wanted)?) {
            joint.turn = turn_of([0, 1, 2].map(|n| bone.angles[n] + steps[n] * bone.angle_step[n]));
        }
    } else if turn_size != 0 {
        let turn = if turn_size == 8 {
            long_turn(turn)
        } else {
            short_turn(turn)
        };
        joints.iter_mut().for_each(|joint| joint.turn = turn);
    }
    let data = &data[turn_size..];
    if kind & PLACE_CURVES != 0 {
        for (joint, steps) in joints.iter_mut().zip(curves(data, length, wanted)?) {
            let rest = bone.rest.place;
            joint.place = [0, 1, 2].map(|n| rest[n] + steps[n] * bone.place_step[n]);
        }
    } else if kind & PLACE_6 != 0 {
        let numbers = field(data, 6)?;
        let place = point([0, 2, 4].map(|at| half(numbers.u16(at))))?;
        joints.iter_mut().for_each(|joint| joint.place = place);
    }
    Ok(joints)
}

fn field(data: &[u8], size: usize) -> Result<Record<'_>, String> {
    Ok(Record(data.get(..size).ok_or("its data is cut")?))
}

/// Three curves, given by where they start after the start of the data: their values in the first
/// `wanted` of `length` frames.
fn curves(data: &[u8], length: usize, wanted: usize) -> Result<Vec<[f32; 3]>, String> {
    let mut values = vec![[0.0; 3]; wanted];
    for (axis, start) in field(data, 6)?.i16x3(0).into_iter().enumerate() {
        if start == 0 {
            continue;
        }
        let mut at = usize::try_from(start).map_err(|_| "a curve lies before its bone")?;
        let mut frame = 0;
        while frame < wanted {
            let run = data.get(at..).unwrap_or_default();
            // So many values, and for so many frames: the last one is kept.
            let [count, covered] = [field(run, 2)?.u8(0), field(run, 2)?.u8(1)].map(usize::from);
            if count == 0 || count > covered || frame + covered > length {
                return Err(format!(
                    "a curve has {count} values for {covered} frames from {frame} of {length}"
                ));
            }
            let run = field(run, 2 + 2 * count)?;
            for (n, value) in values[frame..].iter_mut().take(covered).enumerate() {
                value[axis] = run.i16(2 + 2 * n.min(count - 1)).into();
            }
            frame += covered;
            at += 2 + 2 * count;
        }
    }
    Ok(values)
}

/// Three numbers of 15 or 16 bits. The highest bit of the third is the sign of w.
fn short_turn(field: Record) -> [f32; 4] {
    let [a, b, c] = [0, 2, 4].map(|at| field.u16(at));
    let [x, y] = [a, b].map(|value| f32::from(value) / 32_768.0 - 1.0);
    with_w([x, y, f32::from(c & 0x7fff) / 16_384.0 - 1.0], c >> 15 != 0)
}

/// Three numbers of 21 bits and the sign of w.
fn long_turn(field: Record) -> [f32; 4] {
    let bits = u64::from_le_bytes(field.bytes(0));
    let number = |shift: u32| ((bits >> shift & 0x1f_ffff) as f32 - 1_048_576.0) / 1_048_576.0;
    with_w([0, 21, 42].map(number), bits >> 63 != 0)
}

fn with_w([x, y, z]: [f32; 3], is_negative: bool) -> [f32; 4] {
    let w = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
    let w = if is_negative { -w } else { w };
    // Damaged numbers can be too long.
    let length = (x * x + y * y + z * z + w * w).sqrt();
    [x, y, z, w].map(|value| value / length)
}

/// The quaternion that turns around x, then around y, then around z.
fn turn_of(angles: [f32; 3]) -> [f32; 4] {
    let [(sx, cx), (sy, cy), (sz, cz)] = angles.map(|angle| (angle / 2.0).sin_cos());
    [
        sx * cy * cz - cx * sy * sz,
        cx * sy * cz + sx * cy * sz,
        cx * cy * sz - sx * sy * cz,
        cx * cy * cz + sx * sy * sz,
    ]
}

/// A number with 5 bits of exponent and 10 of fraction. Infinite for what is not a number.
pub(super) fn half(bits: u16) -> f32 {
    let fraction = f32::from(bits & 0x3ff);
    let size = match bits >> 10 & 0x1f {
        0 => fraction * 2.0_f32.powi(-24),
        31 => f32::INFINITY,
        exponent => (1024.0 + fraction) * 2.0_f32.powi(i32::from(exponent) - 25),
    };
    if bits >> 15 != 0 { -size } else { size }
}
