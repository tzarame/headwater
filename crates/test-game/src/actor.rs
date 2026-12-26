//! Somebody who can act: walks in all directions, turns the parts of the body and makes gestures that
//! consist of layers. Layout: `docs/formats/animation.md`, 4.1 and 4.5 to 4.8.

use crate::model::{MeshFile, ModelFile, Point};
use crate::rig::{
    AnimationFile, LayerFile, Place, RigFile, SequenceFile, Track, Turn, bone, event, pose,
    sequence, track,
};

pub const ACTOR: &str = "models/lantern/actor.mdl";
/// The same person, who counts as a woman because of the name of the file.
pub const ACTRESS: &str = "models/lantern/female_actor.mdl";

/// Numbers of the bones.
pub const HIPS: usize = 0;
pub const SPINE: usize = 1;
pub const HEAD: usize = 2;
pub const ARM: usize = 3;
pub const FEET: [usize; 2] = [4, 5];

/// In the space of the head, which looks along x.
pub const EYES: Point = [4.0, 0.0, 2.0];
pub const MOUTH: Point = [4.0, 0.0, -2.0];
/// Heights of the head above the feet while standing.
pub const EYES_ABOVE_FEET: f64 = 67.0;
pub const MOUTH_ABOVE_FEET: f64 = 63.0;

/// How far the head, the spine and the hips turn to the left and to the right, and the head down and
/// up, in degrees.
pub const TURNS: [[f64; 2]; 4] = [[62.0, 50.0], [30.0, 32.0], [20.0, 20.0], [25.0, 35.0]];

/// Units in a second, ahead, to the sides and back.
pub const WALK: [f64; 3] = [80.0, 40.0, 60.0];
/// Heights of the hips that tell which walk it is: back, to the right, ahead, to the left.
pub const WALK_HEIGHTS: [f64; 4] = [36.0, 34.0, 38.0, 32.0];

/// Angles of the arm around x, in degrees: it hangs, is stretched out, and is lifted.
pub const HANGING: f64 = -90.0;
pub const LIFTED: f64 = 45.0;

/// The gesture `wave` takes so many seconds. In its first layer the arm is stretched out and in the
/// second one lifted.
pub const WAVE_SECONDS: f64 = 2.0;
pub const WAVE_WINDOWS: [[f64; 4]; 2] = [[0.0, 0.25, 0.5, 0.75], [0.5, 0.75, 0.875, 1.0]];

/// The sequence `push` takes a second, goes ahead and then to the left while it turns.
pub const PUSH_WAY: [Point; 2] = [[10.0, 0.0, 0.0], [10.0, 20.0, 0.0]];
pub const PUSH_TURNS: [f64; 2] = [0.0, 90.0];

/// `nod` bends the head by so many degrees in its middle, and counts half for it.
pub const NOD: f64 = 20.0;

fn around(axis: usize, degrees: f64) -> Point {
    let mut angles = [0.0; 3];
    angles[axis] = degrees.to_radians();
    angles
}

fn arm(degrees: f64) -> Track {
    track(ARM, Turn::Long(around(0, degrees)), Place::None)
}

fn hips(height: f64) -> Track {
    track(HIPS, Turn::None, Place::Short([0.0, 0.0, height]))
}

/// An addition with a single frame.
fn turned(bone: usize, axis: usize, degrees: f64) -> AnimationFile {
    AnimationFile {
        flags: 0x4,
        ..pose(vec![track(
            bone,
            Turn::Long(around(axis, degrees)),
            Place::None,
        )])
    }
}

