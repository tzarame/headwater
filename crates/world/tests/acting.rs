//! How people stand, walk, make gestures and look around: `docs/behaviour/acting.md`, section 3, and
//! `docs/formats/animation.md`, 4.5 to 4.8. Scenarios "Взгляд на игрока" and "Жест на ходу" of
//! `openspec/changes/acting/specs/scene-acting/spec.md`, as far as bones go.

use glam::{DAffine3, DQuat, DVec3, Mat3, Vec3, Vec4, vec3};
use headwater_files::Game;
use headwater_formats::sound::Phoneme;
use headwater_test_game::actor::{
    ACTOR, ARM, EYES, EYES_ABOVE_FEET, HANGING, HEAD, HIPS, LIFTED, MOUTH, MOUTH_ABOVE_FEET, NOD,
    PUSH_TURNS, PUSH_WAY, SPINE, TURNS, WALK, WALK_HEIGHTS, WAVE_SECONDS, WAVE_WINDOWS, actor,
};
use headwater_test_game::face::{FaceFile, PLAIN, ShiftFile, StepValue, visemes};
use headwater_test_game::rig::{
    AnimationFile, LayerFile, PUPPET, Place, SequenceFile, Turn, pose, sequence, track,
};
use headwater_test_game::scenes::{
    GESTURE, SCENES, SEQUENCE, WALK as WALKS, event, play, scenes_image,
};
use headwater_test_game::{
    GAME, MAP, ModelFile, TempDir, map, static_props, temporary, write_file,
};
use headwater_world::Matrix;
use headwater_world::acting::{Show, Stance, Walk, Words};
use headwater_world::figures::{Figure, Figures, Placed, Told};
use headwater_world::geometry::Geometry;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::props::MovingVertex;
use headwater_world::timing::Timing;

struct Stage {
    figures: Figures<'static>,
    timing: Timing,
    ann: usize,
    /// The vertices around the face of each skin while it is calm, and place of the first one.
    faces: Vec<(usize, Vec<MovingVertex>)>,
    warnings: Vec<String>,
    /// What Ann has in the hand.
    holds: Option<&'static str>,
}

/// Ann, who plays in a scene, and Bob without any role.
fn stage(dir: &TempDir) -> Stage {
    stage_with(dir, "")
}

/// `keys` are more lines for Ann.
fn stage_with(dir: &TempDir, keys: &str) -> Stage {
    let roles = [
        event("Ann", GESTURE, 0.0, 1.0, "Wave"),
        event("!Target2", GESTURE, 0.0, 1.0, "nod"),
        event("Ann", GESTURE, 0.0, 1.0, "nothing like that"),
        event("Ann", SEQUENCE, 0.0, 1.0, "Push"),
        // Not a name but what it shows.
        event("Ann", SEQUENCE, 0.0, 1.0, "act_sit"),
        event("Ann", WALKS, 0.0, 1.0, "mark"),
    ];
    let scene = play("scenes\\a.vcd", 1000, &roles);
    write_file(&dir.path().join(GAME).join(SCENES), scenes_image(&[scene]));
    let mut file = map();
    file.static_props = static_props(&[]);
    file.lumps[0].pop();
    let text = format!(
        r#"{{
"classname" "npc_citizen"
"targetname" "Ann"
"model" "{ACTOR}"
{keys}}}
{{
"classname" "npc_citizen"
"model" "{ACTOR}"
}}
{{
"classname" "logic_choreographed_scene"
"SceneFile" "scenes/a.vcd"
"target2" "Ann"
}}
"#
    );
    file.lumps[0].extend(text.into_bytes());
    file.lumps[0].push(0);
    write_file(
        &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
        file.encode(),
    );
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let map = game.open_map(MAP.as_ref()).unwrap();
    let models = Models::load(&game, &map);
    let timing = Timing::load(&game, &map, &models);
    let materials = Materials::load(&game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    let warnings = models.warnings.clone();
    let ann = map.entities.len() - 3;
    let props = &geometry.props;
    let faces = props.faces.iter().map(|(look, (first, place))| {
        // The triangles of each skin have vertices of their own.
        let surfaces = &props.surfaces[props.looks[look].clone()];
        assert!(
            surfaces
                .iter()
                .all(|s| s.is_face && s.first_vertex + first == place.start)
        );
        let vertices = props.moving_vertices[place.clone()].to_vec();
        (place.start, vertices)
    });
    let faces = faces.collect();
    // Small, and there is one for each test.
    let map = Box::leak(Box::new(map));
    Stage {
        figures: Figures::new(map, models, &geometry),
        timing,
        ann,
        faces,
        warnings,
        holds: None,
    }
}

/// Where Ann stands: the eyes of the test are in her own space.
const FEET: DVec3 = DVec3::new(100.0, 40.0, 8.0);
const YAW: f64 = 30.0;

impl Stage {
    fn matrices(&mut self, stance: &Stance) -> Vec<Matrix> {
        let figures = self.figures_of(stance).into_iter();
        let mut poses = figures.filter_map(|figure| figure.pose);
        poses.next().expect("people have bones")
    }

    /// Ann, and what she holds.
    fn figures_of(&mut self, stance: &Stance) -> Vec<Figure> {
        let ann = self.placed(stance);
        let frame = self.figures.frame([ann].into_iter(), 1.0, |_, _| true);
        frame.figures
    }

