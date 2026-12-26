//! Faces of models and what they say: `docs/formats/animation.md`, 4.10, and
//! `docs/behaviour/acting.md`, 6.3.

use headwater_formats::model::{Face, Mdl, Shape, Shift, Vvd};
use headwater_formats::sound::{Phoneme, Sound, Visemes};
use headwater_test_game::WavFile;
use headwater_test_game::actor::actor;
use headwater_test_game::face::StepValue::{Number, Place};
use headwater_test_game::face::{FaceFile, PLAIN, ShiftFile, said, visemes};

const NUMBER: usize = 1;
const CONTROL: usize = 2;
const SHAPE: usize = 3;
const ADD: usize = 4;
const SUBTRACT: usize = 5;
const MULTIPLY: usize = 6;
const DIVIDE: usize = 7;
const NEGATE: usize = 8;
const NOTHING: usize = 10;
const LARGER: usize = 13;
const SMALLER: usize = 14;

fn face() -> FaceFile {
    let nothing = Place(0);
    FaceFile {
        controls: vec![("Jaw_Drop", [0.0, 1.0]), ("smile", [-1.0, 2.0])],
        shapes: vec![
            "AU26",
            "late",
            "ratio",
            "upper_right",
            "upper_right_lowerer",
        ],
        rules: vec![
            // jaw × (1 - 0.5 × smile)
            (
                0,
                vec![
                    (CONTROL, Place(0)),
                    (NUMBER, Number(1.0)),
                    (NUMBER, Number(0.5)),
                    (CONTROL, Place(1)),
                    (MULTIPLY, nothing),
                    (SUBTRACT, nothing),
                    (MULTIPLY, nothing),
                ],
            ),
            // The first is known, the one of the last rule not yet: AU26 + 0 + 0.25
            (
                2,
                vec![
                    (SHAPE, Place(0)),
                    (SHAPE, Place(4)),
                    (ADD, nothing),
                    (NUMBER, Number(0.25)),
                    (ADD, nothing),
                ],
            ),
            // jaw / smile + 0.25
            (
                4,
                vec![
                    (CONTROL, Place(0)),
                    (CONTROL, Place(1)),
                    (DIVIDE, nothing),
                    (NUMBER, Number(0.25)),
                    (ADD, nothing),
                ],
            ),
        ],
        shifts: Vec::new(),
        mouth: Some(4),
    }
}

fn read(face: &FaceFile) -> Result<Option<Face>, String> {
    Face::read(&face.add_to(actor().mdl()))
}

#[test]
fn controls_become_shapes_by_the_rules_of_the_file() {
    let read = read(&face()).unwrap().unwrap();
    assert_eq!(read.controls[0].name, b"jaw_drop");
    assert_eq!(read.controls[1].limits, [-1.0, 2.0]);
    assert_eq!(read.shapes[0], b"au26");
    assert_eq!(
        read.shares(&[0.8, 0.5]),
        [0.8 * 0.75, 0.0, 0.8 * 0.75 + 0.25, 0.0, 1.85]
    );
    // Nothing can be divided by 0. The rest of the rule counts.
    assert_eq!(read.shares(&[1.0, 0.0])[4], 0.25);
    assert_eq!(Face::read(&actor().mdl()), Ok(None));
    assert_eq!(Face::read(b"IDST"), Ok(None));
}

/// Those of Alyx and of the vortigaunts. What belongs to such a step means nothing.
#[test]
fn steps_that_only_three_models_have_are_followed() {
    let garbage = Place(0x7fff_ffff);
    let rule = |steps: Vec<_>, jaw: f32| {
        let mut face = face();
        face.controls[0].1 = [-2.0, 2.0];
        face.rules[0].1 = steps;
        read(&face).unwrap().unwrap().shares(&[jaw, 0.0])[0]
    };
    let one = |kind| vec![(CONTROL, Place(0)), (kind, garbage)];
    assert_eq!(
        [rule(one(NEGATE), 0.5), rule(one(NOTHING), 0.5)],
        [-0.5, 0.5]
    );
    // The chin goes on up to 1, and never below 0.
    let two = |kind, limit| {
        vec![
            (CONTROL, Place(0)),
            (NUMBER, Number(limit)),
            (kind, garbage),
        ]
    };
    let smaller = [0.25, 1.75].map(|jaw| rule(two(SMALLER, 1.0), jaw));
    let larger = [0.25, -1.75].map(|jaw| rule(two(LARGER, 0.0), jaw));
    assert_eq!((smaller, larger), ([0.25, 1.0], [0.25, 0.0]));
}

#[test]
fn a_model_tells_which_shape_opens_its_lips() {
    let mouth = |mouth| {
        let read = read(&FaceFile { mouth, ..face() });
        read.unwrap().unwrap().mouth
    };
    assert_eq!([Some(4), Some(5), None].map(mouth), [Some(4), None, None]);
}

