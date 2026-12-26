//! What people show with their bodies: sequences and gestures over standing and walking, and where
//! they look. The order in which all of it is put together is in [`Acts::pose`] and nowhere else.
//! Rules: `docs/behaviour/acting.md`, section 3, and `docs/formats/animation.md`, 4.1 and 4.6 to 4.8.

use std::collections::HashMap;
use std::rc::Rc;

use glam::{Affine3A, DVec3, Mat3, Quat, Vec3};
use headwater_formats::model::{Event, Joint, Layer, Sequence, Stretch};

use crate::pose::{Matrix, Motion, blend, places};

// Choices of the engine where the description leaves them open (3.5).

/// How far the head, the spine and the body turn to the side at most, in degrees. The head goes
/// first, the others take what is left.
const SIDEWAYS: [f32; 3] = [60.0, 30.0, 15.0];
/// Nobody can look at what is right behind. From here on, in degrees to the side, people turn back
/// to straight ahead instead of jumping from one shoulder to the other.
const BEHIND: f32 = 150.0;

/// How far the eyes turn in the head, in degrees. What is farther to the side than the second number
/// they leave alone, and in between they turn back.
const EYES_TURN: f32 = 30.0;
const EYES_GIVE_UP: [f32; 2] = [60.0, 120.0];

/// Sequences that turn a part of the body, in the order of [`SIDEWAYS`], then up and down, and then
/// towards a shoulder (4.8).
pub(crate) const TURNS: [&[u8]; 5] = [
    b"head_rot_z",
    b"spine_rot_z",
    b"body_rot_z",
    b"head_rot_y",
    b"head_rot_x",
];
/// Controls of a face that turn the head, around the same axes as the first, the fourth and the
/// fifth of [`TURNS`] and in the same direction: to the left, down, and the left ear up, no farther than
/// so many degrees (6.4).
const NODS: [(&str, f32); 3] = [
    ("head_rightleft", 30.0),
    ("head_updown", 15.0),
    ("head_tilt", 15.0),
];
/// Points of a model.
pub(crate) const EYES: &str = "eyes";
pub(crate) const MOUTH: &str = "mouth";

/// Standing turns into walking and back within this time, in seconds (3.6).
pub const SET_OUT: f32 = 0.2;

/// Whoever is made of more parts than this at once is damaged. Those of the game have a dozen.
const MOST_PARTS: usize = 256;

/// What somebody does at the moment of a picture, on top of standing around.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stance<'a> {
    pub walk: Option<Walk<'a>>,
    /// Later ones lie on earlier ones.
    pub layers: Vec<Show<'a>>,
    /// Places to look at and how much each counts, from 0 to 1. Each leads away from the one before.
    pub looks: Vec<(DVec3, f64)>,
    /// What a scene wants of single controls of the face, by name in lower case. All add up.
    pub face: Vec<(&'a str, f64)>,
    pub words: Option<Words<'a>>,
    /// Where a weapon points to, against the body: degrees to the left and down.
    pub aim: [f64; 2],
}

/// What somebody says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Words<'a> {
    pub sound: &'a str,
    /// For how many seconds, and how long the scene thinks that they last.
    pub seconds: f64,
    pub length: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk<'a> {
    pub name: &'a str,
    /// Circles of the walk since its start.
    pub circles: f64,
    /// How much of it there is, from 0 to 1. The rest stands.
    pub share: f64,
    /// Where the way leads, against where the body looks: degrees to the left.
    pub side: f64,
}

/// A sequence or a gesture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Show<'a> {
    pub name: &'a str,
    /// Which part of its length has passed, from 0 to 1.
    pub time: f64,
    pub share: f64,
}

/// A sequence with everything that it consists of, on the bones of the file where it lies.
pub(crate) struct Act {
    /// For the values of its parameter, evenly over `range`. Never empty.
    pub columns: Vec<Track>,
    pub range: [f32; 2],
    /// The column that is shown if nobody gives a value.
    pub main: usize,
    pub adds: bool,
    pub loops: bool,
    pub fades: [f32; 2],
    /// How much it counts for each bone.
    pub weights: Vec<f32>,
    pub layers: Vec<(Layer, Rc<Act>)>,
    pub events: Vec<Event>,
    /// Set if it follows [`Stance::aim`].
    pub aim: Option<Aims>,
}