    fn placed<'a>(&self, stance: &Stance<'a>) -> Placed<'a> {
        let turn = DQuat::from_rotation_z(YAW.to_radians());
        Placed {
            id: 7,
            entity: self.ann,
            turn,
            origin: FEET,
            motion: DAffine3::IDENTITY,
            skin: None,
            since: 0.0,
            movement: None,
            idle_movement: None,
            told: Told::default(),
            stance: Some(stance.clone()),
            holds: self.holds,
            hangs: None,
            limp: None,
            dials: Vec::new(),
        }
    }

    /// Where a point of a bone is, and where the x axis of the bone leads, in the space of Ann.
    fn at(&mut self, stance: &Stance, bone: usize, point: [f64; 3]) -> (Vec3, Vec3) {
        let model = actor();
        let (point, ahead) = model.rig.unwrap().at_rest(bone, point, [1.0, 0.0, 0.0]);
        let matrix = self.matrices(stance)[bone];
        let back = Mat3::from_rotation_z(-(YAW.to_radians() as f32));
        let of = |vector: [f64; 3], w: f32| {
            let vector = Vec3::from(vector.map(|v| v as f32)).extend(w);
            Vec3::from(matrix.map(|row| Vec4::from(row).dot(vector)))
        };
        (
            back * (of(point, 1.0) - FEET.as_vec3()),
            back * of(ahead, 0.0),
        )
    }

    /// Yaw to the left and pitch down of a bone, in degrees.
    fn turn(&mut self, stance: &Stance, bone: usize) -> [f32; 2] {
        let (_, ahead) = self.at(stance, bone, [0.0; 3]);
        let pitch = -ahead.z.atan2(ahead.truncate().length());
        [ahead.y.atan2(ahead.x), pitch].map(f32::to_degrees)
    }

    /// The angle of the arm around x: -90 if it hangs.
    fn arm(&mut self, stance: &Stance) -> f64 {
        let (shoulder, _) = self.at(stance, ARM, [0.0; 3]);
        let (hand, _) = self.at(stance, ARM, [0.0, 20.0, 0.0]);
        let arm = hand - shoulder;
        assert!((arm.length() - 20.0).abs() < 1e-3);
        f64::from(arm.z.atan2(arm.y).to_degrees())
    }

    fn hips(&mut self, stance: &Stance) -> f64 {
        f64::from(self.at(stance, HIPS, [0.0; 3]).0.z)
    }
}

/// Looks at something 100 units away from the eyes in this direction, in degrees.
fn looking(left: f64, down: f64, share: f64) -> (DVec3, f64) {
    let eyes = DVec3::new(EYES[0], 0.0, EYES_ABOVE_FEET);
    let turn =
        DQuat::from_rotation_z(left.to_radians()) * DQuat::from_rotation_y(down.to_radians());
    let place = eyes + turn * DVec3::X * 100.0;
    let there = DQuat::from_rotation_z(YAW.to_radians()) * place + FEET;
    (there, share)
}

fn look(left: f64, down: f64) -> Stance<'static> {
    Stance {
        looks: vec![looking(left, down, 1.0)],
        ..Stance::default()
    }
}

fn show(name: &str, time: f64, share: f64) -> Stance<'_> {
    Stance {
        layers: vec![Show { name, time, share }],
        ..Stance::default()
    }
}

#[track_caller]
fn assert_near(seen: f64, expected: f64, tolerance: f64) {
    assert!(
        (seen - expected).abs() <= tolerance,
        "{seen} is not {expected}"
    );
}

/// `docs/formats/animation.md`, 4.11: a layer that is always there turns the weapon. Its first row
/// points straight up, and the third one is level.
#[test]
fn a_weapon_points_where_somebody_aims() {
    let dir = temporary();
    let mut model = actor();
    let rig = model.rig.as_mut().unwrap();
    let first = rig.animations.len() as u16;
    let cells = [-90.0, -45.0, 0.0, 45.0_f64].into_iter().flat_map(|down| {
        let row = [-45.0, 0.0, 45.0_f64];
        row.map(|left| [0.0, down.to_radians(), left.to_radians()])
    });
    let cells = cells.map(|angles| AnimationFile {
        flags: 0x4,
        ..pose(vec![track(SPINE, Turn::Long(angles), Place::None)])
    });
    rig.animations.extend(cells);
    let number = rig.sequences.len() as i16;
    rig.sequences.push(SequenceFile {
        flags: 0x404,
        animations: (first..first + 12).collect(),
        range: [-45.0, 45.0],
        parameter: rig.parameters.len() as i32,
        rows: 4,
        row_range: [-90.0, 45.0],
        ..sequence("aims", "", 0, first)
    });
    rig.parameters
        .extend(["aim_yaw", "aim_pitch"].map(String::from));
    let always = LayerFile {
        sequence: number,
        flags: 0,
        window: [0.0; 4],
    };
    for name in ["Push", "walk_all"] {
        let mut own = rig.sequences.iter_mut();
        let own = own.find(|own| own.name == name).unwrap();
        own.layers = vec![always.clone()];
    }
    model.write(dir.path(), ACTOR);
    let mut stage = stage(&dir);
    let calm = stage.turn(&show("push", 0.5, 1.0), SPINE);
    for (left, down) in [
        (0.0, 0.0),
        (20.0, 0.0),
        (0.0, -60.0),
        (-30.0, 30.0),
        (0.0, 45.0),
    ] {
        let shoots = Stance {
            aim: [left, down],
            ..show("push", 0.5, 1.0)
        };
        let walks = Stance {
            walk: Some(Walk {
                name: "walk",
                circles: 0.0,
                share: 1.0,
                side: 0.0,
            }),
            aim: [left, down],
            ..Stance::default()
        };
        for stance in [shoots, walks] {
            let seen = stage.turn(&stance, SPINE);
            assert_near(f64::from(seen[0] - calm[0]), left, 0.1);
            assert_near(f64::from(seen[1] - calm[1]), down, 0.1);
        }
    }
    // Not farther than the files let it.
    let far = Stance {
        aim: [80.0, 80.0],
        ..show("push", 0.5, 1.0)
    };
    let seen = stage.turn(&far, SPINE);
    assert_near(f64::from(seen[0] - calm[0]), 45.0, 0.1);
    assert_near(f64::from(seen[1] - calm[1]), 45.0, 0.1);
}

