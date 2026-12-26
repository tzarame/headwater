//! Bones and movements: whole, damaged as `docs/formats/animation.md` lists in section 10, and
//! random.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2};

use headwater_formats::model::{
    Binding, Event, Joint, Layer, Mdl, Phy, Rig, Sequence, Shape, Tie, Vvd,
};
use headwater_test_game::actor::{HEAD, HIPS as PELVIS, WAVE_WINDOWS, actor};
use headwater_test_game::rig::{
    ANGLE_STEP, RigFile, TAIL_ANGLES, TAIL_STEPS, TAIL_STOPS, puppet, puppet_moves,
};
use headwater_test_game::{ModelFile, crate_model};

const HIPS: [f32; 3] = [0.0, 0.0, 20.0];
const SHOULDER: [f32; 3] = [0.0, 4.0, 10.0];
const STILL: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn little(value: i32) -> [u8; 4] {
    value.to_le_bytes()
}

fn int(data: &[u8], at: usize) -> usize {
    i32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize
}

fn with(mut data: Vec<u8>, at: usize, bytes: &[u8]) -> Vec<u8> {
    data[at..at + bytes.len()].copy_from_slice(bytes);
    data
}

fn ani(model: &ModelFile) -> Vec<u8> {
    model.rig.as_ref().and_then(RigFile::ani).unwrap()
}

/// A turn around x.
fn around_x(angle: f32) -> [f32; 4] {
    [(angle / 2.0).sin(), 0.0, 0.0, (angle / 2.0).cos()]
}

/// First around x, then around y, then around z.
fn turned(angles: [f64; 3]) -> [f32; 4] {
    let half = |axis: usize| {
        let (sin, cos) = (angles[axis] / 2.0).sin_cos();
        let mut turn = [0.0, 0.0, 0.0, cos];
        turn[axis] = sin;
        turn
    };
    let times = |a: [f64; 4], b: [f64; 4]| {
        let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
        [
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ]
    };
    times(half(2), times(half(1), half(0))).map(|value| value as f32)
}

#[track_caller]
fn assert_joint(joint: Joint, place: [f32; 3], turn: [f32; 4]) {
    let pairs = joint
        .place
        .iter()
        .zip(&place)
        .chain(joint.turn.iter().zip(&turn));
    let is_near = pairs.into_iter().all(|(a, b)| (a - b).abs() < 2e-4);
    assert!(is_near, "{joint:?} is not {place:?} {turn:?}");
}

fn sequence<'a>(rig: &'a Rig, name: &str) -> &'a Sequence {
    let mut sequences = rig.sequences.iter().map(|(_, sequence)| sequence);
    sequences.find(|s| s.name == name.as_bytes()).expect(name)
}

/// All frames of a movement of the second file.
fn frames(name: &str) -> (Rig, Vec<Joint>) {
    let model = puppet_moves();
    let mdl = model.mdl();
    let rig = Rig::read(&mdl).unwrap();
    let ani = ani(&model);
    rig.check_ani(&ani).unwrap();
    let animation = sequence(&rig, name).animation;
    let (joints, warnings) = rig.frames(&mdl, Some(&ani), animation, usize::MAX).unwrap();
    assert_eq!(warnings, [""; 0]);
    (rig, joints)
}