/// Columns like those of an act for some angles down, evenly from the first to the last one.
pub(crate) struct Aims {
    pub rows: Vec<Vec<Track>>,
    pub down: [f32; 2],
}

/// What a bone adds that adds nothing.
const UNTURNED: Joint = Joint {
    place: [0.0; 3],
    turn: [0.0, 0.0, 0.0, 1.0],
};

/// The movement of some bones.
pub(crate) struct Track {
    /// Their numbers, and for each frame where each of them is.
    pub bones: Vec<usize>,
    pub joints: Vec<Joint>,
    pub frames: usize,
    /// Frames in a second.
    pub rate: f32,
    pub stretches: Vec<Stretch>,
}

/// An act for a model. Its bones have other numbers than those of the file with the act.
#[derive(Clone)]
pub(crate) struct Own {
    pub act: Rc<Act>,
    pub numbers: Rc<Vec<Option<usize>>>,
}

/// Everything that somebody can be asked to show.
pub(crate) struct Acts {
    /// By the name by which it is asked for, in lower case.
    pub named: HashMap<String, Own>,
    /// See [`TURNS`].
    pub turns: [Option<Own>; 5],
    /// The bone and the place there from which one looks along x, and the same for the mouth.
    pub eyes: Option<(usize, Affine3A)>,
    pub mouth: Option<(usize, Affine3A)>,
    /// A box around everything that can ever be reached, in the space of the model.
    pub reach: [Vec3; 2],
}

impl Act {
    pub fn new(sequence: &Sequence, adds: bool, columns: Vec<Track>) -> Self {
        let mut row = sequence.row.iter();
        let main = row.position(|animation| *animation == sequence.animation);
        Self {
            main: main.unwrap_or(0).min(columns.len() - 1),
            columns,
            range: sequence.range,
            adds,
            loops: sequence.loops,
            fades: sequence.fades,
            weights: sequence.weights.clone(),
            layers: Vec::new(),
            events: sequence.events.clone(),
            aim: None,
        }
    }

    /// Itself and all that it consists of.
    pub fn parts(&self) -> usize {
        let layers = self.layers.iter().map(|(_, act)| act.parts());
        1 + layers.sum::<usize>()
    }

    /// Whether another part still fits.
    pub fn has_room_for(&self, other: &Act) -> bool {
        self.parts() + other.parts() <= MOST_PARTS
    }

    /// The column for a value of the parameter, and how much of the next one belongs to it.
    pub fn column(&self, value: f32) -> (usize, f32) {
        place_on(value, self.range, self.columns.len())
    }

    /// Lays it on a pose. `time` is the share of its length that has passed. For `aim` see [`Stance`].
    fn lay(
        &self,
        joints: &mut [Joint],
        numbers: &[Option<usize>],
        time: f32,
        share: f32,
        aim: [f32; 2],
    ) {
        match &self.aim {
            Some(aims) => self.lay_aim(aims, joints, numbers, time, share, aim),
            None => self.lay_column(self.main, joints, numbers, time, share),
        }
        for (layer, act) in &self.layers {
            if let Some((own, time)) = part_of(layer, time, share) {
                act.lay(joints, numbers, time, own, aim);
            }
        }
    }

    /// What an addition does to each bone. It only names those that it turns.
    fn whole(&self, track: &Track, time: f32) -> Vec<Joint> {
        let mut all = vec![UNTURNED; self.weights.len()];
        for (bone, joint) in track.at(time) {
            all[bone] = joint;
        }
        all
    }

    /// Mixes the four directions around that one, first to the side and then up or down (4.11).
    fn lay_aim(
        &self,
        aims: &Aims,
        joints: &mut [Joint],
        numbers: &[Option<usize>],
        time: f32,
        share: f32,
        [left, down]: [f32; 2],
    ) {
        let (row, below) = place_on(down, aims.down, aims.rows.len());
        let (column, next) = self.column(left);
        let cell = |row: usize, column: usize| {
            let row = &aims.rows[row.min(aims.rows.len() - 1)];
            self.whole(&row[column.min(row.len() - 1)], time)
        };
        let mix = |a: Vec<Joint>, b: Vec<Joint>, share: f32| -> Vec<Joint> {
            let pairs = a.iter().zip(&b);
            pairs.map(|(a, b)| mixed(a, b, share)).collect()
        };
        let [upper, lower] =
            [row, row + 1].map(|row| mix(cell(row, column), cell(row, column + 1), next));
        let all = mix(upper, lower, below).into_iter().enumerate();
        self.lay_bones(joints, numbers, share, all);
    }