#[test]
fn the_look_is_shared_between_head_spine_and_body_within_the_limits_of_the_model() {
    let mut stage = stage(&temporary());
    assert_eq!(stage.warnings.len(), 1, "{:?}", stage.warnings);
    assert!(stage.warnings[0].contains("skipped layers: 1"));
    // How far the hips, then the spine, then the head look to the left. Each takes what the others
    // leave, and a model can do less than the engine would like.
    let right = [TURNS[0][1], TURNS[1][1], TURNS[2][1]];
    assert_eq!(right, [50.0, 32.0, 20.0]);
    for (goal, body, spine, head) in [
        (0.0, 0.0, 0.0, 0.0),
        (45.0, 0.0, 0.0, 45.0),
        (60.0, 0.0, 0.0, 60.0),
        (80.0, 0.0, 20.0, 80.0),
        (100.0, 10.0, 40.0, 100.0),
        (130.0, 15.0, 45.0, 105.0),
        (-45.0, 0.0, 0.0, -45.0),
        (-70.0, 0.0, -20.0, -70.0),
        (-140.0, -15.0, -45.0, -95.0),
    ] {
        let stance = look(goal, 0.0);
        let seen = [HIPS, SPINE, HEAD].map(|bone| f64::from(stage.turn(&stance, bone)[0]));
        for (seen, expected) in seen.into_iter().zip([body, spine, head]) {
            assert_near(seen, expected, 0.3);
        }
    }
    let [down, up] = TURNS[3];
    for (goal, expected) in [(10.0, 10.0), (-20.0, -20.0), (70.0, down), (-70.0, -up)] {
        let seen = stage.turn(&look(0.0, goal), HEAD);
        assert_near(seen[1].into(), expected, 0.3);
        assert_near(seen[0].into(), 0.0, 0.3);
        // The feet do not know of it.
        assert_near(stage.hips(&look(0.0, goal)), 40.0, 1e-3);
    }
}

/// What the head leaves the eyes take, and nobody turns them out of the head (3.5, item 6).
#[test]
fn the_eyes_look_where_the_head_does_not_get() {
    let mut stage = stage(&temporary());
    for (stance, left, down) in [
        (Stance::default(), 0.0, 0.0),
        (look(45.0, 0.0), 0.0, 0.0),
        // The head stops at 95 to the right and at 25 down.
        (look(-105.0, 0.0), -10.0, 0.0),
        (look(0.0, 40.0), 0.0, 15.0),
        (look(0.0, 80.0), 0.0, 30.0),
        // Behind her there is nothing to see.
        (look(180.0, 0.0), 0.0, 0.0),
        // Half way with the head they are nearly there: 7 of 8 parts of what is left.
        (
            Stance {
                looks: vec![looking(40.0, 0.0, 0.5)],
                ..Stance::default()
            },
            17.5,
            0.0,
        ),
    ] {
        let eyes = stage.matrices(&stance).pop().unwrap()[0];
        let [a, b, c, d] = eyes.map(f64::from);
        // The eyes themselves move with the head by a few units, and the goal is only 100 away.
        assert_near(a.atan2(b).to_degrees(), left, 2.5);
        assert_near(c.atan2(d).to_degrees(), down, 2.5);
    }
}

/// Scenario "Взгляд на игрока": somebody walks around her once.
#[test]
fn the_head_follows_all_around_without_a_jump() {
    let mut stage = stage(&temporary());
    let mut before = 0.0;
    let mut farthest = 0.0_f32;
    for step in 0..=720 {
        let goal = f64::from(step) / 2.0;
        let [seen, _] = stage.turn(&look(goal, 0.0), HEAD);
        assert!(
            (seen - before).abs() < 2.0,
            "{goal}: from {before} to {seen}"
        );
        farthest = farthest.max(seen.abs());
        before = seen;
    }
    assert!((104.0..=105.5).contains(&farthest), "{farthest}");
    assert_near(before.into(), 0.0, 0.1);
}

#[test]
fn a_look_counts_as_much_as_it_says_and_leads_away_from_the_one_before() {
    let mut stage = stage(&temporary());
    let mut yaw = |looks: &[(DVec3, f64)]| {
        let stance = Stance {
            looks: looks.to_vec(),
            ..Stance::default()
        };
        f64::from(stage.turn(&stance, HEAD)[0])
    };
    let [left, right] = [40.0, -20.0].map(|angle| move |share| looking(angle, 0.0, share));
    assert_near(yaw(&[left(0.5)]), 20.0, 0.3);
    assert_near(yaw(&[left(0.0)]), 0.0, 1e-3);
    assert_near(yaw(&[left(1.0), right(0.25)]), 25.0, 0.3);
    assert_near(yaw(&[left(1.0), right(1.0)]), -20.0, 0.3);
}

#[test]
fn a_gesture_is_made_of_its_layers_and_begins_and_ends_with_nothing() {
    let mut stage = stage(&temporary());
    let idle = stage.matrices(&Stance::default());
    assert_near(stage.arm(&Stance::default()), HANGING, 1e-3);
    for time in [0.0, 1.0] {
        assert_eq!(stage.matrices(&show("wave", time, 1.0)), idle, "{time}");
    }
    assert_eq!(stage.matrices(&show("wave", 0.4, 0.0)), idle);
    // While the first layer goes the second one appears.
    assert_eq!(WAVE_WINDOWS[0][2..], WAVE_WINDOWS[1][..2]);
    for (time, share, expected) in [
        (0.125, 1.0, HANGING / 2.0),
        (0.0625, 1.0, HANGING * (1.0 - 0.15625)),
        (0.4, 1.0, 0.0),
        (0.4, 0.25, HANGING * 0.75),
        // The arm that hangs does not show through: half of one and half of the other.
        (0.625, 1.0, LIFTED / 2.0),
        (0.625, 0.5, HANGING / 2.0 + LIFTED / 4.0),
        (0.8, 1.0, LIFTED),
        (0.9375, 1.0, (HANGING + LIFTED) / 2.0),
    ] {
        assert_near(stage.arm(&show("wave", time, share)), expected, 0.05);
        // No other part of the body moves.
        let moved = stage.matrices(&show("wave", time, share));
        assert_eq!(moved[..ARM], idle[..ARM]);
    }
    // Without a jerk: at 200 pictures in a second no step is larger than the steepest curve allows.
    let steps = (WAVE_SECONDS * 200.0) as usize;
    let angles: Vec<_> = (0..=steps)
        .map(|n| stage.arm(&show("wave", n as f64 / steps as f64, 1.0)))
        .collect();
    let largest = angles
        .windows(2)
        .map(|a| (a[1] - a[0]).abs())
        .fold(0.0, f64::max);
    let fastest = 1.5 * (LIFTED - HANGING) / (0.125 * steps as f64);
    assert!(largest <= fastest * 1.02, "{largest} {fastest}");
}