#[test]
fn bones_and_sequences_are_read() {
    let rig = Rig::read(&puppet().mdl()).unwrap();
    assert_eq!(rig.warnings, [""; 0]);
    let names: Vec<_> = rig.bones.iter().map(|bone| &bone.name[..]).collect();
    assert_eq!(names, [&b"hips"[..], b"arm", b"sleeve"]);
    let parents: Vec<_> = rig.bones.iter().map(|bone| bone.parent).collect();
    assert_eq!(parents, [None, Some(0), Some(0)]);
    assert_joint(
        rig.bones[0].rest,
        HIPS,
        [0.0, 0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2],
    );
    // From the space of the model to that of the hips, which look along y.
    let [x, y, z] = rig.bones[0].to_bone;
    for (row, expected) in [
        (x, [0.0, 1.0, 0.0, 0.0]),
        (y, [-1.0, 0.0, 0.0, 0.0]),
        (z, [0.0, 0.0, 1.0, -20.0]),
    ] {
        assert!(
            row.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-6),
            "{row:?}"
        );
    }
    assert!(rig.bones[0].helper.is_none() && rig.bones[1].helper.is_none());
    let helper = rig.bones[2].helper.as_ref().unwrap();
    assert_eq!((helper.control, helper.samples.len()), (1, 2));
    assert!((helper.samples[1].sharpness * FRAC_PI_2 - 1.0).abs() < 1e-6);
    assert_joint(
        helper.samples[1].joint,
        SHOULDER,
        around_x(-FRAC_PI_2 / 2.0),
    );

    // What only adds to other poses is none of its own.
    let own: Vec<_> = rig
        .sequences
        .iter()
        .map(|(n, s)| (*n, &s.name[..]))
        .collect();
    assert_eq!(own, [(0, &b"spread"[..])]);
    assert_eq!(rig.included, [b"models/lantern/puppet_moves.mdl"]);
    // It can say so itself or leave it to its animation.
    for (flags, animation, count) in [(0x4, 1, 1), (0, 0, 1), (0, 1, 2)] {
        let mut model = puppet();
        let nod = &mut model.rig.as_mut().unwrap().sequences[1];
        (nod.flags, nod.animations) = (flags, vec![animation]);
        let rig = Rig::read(&model.mdl()).unwrap();
        assert_eq!((rig.sequences.len(), rig.warnings.len()), (count, 0));
    }

    let rig = Rig::read(&puppet_moves().mdl()).unwrap();
    let [rare, idle, wave, walk] =
        ["rare", "idle", "wave", "walk"].map(|name| sequence(&rig, name));
    assert_eq!((&rare.activity[..], rare.weight), (&b"act_idle"[..], 0));
    assert_eq!((&idle.activity[..], idle.weight), (&b"act_idle"[..], 1));
    assert_eq!((wave.loops, idle.loops), (true, false));
    assert_eq!(rig.pace(wave.animation), (71, 35.0));
    // Of a row from -180 to 180 the one in the middle: straight ahead.
    assert_eq!(walk.animation, 4);
}

#[test]
fn each_frame_is_exact_in_every_way_of_storing_it() {
    // Three parts, whose ends share a frame.
    let (rig, joints) = frames("wave");
    let bones = rig.bones.len();
    assert_eq!(joints.len(), 71 * bones);
    for (frame, joints) in joints.chunks(bones).enumerate() {
        let share = 1.0 - (frame as f32 / 35.0 - 1.0).abs();
        assert_joint(joints[0], HIPS, STILL);
        // Steps are added to the angles at rest, and the last ones are held.
        let steps = TAIL_STEPS.map(|step| f64::from(step) * frame.min(TAIL_STOPS) as f64);
        let angles = [0, 1, 2].map(|n| TAIL_ANGLES[n] + steps[n] * ANGLE_STEP);
        assert_joint(joints[1], [9.0; 3], turned(angles));
        assert_joint(joints[2], SHOULDER, around_x((share - 1.0) * FRAC_PI_2));
    }
    // The end is the start again, except for the tail.
    assert_eq!(joints[2], joints[70 * bones + 2]);

    // Two sets of curves behind each other, the first without any curve.
    let (_, joints) = frames("fall");
    assert_eq!(joints.len(), 9 * bones);
    for (frame, joints) in joints.chunks(bones).enumerate() {
        assert_joint(joints[0], [0.0, 0.0, 20.0 - frame as f32], STILL);
        assert_joint(joints[1], [9.0; 3], turned([1.0; 3]));
        assert_joint(joints[2], SHOULDER, around_x(-FRAC_PI_2));
    }
    let (_, joints) = frames("rare");
    assert_joint(joints[0], [-1.0, 0.0, 20.0], STILL);
    // Nothing is stored about this one.
    assert_joint(joints[1], [9.0; 3], turned(TAIL_ANGLES));
}

#[test]
fn only_as_many_frames_as_wanted_are_read() {
    let model = puppet_moves();
    let (rig, all) = frames("wave");
    let animation = sequence(&rig, "wave").animation;
    // In the first part, up to its end, and into the last one.
    for wanted in [0, 1, 29, 30, 31, 61, 71] {
        let read = rig.frames(&model.mdl(), Some(&ani(&model)), animation, wanted);
        let (joints, warnings) = read.unwrap();
        assert_eq!(warnings, [""; 0]);
        assert_eq!(joints, all[..wanted.max(1) * rig.bones.len()], "{wanted}");
    }
}