    fn lay_column(
        &self,
        column: usize,
        joints: &mut [Joint],
        numbers: &[Option<usize>],
        time: f32,
        share: f32,
    ) {
        self.lay_bones(joints, numbers, share, self.columns[column].at(time));
    }

    fn lay_bones(
        &self,
        joints: &mut [Joint],
        numbers: &[Option<usize>],
        share: f32,
        shown: impl Iterator<Item = (usize, Joint)>,
    ) {
        for (bone, shown) in shown {
            let share = share * self.weights[bone];
            if let Some(number) = numbers[bone].filter(|_| share > 0.0) {
                let joint = &mut joints[number];
                *joint = if self.adds {
                    added(joint, &shown, share)
                } else {
                    mixed(joint, &shown, share)
                };
            }
        }
    }

    /// Lays one of several directions on a pose.
    fn lay_direction(
        &self,
        value: f32,
        joints: &mut [Joint],
        numbers: &[Option<usize>],
        time: f32,
        share: f32,
    ) {
        let (column, next) = self.column(value);
        let first = self.columns[column].at(time);
        if next == 0.0 {
            return self.lay_bones(joints, numbers, share, first);
        }
        if self.adds {
            let [a, b] = [column, column + 1].map(|column| self.whole(&self.columns[column], time));
            let both = a.iter().zip(&b).map(|(a, b)| mixed(a, b, next));
            return self.lay_bones(joints, numbers, share, both.enumerate());
        }
        let pairs = first.zip(self.columns[column + 1].at(time));
        let both = pairs.map(|((bone, a), (_, b))| {
            let pair = [(a, 1.0 - next), (b, next)];
            (bone, blend(pair.into_iter()))
        });
        self.lay_bones(joints, numbers, share, both);
    }

    /// Turns a part of the body by so many degrees, or as far as it goes. The column in the middle
    /// is straight ahead, wherever the middle of the range is.
    fn turn(&self, degrees: f32, joints: &mut [Joint], numbers: &[Option<usize>]) {
        let last = self.columns.len() - 1;
        let [first_end, last_end] = self.range;
        let (column, end) = if degrees * first_end > 0.0 {
            (0, first_end)
        } else {
            (last, last_end)
        };
        let share = degrees / end;
        if share > 0.0 {
            self.lay_column(column, joints, numbers, 0.0, share.min(1.0));
        }
    }

    /// The largest turn to the side of `degrees`.
    fn limit(&self, degrees: f32) -> f32 {
        let [a, b] = self.range;
        degrees.clamp(a.min(b).min(0.0), a.max(b).max(0.0))
    }
}

impl Own {
    /// The matrices of a movement with this on it, for a value of its parameter.
    pub fn on(&self, motion: &Motion, place: Affine3A, seconds: f64, value: f32) -> Vec<Matrix> {
        let mut joints = motion.clip.at(motion.bones.len(), seconds);
        self.act
            .lay_direction(value, &mut joints, &self.numbers, 0.0, 1.0);
        motion.placed(place, &places(&motion.bones, joints, &[]), [0.0; 2])
    }
}

/// Turns a part of a thing, like the rudder of a boat.
pub(crate) struct Dial {
    /// In lower case.
    pub parameter: String,
    pub own: Own,
}

/// The matrices of a movement with these on it, as far as they have a value.
pub(crate) fn dialed(
    motion: &Motion,
    place: Affine3A,
    seconds: f64,
    dials: &[Dial],
    values: &[(&str, f64)],
) -> Vec<Matrix> {
    let mut joints = motion.clip.at(motion.bones.len(), seconds);
    lay_dials(&mut joints, dials, values);
    motion.placed(place, &places(&motion.bones, joints, &[]), [0.0; 2])
}

/// Turns the parts for these values of the parameters.
fn lay_dials(joints: &mut [Joint], dials: &[Dial], values: &[(&str, f64)]) {
    for Dial { parameter, own } in dials {
        if let Some((_, value)) = values.iter().find(|(name, _)| name == parameter) {
            let value = *value as f32;
            own.act.lay_direction(value, joints, &own.numbers, 0.0, 1.0);
        }
    }
}

impl Track {
    /// How many seconds it takes from the first to the last frame.
    pub fn seconds(&self) -> f64 {
        let seconds = (self.frames - 1) as f64 / f64::from(self.rate);
        if seconds.is_finite() { seconds } else { 0.0 }
    }