/// Scenario "Жест на ходу", and all else that lies on each other.
#[test]
fn the_order_is_walk_sequence_gesture_look() {
    let mut stage = stage(&temporary());
    let walk = |side: f64, share: f64| Walk {
        name: "walk",
        circles: 3.3,
        share,
        side,
    };
    let [back, right, ahead, left] = WALK_HEIGHTS;
    for (side, share, expected) in [
        (0.0, 1.0, ahead),
        (90.0, 1.0, left),
        (45.0, 1.0, (ahead + left) / 2.0),
        (-90.0, 1.0, right),
        (180.0, 1.0, back),
        (-180.0, 1.0, back),
        (-157.5, 1.0, back * 0.75 + right * 0.25),
        (0.0, 0.5, (40.0 + ahead) / 2.0),
        (0.0, 0.0, 40.0),
    ] {
        let stance = Stance {
            walk: Some(walk(side, share)),
            ..Stance::default()
        };
        assert_near(stage.hips(&stance), expected, 1e-3);
    }
    let shown = |name| Show {
        name,
        time: 0.4,
        share: 1.0,
    };
    // The legs go on, the arm waves, and the head looks around.
    let mut stance = Stance {
        walk: Some(walk(0.0, 1.0)),
        layers: vec![shown("wave")],
        looks: vec![looking(30.0, 0.0, 1.0)],
        ..Stance::default()
    };
    assert_near(stage.hips(&stance), ahead, 1e-3);
    assert_near(stage.arm(&stance), 0.0, 0.05);
    assert_near(stage.turn(&stance, HEAD)[0].into(), 30.0, 0.3);
    // Later ones lie on earlier ones: a sequence for the whole body covers the walk.
    stance.layers.insert(0, shown("act_sit"));
    assert_near(stage.hips(&stance), 20.0, 1e-3);
    assert_near(stage.arm(&stance), 0.0, 0.05);
    stance.layers.reverse();
    assert_near(stage.arm(&stance), HANGING, 0.05);
    // What is not there changes nothing.
    let unknown = show("nothing like that", 0.5, 1.0);
    assert_eq!(stage.matrices(&unknown), stage.matrices(&Stance::default()));
}

/// Who holds a weapon stands with it, makes gestures over that, and keeps it in the hand.
#[test]
fn people_who_act_keep_their_weapon_in_the_hand() {
    let dir = temporary();
    let mut armed = actor();
    let sequences = &mut armed.rig.as_mut().unwrap().sequences;
    let mut aims = sequences[0].clone();
    // With the arm stretched out.
    (aims.name, aims.animations) = ("aim".to_owned(), vec![16]);
    aims.activity = "ACT_IDLE_SMG1".to_owned();
    sequences.push(aims);
    armed.write(dir.path(), ACTOR);
    // The weapon has only the arm in common with her. There it hangs down.
    let mut weapon = actor();
    let bones = &mut weapon.rig.as_mut().unwrap().bones;
    bones.iter_mut().for_each(|bone| bone.name += "_of_weapon");
    bones[ARM].name = "arm".to_owned();
    weapon.write(dir.path(), "models/lantern/tool.mdl");
    let script = dir.path().join(format!("{GAME}/scripts/weapon_smg1.txt"));
    write_file(
        &script,
        "WeaponData { playermodel models/lantern/tool.mdl }",
    );
    let mut stage = stage_with(&dir, "\"additionalequipment\" \"weapon_smg1\"\n");
    assert!(
        stage.figures_of(&Stance::default()).len() == 1,
        "her hand is empty"
    );
    stage.holds = Some("weapon_smg1");
    for (stance, expected) in [
        (Stance::default(), 0.0),
        (show("wave", 0.8, 1.0), LIFTED),
        (show("wave", 0.8, 0.5), LIFTED / 2.0),
        (show("act_sit", 0.5, 1.0), HANGING),
    ] {
        assert_near(stage.arm(&stance), expected, 0.05);
        let figures = stage.figures_of(&stance);
        let held = figures.iter().find(|figure| figure.pose.is_none());
        let along = held.expect("she holds it").instance.turn * -Vec3::Z;
        let back = Mat3::from_rotation_z(-(YAW.to_radians() as f32)) * along;
        assert_near(back.z.atan2(back.y).to_degrees().into(), expected, 0.05);
    }
}

/// The soldiers of the game have no `ACT_RUN` and no `ACT_WALK`, but 58 scripts tell them to go somewhere.
#[test]
fn whoever_can_only_go_with_a_rifle_does_that() {
    let dir = temporary();
    let mut armed = actor();
    let sequences = &mut armed.rig.as_mut().unwrap().sequences;
    let walk = sequences.iter_mut().find(|own| own.activity == "ACT_WALK");
    walk.unwrap().activity = "ACT_WALK_RIFLE".into();
    armed.write(dir.path(), ACTOR);
    let stage = stage(&dir);
    let own = &stage.timing.movements[&stage.ann];
    assert_near(own["walk"].speed, WALK[0], 1e-3);
}