#[test]
fn the_way_of_an_animation_ends_where_its_last_stretch_ends() {
    let mut model = puppet_moves();
    let animations = &mut model.rig.as_mut().unwrap().animations;
    animations[0].way = vec![[30.0, 1.0, 0.0], [80.0, 2.0, -3.0]];
    animations[1].way = vec![[f64::NAN, 0.0, 0.0]];
    let mdl = model.mdl();
    let rig = Rig::read(&mdl).unwrap();
    assert_eq!(rig.way(0), [80.0, 2.0, -3.0]);
    // Without its way it can still be shown.
    assert_eq!(
        (rig.way(1), rig.way(2), rig.way(99)),
        ([0.0; 3], [0.0; 3], [0.0; 3])
    );
    assert_eq!(rig.pace(1), (9, 10.0));
    let [warning] = &rig.warnings[..] else {
        panic!("{:?}", rig.warnings);
    };
    assert!(warning.contains("way forward: 1, first: 1"), "{warning}");
    let table = int(&mdl, 184);
    for (field, value) in [(20, -1), (20, 5000), (24, i32::MAX), (24, i32::MIN)] {
        let rig = Rig::read(&with(mdl.clone(), table + field, &little(value))).unwrap();
        assert_eq!((rig.way(0), rig.pace(0)), ([0.0; 3], (71, 35.0)), "{field}");
    }
}

#[test]
fn a_body_is_chosen_by_one_number_for_all_parts() {
    let model = puppet();
    let (mdl, vvd) = (
        Mdl::read(&model.mdl()).unwrap(),
        Vvd::read(&model.vvd()).unwrap(),
    );
    assert!(!mdl.is_still && Mdl::read(&crate_model().mdl()).unwrap().is_still);
    // Boxes of the meshes: a hat, if any, then the body with its arm and sleeve or the thick one.
    for (body, expected) in [
        (0, &[3][..]),
        (1, &[1, 3]),
        (2, &[1, 3]),
        (3, &[1]),
        (4, &[1, 1]),
        (6, &[3]),
        (usize::MAX, &[1]),
    ] {
        let shape = Shape::read(&mdl, &vvd, &model.vtx(), body).unwrap();
        let boxes = shape.meshes.iter().map(|mesh| mesh.vertices.len() / 24);
        assert!(
            boxes.eq(expected.iter().copied()),
            "{body}: {:?}",
            shape.meshes
        );
    }
    let height = |body| {
        let shape = Shape::read(&mdl, &vvd, &model.vtx(), body).unwrap();
        let heights = shape.vertices.iter().map(|vertex| vertex.position[2]);
        heights.fold(0.0, f32::max).round()
    };
    assert_eq!(
        [0, 1, 2, 3, 4, 5].map(height),
        [40.0, 50.0, 60.0, 40.0, 50.0, 60.0]
    );
}

#[test]
fn damaged_bindings_follow_the_first_bone() {
    let model = puppet();
    let whole = model.vvd();
    let first = int(&whole, 56);
    let read = |at: usize, bytes: &[u8]| {
        let vvd = Vvd::read(&with(whole.clone(), first + at, bytes)).unwrap();
        // Rows of the table say where the first vertex of the file belongs.
        let rows = (0..int(&whole, 48)).map(|n| 64 + 12 * n);
        let before = rows.take_while(|at| int(&whole, at + 4) != 0);
        vvd.vertices[before.map(|at| int(&whole, at + 8)).sum::<usize>()].binding
    };
    let half = 0.5_f32.to_le_bytes();
    let two = [&half[..], &half, &[0; 4], &[2, 1, 9, 2]].concat();
    let expected = Binding {
        shares: [0.5, 0.5, 0.0],
        bones: [2, 1, 0],
    };
    assert_eq!(read(0, &two), expected);
    // The next number after 1, which 591 vertices of the game have: no damage.
    let more = 1.0_f32.next_up();
    let one = [&more.to_le_bytes()[..], &[0; 8], &[2, 0, 0, 1]].concat();
    let expected = Binding {
        shares: [more, 0.0, 0.0],
        bones: [2, 0, 0],
    };
    assert_eq!(read(0, &one), expected);
    let nan = f32::NAN.to_le_bytes();
    let negative = [(-0.5_f32).to_le_bytes(), 1.5_f32.to_le_bytes()].concat();
    let bad: [(usize, &[u8]); 7] = [
        (0, &2.0_f32.to_le_bytes()),
        (0, &[&negative[..], &[0; 4], &[2, 1, 0, 2]].concat()),
        (15, &[0]),
        (15, &[4]),
        (0, &half),
        (0, &nan),
        (12, &[0, 0, 0, 0]),
    ];
    for (at, bytes) in bad {
        assert_eq!(read(at, bytes), Binding::ROOT, "{at}");
    }
}