    /// Where its bones are when this share of its length has passed.
    fn at(&self, time: f32) -> impl Iterator<Item = (usize, Joint)> {
        let place = time.clamp(0.0, 1.0) * (self.frames - 1) as f32;
        let frame = (place as usize).min(self.frames.saturating_sub(2));
        let next = (frame + 1).min(self.frames - 1);
        let share = place - frame as f32;
        let count = self.bones.len();
        let [before, after] = [frame, next].map(|frame| &self.joints[frame * count..][..count]);
        let pairs = before.iter().zip(after);
        let joints = pairs.map(move |(a, b)| {
            let pair = [(*a, 1.0 - share), (*b, share)];
            blend(pair.into_iter())
        });
        self.bones.iter().copied().zip(joints)
    }
}

/// Between which of so many places, evenly over a range, a value lies: the first one, and how much of the
/// next one belongs to it.
fn place_on(value: f32, [first, last]: [f32; 2], count: usize) -> (usize, f32) {
    let place = (value - first) / (last - first) * (count - 1) as f32;
    if !place.is_finite() || count < 2 {
        return (0, 0.0);
    }
    let place = place.clamp(0.0, (count - 1) as f32);
    let own = (place as usize).min(count - 2);
    (own, place - own as f32)
}

/// How much of a layer there is when `time` of the whole has passed and the whole counts `share`, and
/// which part of its own length has passed (4.7).
fn part_of(layer: &Layer, time: f32, share: f32) -> Option<(f32, f32)> {
    let Some([start, peak, tail, end]) = layer.window else {
        return Some((share, time));
    };
    if time < start || time >= end {
        return None;
    }
    let mut own = if time < peak {
        (time - start) / (peak - start)
    } else if time > tail {
        (end - time) / (end - tail)
    } else {
        1.0
    };
    if layer.is_smooth {
        own = smooth(own);
    }
    own *= share;
    if layer.is_crossing && time > tail && own > 0.0 {
        own /= 1.0 - share + own;
    }
    Some((own, (time - start) / (end - start)))
}

/// Starts and ends without a jerk.
fn smooth(share: f32) -> f32 {
    share * share * (3.0 - 2.0 * share)
}

fn mixed(joint: &Joint, other: &Joint, share: f32) -> Joint {
    let turn = Quat::from_array(joint.turn).slerp(Quat::from_array(other.turn), share);
    let place = Vec3::from(joint.place).lerp(other.place.into(), share);
    Joint {
        place: place.into(),
        turn: turn.normalize().into(),
    }
}

/// What is added acts first, along the axes of the bone itself (4.6).
fn added(joint: &Joint, addition: &Joint, share: f32) -> Joint {
    let addition_turn = Quat::IDENTITY.slerp(Quat::from_array(addition.turn), share);
    let turn = Quat::from_array(joint.turn) * addition_turn;
    let place = Vec3::from(joint.place) + Vec3::from(addition.place) * share;
    Joint {
        place: place.into(),
        turn: turn.normalize().into(),
    }
}

/// How far to look to the side for something at this angle, all in degrees.
fn sideways(angle: f32) -> f32 {
    let most = SIDEWAYS.iter().sum::<f32>();
    let back = ((180.0 - angle.abs()) / (180.0 - BEHIND)).min(1.0);
    angle.clamp(-most, most) * back
}

impl Acts {
    /// One matrix for each bone of a model that stands at `place` and has stood around for so many
    /// seconds.
    pub fn pose(
        &self,
        motion: &Motion,
        place: Affine3A,
        seconds: f64,
        stance: &Stance,
        (dials, values): (&[Dial], &[(&str, f64)]),
    ) -> Vec<Matrix> {
        let aim = stance.aim.map(|angle| angle as f32);
        // Standing, and walking over it.
        let mut joints = motion.clip.at(motion.bones.len(), seconds);
        if let Some(walk) = &stance.walk
            && let Some(Own { act, numbers }) = self.named.get(walk.name)
        {
            let time = walk.circles.rem_euclid(1.0) as f32;
            let (side, share) = (walk.side as f32, walk.share as f32);
            act.lay_direction(side, &mut joints, numbers, time, share);
            // shortcut: of the layers of a walk only the aim is shown. Show the others when it is known
            // what they are for.
            let aims = act.layers.iter().filter(|(_, own)| own.aim.is_some());
            for (layer, own) in aims {
                if let Some((share, time)) = part_of(layer, time, share) {
                    own.lay(&mut joints, numbers, time, share, aim);
                }
            }
        }
        // Sequences and gestures.
        for Show { name, time, share } in &stance.layers {
            if let Some(Own { act, numbers }) = self.named.get(*name) {
                act.lay(&mut joints, numbers, *time as f32, *share as f32, aim);
            }
        }
        lay_dials(&mut joints, dials, values);
        // The look, over all that, and the eyes take what the head leaves.
        self.look(motion, place, stance, &mut joints);
        let bones = places(&motion.bones, joints, &[]);
        let eyes = self.glance(place, &stance.looks, &bones);
        motion.placed(place, &bones, eyes)
    }