#[test]
fn an_addition_turns_a_bone_from_where_it_is() {
    let mut stage = stage(&temporary());
    // It counts half for the head. In its middle it is largest.
    for (time, share, expected) in [
        (0.5, 1.0, NOD / 2.0),
        (0.25, 1.0, NOD / 4.0),
        (0.5, 0.5, NOD / 4.0),
    ] {
        let seen = stage.turn(&show("nod", time, share), HEAD);
        assert_near(seen[1].into(), expected, 0.1);
    }
    let mut stance = show("nod", 0.5, 1.0);
    stance.looks = vec![looking(40.0, 0.0, 1.0)];
    let (_, ahead) = stage.at(&stance, HEAD, [0.0; 3]);
    // The turn to the side acts after the nod, along the axes that the bone has then.
    let bent = Mat3::from_rotation_y((NOD / 2.0).to_radians() as f32);
    let expected = bent * Mat3::from_rotation_z(40.0_f32.to_radians()) * Vec3::X;
    assert!(ahead.distance(expected) < 0.02, "{ahead} {expected}");
}

/// What the logic of the map gets to know.
#[test]
fn people_know_how_fast_they_walk_and_where_a_sequence_carries_them() {
    let dir = temporary();
    let mut stage = stage(&dir);
    let build = stage.timing.people[&stage.ann].clone();
    assert!(
        build.eyes.distance(DVec3::new(4.0, 0.0, EYES_ABOVE_FEET)) < 1e-3,
        "{build:?}"
    );
    assert!(build.mouth.distance(DVec3::new(4.0, 0.0, MOUTH_ABOVE_FEET)) < 1e-3);
    let own = &stage.timing.movements[&stage.ann];
    let mut names: Vec<_> = own.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, ["act_sit", "nod", "push", "walk", "wave"]);
    // Nobody asks anything of Bob, but he can look around.
    assert!(stage.timing.people.contains_key(&(stage.ann + 1)));
    assert!(stage.timing.movements[&(stage.ann + 1)].is_empty());

    let walk = &own["walk"];
    let [ahead, aside, back] = WALK;
    assert_near(walk.speed, ahead, 1e-3);
    for (side, expected) in [
        (0.0, ahead),
        (90.0, aside),
        (-90.0, aside),
        (180.0, back),
        (45.0, (ahead / 2.0).hypot(aside / 2.0)),
    ] {
        assert_near(walk.speed_to(side), expected, 1e-3);
    }
    // One foot has to be a little ahead when she sets out, and stay on the floor. The left one is
    // there after a fifth of the circle, the right one half a circle later.
    let first = walk.first_step % 0.5;
    assert!((0.1..=0.25).contains(&first), "{}", walk.first_step);
    assert_near(own["wave"].seconds, WAVE_SECONDS, 1e-3);
    assert!(own["act_sit"].loops && !own["push"].loops);

    // In the first half the push goes ahead and becomes faster, then it goes to the left and turns.
    let push = &own["push"];
    assert_eq!((push.seconds, push.fades), (1.0, [f64::from(0.2_f32); 2]));
    let sounds = push.sounds.iter().map(|(at, name)| (*at, name.as_str()));
    let sounds: Vec<_> = sounds.collect();
    assert_eq!(sounds, [(0.25, "test.once"), (0.75, "test.late")]);
    assert_eq!(push.signals, [(0.5, 1), (1.0, 2)]);
    for (time, place, turn) in [
        (0.0, [0.0; 3], 0.0),
        (0.25, [PUSH_WAY[0][0] / 4.0, 0.0, 0.0], 0.0),
        (0.5, PUSH_WAY[0], PUSH_TURNS[0]),
        (0.75, [10.0, 5.0, 0.0], 45.0),
        (1.0, PUSH_WAY[1], PUSH_TURNS[1]),
        (2.0, PUSH_WAY[1], PUSH_TURNS[1]),
    ] {
        let there = push.along(time);
        assert!(
            there.translation.distance(place.into()) < 1e-3,
            "{time}: {there}"
        );
        let ahead = there.transform_vector3(DVec3::X);
        assert_near(ahead.y.atan2(ahead.x).to_degrees(), turn, 1e-3);
    }
    // One who can act is never cut from the picture while a part of the body is in it.
    let ball = std::cell::Cell::new(None);
    let thing = Placed {
        id: 1,
        entity: stage.ann,
        turn: DQuat::IDENTITY,
        origin: DVec3::ZERO,
        motion: DAffine3::IDENTITY,
        skin: None,
        since: 0.0,
        movement: None,
        idle_movement: None,
        told: Told::default(),
        stance: Some(Stance::default()),
        holds: None,
        hangs: None,
        limp: None,
        dials: Vec::new(),
    };
    stage
        .figures
        .frame([thing].into_iter(), 0.0, |center, radius| {
            ball.set(Some((center, radius)));
            true
        });
    let (center, radius) = ball.get().unwrap();
    // With the arm straight up, and sitting on the floor.
    for point in [vec3(0.0, 8.0, 40.0 + 15.0 + 20.0), vec3(0.0, 0.0, -20.0)] {
        assert!(center.distance(point) < radius, "{center} {radius}");
    }
}

