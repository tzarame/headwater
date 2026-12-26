//! A policeman who can fall: seven parts that hang together. Layout: `docs/formats/animation.md`,
//! section 8, and `docs/behaviour/map-physics.md`, 3.8.

use std::path::Path;

use crate::model::{MeshFile, ModelFile, Point};
use crate::rig::{AnimationFile, Place, RigFile, SequenceFile, Turn, bone, pose, sequence, track};

pub const FALLER: &str = "models/police.mdl";
/// Units in a second.
pub const RUN: f64 = 184.0;
/// In kilograms, of each part.
pub const PART_MASS: f64 = 10.0;
/// Numbers of the bones and of the parts.
pub const HIPS: usize = 0;
pub const HEAD: usize = 2;
pub const SHINS: [usize; 2] = [4, 6];
/// How far a knee bends, in degrees around y.
pub const KNEE: [f64; 2] = [-5.0, 130.0];

/// Name, parent, place there, and the box around it.
const BONES: [(&str, Option<usize>, Point, [Point; 2]); 7] = [
    (
        "Hips",
        None,
        [0.0, 0.0, 36.0],
        [[-4.0, -7.0, -4.0], [4.0, 7.0, 6.0]],
    ),
    (
        "Chest",
        Some(0),
        [0.0, 0.0, 8.0],
        [[-5.0, -8.0, 0.0], [5.0, 8.0, 14.0]],
    ),
    (
        "Head",
        Some(1),
        [0.0, 0.0, 16.0],
        [[-4.0, -4.0, 0.0], [4.0, 4.0, 10.0]],
    ),
    (
        "LeftThigh",
        Some(0),
        [0.0, 4.0, -2.0],
        [[-3.0, -3.0, -16.0], [3.0, 3.0, -1.0]],
    ),
    (
        "LeftShin",
        Some(3),
        [0.0, 0.0, -17.0],
        [[-3.0, -3.0, -17.0], [3.0, 3.0, -1.0]],
    ),
    (
        "RightThigh",
        Some(0),
        [0.0, -4.0, -2.0],
        [[-3.0, -3.0, -16.0], [3.0, 3.0, -1.0]],
    ),
    (
        "RightShin",
        Some(5),
        [0.0, 0.0, -17.0],
        [[-3.0, -3.0, -17.0], [3.0, 3.0, -1.0]],
    ),
];

/// A block of the text for a joint, with limits around x, y and z.
pub fn tie(parent: usize, child: usize, limits: [[f64; 2]; 3]) -> String {
    let axes = ["x", "y", "z"].into_iter().zip(limits);
    let axes = axes.map(|(axis, [min, max])| {
        format!("\"{axis}min\" \"{min:.6}\"\n\"{axis}max\" \"{max:.6}\"\n")
    });
    let axes: String = axes.collect();
    format!("ragdollconstraint {{\n\"parent\" \"{parent}\"\n\"child\" \"{child}\"\n{axes}}}\n")
}

/// Like the policeman of the game its thighs and shins stop each other, and nothing else does.
pub fn ties() -> String {
    let still = [0.0; 2];
    let all = [
        tie(0, 1, [[-25.0, 25.0], [-30.0, 50.0], [-40.0, 40.0]]),
        tie(1, 2, [[-20.0, 20.0], [-25.0, 30.0], [-20.0, 20.0]]),
        tie(0, 3, [[-10.0, 40.0], [-97.0, 25.0], [-20.0, 20.0]]),
        tie(3, 4, [still, KNEE, still]),
        tie(0, 5, [[-40.0, 10.0], [-97.0, 25.0], [-20.0, 20.0]]),
        tie(5, 6, [still, KNEE, still]),
    ];
    all.concat() + "collisionrules {\n\"collisionpair\" \"3,5\"\n\"collisionpair\" \"4,6\"\n}\n"
}