    /// How far the eyes turn to the left and down, in radians, when the bones are there.
    fn glance(&self, place: Affine3A, looks: &[(DVec3, f64)], bones: &[Affine3A]) -> [f32; 2] {
        let Some((bone, eyes)) = self.eyes else {
            return [0.0; 2];
        };
        let to_eyes = (place * bones[bone] * eyes).inverse();
        let [mut side, mut down] = [0.0_f32; 2];
        for (goal, share) in looks {
            let way = to_eyes.transform_point3(goal.as_vec3());
            let angle = way.y.atan2(way.x).to_degrees();
            let [first, last] = EYES_GIVE_UP;
            let left = ((last - angle.abs()) / (last - first)).clamp(0.0, 1.0);
            // The curves of the scenes are made so that the head does not quite reach its goal. The
            // eyes are ahead of it.
            let share = 1.0 - (1.0 - *share as f32).powi(3);
            side += (angle.clamp(-EYES_TURN, EYES_TURN) * left - side) * share;
            let angle = -way.z.atan2(way.truncate().length()).to_degrees();
            down += (angle.clamp(-EYES_TURN, EYES_TURN) * left - down) * share;
        }
        [side, down].map(f32::to_radians)
    }

    fn look(&self, motion: &Motion, place: Affine3A, stance: &Stance, joints: &mut [Joint]) {
        let looks = &stance.looks;
        let nods = NODS.map(|(name, most)| {
            let own = stance.face.iter().filter(|(control, _)| *control == name);
            let own = own.map(|(_, value)| *value as f32).sum::<f32>();
            own.clamp(-most, most)
        });
        let is_calm = nods == [0.0; 3] && looks.iter().all(|look| look.1 <= 0.0);
        let Some((bone, eyes)) = self.eyes.filter(|_| !is_calm) else {
            return;
        };
        let bones = &motion.bones;
        let eyes = places(bones, joints.to_vec(), &[])[bone] * eyes;
        let to_model = place.inverse();
        let [mut side, mut down] = [0.0_f32; 2];
        for (goal, share) in looks {
            let way = to_model.transform_point3(goal.as_vec3()) - Vec3::from(eyes.translation);
            let share = *share as f32;
            let angle = sideways(way.y.atan2(way.x).to_degrees());
            side += (angle - side) * share;
            let angle = -way.z.atan2(way.truncate().length()).to_degrees();
            down += (angle - down) * share;
        }
        let [sideways @ .., updown, tilt] = &self.turns;
        // Only the head nods.
        let nod = [nods[0], 0.0, 0.0];
        for ((own, most), nod) in sideways.iter().zip(SIDEWAYS).zip(nod) {
            if let Some(Own { act, numbers }) = own {
                let turn = act.limit(side.clamp(-most, most));
                act.turn(act.limit(turn + nod), joints, numbers);
                side -= turn;
            }
        }
        for (own, angle) in [(updown, down + nods[1]), (tilt, nods[2])] {
            if let Some(Own { act, numbers }) = own {
                act.turn(act.limit(angle), joints, numbers);
            }
        }
    }