#[test]
fn a_thing_can_hang_on_a_point_of_somebody() {
    let dir = temporary();
    actor().write(dir.path(), ACTOR);
    let mut stage = stage(&dir);
    let stance = Stance {
        looks: vec![looking(50.0, 10.0, 1.0)],
        ..Stance::default()
    };
    let (mouth, _) = stage.at(&stance, HEAD, MOUTH);
    let mouth = FEET.as_vec3() + Mat3::from_rotation_z(YAW.to_radians() as f32) * mouth;
    let ahead = Mat3::from_rotation_z(((YAW + 50.0) as f32).to_radians());
    let ann = stage.placed(&stance);
    // The logic finds the same place, but for the look, which it does not follow.
    let (own, _) = stage.at(&Stance::default(), HEAD, MOUTH);
    let own = FEET.as_vec3() + Mat3::from_rotation_z(YAW.to_radians() as f32) * own;
    let place = DAffine3::from_rotation_translation(ann.turn, FEET);
    let body = &stage.timing.bodies[&stage.ann];
    assert!(body.point("hand", place, 1.0, None).is_none());
    let found = body.point("mouth", place, 1.0, Some(&stance)).unwrap();
    assert!(found.translation.as_vec3().distance(own) < 1e-3, "{found}");
    // Bob stands for it. Where nobody has such a point, or is not there, the place of his own counts.
    for (id, point, is_there) in [(7, "mouth", true), (7, "hand", false), (9, "mouth", false)] {
        let bob = Placed {
            id: 8,
            entity: stage.ann + 1,
            origin: DVec3::X * 50.0,
            holds: None,
            hangs: Some((id, point)),
            limp: None,
            dials: Vec::new(),
            ..stage.placed(&Stance::default())
        };
        let things = [ann.clone(), bob];
        let frame = stage.figures.frame(things.into_iter(), 1.0, |_, _| true);
        let mut figures = frame.figures.iter();
        let is_ann = |figure: &&Figure| figure.instance.origin == FEET.as_vec3();
        let bob = figures.find(|figure| !is_ann(figure)).unwrap();
        let expected = if is_there { mouth } else { Vec3::X * 50.0 };
        let origin = bob.instance.origin;
        assert!(
            origin.distance(expected) < 1e-3,
            "{point}: {origin} {expected}"
        );
        if is_there {
            let along = (bob.instance.turn * Vec3::X).with_z(0.0).normalize();
            assert!(along.distance(ahead * Vec3::X) < 0.02, "{along}");
        }
    }
}

/// All directions of a sequence may name the same long movement, which costs nothing in the file.
#[test]
fn a_small_file_cannot_ask_for_endless_movements() {
    for (directions, is_shown_whole) in [(2, true), (3, false), (4000, false)] {
        let dir = temporary();
        let mut model = actor();
        let rig = model.rig.as_mut().unwrap();
        let arm = track(ARM, Turn::Long([0.1, 0.0, 0.0]), Place::None);
        // With the six bones of the actor three of them are more than what is allowed.
        rig.animations.push(AnimationFile {
            frames: 65_536,
            ..pose(vec![arm])
        });
        let number = rig.animations.len() as u16 - 1;
        let wave = rig
            .sequences
            .iter_mut()
            .find(|own| own.name.eq_ignore_ascii_case("wave"));
        *wave.unwrap() = SequenceFile {
            animations: vec![number; directions],
            range: [-180.0, 180.0],
            ..sequence("wave", "", 0, number)
        };
        model.write(dir.path(), ACTOR);
        let stage = stage(&dir);
        let refusals = stage.warnings.iter();
        let refusals = refusals.filter(|own| own.contains("too long together"));
        assert_eq!(refusals.count(), usize::from(!is_shown_whole));
        // The one in the middle is shown in any case.
        let pace = &stage.timing.movements[&stage.ann]["wave"];
        assert_eq!(pace.seconds, 65_535.0 / 30.0);
        assert_eq!(pace.sideways.len(), if is_shown_whole { 2 } else { 0 });
    }
}

#[test]
fn whoever_has_no_part_to_turn_and_no_role_stands_as_before() {
    let dir = temporary();
    let mut model = actor();
    model.rig.as_mut().unwrap().sequences.drain(2..6);
    model.write(dir.path(), PUPPET);
    let mut text = map();
    text.lumps[0].pop();
    let entity = format!("{{\n\"classname\" \"npc_citizen\"\n\"model\" \"{PUPPET}\"\n}}\n");
    text.lumps[0].extend(entity.into_bytes());
    text.lumps[0].push(0);
    write_file(
        &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
        text.encode(),
    );
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let map = game.open_map(MAP.as_ref()).unwrap();
    let models = Models::load(&game, &map);
    let timing = Timing::load(&game, &map, &models);
    assert!(timing.people.is_empty());
    let object = &models.objects[0];
    assert!(
        models.models[object.model]
            .as_ref()
            .unwrap()
            .motion
            .is_none()
    );
}

#[test]
fn random_damage_never_panics() {
    // The seed is fixed, so a failure repeats.
    let mut state = 0x6163_746f_7273_2121_u64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let dir = temporary();
    let whole = actor().mdl();
    let path = dir.path().join(GAME).join(ACTOR);
    // Everything after the bones: sequences, layers, points and movements.
    let first = 408 + 4 * 216;
    let (mut acting, mut changed) = (0, 0);
    for _ in 0..150 {
        let mut data = whole.clone();
        for _ in 0..=below(6) {
            let at = first + below(data.len() - first);
            data[at] = [0, 1, 0x7f, 0xff, below(256) as u8][below(5)];
        }
        write_file(&path, data);
        let mut stage = stage(&dir);
        changed += usize::from(stage.warnings.len() != 1);
        if !stage.timing.people.contains_key(&stage.ann) {
            continue;
        }
        acting += 1;
        for pace in stage.timing.movements[&stage.ann].values() {
            assert!(pace.seconds.is_finite() && pace.speed.is_finite());
            for time in [0.0, 0.3, 1.0, 2.0] {
                assert!(pace.along(time).is_finite() && pace.speed_to(time * 200.0).is_finite());
            }
        }
        let mut stance = look(120.0, 50.0);
        let names = ["wave", "nod", "push", "act_sit"].into_iter();
        stance.layers = names
            .map(|name| Show {
                name,
                time: 0.6,
                share: 0.7,
            })
            .collect();
        stance.walk = Some(Walk {
            name: "walk",
            circles: 7.7,
            share: 0.5,
            side: -130.0,
        });
        let matrices = stage.matrices(&stance);
        assert!(
            matrices
                .as_flattened()
                .as_flattened()
                .iter()
                .all(|v| v.is_finite())
        );
    }
    assert!(acting > 60 && changed > 20, "{acting} {changed}");
}

const BROW: u16 = 48;