#[test]
fn solids_have_the_names_of_their_bones() {
    let whole = puppet().phy();
    let phy = Phy::read(&whole).unwrap();
    assert_eq!(phy.warnings, [""; 0]);
    let names: Vec<_> = phy.solids.iter().map(|solid| &solid.name[..]).collect();
    assert_eq!(names, [&b"hips"[..], b"arm"]);
    let highest = |n: usize| {
        let corners = phy.solids[n].bodies[0].iter();
        corners
            .map(|corner| corner[1])
            .fold(f32::MIN, f32::max)
            .round()
    };
    assert_eq!([0, 1].map(highest), [4.0, 20.0]);

    // A damaged solid costs only itself, a damaged text only the names.
    let form = 16 + 4 + 28;
    let phy = Phy::read(&with(whole.clone(), form + 44, b"IVPX")).unwrap();
    assert_eq!(
        (phy.solids[0].bodies.len(), phy.solids[1].bodies.len()),
        (0, 1)
    );
    assert_eq!(
        (&phy.solids[1].name[..], phy.warnings.len()),
        (&b"arm"[..], 1)
    );
    let end = whole.len() - 4;
    let phy = Phy::read(&with(whole.clone(), end, b"{{\"")).unwrap();
    assert!(phy.solids.iter().all(|solid| solid.bodies.len() == 1));
    assert_eq!(phy.warnings.len(), 1);
    for (count, reason) in [(3, "cut"), (1025, "1025 solids"), (0, "no usable body")] {
        let error = Phy::read(&with(whole.clone(), 8, &little(count))).unwrap_err();
        assert!(error.contains(reason), "{reason}: {error}");
    }
}

/// `docs/behaviour/map-physics.md`, 3.8.
#[test]
fn solids_hang_together_when_somebody_falls() {
    let tie = |parent: &str, child: &str, x: &str, zmax: &str| {
        format!(
            "ragdollconstraint {{\n\"parent\" \"{parent}\"\n\"child\" \"{child}\"\n{x}\"ymin\" \"0\"\n\
             \"ymax\" \"0\"\n\"zmin\" \"-12.5\"\n\"zmax\" \"{zmax}\"\n}}\n"
        )
    };
    let x = "\"xmin\" \"-20\"\n\"xmax\" \"30.0\"\n";
    let read = |text: String| {
        let mut model = puppet();
        model.rig.as_mut().unwrap().ties = text;
        Phy::read(&model.phy()).unwrap()
    };
    let rules = "collisionrules {\n\"collisionpair\" \"0,1\"\n\"collisionpair\" \"x\"\n}\n";
    let phy = read(tie("0", "1", x, "126") + rules);
    let expected = Tie {
        parent: 0,
        child: 1,
        limits: [[-20.0, 30.0], [0.0; 2], [-12.5, 126.0]],
    };
    assert_eq!(phy.ties, std::slice::from_ref(&expected));
    assert_eq!(phy.pairs, Some(vec![[0, 1]]));
    assert_eq!(phy.warnings, [""; 0]);
    let nobody = read("collisionrules {\n\"selfcollisions\" \"0\"\n}\n".into());
    assert_eq!((nobody.ties.len(), nobody.pairs), (0, Some(Vec::new())));
    assert_eq!(read(String::new()).pairs, None);

    // Nobody hangs on what is not there, on itself or in a circle, or turns by no number.
    let bad = [
        tie("0", "2", x, "126"),
        tie("-1", "1", x, "126"),
        tie("1", "1", x, "126"),
        tie("1", "0", x, "126"),
        tie("0", "1", x, "-13"),
        tie("0", "1", x, "nan"),
        tie("0", "1", "", "126"),
    ];
    for text in bad {
        let phy = read(tie("0", "1", x, "126") + &text);
        assert_eq!(phy.ties, std::slice::from_ref(&expected), "{text}");
        assert_eq!(phy.warnings.len(), 1, "{text}");
    }
}