/// Each foot stays where it is on the floor for half of a circle, and swings ahead in the other half.
fn walk(height: f64, way: Point) -> AnimationFile {
    const LAST: usize = 30;
    let foot = |bone: usize, first: usize| {
        let steps = (0..=LAST).map(|frame| {
            let half = LAST / 2;
            let time = (frame + first) % LAST;
            let share = (time % half) as f64 / half as f64;
            let ahead = if time < half {
                1.0 - 2.0 * share
            } else {
                2.0 * share - 1.0
            };
            [0, 1, 2].map(|axis| (way[axis] / 4.0 * ahead * 64.0).round() as i16)
        });
        // Data for the place alone does not occur.
        track(
            bone,
            Turn::Curves(vec![[0; 3]; LAST + 1]),
            Place::Curves(steps.collect()),
        )
    };
    AnimationFile {
        flags: 0x1,
        frames: LAST + 1,
        way: vec![way],
        ..pose(vec![
            hips(height),
            arm(HANGING),
            foot(FEET[0], 0),
            foot(FEET[1], LAST / 2),
        ])
    }
}

/// Lies on every pose, with one animation for each end and one that does nothing between them.
fn turning(
    name: &str,
    animations: Vec<u16>,
    [left, right]: [f64; 2],
    parameter: i32,
) -> SequenceFile {
    SequenceFile {
        flags: 0x4 | 0x8,
        animations,
        range: [left, -right],
        parameter,
        ..sequence(name, "", 0, 0)
    }
}