#[test]
fn a_face_that_is_not_understood_is_refused_as_a_whole() {
    let nothing = Place(0);
    let refused = |steps: Vec<_>| {
        let mut face = face();
        face.rules[1].1 = steps;
        read(&face).unwrap_err()
    };
    for kind in [0, 9, 11, 12, 15] {
        let steps = vec![(CONTROL, Place(0)), (kind, nothing)];
        assert!(refused(steps).contains(&format!("kind {kind} ")));
    }
    for steps in [
        vec![],
        vec![(ADD, nothing)],
        vec![(NEGATE, nothing)],
        vec![(CONTROL, Place(0)), (ADD, nothing)],
        vec![(CONTROL, Place(0)), (CONTROL, Place(0))],
    ] {
        assert!(refused(steps).contains("does not lead to one number"));
    }
    for (kind, place) in [(CONTROL, 2), (SHAPE, 5), (CONTROL, usize::MAX)] {
        assert!(refused(vec![(kind, Place(place))]).contains("refers to number"));
    }
    let mut wrong = face();
    wrong.rules[0].0 = 5;
    assert!(read(&wrong).unwrap_err().contains("refers to number 5"));
    let mut wrong = face();
    wrong.controls[0].1 = [1.0, 0.0];
    assert!(read(&wrong).unwrap_err().contains("limits"));
}

fn shift(shapes: [usize; 2], edges: [f64; 4], vertices: &[u16]) -> ShiftFile {
    let ways = [[0.5, -0.25, 1.5], [0.0, 0.0, -1.0]];
    let vertices = vertices.iter().map(|vertex| (*vertex, 51, ways));
    ShiftFile {
        shapes,
        edges,
        vertices: vertices.collect(),
    }
}

fn shape(face: &FaceFile) -> (Mdl, Shape) {
    let model = actor();
    let mdl = Mdl::read(&face.add_to(model.mdl())).unwrap();
    let vvd = Vvd::read(&model.vvd()).unwrap();
    let shape = Shape::read(&mdl, &vvd, &model.vtx(), 0).unwrap();
    (mdl, shape)
}

#[test]
fn shifts_know_their_vertices_and_how_much_of_them_there_is() {
    let mut face = face();
    face.shifts = vec![
        shift([0, 2], PLAIN, &[3, 50]),
        shift([2, 0], [0.0, 0.5, 0.75, 1.0], &[7]),
    ];
    let (mdl, shape) = shape(&face);
    assert!(mdl.warnings.is_empty());
    // They point to the same places as the numbers in the mesh.
    let corners = Vvd::read(&actor().vvd()).unwrap().vertices;
    let [plain, hill] = &shape.shifts[..] else {
        panic!("{:?}", shape.shifts);
    };
    let places = plain
        .vertices
        .iter()
        .map(|v| shape.vertices[v.vertex as usize]);
    let places: Vec<_> = places.map(|vertex| vertex.position).collect();
    assert_eq!(places, [corners[3].position, corners[50].position]);
    assert_eq!(plain.shapes, [0, 2]);
    let vertex = plain.vertices[0];
    assert_eq!(
        (vertex.place, vertex.normal),
        ([0.5, -0.25, 1.5], [0.0, 0.0, -1.0])
    );
    assert!((vertex.left - 0.2).abs() < 1e-6);
    // Without another shape both sides have the same.
    assert_eq!(hill.shapes, [2, 2]);

    let sides = |shift: &Shift, share: f32| shift.sides(&[0.25, 0.0, share])[1];
    let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-6, "{a} {b}");
    near(plain.sides(&[0.25, 0.0, 0.75])[0], 0.25);
    for (share, plain_one, hill_one) in [
        (-1.0, 0.0, 0.0),
        (0.25, 0.25, 0.5),
        (0.6, 0.6, 1.0),
        (0.9, 0.9, 0.4),
        (1.0, 1.0, 0.0),
        (3.0, 1.0, 0.0),
    ] {
        near(sides(plain, share), plain_one);
        near(sides(hill, share), hill_one);
    }
}

#[test]
fn of_the_lids_only_what_shuts_the_eye_is_used() {
    let mut face = face();
    let lowered = [-11.0, -10.0, -0.3, 0.2];
    let raised = [0.2, 0.3, 10.0, 11.0];
    face.shifts = vec![
        shift([3, 3], lowered, &[1]),
        shift([3, 3], raised, &[2]),
        shift([1, 1], PLAIN, &[3]),
        shift([0, 0], PLAIN, &[4]),
    ];
    let (_, shape) = shape(&face);
    let usable = read(&face).unwrap().unwrap().usable(shape.shifts);
    let shapes: Vec<_> = usable.iter().map(|shift| shift.shapes).collect();
    assert_eq!(shapes, [[4, 4], [0, 0]]);
    // As much as the shape says by which the lid is lowered.
    assert_eq!(usable[0].sides(&[0.0, 0.0, 0.0, 0.0, 0.75]), [0.75; 2]);
}