#[test]
fn damaged_bones_are_refused_and_damaged_movements_are_left_out() {
    let model = puppet_moves();
    let mdl = model.mdl();
    let nan = f32::NAN.to_le_bytes();
    let bone = int(&mdl, 160) + 216;
    for (at, bytes, reason) in [
        (156, &little(0)[..], "no bones"),
        (156, &little(257), "257 bones"),
        (160, &little(i32::MAX), "are not there"),
        // Itself, a later one, and none that exists.
        (bone + 4, &little(1), "its parent is 1"),
        (bone + 4, &little(2), "its parent is 2"),
        (bone + 4, &little(-2), "its parent is -2"),
        (bone + 32, &nan, "impossible"),
        (bone + 56, &little(0), "not a turn"),
        (bone + 44, &nan, "not a turn"),
        (bone + 72, &nan, "impossible"),
        (bone + 108, &nan, "impossible"),
    ] {
        let error = Rig::read(&with(mdl.clone(), at, bytes)).expect_err(reason);
        assert!(error.contains(reason), "{reason}: {error}");
    }
    assert!(Rig::read(&mdl[..300]).is_err());

    let animation = int(&mdl, 184);
    let sequence = int(&mdl, 192);
    for (at, bytes, left, reason) in [
        // "wave" lies in the first animation, "rare" is the first sequence.
        (
            animation,
            &little(-1)[..],
            4,
            "skipped animations: 1, first: 0",
        ),
        (animation + 16, &little(0), 4, "0 frames"),
        (animation + 16, &little(65_537), 4, "65537 frames"),
        (animation + 8, &nan, 4, "in a second"),
        (sequence, &little(0), 4, "skipped sequences: 1, first: 0"),
        (sequence + 56, &little(2), 4, "do not make 1 x 1"),
        (sequence + 60, &little(i32::MAX), 4, "are not there"),
        (sequence + 4, &little(i32::MAX), 4, "outside"),
        (180, &little(4097), 0, "4097 animations"),
        (188, &little(-1), 0, "-1 sequences"),
        (192, &little(i32::MAX), 0, "are not there"),
        (336, &little(33), 0, "33 included"),
        (352, &little(1025), 0, "1025 blocks"),
        (int(&mdl, 356) + 8, &little(i32::MAX), 0, "out of line"),
    ] {
        let rig = Rig::read(&with(mdl.clone(), at, bytes)).unwrap();
        let warnings = rig.warnings.join("; ");
        assert!(warnings.contains(reason), "{reason}: {warnings}");
        assert_eq!(
            (rig.bones.len(), rig.sequences.len()),
            (3, left),
            "{reason}"
        );
    }

    let mdl = puppet().mdl();
    let sleeve = int(&mdl, 160) + 2 * 216;
    let rule = sleeve + int(&mdl, sleeve + 168);
    for (at, value) in [
        (sleeve + 168, i32::MAX),
        (rule, 3),
        (rule, -1),
        (rule + 4, 65),
        (rule + 4, 0),
    ] {
        let rig = Rig::read(&with(mdl.clone(), at, &little(value))).unwrap();
        assert!(rig.bones[2].helper.is_none(), "{at}");
        assert_eq!(rig.warnings.len(), 1);
    }
}