pub fn actor() -> ModelFile {
    let mesh = |boxes| MeshFile {
        slot: 0,
        boxes,
        far: 1,
        eye: None,
    };
    let only_arm = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut animations = vec![
        // 0: stands.
        pose(vec![arm(HANGING)]),
        // 1 to 4: walks back, to the right, ahead and to the left.
        walk(WALK_HEIGHTS[0], [-WALK[2], 0.0, 0.0]),
        walk(WALK_HEIGHTS[1], [0.0, -WALK[1], 0.0]),
        walk(WALK_HEIGHTS[2], [WALK[0], 0.0, 0.0]),
        walk(WALK_HEIGHTS[3], [0.0, WALK[1], 0.0]),
        // 5: adds nothing.
        AnimationFile {
            flags: 0x4,
            ..pose(Vec::new())
        },
    ];
    // 6 to 13: turns to both sides.
    for (part, [first, last]) in TURNS.iter().enumerate() {
        let (bone, axis) = [(HEAD, 2), (SPINE, 2), (HIPS, 2), (HEAD, 1)][part];
        animations.push(turned(bone, axis, *first));
        animations.push(turned(bone, axis, -last));
    }
    let nod = |degrees: f64| [0, (degrees.to_radians() * 4096.0).round() as i16, 0];
    animations.extend([
        // 14: pushes, with a way of its own.
        AnimationFile {
            frames: 31,
            way: PUSH_WAY.to_vec(),
            turns: PUSH_TURNS.to_vec(),
            speeds: [0.0, 2.0],
            ..pose(vec![arm(90.0)])
        },
        // 15: nothing but a length.
        AnimationFile {
            flags: 0x20,
            frames: (WAVE_SECONDS * 30.0) as usize + 1,
            ..pose(Vec::new())
        },
        // 16 and 17: the arm out and up.
        pose(vec![arm(0.0)]),
        pose(vec![arm(LIFTED)]),
        // 18: a nod.
        AnimationFile {
            flags: 0x4,
            frames: 3,
            rate: 2.0,
            ..pose(vec![track(
                HEAD,
                Turn::Curves(vec![nod(0.0), nod(NOD), nod(0.0)]),
                Place::None,
            )])
        },
        // 19: sits, and moves a little.
        AnimationFile {
            flags: 0x1,
            frames: 5,
            ..pose(vec![hips(20.0), arm(HANGING)])
        },
    ]);
    // Gently. The first one goes over into the next one, the last one into nothing.
    let layer = |sequence, window| LayerFile {
        sequence,
        flags: if sequence == 8 { 0x40 | 0x80 } else { 0x40 },
        window,
    };
    let ends = |n: u16| vec![6 + 2 * n, 5, 7 + 2 * n];
    let sequences = vec![
        SequenceFile {
            flags: 0x1,
            ..sequence("idle", "ACT_IDLE", 1, 0)
        },
        SequenceFile {
            flags: 0x1,
            animations: vec![1, 2, 3, 4, 1],
            range: [-180.0, 180.0],
            ..sequence("walk_all", "ACT_WALK", 1, 0)
        },
        turning("head_rot_z", ends(0), TURNS[0], 1),
        turning("spine_rot_z", ends(1), TURNS[1], 2),
        turning("body_rot_z", ends(2), TURNS[2], 3),
        turning("head_rot_y", ends(3), TURNS[3], 4),
        SequenceFile {
            // Steps are not followed, and there is no ninth signal.
            events: vec![
                event(0.5, 1003, "", "1"),
                event(0.25, 1004, "", "Test.Once"),
                event(0.75, 0, "AE_CL_PLAYSOUND", "Test.Late"),
                event(0.5, 6004, "", ""),
                event(0.5, 0, "AE_NPC_LEFTFOOT", "Test.Step"),
                event(0.6, 1003, "", "9"),
                event(1.0, 1003, "", "2"),
            ],
            ..sequence("Push", "", 0, 14)
        },
        SequenceFile {
            weights: vec![0.0; 6],
            // The last two lead nowhere or are damaged.
            layers: vec![
                layer(8, WAVE_WINDOWS[0]),
                layer(9, WAVE_WINDOWS[1]),
                layer(99, WAVE_WINDOWS[1]),
                layer(9, [f64::NAN; 4]),
            ],
            ..sequence("Wave", "", 0, 15)
        },
        SequenceFile {
            flags: 0x400,
            weights: only_arm.clone(),
            ..sequence("wave_in", "", 0, 16)
        },
        SequenceFile {
            flags: 0x400,
            weights: only_arm,
            ..sequence("wave_hold", "", 0, 17)
        },
        SequenceFile {
            flags: 0x4,
            weights: vec![1.0, 1.0, 0.5, 1.0],
            ..sequence("nod", "", 0, 18)
        },
        SequenceFile {
            flags: 0x1,
            ..sequence("sit", "ACT_SIT", 1, 19)
        },
    ];
    ModelFile {
        checksum: 0x0ac7_0b0b,
        middle: [0.0; 3],
        materials: vec!["crate".into()],
        folders: vec!["models/lantern/".into()],
        skins: vec![vec![0]],
        meshes: vec![mesh(vec![
            [[-4.0, -8.0, -40.0], [4.0, 8.0, 5.0]],
            [[-4.0, -8.0, -5.0], [4.0, 8.0, 8.0]],
            [[-4.0, -4.0, -6.0], [4.0, 4.0, 8.0]],
            [[-2.0, 0.0, -2.0], [2.0, 20.0, 2.0]],
        ])],
        parts: vec![vec![0..1]],
        bodies: Vec::new(),
        matter: None,
        rig: Some(RigFile {
            bones: vec![
                bone("Hips", None, [0.0, 0.0, 40.0], [0.0; 3]),
                bone("Spine", Some(HIPS), [0.0, 0.0, 10.0], [0.0; 3]),
                bone("Head", Some(SPINE), [0.0, 0.0, 15.0], [0.0; 3]),
                bone("Arm", Some(SPINE), [0.0, 8.0, 5.0], [0.0; 3]),
                bone("LeftFoot", Some(HIPS), [0.0, 4.0, -38.0], [0.0; 3]),
                bone("RightFoot", Some(HIPS), [0.0, -4.0, -38.0], [0.0; 3]),
            ],
            follows: (0..4).map(|bone| vec![(bone, 1.0)]).collect(),
            solids: vec![("hips".into(), vec![[[-8.0, -8.0, -40.0], [8.0, 8.0, 30.0]]])],
            ties: String::new(),
            surface: String::new(),
            animations,
            sequences,
            parameters: [
                "move_yaw",
                "head_yaw",
                "spine_yaw",
                "body_yaw",
                "head_pitch",
            ]
            .map(String::from)
            .into(),
            points: vec![("Eyes".into(), HEAD, EYES), ("mouth".into(), HEAD, MOUTH)],
            ..RigFile::default()
        }),
    }
}