#[test]
fn damaged_shifts_cost_only_themselves() {
    let mut face = face();
    face.shifts = vec![shift([0, 0], [0.0, 2.0, 1.0, 3.0], &[1])];
    let (mdl, whole) = shape(&face);
    assert!(
        mdl.warnings
            .iter()
            .any(|line| line.contains("does not move"))
    );
    assert!(whole.shifts.is_empty() && !whole.vertices.is_empty());
    // One that the mesh does not have is not there.
    face.shifts = vec![shift([0, 0], PLAIN, &[1, 60_000])];
    assert_eq!(shape(&face).1.shifts[0].vertices.len(), 1);
}

/// A small file could ask for any amount of memory that way.
#[test]
fn shapes_that_share_their_vertices_are_refused() {
    let mut face = face();
    face.shifts = vec![shift([0, 0], PLAIN, &[]); 200];
    face.shifts[0] = shift([0, 0], PLAIN, &[7; 200]);
    let mut file = face.add_to(actor().mdl());
    let is_stiff = |file: &[u8]| {
        let warnings = Mdl::read(file).unwrap().warnings;
        warnings.iter().any(|line| line.contains("does not move"))
    };
    assert!(!is_stiff(&file));

    let number =
        |file: &[u8], at: usize| i32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let part = number(&file, 236);
    let variant = part + number(&file, part + 12);
    let mesh = variant + number(&file, variant + 76);
    let first = mesh + number(&file, mesh + 20);
    let vertices = first + number(&file, first + 24);
    for shape in (first..).step_by(60).take(200) {
        file[shape + 20..][..4].copy_from_slice(&200_i32.to_le_bytes());
        file[shape + 24..][..4].copy_from_slice(&((vertices - shape) as i32).to_le_bytes());
    }
    assert!(is_stiff(&file));
}

#[test]
fn random_damage_never_panics() {
    let mut face = face();
    face.shifts = vec![shift([0, 2], PLAIN, &[3, 50]), shift([3, 3], PLAIN, &[7])];
    let whole = face.add_to(actor().mdl());
    let start = actor().mdl().len();
    let mut state = 1_u32;
    let mut random = |limit: usize| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as usize % limit
    };
    let (mut good, mut bad) = (0, 0);
    for _ in 0..4000 {
        let mut data = whole.clone();
        for _ in 0..1 + random(3) {
            let place = if random(4) == 0 {
                260 + random(24)
            } else {
                start + random(whole.len() - start)
            };
            data[place] = [0, 1, 0x7f, 0xff, random(256) as u8][random(5)];
        }
        let _ = Mdl::read(&data);
        match Face::read(&data) {
            Ok(Some(face)) => {
                let shares = face.shares(&vec![0.5; face.controls.len()]);
                assert!(shares.iter().all(|share| share.is_finite()));
                good += 1;
            }
            Ok(None) => {}
            Err(_) => bad += 1,
        }
    }
    assert!(good > 500 && bad > 500, "{good} {bad}");
}

#[test]
fn a_recording_tells_when_which_sound_is_said() {
    let mut file = WavFile::new(1, vec![0; 10]);
    let read = |file: &WavFile| {
        let (sound, warnings) = Sound::read(file.encode()).unwrap();
        assert!(warnings.is_empty());
        sound.words
    };
    assert_eq!(read(&file), []);
    file.said = Some(said(&[(98, 0.128, 0.256), (652, 0.25, 0.5)]) + "7 x 0.5 0.4 1\n8 y 1 nan 1");
    let phoneme = |code, start, end| Phoneme {
        code,
        start,
        end,
        strength: 1.0,
    };
    assert_eq!(
        read(&file),
        [phoneme(98, 0.128, 0.256), phoneme(652, 0.25, 0.5)]
    );
}

#[test]
fn faces_of_sounds_are_found_by_their_sign() {
    let text = visemes(&[("b", "Jaw_Drop", 0.2), ("0x028c", "presser", 2.0)]);
    // The second number is a weight.
    let text = text.replace("0.200 1.000", "0.200 0.500");
    let read = Visemes::read(text.as_bytes()).unwrap();
    assert_eq!(read.faces[&98], [("jaw_drop".to_owned(), 0.1)]);
    assert_eq!(read.faces[&0x28c], [("presser".to_owned(), 2.0)]);
    assert_eq!((read.faces.len(), read.open), (2, None));
    let read = Visemes::read(visemes(&[("b", "x", 1.0), ("a", "y", 1.0)]).as_bytes());
    assert_eq!(read.unwrap().open, Some(97));
    assert!(Visemes::read(b"$keys a b\n").is_err());
    assert!(Visemes::read(b"$keys a\n\"x\" \"0xzz\" 1 1 \"\"").is_err());
    assert!(Visemes::read(b"$keys a\n\"x\" \"x\" 1 one \"\"").is_err());
}