/// What cannot be read stays at rest, and the rest does not suffer.
#[test]
fn damaged_frames_cost_as_little_as_possible() {
    let model = puppet_moves();
    let (mdl, ani) = (model.mdl(), ani(&model));
    let (rig, whole) = frames("wave");
    let wave = sequence(&rig, "wave").animation;
    let read = |mdl: &[u8], ani: Option<&[u8]>, animation: usize| {
        let (joints, warnings) = rig.frames(mdl, ani, animation, usize::MAX).unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        (joints, warnings[0].clone())
    };
    let rest: Vec<_> = rig.bones.iter().map(|bone| bone.rest).collect();
    let (joints, warning) = read(&mdl, None, wave);
    assert!(warning.contains("no usable .ani"), "{warning}");
    assert_eq!(joints, rest.repeat(71));

    // The second part has the hips, the tail and the arm, each with its way to the next.
    let second = int(&mdl, int(&mdl, 356) + 16);
    let next = |at: usize| at + usize::from(ani[at + 2]) + 256 * usize::from(ani[at + 3]);
    let arm = next(next(second));
    assert_eq!((ani[arm], ani[arm + 1]), (2, 8));
    let curve = arm + 4 + usize::from(ani[arm + 4]);
    for (at, bytes, reason) in [
        (arm, &[0][..], "follows"),
        (arm, &[3], "follows"),
        (arm + 1, &[4 | 1], "kind 5"),
        (arm + 1, &[0x40], "kind 64"),
        (second + 2, &[0xff, 0xff], "goes back"),
        (second + 2, &[0xff, 0x7f], "cut"),
        (arm + 4, &[0xff, 0xff], "before its bone"),
        (arm + 4, &[0xff, 0x7f], "cut"),
        (curve, &[0], "0 values"),
        (curve, &[13], "13 values for 12"),
        (curve + 1, &[255], "for 255 frames from 0 of 31"),
    ] {
        let (joints, warning) = read(&mdl, Some(&with(ani.clone(), at, bytes)), wave);
        assert!(warning.contains(reason), "{reason}: {warning}");
        for (frame, (seen, whole)) in joints.chunks(3).zip(whole.chunks(3)).enumerate() {
            assert_eq!(seen[0], whole[0]);
            let expected = if (30..60).contains(&frame) {
                rest[2]
            } else {
                whole[2]
            };
            assert_eq!(seen[2], expected, "{reason}, frame {frame}");
        }
    }

    // A place that is not a number.
    let idle = sequence(&rig, "rare").animation;
    let record = int(&mdl, 184) + 100 * idle;
    let place = record + int(&mdl, record + 56) + 4 + 6;
    let (joints, warning) = read(&with(mdl.clone(), place, &[0, 0x7c]), None, idle);
    assert!(warning.contains("impossible"), "{warning}");
    assert_eq!(joints[0], rest[0]);
    assert_joint(joints[2], SHOULDER, around_x(-FRAC_PI_2));

    assert!(rig.check_ani(&ani[..ani.len() - 1]).is_err());
    assert!(rig.check_ani(&with(ani.clone(), 0, b"IDAX")).is_err());
    assert!(rig.frames(&mdl, Some(&ani), 99, 1).is_err());
}

/// 65536 frames for 256 bones would take more than half a gigabyte.
#[test]
fn a_small_file_cannot_ask_for_endless_frames() {
    let model = puppet_moves();
    let mdl = model.mdl();
    let animation = int(&mdl, 184) + 200;
    let mdl = with(mdl.clone(), animation + 16, &little(65_536));
    let rig = Rig::read(&mdl).unwrap();
    let (joints, _) = rig.frames(&mdl, None, 2, usize::MAX).unwrap();
    assert_eq!(joints.len(), 65_536 * 3);
    let mut many = model;
    let own = many.rig.as_mut().unwrap();
    own.bones.extend(vec![own.bones[1].clone(); 97]);
    let mdl = many.mdl();
    let animation = int(&mdl, 184) + 200;
    let mdl = with(mdl, animation + 16, &little(65_536));
    let rig = Rig::read(&mdl).unwrap();
    let error = rig.frames(&mdl, None, 2, usize::MAX).unwrap_err();
    assert!(error.contains("too many"), "{error}");
    assert!(rig.frames(&mdl, None, 2, 1).is_ok());
}

