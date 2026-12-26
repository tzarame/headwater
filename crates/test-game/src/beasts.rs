//! Models of enemies for the test game: a barnacle and a zombie, made of a few boxes. Nothing of it is
//! written unless a test asks for it. `docs/behaviour/enemies.md`, sections 4 and 6.

use std::path::Path;

use crate::model::{MeshFile, ModelFile, Point};
use crate::rig::{
    AnimationFile, BoneFile, Place, RigFile, SequenceFile, Turn, bone, event, pose, sequence, track,
};

pub const BARNACLE: &str = "models/barnacle.mdl";
pub const ZOMBIE: &str = "models/zombie/classic.mdl";

/// The body of the barnacle, below its place. It has no file with bodies, only boxes for blows.
pub const BARNACLE_BODY: [Point; 2] = [[-10.0, -10.0, -30.0], [10.0, 10.0, 0.0]];
/// Its tongue has so many bones, and hangs down this far in its movements.
pub const TONGUE_BONES: usize = 8;
pub const TONGUE_AT_REST: f64 = 80.0;

/// The body of the zombie, its head, and what may sit on that.
pub const ZOMBIE_BODY: [Point; 2] = [[-6.0, -8.0, 0.0], [6.0, 8.0, 56.0]];
pub const ZOMBIE_HEAD: [Point; 2] = [[-4.0, -4.0, 56.0], [4.0, 4.0, 66.0]];
pub const CRAB: [Point; 2] = [[-6.0, -6.0, 60.0], [6.0, 6.0, 72.0]];
/// How far the zombie gets in a second.
pub const ZOMBIE_SPEED: f64 = 40.0;

/// Movements by their name, their length, whether they start again, and what happens when.
type Movement = (&'static str, f64, bool, &'static [(f64, &'static str)]);

pub const BARNACLE_MOVEMENTS: [Movement; 4] = [
    ("Idle01", 2.0, true, &[]),
    ("slurp", 0.6, true, &[]),
    ("attack_player", 1.4, true, &[(0.5, "AE_BARNACLE_BITE")]),
    ("death", 1.0, false, &[]),
];
pub const ZOMBIE_MOVEMENTS: [Movement; 4] = [
    ("Idle01", 1.0, true, &[]),
    ("walk", 1.0, true, &[(0.2, "AE_ZOMBIE_STEP_LEFT")]),
    (
        "attackA",
        1.8,
        false,
        &[
            (0.2, "AE_ZOMBIE_ATTACK_SCREAM"),
            (0.8, "AE_ZOMBIE_ATTACK_RIGHT"),
        ],
    ),
    (
        "attackE",
        1.4,
        false,
        &[
            (0.2, "AE_ZOMBIE_ATTACK_SCREAM"),
            (0.8, "AE_ZOMBIE_ATTACK_BOTH"),
        ],
    ),
];

const RATE: f64 = 10.0;

/// Every bone stays where it is, but there are frames in which it does so.
fn movements(all: &[Movement], bones: &[BoneFile], speed: f64) -> RigFile {
    let animations = all.iter().map(|(name, seconds, ..)| {
        let frames = (seconds * RATE).round() as usize + 1;
        let still = |bone| track(bone, Turn::Curves(vec![[0; 3]; frames]), Place::None);
        let way = [speed * seconds, 0.0, 0.0];
        AnimationFile {
            rate: RATE,
            frames,
            way: if *name == "walk" {
                vec![way]
            } else {
                Vec::new()
            },
            ..pose((0..bones.len()).map(still).collect())
        }
    });
    let sequences = (0..).zip(all);
    let sequences = sequences.map(|(number, (name, seconds, loops, events))| {
        let activity = match *name {
            "walk" => "ACT_WALK",
            "Idle01" => "ACT_IDLE",
            _ => "",
        };
        let events = events.iter();
        let events = events.map(|(when, name)| event(when / seconds, 0, name, ""));
        SequenceFile {
            flags: u32::from(*loops),
            events: events.collect(),
            ..sequence(name, activity, i32::from(!activity.is_empty()), number)
        }
    });
    RigFile {
        bones: bones.to_vec(),
        animations: animations.collect(),
        sequences: sequences.collect(),
        ..RigFile::default()
    }
}

fn mesh(corners: Vec<[Point; 2]>) -> MeshFile {
    MeshFile {
        slot: 0,
        boxes: corners,
        far: 0,
        eye: None,
    }
}

/// The body is one bone, the tongue eight more, with a small box at each.
fn barnacle() -> ModelFile {
    let height = |n: usize| -TONGUE_AT_REST * n as f64 / (TONGUE_BONES - 1) as f64;
    let mut bones = vec![bone("Barnacle.body", None, [0.0; 3], [0.0; 3])];
    bones.extend((0..TONGUE_BONES).map(|n| {
        let name = format!("Barnacle.tongue{}", n + 1);
        bone(&name, None, [0.0, 0.0, height(n)], [0.0; 3])
    }));
    let bead = [[-1.0; 3], [1.0; 3]];
    let mut corners = vec![BARNACLE_BODY];
    corners.extend(vec![bead; TONGUE_BONES]);
    ModelFile {
        checksum: 0x0000_ba55,
        middle: [0.0; 3],
        materials: vec!["crate".into()],
        folders: vec!["models/lantern/".into()],
        skins: vec![vec![0]],
        meshes: vec![mesh(corners)],
        parts: vec![vec![0..1]],
        bodies: Vec::new(),
        matter: None,
        rig: Some(RigFile {
            follows: (0..=TONGUE_BONES).map(|bone| vec![(bone, 1.0)]).collect(),
            hit_boxes: vec![(0, 0, BARNACLE_BODY)],
            ..movements(&BARNACLE_MOVEMENTS, &bones, 0.0)
        }),
    }
}

/// Two bones, and a second part that is nothing or the headcrab.
fn zombie() -> ModelFile {
    let bones = ["Spine", "Head"].map(|name| bone(name, None, [0.0; 3], [0.0; 3]));
    ModelFile {
        checksum: 0x0000_dead,
        middle: [0.0; 3],
        materials: vec!["crate".into()],
        folders: vec!["models/lantern/".into()],
        skins: vec![vec![0]],
        meshes: vec![mesh(vec![ZOMBIE_BODY, ZOMBIE_HEAD]), mesh(vec![CRAB])],
        parts: vec![vec![0..1], vec![1..1, 1..2]],
        bodies: Vec::new(),
        matter: None,
        rig: Some(RigFile {
            follows: [0, 1, 1].map(|bone| vec![(bone, 1.0)]).into(),
            solids: vec![
                ("Head".into(), vec![ZOMBIE_HEAD]),
                ("Spine".into(), vec![ZOMBIE_BODY]),
            ],
            ties: String::new(),
            surface: String::new(),
            hit_boxes: vec![(0, 2, ZOMBIE_BODY), (1, 1, ZOMBIE_HEAD)],
            ..movements(&ZOMBIE_MOVEMENTS, &bones, ZOMBIE_SPEED)
        }),
    }
}

/// Writes them below the folder of the installed game.
pub fn beasts(root: &Path) {
    barnacle().write(root, BARNACLE);
    zombie().write(root, ZOMBIE);
}