pub fn faller() -> ModelFile {
    const LAST: usize = 30;
    // One leg goes ahead of the other and back.
    let leg = |bone: usize, side: f64| {
        let steps = (0..=LAST).map(|frame| {
            let angle = (frame as f64 / LAST as f64 * std::f64::consts::TAU).sin() * side * 0.5;
            [0, (angle * 4096.0) as i16, 0]
        });
        track(bone, Turn::Curves(steps.collect()), Place::None)
    };
    let run = AnimationFile {
        flags: 0x1,
        frames: LAST + 1,
        way: vec![[RUN, 0.0, 0.0]],
        ..pose(vec![leg(3, 1.0), leg(5, -1.0)])
    };
    let boxes = BONES.map(|(.., around)| around);
    ModelFile {
        checksum: 0x0000_fa11,
        middle: [0.0; 3],
        materials: vec!["crate".into()],
        folders: vec!["models/lantern/".into()],
        skins: vec![vec![0]],
        meshes: vec![MeshFile {
            boxes: boxes.to_vec(),
            far: 1,
            slot: 0,
            eye: None,
        }],
        parts: vec![vec![0..1]],
        bodies: Vec::new(),
        matter: Some((PART_MASS, String::new())),
        rig: Some(RigFile {
            bones: BONES
                .map(|(name, parent, place, _)| bone(name, parent, place, [0.0; 3]))
                .into(),
            follows: (0..BONES.len()).map(|bone| vec![(bone, 1.0)]).collect(),
            solids: BONES
                .map(|(name, .., around)| (name.to_owned(), vec![around]))
                .into(),
            ties: ties(),
            surface: "flesh".into(),
            hit_boxes: (0..).zip(boxes).map(|(n, around)| (n, 1, around)).collect(),
            animations: vec![pose(Vec::new()), run],
            sequences: ["idle", "run_aiming_pistol_all"]
                .into_iter()
                .zip(0..)
                .map(|(name, animation)| SequenceFile {
                    flags: 0x1,
                    ..sequence(name, "", 1, animation)
                })
                .collect(),
            ..RigFile::default()
        }),
    }
}

/// Only some of its bones, as a model of its own: what is left when somebody is cut through. The bones
/// have the same names, but other numbers.
pub fn half(which: &[usize]) -> ModelFile {
    let whole = faller();
    let number = |bone: usize| which.iter().position(|own| *own == bone);
    let own = which.iter().map(|bone| {
        let (name, mut parent, mut place, around) = BONES[*bone];
        // The first one is where it was in the whole body.
        while let Some(above) = parent.filter(|above| number(*above).is_none()) {
            let (_, next, there, _) = BONES[above];
            place = [0, 1, 2].map(|axis| place[axis] + there[axis]);
            parent = next;
        }
        (name, parent.and_then(number), place, around)
    });
    let own: Vec<_> = own.collect();
    let joints = own.iter().zip(0..);
    let joints = joints
        .filter_map(|((_, parent, ..), bone)| Some(tie((*parent)?, bone, [[-30.0, 30.0]; 3])));
    let boxes: Vec<_> = own.iter().map(|(.., around)| *around).collect();
    let mut meshes = whole.meshes;
    meshes[0].boxes.clone_from(&boxes);
    let bones = own.iter();
    let bones = bones.map(|(name, parent, place, _)| bone(name, *parent, *place, [0.0; 3]));
    let solids = own.iter();
    let solids = solids.map(|(name, .., around)| ((*name).to_owned(), vec![*around]));
    let rig = whole.rig.map(|rig| RigFile {
        bones: bones.collect(),
        follows: (0..own.len()).map(|bone| vec![(bone, 1.0)]).collect(),
        solids: solids.collect(),
        ties: joints.collect(),
        hit_boxes: (0..).zip(boxes).map(|(n, around)| (n, 1, around)).collect(),
        animations: vec![pose(Vec::new())],
        sequences: vec![sequence("idle", "", 1, 0)],
        ..rig
    });
    ModelFile {
        checksum: 0x0000_fa12 + which[0] as u32,
        meshes,
        rig,
        ..whole
    }
}

/// Writes it below the folder of the installed game.
pub fn write(root: &Path, model: &ModelFile) {
    model.write(root, FALLER);
}