#[test]
fn random_damage_never_panics() {
    // The seed is fixed, so a failure repeats.
    let mut state = 0x5075_7070_6574_2121_u64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let whole = [puppet(), puppet_moves()].map(|model| {
        let ani = model
            .rig
            .as_ref()
            .and_then(RigFile::ani)
            .unwrap_or_default();
        [model.mdl(), ani, puppet().phy()]
    });
    let (mut fine, mut refused, mut warned) = (0, 0, 0);
    for round in 0..6000 {
        let mut files = whole[round % 2].clone();
        for _ in 0..=below(4) {
            let file = &mut files[below(3)];
            if below(30) == 0 {
                file.truncate(below(file.len() + 1));
            } else if !file.is_empty() {
                let at = below(file.len());
                file[at] = [0, 1, 0x7f, 0xff, below(256) as u8][below(5)];
            }
        }
        let [mdl, ani, phy] = &files;
        let _ = Phy::read(phy);
        let Ok(rig) = Rig::read(mdl) else {
            refused += 1;
            continue;
        };
        let mut is_fine = rig.warnings.is_empty();
        for number in 0..6 {
            if let Ok((joints, warnings)) = rig.frames(mdl, Some(ani), number, usize::MAX) {
                is_fine &= warnings.is_empty();
                assert_eq!(joints.len() % rig.bones.len(), 0);
                for joint in joints {
                    let length: f32 = joint.turn.iter().map(|v| v * v).sum();
                    assert!((length - 1.0).abs() < 1e-3, "{joint:?}");
                    assert!(joint.place.iter().all(|value| value.is_finite()));
                }
            }
        }
        *if is_fine { &mut fine } else { &mut warned } += 1;
    }
    let counts = [fine, refused, warned];
    assert!(counts.iter().all(|count| *count > 100), "{counts:?}");
}

/// What gestures and looks need: `docs/formats/animation.md`, 4.1 and 4.5 to 4.8.
#[test]
fn additions_layers_and_points_are_read() {
    let mdl = actor().mdl();
    let rig = Rig::read(&mdl).unwrap();
    let names = |all: &[(usize, Sequence)]| -> Vec<String> {
        let names = all
            .iter()
            .map(|(_, s)| String::from_utf8_lossy(&s.name).into_owned());
        names.collect()
    };
    let poses = [
        "idle",
        "walk_all",
        "push",
        "wave",
        "wave_in",
        "wave_hold",
        "sit",
    ];
    assert_eq!(names(&rig.sequences), poses);
    let turns = [
        "head_rot_z",
        "spine_rot_z",
        "body_rot_z",
        "head_rot_y",
        "nod",
    ];
    assert_eq!(names(&rig.additions), turns);
    let is_always = rig.additions.iter().map(|(_, sequence)| sequence.is_always);
    assert_eq!(
        is_always.collect::<Vec<_>>(),
        [true, true, true, true, false]
    );

    // The layer with damaged numbers is gone, that with a wrong number is up to whoever follows it.
    let wave = sequence(&rig, "wave");
    let layer = |sequence: usize, window: [f64; 4], is_crossing| Layer {
        sequence,
        window: Some(window.map(|share| share as f32)),
        is_smooth: true,
        is_crossing,
    };
    let [first, second] = WAVE_WINDOWS;
    let expected = [
        layer(8, first, true),
        layer(9, second, false),
        layer(99, second, false),
    ];
    assert_eq!(wave.layers, expected);
    assert_eq!((&wave.weights[..], wave.fades), (&[0.0; 6][..], [0.2; 2]));
    assert_eq!(
        sequence(&rig, "wave_in").weights,
        [0.0, 0.0, 0.0, 1.0, 0.0, 0.0]
    );
    assert!(rig.warnings.len() == 1 && rig.warnings[0].contains("skipped layers: 1"));

    // All columns of a row, and the one in the middle for whoever does not ask.
    let (_, look) = &rig.additions[0];
    assert_eq!((look.row.len(), look.row[1]), (3, look.animation));
    assert_eq!(look.range, [62.0, -50.0]);
    let (joints, warnings) = rig.frames(&mdl, None, look.row[0], usize::MAX).unwrap();
    assert_eq!(warnings, [""; 0]);
    // An addition is a difference: nothing for bones without data, whatever their place at rest.
    assert_joint(joints[PELVIS], [0.0; 3], STILL);
    assert_joint(
        joints[HEAD],
        [0.0; 3],
        turned([0.0, 0.0, 62.0_f64.to_radians()]),
    );
    // Also one that is stored as curves, which add nothing to the angles at rest.
    let (_, nod) = &rig.additions[4];
    let (joints, _) = rig.frames(&mdl, None, nod.animation, usize::MAX).unwrap();
    let nods = [0, 1, 2].map(|frame| joints[frame * rig.bones.len() + HEAD].turn);
    assert!(nods[0] == STILL && nods[2] == STILL);
    assert_joint(
        joints[rig.bones.len() + HEAD],
        [0.0; 3],
        turned([0.0, 20.0_f64.to_radians(), 0.0]),
    );

    let push = rig.stretches(sequence(&rig, "push").animation);
    let ends: Vec<_> = push
        .iter()
        .map(|part| (part.frame, part.place, part.turn))
        .collect();
    assert_eq!(
        ends,
        [(15, [10.0, 0.0, 0.0], 0.0), (30, [10.0, 20.0, 0.0], 90.0)]
    );
    assert_eq!(push[0].speeds, [0.0, 2.0]);

    // In the order of time, and what happens at once in that of the file.
    let events = [
        (0.25, "1004", "Test.Once"),
        (0.5, "1003", "1"),
        (0.5, "6004", ""),
        (0.5, "ae_npc_leftfoot", "Test.Step"),
        (0.6, "1003", "9"),
        (0.75, "ae_cl_playsound", "Test.Late"),
        (1.0, "1003", "2"),
    ];
    let events = events.map(|(share, name, text)| Event {
        share,
        name: name.to_owned(),
        text: text.to_owned(),
    });
    assert_eq!(sequence(&rig, "push").events, events);

    let points: Vec<_> = rig
        .points
        .iter()
        .map(|point| (&point.name[..], point.bone))
        .collect();
    assert_eq!(points, [("eyes", HEAD), ("mouth", HEAD)]);
    assert_eq!(rig.points[0].place[0], [1.0, 0.0, 0.0, 4.0]);
}