    /// Finds [`Self::reach`]: wherever some movement puts the root of the bones, nothing is farther
    /// from it than all bones together are long.
    pub fn measure(&mut self, motion: &Motion) {
        let bones = &motion.bones;
        let mut lengths: Vec<f32> = Vec::with_capacity(bones.len());
        for bone in bones {
            let own = Vec3::from(bone.rest.place).length();
            lengths.push(bone.parent.map_or(0.0, |parent| lengths[parent] + own));
        }
        let ends = motion.radii.iter().zip(&lengths);
        let ends = ends.filter_map(|(radius, length)| Some((*radius)? + length));
        let longest = ends.fold(0.0, f32::max);
        let is_root = |bone: usize| bones[bone].parent.is_none();
        let stood = motion.clip.joints.chunks(bones.len());
        let stood = stood.flat_map(|frame| frame.iter().zip(bones));
        let stood = stood.filter(|(_, bone)| bone.parent.is_none());
        let mut reach = [Vec3::INFINITY, Vec3::NEG_INFINITY];
        let mut add = |joint: &Joint| {
            let place = Vec3::from(joint.place);
            reach[0] = reach[0].min(place - longest);
            reach[1] = reach[1].max(place + longest);
        };
        stood.for_each(|(joint, _)| add(joint));
        for Own { act, numbers } in self.named.values().filter(|own| !own.act.adds) {
            for track in &act.columns {
                let count = track.bones.len();
                for (place, bone) in track.bones.iter().enumerate() {
                    if numbers[*bone].is_some_and(is_root) {
                        track
                            .joints
                            .iter()
                            .skip(place)
                            .step_by(count)
                            .for_each(&mut add);
                    }
                }
            }
        }
        self.reach = reach;
    }

    /// With which part of its circle a walk begins: the one where the better foot slides least while
    /// standing turns into walking (3.6). `speed` in units per second.
    pub fn first_step(&self, own: &Own, motion: &Motion, speed: f32) -> f32 {
        const TRIED: usize = 20;
        const STEPS: usize = 8;
        let bones = &motion.bones;
        let standing = motion.clip.at(bones.len(), 0.0);
        let stood = places(bones, standing.clone(), &[]);
        let mut feet: Vec<_> = (0..bones.len()).collect();
        feet.sort_by(|a, b| stood[*a].translation.z.total_cmp(&stood[*b].translation.z));
        feet.truncate(2);
        let Own { act, numbers } = own;
        let seconds = act.columns[act.main].seconds() as f32;
        let slide = |first: f32| -> f32 {
            let mut before: Vec<Vec3> = feet.iter().map(|n| stood[*n].translation.into()).collect();
            let mut slid = 0.0;
            for step in 1..=STEPS {
                let share = step as f32 / STEPS as f32;
                let time = share * SET_OUT;
                let mut joints = standing.clone();
                let circles = (first + time / seconds).fract();
                act.lay_direction(0.0, &mut joints, numbers, circles, share);
                let bones = places(bones, joints, &[]);
                // The body becomes faster as evenly as the walk appears.
                let way = Vec3::X * speed * time * share / 2.0;
                let now = feet.iter().map(|n| Vec3::from(bones[*n].translation) + way);
                let now: Vec<_> = now.collect();
                let ways = now
                    .iter()
                    .zip(&before)
                    .map(|(a, b)| (a - b).truncate().length());
                slid += ways.fold(f32::INFINITY, f32::min);
                before = now;
            }
            slid
        };
        let first = (0..TRIED).map(|n| n as f32 / TRIED as f32);
        let best = first.min_by(|a, b| slide(*a).total_cmp(&slide(*b)));
        best.unwrap_or(0.0)
    }

    /// Where the bones are at the end of a movement, in the space of the model.
    pub fn end_of(&self, motion: &Motion, movement: &str) -> Option<Vec<Affine3A>> {
        let Own { act, numbers } = self.named.get(movement)?;
        let mut joints = motion.clip.at(motion.bones.len(), 0.0);
        act.lay(&mut joints, numbers, 1.0, 1.0, [0.0; 2]);
        Some(places(&motion.bones, joints, &[]))
    }

    /// Where the eyes and the mouth are in the space of the model when it stands calmly.
    pub fn standing_points(&self, motion: &Motion) -> [Option<Vec3>; 2] {
        let joints = motion.clip.at(motion.bones.len(), 0.0);
        let bones = places(&motion.bones, joints, &[]);
        [self.eyes, self.mouth]
            .map(|point| point.map(|(bone, place)| (bones[bone] * place).translation.into()))
    }
}

/// Rows of a matrix from a file.
pub(crate) fn from_rows([x, y, z]: [[f32; 4]; 3]) -> Affine3A {
    let turn = Mat3::from_cols_array_2d(&[x, y, z].map(|[a, b, c, _]| [a, b, c])).transpose();
    Affine3A::from_mat3_translation(turn, [x, y, z].map(|[.., shift]| shift).into())
}