/// Gives everybody a face: its head box shows a mouth that drops, a smile with two sides and lids.
fn write_face(dir: &TempDir, model: &ModelFile) {
    let control = |number| vec![(2, StepValue::Place(number))];
    // The second vertex, on the right side of the face, goes twice as far.
    let shift = |shapes, vertex, way: [f64; 3]| ShiftFile {
        shapes,
        edges: PLAIN,
        vertices: vec![
            (vertex, 255, [way, [0.0; 3]]),
            (vertex + 1, 0, [way.map(|v| 2.0 * v), [0.0; 3]]),
        ],
    };
    let face = FaceFile {
        controls: vec![
            ("blink", [0.0, 1.0]),
            ("jaw_drop", [0.0, 1.0]),
            ("right_smile", [0.0, 0.75]),
            ("left_smile", [0.0, 1.0]),
        ],
        shapes: vec!["lids", "mouth", "smile_right", "smile_left"],
        rules: (0..4).map(|number| (number, control(number))).collect(),
        shifts: vec![
            shift([0, 0], BROW, [1.0, 0.0, 0.0]),
            shift([1, 1], BROW + 2, [0.0, 1.0, 0.0]),
            shift([2, 3], BROW + 4, [0.0, 0.0, 1.0]),
        ],
        mouth: Some(1),
    };
    model.write(dir.path(), ACTOR);
    let file = face.add_to(model.mdl());
    write_file(&dir.path().join(GAME).join(ACTOR), file);
    let faces = [("a", "jaw_drop", 0.5), ("b", "jaw_drop", 1.0)];
    let place = dir.path().join(GAME).join("expressions/phonemes.txt");
    write_file(&place, visemes(&faces));
}

/// How far the lids, the mouth and the smile have moved their two vertices together, at a time of the
/// map.
fn shifted(stage: &mut Stage, stance: &Stance, now: f64) -> Option<[f32; 3]> {
    let ann = stage.placed(stance);
    let frame = stage.figures.frame([ann].into_iter(), now, |_, _| true);
    let face = frame.figures.into_iter().next().unwrap().face?;
    let (first, still) = &stage.faces[0];
    assert_eq!((face.first, face.vertices.len()), (*first, still.len()));
    let ways = face.vertices.iter().zip(still);
    let ways = ways.map(|(a, b)| Vec3::from(a.position) - Vec3::from(b.position));
    Some(ways.sum::<Vec3>().into())
}

/// Far from any blink of Ann.
fn calm(stage: &mut Stage) -> f64 {
    let times = (0..200).map(|n| f64::from(n) * 0.1);
    let stance = Stance::default();
    let mut calm = times.filter(|time| {
        [0.0, 0.3]
            .iter()
            .all(|later| shifted(stage, &stance, time + later).is_none())
    });
    calm.next().unwrap()
}

/// Scenario "Речь вблизи" of `openspec/changes/acting/specs/speech/spec.md`, and
/// `docs/behaviour/acting.md`, 6.3.
#[test]
fn a_mouth_moves_only_while_its_words_are_said() {
    let dir = temporary();
    write_face(&dir, &actor());
    let mut stage = stage(&dir);
    let now = calm(&mut stage);
    let phoneme = |code: u32, start, end| Phoneme {
        code,
        start,
        end,
        strength: 1.0,
    };
    let words = vec![phoneme(97, 1.0, 1.5), phoneme(98, 1.5, 2.0)];
    stage.figures.words[0].insert("ann.hello".into(), words);
    let mut mouth = |sound: &str, seconds: f64| {
        let stance = Stance {
            words: Some(Words {
                sound,
                seconds,
                length: 2.0,
            }),
            ..Stance::default()
        };
        shifted(&mut stage, &stance, now).map_or(0.0, |[_, mouth, _]| f64::from(mouth))
    };
    for (seconds, open) in [
        (0.0, 0.0),
        (0.97, 0.0),
        (1.0, 0.75),
        (1.25, 1.5),
        // One sound turns into the next one.
        (1.5, 2.25),
        (1.75, 3.0),
        (2.03, 0.0),
        (9.0, 0.0),
    ] {
        assert_near(mouth("ann.hello", seconds), open, 1e-3);
    }
    // With the sound off nothing tells what is said, only for how long. Fully open are three units.
    let open: Vec<_> = (0..200)
        .map(|n| mouth("ann.unknown", f64::from(n) * 0.01))
        .collect();
    let widest = open.iter().fold(0.0, |a, b| f64::max(a, *b));
    // Half of the sound `aa`, which opens it by a half.
    assert_near(widest, 0.5 * 0.5 * 3.0, 0.01);
    let shuts = open
        .windows(2)
        .filter(|pair| pair[0] > 0.2 && pair[1] <= 0.2);
    assert_eq!(shuts.count(), 8);
    assert_eq!(mouth("ann.unknown", 2.01), 0.0);
}