/// Of a gesture in several sizes the one in the middle is shown (4.7), and data of a pose are none
/// for an addition.
#[test]
fn the_size_of_a_gesture_is_the_middle_one() {
    let mut model = actor();
    let rig = model.rig.as_mut().unwrap();
    rig.parameters[1] = "Gesture_Width".into();
    rig.sequences[2].range = [0.0, 5.0];
    let read = Rig::read(&model.mdl()).unwrap();
    let (_, sized) = &read.additions[0];
    assert_eq!(sized.animation, sized.row[1]);
    model.rig.as_mut().unwrap().parameters[1] = "head_yaw".into();
    let read = Rig::read(&model.mdl()).unwrap();
    let (_, turn) = &read.additions[0];
    assert_eq!(turn.animation, turn.row[0]);

    let mdl = actor().mdl();
    let rig = Rig::read(&mdl).unwrap();
    let addition = rig.additions[0].1.row[0];
    let record = int(&mdl, 184) + 100 * addition;
    let data = record + int(&mdl, record + 56);
    assert_eq!(mdl[data..data + 2], [HEAD as u8, 0x30]);
    let (joints, warnings) = rig
        .frames(&with(mdl, data + 1, &[0x20]), None, addition, 1)
        .unwrap();
    assert!(warnings[0].contains("kind 32"), "{warnings:?}");
    assert_joint(joints[HEAD], [0.0; 3], STILL);
}

#[test]
fn damaged_points_and_weights_cost_only_themselves() {
    let mdl = actor().mdl();
    let nan = f32::NAN.to_le_bytes();
    let points = int(&mdl, 244);
    for (at, bytes) in [
        (240, &little(1025)[..]),
        (244, &little(i32::MAX)),
        (points + 8, &little(6)),
        (points + 8, &little(-1)),
        (points + 12, &nan),
    ] {
        let rig = Rig::read(&with(mdl.clone(), at, bytes)).unwrap();
        assert!(rig.points.is_empty(), "{at}");
        assert_eq!((rig.warnings.len(), rig.sequences.len()), (2, 7));
    }
    let idle = int(&mdl, 192);
    let weights = idle + int(&mdl, idle + 156);
    for (at, bytes) in [
        (weights, &nan[..]),
        (weights, &2.0_f32.to_le_bytes()),
        (idle + 156, &little(i32::MAX)),
        (idle + 148, &little(257)),
        (idle + 152, &little(i32::MIN)),
    ] {
        // Without a layer it does not matter where they would be, only that this is in the file.
        let rig = Rig::read(&with(mdl.clone(), at, bytes)).unwrap();
        assert_eq!(rig.sequences.len(), 6, "{at}: {:?}", rig.warnings);
    }
}