#[test]
fn a_scene_moves_single_controls_of_a_face_that_is_near() {
    let dir = temporary();
    write_face(&dir, &actor());
    let mut stage = stage(&dir);
    let now = calm(&mut stage);
    let face = |controls: &[(&'static str, f64)]| Stance {
        face: controls.to_vec(),
        ..Stance::default()
    };
    // A name without a side means both.
    let mut seen = |controls: &[(&'static str, f64)]| shifted(&mut stage, &face(controls), now);
    let near = |seen: Option<[f32; 3]>, expected: [f32; 3]| {
        let seen = Vec3::from(seen.unwrap());
        assert!(seen.distance(expected.into()) < 1e-3, "{seen} {expected:?}");
    };
    near(seen(&[("smile", 0.5)]), [0.0, 0.0, 1.5]);
    near(seen(&[("left_smile", 0.25)]), [0.0, 0.0, 0.25]);
    near(seen(&[("right_smile", 0.25)]), [0.0, 0.0, 0.5]);
    // All add up, and stop at the limits of the control.
    near(
        seen(&[("jaw_drop", 0.5), ("jaw_drop", 0.25)]),
        [0.0, 2.25, 0.0],
    );
    near(seen(&[("right_smile", 3.0)]), [0.0, 0.0, 1.5]);
    assert_eq!(seen(&[("unknown", 1.0), ("jaw_drop", -1.0)]), None);
    stage.figures.eyes = FEET.as_vec3() + vec3(600.0, 0.0, 0.0);
    assert_eq!(shifted(&mut stage, &face(&[("jaw_drop", 1.0)]), now), None);
}

#[test]
fn people_blink_now_and_then_by_themselves() {
    let dir = temporary();
    write_face(&dir, &actor());
    let mut stage = stage(&dir);
    let mut starts = Vec::new();
    let (mut most, mut shut) = (0.0_f32, 0);
    for step in 0..6000 {
        let lids = shifted(&mut stage, &Stance::default(), f64::from(step) * 0.01);
        let lids = lids.map_or(0.0, |[lids, ..]| lids / 3.0);
        if lids > 0.0 && shut == 0 {
            starts.push(f64::from(step) * 0.01);
        }
        shut = if lids > 0.0 { shut + 1 } else { 0 };
        assert!(shut <= 21);
        most = most.max(lids);
    }
    assert!(
        most > 0.9 && (10..=20).contains(&starts.len()),
        "{starts:?}"
    );
    let pauses = starts.windows(2).map(|pair| pair[1] - pair[0]);
    let pauses: Vec<_> = pauses.collect();
    assert!(
        pauses.iter().all(|pause| (2.9..6.1).contains(pause)),
        "{pauses:?}"
    );
    // Not like a clock.
    let longest = pauses.iter().fold(0.0_f64, |a, b| a.max(*b));
    assert!(
        pauses.iter().any(|pause| longest - pause > 0.5),
        "{pauses:?}"
    );
}

#[test]
fn nods_of_a_scene_are_added_to_the_look() {
    let dir = temporary();
    let mut stage = stage(&dir);
    let nod = |face: &[(&'static str, f64)], looks| Stance {
        face: face.to_vec(),
        looks,
        ..Stance::default()
    };
    let nods = [("head_updown", 6.0), ("head_rightleft", 10.0)];
    let [left, down] = stage.turn(&nod(&nods, Vec::new()), HEAD);
    assert_near(left.into(), 10.0, 0.5);
    assert_near(down.into(), 6.0, 0.5);
    let [left, down] = stage.turn(&nod(&nods, vec![looking(20.0, 5.0, 1.0)]), HEAD);
    assert_near(left.into(), 30.0, 0.5);
    assert_near(down.into(), 11.0, 0.5);
    // Two at once, and still no farther than one can.
    let nods = [25.0, 25.0].map(|value| ("head_rightleft", value));
    let [left, _] = stage.turn(&nod(&nods, Vec::new()), HEAD);
    assert_near(left.into(), 30.0, 0.5);
}

/// `docs/formats/materials.md`, 10.8: as much as the lips are open, and never quite dark.
#[test]
fn light_falls_into_an_open_mouth() {
    let dir = temporary();
    write_face(&dir, &actor());
    let mut stage = stage(&dir);
    let mut mouth = |open: f64, eyes: Vec3| {
        let stance = Stance {
            face: vec![("jaw_drop", open)],
            ..Stance::default()
        };
        stage.figures.eyes = eyes;
        stage.figures_of(&stance)[0].mouth
    };
    let near = FEET.as_vec3();
    assert_eq!(
        [0.0, 0.05, 0.5, 1.0].map(|open| mouth(open, near)),
        [0.1, 0.1, 0.5, 1.0]
    );
    // Nobody looks into the mouth of somebody far away.
    assert_eq!(mouth(1.0, near + vec3(600.0, 0.0, 0.0)), 0.1);
    // Without a face: somebody who could act, and a thing.
    let dir = temporary();
    actor().write(dir.path(), ACTOR);
    let mut stage = self::stage(&dir);
    for (stance, expected) in [(Some(Stance::default()), 0.1), (None, 1.0)] {
        let thing = Placed {
            stance,
            ..stage.placed(&Stance::default())
        };
        let frame = stage.figures.frame([thing].into_iter(), 1.0, |_, _| true);
        assert_eq!(frame.figures[0].mouth, expected);
    }
}

#[test]
fn each_skin_has_a_face_of_its_own() {
    let dir = temporary();
    let mut model = actor();
    model.skins = vec![vec![0], vec![0]];
    write_face(&dir, &model);
    let mut stage = stage_with(&dir, "\"skin\" \"1\"\n");
    let stance = Stance {
        face: vec![("jaw_drop", 1.0)],
        ..Stance::default()
    };
    let ann = stage.placed(&stance);
    let bob = Placed {
        id: 8,
        entity: ann.entity + 1,
        ..ann.clone()
    };
    let frame = stage
        .figures
        .frame([ann, bob].into_iter(), 1.0, |_, _| true);
    let seen = frame.figures.iter().map(|figure| {
        let face = figure.face.as_ref().unwrap();
        (figure.look.1, face.first)
    });
    let places: Vec<_> = stage.faces.iter().map(|face| face.0).collect();
    assert_eq!(seen.collect::<Vec<_>>(), [(0, places[0]), (1, places[1])]);
}

/// Somebody whose face the engine does not understand still acts.
#[test]
fn a_face_that_is_refused_costs_only_itself() {
    let dir = temporary();
    let face = FaceFile {
        controls: vec![("jaw_drop", [0.0, 1.0])],
        shapes: vec!["mouth"],
        rules: vec![(0, vec![(9, StepValue::Place(0))])],
        shifts: Vec::new(),
        mouth: None,
    };
    write_file(
        &dir.path().join(GAME).join(ACTOR),
        face.add_to(actor().mdl()),
    );
    let mut stage = stage(&dir);
    assert!(
        stage
            .warnings
            .iter()
            .any(|line| line.contains("its face stays still"))
    );
    let stance = Stance {
        face: vec![("jaw_drop", 1.0)],
        ..Stance::default()
    };
    assert_eq!(shifted(&mut stage, &stance, 1.0), None);
    assert_near(stage.turn(&look(20.0, 0.0), HEAD)[0].into(), 20.0, 0.5);
}
