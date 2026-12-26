//! Props and people that can move: which are there, how they stand, what moves and what is solid.
//! Scenarios of `openspec/changes/living-map/specs/map-objects/spec.md`, as far as they need no
//! picture.

use std::cell::RefCell;

use glam::{DAffine3, DVec3, Vec3, vec3};
use headwater_files::Game;
use headwater_game::Game as Logic;
use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_test_game::actor::{ACTOR, MOUTH_ABOVE_FEET};
use headwater_test_game::rig::{
    ARM, BoneFile, FALL_SECONDS, FALL_SPEED, PUPPET, PUPPET_MOVES, SequenceFile, TORSO,
    WAVE_SECONDS, puppet, puppet_moves,
};
use headwater_test_game::{
    CRATE, GAME, LampFile, MAP, MeshFile, ModelFile, SKY_CAMERA, TempDir, crate_model, lamps, map,
    static_props, temporary, write_file,
};
use headwater_world::Matrix;
use headwater_world::air::Paint;
use headwater_world::figures::{Figure, Figures, Placed, Told};
use headwater_world::geometry::Geometry;
use headwater_world::items::PATTERN;
use headwater_world::limp::Limp;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::objects::Counts;
use headwater_world::props::{PropSurface, Props};
use headwater_world::solid::Solids;
use headwater_world::timing::Timing;

const ENTITIES: usize = 0;
const WORLDLIGHTS: usize = 15;

struct Loaded {
    models: Models,
    materials: Materials,
    props: Props,
    /// What the logic of the map makes of the entities.
    logic: Logic,
    figures: RefCell<Figures<'static>>,
    /// Not known to `logic` yet.
    timing: Timing,
    /// The pieces of the bodies of all models, where the map puts them.
    bodies: Vec<Vec<DVec3>>,
    warnings: Vec<String>,
}

/// One material of a thing in its place.
struct Drawn<'a> {
    surface: &'a PropSurface,
    figure: usize,
    frame: &'a [Figure],
}

/// The test map with these entities, one lamp and no other models. Each entity is a list of keys
/// and values.
fn load_from(dir: &TempDir, entities: &[&[(&str, &str)]]) -> Loaded {
    let mut file = map();
    file.static_props = static_props(&[]);
    file.lumps[WORLDLIGHTS] = lamps(&[LampFile::new([200.0, 145.0, 50.0], [1.0; 3])]);
    let text = &mut file.lumps[ENTITIES];
    text.pop();
    for entity in entities {
        let pairs = entity
            .iter()
            .map(|(key, value)| format!("\"{key}\" \"{value}\"\n"));
        text.extend(format!("{{\n{}}}\n", pairs.collect::<String>()).into_bytes());
    }
    text.push(0);
    write_file(
        &dir.path().join(format!("{GAME}/maps/{MAP}.bsp")),
        file.encode(),
    );
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let map: std::rc::Rc<_> = game.open_map(MAP.as_ref()).unwrap().into();
    let models = Models::load(&game, &map);
    let materials = Materials::load(&game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    let solids = Solids::new(&map, &models);
    let is_model = |entity: usize| map.entities[entity].model.is_none();
    let shapes = solids
        .entities
        .iter()
        .filter(|shape| is_model(shape.entity));
    let bodies = shapes.flat_map(|shape| {
        let place = |corner: &DVec3| shape.place.transform_point3(*corner);
        let pieces = shape.pieces.iter();
        pieces.map(move |piece| piece.iter().map(place).collect())
    });
    let bodies = bodies.collect();
    let warnings = models.warnings.iter().chain(&solids.warnings).cloned();
    let warnings = warnings.collect();
    // Small, and there is one for each test.
    let timing = Timing::load(&game, &map, &models);
    let living_map: &'static _ = Box::leak(Box::new(map.clone()));
    let figures = Figures::new(living_map, Models::load(&game, &map), &geometry);
    Loaded {
        logic: Logic::new(map, solids, true),
        figures: figures.into(),
        timing,
        bodies,
        warnings,
        models,
        materials,
        props: geometry.props,
    }
}

fn load(entities: &[&[(&str, &str)]]) -> Loaded {
    load_from(&temporary(), entities)
}

type Extent = [Vec3; 2];

fn extent(points: impl Iterator<Item = Vec3>) -> Extent {
    points.fold([Vec3::INFINITY, Vec3::NEG_INFINITY], |[min, max], point| {
        [min.min(point), max.max(point)]
    })
}

#[track_caller]
fn assert_extent(seen: Extent, expected: Extent) {
    let is_near = |n: usize| (seen[n] - expected[n]).abs().max_element() < 0.02;
    assert!(is_near(0) && is_near(1), "{seen:?} is not {expected:?}");
}

/// A box of the test game that is only moved.
fn moved([min, max]: [[f64; 3]; 2], by: Vec3) -> Extent {
    [min, max].map(|corner| Vec3::from(corner.map(|value| value as f32)) + by)
}

const HIPS: Vec3 = vec3(0.0, 0.0, 20.0);
const SHOULDER: Vec3 = vec3(0.0, 4.0, 30.0);
/// The arm of someone who stands calmly: down from the shoulder.
const HANGING: Extent = [vec3(-2.0, 2.0, 10.0), vec3(2.0, 6.0, 30.0)];
/// The sleeve then: turned half as far as the arm.
const HALF_DOWN: Extent = [vec3(-3.0, 1.8787, 25.0503), vec3(3.0, 8.9497, 32.1213)];

impl Loaded {
    /// Everything that is there at the start of the map, after so many seconds.
    fn frame(&self, seconds: f64) -> Vec<Figure> {
        self.frame_seen(seconds, |_, _| true)
    }

    fn frame_seen(&self, seconds: f64, is_seen: impl Fn(Vec3, f32) -> bool) -> Vec<Figure> {
        let mut figures = self.figures.borrow_mut();
        figures
            .frame(self.logic.placed(1.0), seconds, is_seen)
            .figures
    }

    fn drawn<'a>(&'a self, frame: &'a [Figure]) -> Vec<Drawn<'a>> {
        let surfaces = frame.iter().enumerate().flat_map(|(figure, own)| {
            let surfaces = &self.props.surfaces[self.props.looks[&own.look].clone()];
            surfaces.iter().map(move |surface| Drawn {
                surface,
                figure,
                frame,
            })
        });
        surfaces.collect()
    }

    /// Boxes with 24 corners each, where they are in the map.
    fn boxes(&self, drawn: &Drawn) -> Vec<Extent> {
        let surface = drawn.surface;
        let figure = &drawn.frame[drawn.figure];
        assert_eq!(surface.is_moving, figure.pose.is_some());
        let indices = &self.props.indices[surface.indices.clone()];
        let corners = indices.iter().map(|n| {
            let number = surface.first_vertex + *n as usize;
            let Some(matrices) = &figure.pose else {
                let vertex = &self.props.vertices[number];
                let instance = &figure.instance;
                return instance.turn * Vec3::from(vertex.position) + instance.origin;
            };
            let vertex = &self.props.moving_vertices[number];
            let bones = vertex.binding.bones.iter().zip(vertex.binding.shares);
            let places = bones.map(|(bone, share)| {
                let at = |row: [f32; 4]| Vec3::from(vertex.position).extend(1.0).dot(row.into());
                Vec3::from(matrices[usize::from(*bone)].map(at)) * share
            });
            places.sum()
        });
        let corners: Vec<Vec3> = corners.collect();
        corners
            .chunks(36)
            .map(|all| extent(all.iter().copied()))
            .collect()
    }

    /// The boxes of the first material of the only thing, after so many seconds.
    fn boxes_at(&self, seconds: f64) -> Vec<Extent> {
        let frame = self.frame(seconds);
        self.boxes(&self.drawn(&frame)[0])
    }

    /// How many things in this frame follow bones.
    fn moving(&self) -> usize {
        let frame = self.frame(0.0);
        frame.iter().filter(|figure| figure.pose.is_some()).count()
    }
}

const PLACE: (&str, &str) = ("origin", "100 50 0");
const AT: Vec3 = vec3(100.0, 50.0, 0.0);

/// Scenario "Вокзал с людьми": whole, in a calm pose, with their skin and parts.
#[test]
fn people_stand_calmly_and_props_show_their_first_sequence() {
    let loaded = load(&[
        &[("classname", "prop_dynamic"), ("model", PUPPET), PLACE],
        &[
            ("classname", "NPC_Someone"),
            ("model", "Models\\Lantern/PUPPET.mdl"),
            PLACE,
            ("skin", "1"),
        ],
    ]);
    assert_eq!(loaded.warnings, [""; 0]);
    let frame = loaded.frame(0.0);
    let [prop, person] = &loaded.drawn(&frame)[..] else {
        panic!("{:?}", loaded.props.surfaces);
    };
    // The files have the vertices turned by a quarter and the arm to the front.
    let [torso, arm, sleeve] = loaded.boxes(prop)[..] else {
        panic!("three boxes");
    };
    assert_extent(torso, moved(TORSO, AT + HIPS));
    assert_extent(arm, moved(ARM, AT + SHOULDER));
    assert_extent(
        sleeve,
        [vec3(-3.0, 0.0, -3.0), vec3(3.0, 4.0, 3.0)].map(|p| p + AT + SHOULDER),
    );

    // The pose comes from another file, whose bones have other numbers. Before it come one that
    // only adds to a pose and one that asks never to be chosen.
    let [torso, arm, sleeve] = loaded.boxes(person)[..] else {
        panic!("three boxes");
    };
    assert_extent(torso, moved(TORSO, AT + HIPS));
    assert_extent(arm, HANGING.map(|corner| corner + AT));
    assert_extent(sleeve, HALF_DOWN.map(|corner| corner + AT));

    let name = |drawn: &Drawn| {
        loaded.materials.materials[drawn.surface.material]
            .name
            .to_lowercase()
    };
    assert!(name(prop).ends_with("/crate.vmt") && name(person).ends_with("/crate_painted.vmt"));
    // Light and distance are those of the pose and not of what the file says.
    let center = frame[person.figure].instance.center;
    assert!(center.distance(AT + vec3(0.0, 2.4, 20.0)) < 1.0, "{center}");
    assert_eq!(loaded.moving(), 0);
}

/// For these classes maps name no model. The one that each of them has is not in the test game, so it is missed.
#[test]
fn classes_without_a_model_in_the_map_have_their_own() {
    for (class, file) in [
        ("npc_rollermine", "roller.mdl"),
        ("combine_mine", "combine_mine01.mdl"),
    ] {
        let warnings = load(&[&[("classname", class), PLACE]]).warnings;
        assert!(
            warnings.iter().any(|own| own.contains(file)),
            "{warnings:?}"
        );
    }
}

#[test]
fn normals_turn_with_their_bones() {
    let loaded = load(&[&[("classname", "npc_someone"), ("model", PUPPET)]]);
    let surface = &loaded.props.surfaces[0];
    let mut seen = 0;
    for triangle in loaded.props.indices[surface.indices.clone()]
        .as_chunks::<3>()
        .0
    {
        let [a, b, c] = triangle.map(|n| loaded.props.vertices[surface.first_vertex + n as usize]);
        let [p, q, r] = [a, b, c].map(|vertex| Vec3::from(vertex.position));
        let outward = (r - p).cross(q - p).normalize();
        for vertex in [a, b, c] {
            assert!(outward.dot(vertex.normal.into()) > 0.999, "{vertex:?}");
            seen += 1;
        }
    }
    assert_eq!(seen, 3 * 36);
}

#[test]
fn keys_choose_the_body_and_a_turned_place() {
    let thick = |by| [vec3(-12.0, -4.0, 0.0), vec3(12.0, 4.0, 40.0)].map(|corner| corner + by);
    for (class, key) in [
        ("prop_dynamic", "SetBodyGroup"),
        ("prop_door_rotating", "hardware"),
        ("monster_generic", "body"),
    ] {
        // The first hat and the thick body.
        let loaded = load(&[&[
            ("classname", class),
            ("model", PUPPET),
            (key, "4"),
            ("skin", "7"),
        ]]);
        let frame = loaded.frame(0.0);
        let drawn = loaded.drawn(&frame);
        let boxes: Vec<_> = drawn.iter().map(|s| loaded.boxes(s)[0]).collect();
        assert_eq!(boxes.len(), 2, "{class}");
        assert_extent(boxes[0], [vec3(-3.0, -3.0, 40.0), vec3(3.0, 3.0, 50.0)]);
        assert_extent(boxes[1], thick(Vec3::ZERO));
        let [warning] = &loaded.models.warnings[..] else {
            panic!("{:?}", loaded.models.warnings);
        };
        assert!(warning.contains("no skin 7 among 2"), "{warning}");
    }
    let turned = [
        ("classname", "prop_dynamic"),
        ("model", PUPPET),
        PLACE,
        ("angles", "0 90 0"),
        ("SetBodyGroup", "3"),
    ];
    let loaded = load(&[&turned]);
    let seen = loaded.boxes_at(0.0)[0];
    assert_extent(
        seen,
        [vec3(-4.0, -12.0, 0.0), vec3(4.0, 12.0, 40.0)].map(|corner| corner + AT),
    );
}

/// Scenarios "Модель не указана", "Выключенный предмет" and people that the map makes later.
#[test]
fn what_is_not_there_at_the_start_is_not_shown_but_counted() {
    let dir = temporary();
    let mut crow = puppet();
    crow.checksum = 7;
    crow.write(dir.path(), "models/crow.mdl");
    let class = |class| ("classname", class);
    let model = ("model", CRATE);
    let loaded = load_from(
        &dir,
        &[
            &[class("prop_dynamic"), model],
            &[class("prop_dynamic"), model, ("StartDisabled", "1")],
            &[class("prop_dynamic"), model, ("StartDisabled", "0")],
            &[class("prop_physics"), model, ("rendermode", "10")],
            &[class("prop_physics"), model, ("targetname", "Thrown")],
            &[class("point_template"), ("Template02", "thrown")],
            &[
                class("npc_citizen"),
                ("model", PUPPET),
                ("targetname", "guest"),
                ("spawnflags", "2048"),
            ],
            &[class("npc_template_maker"), ("TemplateName", "GUEST")],
            // The engine has a table of what they look like, but not for all.
            &[class("npc_crow")],
            &[class("npc_unheard_of")],
            &[class("npc_unheard_of")],
            // Not things, and a part of the map itself.
            &[class("npc_bullseye")],
            &[class("env_particlescript"), model],
            &[class("npc_heli_nobomb"), ("model", "*1")],
        ],
    );
    let counts = |shown, hidden, later, skipped| Counts {
        shown,
        hidden,
        later,
        skipped,
    };
    let seen: Vec<_> = loaded
        .models
        .object_counts
        .iter()
        .map(|(c, n)| (&c[..], *n))
        .collect();
    assert_eq!(
        seen,
        [
            ("npc_citizen", counts(0, 0, 1, 0)),
            ("npc_crow", counts(1, 0, 0, 0)),
            ("npc_unheard_of", counts(0, 0, 0, 2)),
            ("prop_dynamic", counts(2, 1, 0, 0)),
            ("prop_physics", counts(0, 1, 1, 0)),
        ]
    );
    let [warning] = &loaded.models.warnings[..] else {
        panic!("one line for both: {:?}", loaded.models.warnings);
    };
    assert!(
        warning.starts_with("npc_unheard_of is not shown"),
        "{warning}"
    );
    // Two crates and the crow. Loaded are also those that a signal or a maker can bring.
    assert_eq!(loaded.frame(0.0).len(), 3);
    assert_eq!(loaded.models.objects.len(), 3 + 1 + 1 + 1);
    // Four crates, and the hips and the arm of the crow and of the guest.
    assert_eq!(loaded.bodies.len(), 4 + 2 + 2);
}

#[test]
fn things_that_are_alike_share_their_vertices_and_others_do_not() {
    let someone = |class| [("classname", class), ("model", PUPPET)];
    let loaded = load(&[
        &someone("npc_a"),
        &someone("npc_b"),
        &someone("prop_dynamic"),
        &[("classname", "prop_physics"), ("model", CRATE)],
        &[("classname", "prop_dynamic"), ("model", CRATE), PLACE],
    ]);
    let frame = loaded.frame(0.0);
    let looks = frame.chunk_by(|a, b| a.look == b.look);
    let mut counts: Vec<_> = looks.map(<[_]>::len).collect();
    counts.sort_unstable();
    assert_eq!(loaded.props.surfaces.len(), 3);
    assert_eq!(counts, [1, 2, 2]);
    assert_eq!(loaded.props.vertices.len(), 24 * (3 + 3 + 1));
}

fn wave() -> Loaded {
    load(&[&[
        ("classname", "prop_dynamic"),
        ("model", PUPPET),
        PLACE,
        ("DefaultAnim", "Wave"),
    ]])
}

/// How high the arm of a waving puppet is, from -90 degrees to 0.
fn angle(loaded: &Loaded, seconds: f64) -> f64 {
    let frame = loaded.frame(seconds);
    // The arm has turned the front of its bone, which is y in the file and x in the matrix.
    let arm: Matrix = frame[0].pose.as_ref().unwrap()[1];
    let place = |at: Vec3| Vec3::from(arm.map(|row| at.extend(1.0).dot(row.into())));
    // In the file the hips are turned by a quarter, so the shoulder is at x = -4.
    let shoulder = place(vec3(-4.0, 0.0, 30.0));
    assert!(shoulder.distance(AT + SHOULDER) < 1e-2, "{shoulder}");
    let hand = place(vec3(-4.0, 20.0, 30.0)) - shoulder;
    assert!((hand.length() - 20.0).abs() < 1e-2 && hand.x.abs() < 1e-2);
    f64::from(hand.z.atan2(hand.y).to_degrees())
}

/// "Анимации": the right speed, whatever the times at which someone looks.
#[test]
fn a_movement_has_the_same_speed_at_any_rate_of_pictures() {
    let loaded = wave();
    assert_eq!(loaded.warnings, [""; 0]);
    assert_eq!((loaded.moving(), loaded.props.surfaces.len()), (1, 1));
    let expected = |seconds: f64| {
        let share = (seconds / WAVE_SECONDS).fract();
        -90.0 + 90.0 * (1.0 - (2.0 * share - 1.0).abs())
    };
    for rate in [7.0, 30.0, 60.0, 144.0] {
        for frame in 0..(5.0 * rate) as usize {
            let seconds = frame as f64 / rate;
            let seen = angle(&loaded, seconds);
            assert!((seen - expected(seconds)).abs() < 0.1, "{seconds}: {seen}");
        }
    }
    // After a day it still is exact.
    let late = 86_400.0 + 0.3;
    assert!((angle(&loaded, late) - expected(late)).abs() < 0.1);
}

/// Scenario "Повторяющаяся анимация": no jump and no pause where it starts again.
#[test]
fn a_movement_repeats_without_a_jump() {
    let loaded = wave();
    let step = 1.0 / 1000.0;
    let speed = 2.0 * 90.0 / WAVE_SECONDS;
    let mut before = angle(&loaded, 1.5);
    for n in 1..1000 {
        let seen = angle(&loaded, 1.5 + n as f64 * step);
        let change = (seen - before).abs();
        // It turns at the seam, so that step can be shorter.
        let is_seam = (n - 500_i32).abs() <= 1;
        assert!(change < speed * step * 1.5, "{n}: {change}");
        assert!(is_seam || change > speed * step * 0.5, "{n}: {change}");
        before = seen;
    }
}

#[test]
fn a_movement_that_does_not_repeat_stops_at_its_end() {
    // By its number in the second file it would be another one: names come first.
    let entity = [
        ("classname", "cycler"),
        ("model", PUPPET),
        ("sequence", "fall"),
    ];
    let loaded = load(&[&entity]);
    for (seconds, sunken) in [
        (0.0, 0.0),
        (0.25, 0.25),
        (0.75, 0.75),
        (FALL_SECONDS, FALL_SECONDS),
        (100.0, FALL_SECONDS),
    ] {
        let [torso, arm, _] = loaded.boxes_at(seconds)[..] else {
            panic!("three boxes");
        };
        let down = -Vec3::Z * (sunken * FALL_SPEED) as f32;
        assert_extent(torso, moved(TORSO, HIPS + down));
        assert_extent(arm, HANGING.map(|corner| corner + down));
    }
}

#[test]
fn numbers_and_unknown_names_of_sequences_are_handled() {
    let with = |name| {
        load(&[&[
            ("classname", "cycler"),
            ("model", PUPPET),
            ("sequence", name),
        ]])
    };
    // The first sequence of the model itself has one frame, so nothing moves.
    let loaded = with("0");
    assert_eq!((loaded.moving(), loaded.models.warnings.len()), (0, 0));
    assert_extent(loaded.boxes_at(0.0)[1], moved(ARM, SHOULDER));
    // The second only adds to a pose.
    for name in ["nothing", "1"] {
        let loaded = with(name);
        assert_extent(loaded.boxes_at(0.0)[1], moved(ARM, SHOULDER));
        let warnings = &loaded.models.warnings;
        assert!(
            warnings.len() == 1 && warnings[0].contains(name),
            "{warnings:?}"
        );
    }
}

/// The slab reaches from (215, 110, 56) to (285, 180, 64), and the lamp is behind it.
#[test]
fn light_is_that_of_the_place_where_a_model_is_now() {
    let falls = |origin| {
        load(&[&[
            ("classname", "prop_dynamic"),
            ("model", PUPPET),
            ("origin", origin),
            ("DefaultAnim", "fall"),
        ]])
    };
    // It is 40 units high and sinks by 8.
    let loaded = falls("300 145 40");
    let light = |loaded: &Loaded, seconds: f64| loaded.frame(seconds)[0].instance.light;
    let [before, after] = [0.0, FALL_SECONDS].map(|seconds| light(&loaded, seconds));
    assert_eq!((before.lamps[0], after.lamps[0]), (None, Some(0)));
    // The same as if it had always stood there.
    let below = light(&falls("300 145 32"), 0.0);
    assert_eq!(after.lamps, below.lamps);
    let pairs = after
        .cube
        .as_flattened()
        .iter()
        .zip(below.cube.as_flattened());
    assert!(pairs.into_iter().all(|(a, b)| (a - b).abs() < 1e-4));
    // With rays a lamp counts too that reaches only a part of the thing, and nothing is left of what was
    // remembered without them.
    let rays = |has_rays| loaded.figures.borrow_mut().set_rays(has_rays);
    rays(true);
    assert_eq!(light(&loaded, 0.0).lamps[0], Some(0));
    rays(false);
    assert_eq!(light(&loaded, 0.0).lamps[0], None);
}

/// Poses are computed only for what moves and can be seen.
#[test]
fn what_nobody_sees_gets_no_pose() {
    let far = [
        ("classname", "prop_dynamic"),
        ("model", PUPPET),
        ("origin", "300 50 0"),
        ("DefaultAnim", "wave"),
    ];
    let near = [&far[..2], &[PLACE, far[3]]].concat();
    let still = [("classname", "npc_someone"), ("model", PUPPET)];
    let loaded = load(&[&near, &far, &still]);
    assert_eq!(loaded.moving(), 2);
    let mut balls = RefCell::new(Vec::new());
    let frame = loaded.frame_seen(0.4, |center, radius| {
        balls.borrow_mut().push((center, radius));
        center.x > 200.0
    });
    assert_eq!(frame.len(), 1);
    assert!(frame[0].instance.origin.x > 200.0 && frame[0].pose.is_some());
    // The ball holds everything at any time.
    let (center, radius) = balls.get_mut()[0];
    let alone = load(&[&near]);
    for tenth in 0..20 {
        for corner in alone.boxes_at(f64::from(tenth) / 10.0).concat() {
            assert!(
                corner.distance(center) <= radius,
                "{corner} {center} {radius}"
            );
        }
    }
    assert!(radius < 60.0, "{radius}");
}

/// "Твёрдость": the bodies are where the bones are.
#[test]
fn bodies_follow_their_bones_and_the_key_solid() {
    let bodies = |entity: &[(&str, &str)]| {
        let loaded = load(&[entity]);
        let point = |point: &DVec3| point.as_vec3();
        let pieces = loaded.bodies.iter();
        pieces
            .map(|piece| extent(piece.iter().map(point)))
            .collect::<Vec<_>>()
    };
    let person = bodies(&[("classname", "npc_someone"), ("model", PUPPET), PLACE]);
    assert_eq!(person.len(), 2);
    assert_extent(person[0], moved(TORSO, AT + HIPS));
    assert_extent(person[1], HANGING.map(|corner| corner + AT));
    let prop = [("classname", "prop_dynamic"), ("model", PUPPET), PLACE];
    let with = |solid| bodies(&[&prop[..], &[("solid", solid)]].concat());
    assert_extent(with("6")[1], moved(ARM, AT + SHOULDER));
    assert_eq!(with("0").len(), 0);
    // One box around the pose, which is not the box that the file tells.
    let whole = with("2");
    assert_eq!(whole.len(), 1);
    assert_extent(
        whole[0],
        [vec3(-8.0, -4.0, 0.0), vec3(8.0, 24.0, 40.0)].map(|p| p + AT),
    );
}

/// A single solid that belongs to no bone is in the space of the model in its first sequence.
#[test]
fn a_solid_without_a_bone_stays_in_the_space_of_the_model() {
    let dir = temporary();
    let mut model = puppet();
    model.rig.as_mut().unwrap().solids = vec![("nobody".into(), vec![TORSO])];
    model.write(dir.path(), PUPPET);
    let entity = [("classname", "prop_physics"), ("model", PUPPET), PLACE];
    let loaded = load_from(&dir, &[&entity]);
    let seen = extent(loaded.bodies[0].iter().map(|point| point.as_vec3()));
    assert_extent(seen, moved(TORSO, AT));
}

#[test]
fn single_solids_of_a_fallen_body_have_turns_of_their_own() {
    // The hips look up, the arm to the left. The numbers are those of the solids.
    let loaded = load(&[&[
        ("classname", "prop_ragdoll"),
        ("model", PUPPET),
        PLACE,
        ("angleOverride", "0,-90 0 0,1,0 90 0,9,5 5 5"),
    ]]);
    let [torso, arm, _] = loaded.boxes_at(0.0)[..] else {
        panic!("three boxes");
    };
    // x of the hips looks up and z backwards.
    assert_extent(
        torso,
        [vec3(-20.0, -4.0, 12.0), vec3(20.0, 4.0, 28.0)].map(|p| p + AT),
    );
    // The shoulder follows the hips, but the turn of the arm is not added to theirs.
    assert_extent(
        arm,
        [vec3(-30.0, 2.0, 18.0), vec3(-10.0, 6.0, 22.0)].map(|p| p + AT),
    );
    let solid = extent(loaded.bodies[1].iter().map(|point| point.as_vec3()));
    assert_extent(solid, arm);

    // The sleeve follows the arm, however that came to its turn.
    let loaded = load(&[&[
        ("classname", "prop_ragdoll"),
        ("model", PUPPET),
        PLACE,
        ("angleOverride", "1,0 0 -90"),
    ]]);
    let [_, arm, sleeve] = loaded.boxes_at(0.0)[..] else {
        panic!("three boxes");
    };
    assert_extent(arm, HANGING.map(|corner| corner + AT));
    assert_extent(sleeve, HALF_DOWN.map(|corner| corner + AT));
}

/// Far from where the map had it, and each part where the simulation says.
#[test]
fn the_bones_of_who_has_fallen_go_with_the_parts() {
    let loaded = load(&[&[("classname", "prop_ragdoll"), ("model", PUPPET), PLACE]]);
    let away = vec3(700.0, 0.0, -300.0);
    let part = |place: Vec3| DAffine3::from_translation(place.as_dvec3());
    // The sleeve goes with the hips.
    let bones = [
        (0, part(Vec3::ZERO)),
        (1, part(Vec3::ZERO)),
        (0, part(vec3(0.0, 9.0, 0.0))),
    ];
    let far = vec3(0.0, 50.0, 0.0);
    let fallen = loaded.logic.placed(1.0).map(|own| Placed {
        limp: Some(Limp {
            parts: vec![part(away), part(away + far)],
            bones: &bones,
        }),
        ..own
    });
    let mut figures = loaded.figures.borrow_mut();
    let is_near = |center: Vec3, radius: f32| center.distance(away) < 60.0 && radius < 100.0;
    let frame = figures.frame(fallen, 0.0, is_near).figures;
    let [torso, arm, sleeve] = loaded.boxes(&loaded.drawn(&frame)[0])[..] else {
        panic!("three boxes");
    };
    assert_extent(torso, moved(TORSO, away));
    assert_extent(arm, moved(ARM, away + far));
    let own = [vec3(-3.0, 0.0, -3.0), vec3(3.0, 4.0, 3.0)];
    assert_extent(
        sleeve,
        own.map(|corner| corner + away + vec3(0.0, 9.0, 0.0)),
    );
}

/// Damage costs only the movement, not the model.
#[test]
fn damaged_movements_leave_the_model_in_a_simpler_pose() {
    let name = |file: &str| format!("{GAME}/{file}");
    let person: &[(&str, &str)] = &[("classname", "npc_someone"), ("model", PUPPET)];
    let waving: &[(&str, &str)] = &[
        ("classname", "prop_dynamic"),
        ("model", PUPPET),
        ("DefaultAnim", "wave"),
    ];
    let ani = puppet_moves().rig.unwrap().ani().unwrap();
    let cut = ani[..ani.len() - 1].to_vec();
    let moves = PUPPET_MOVES.replace(".mdl", ".ani");
    for (file, data, entity, arm, reasons) in [
        // Without the other file there is no calm pose, so the first sequence is shown.
        (
            PUPPET_MOVES,
            Some(b"damaged".to_vec()),
            person,
            true,
            &["puppet_moves.mdl", "too short"][..],
        ),
        (
            PUPPET_MOVES,
            None,
            person,
            true,
            &["puppet_moves.mdl", "not found"],
        ),
        // At rest in the file with the movements the arm reaches forward too.
        (&moves, None, waving, true, &[".ani", "not found"]),
        (
            &moves,
            Some(cut),
            waving,
            true,
            &[".ani", "bytes, but the model needs"],
        ),
    ] {
        let dir = temporary();
        let path = dir.path().join(name(file));
        match data {
            Some(data) => write_file(&path, data),
            None => std::fs::remove_file(path).unwrap(),
        }
        let loaded = load_from(&dir, &[entity]);
        let boxes = loaded.boxes_at(0.7);
        assert_eq!(boxes.len(), 3);
        if arm {
            assert_extent(boxes[1], moved(ARM, SHOULDER));
        }
        let warnings = loaded.models.warnings.join("; ");
        assert!(
            reasons.iter().all(|reason| warnings.contains(reason)),
            "{warnings}"
        );
        assert!(loaded.models.warnings.len() <= 2, "{warnings}");
    }
}

#[test]
fn a_model_without_usable_bones_becomes_a_box() {
    let dir = temporary();
    let mut mdl = puppet().mdl();
    mdl[156..160].copy_from_slice(&0_i32.to_le_bytes());
    write_file(&dir.path().join(format!("{GAME}/{PUPPET}")), mdl);
    let loaded = load_from(&dir, &[&[("classname", "npc_someone"), ("model", PUPPET)]]);
    let model = loaded.models.models.iter().flatten().next().unwrap();
    assert!(model.is_substitute);
    assert!(
        loaded
            .models
            .warnings
            .iter()
            .any(|w| w.contains("no bones"))
    );
    assert_eq!(loaded.bodies.len(), 0);
}

#[test]
fn objects_in_the_room_of_the_3d_sky_are_distant() {
    let [x, y, z] = SKY_CAMERA;
    let origin = format!("{} {y} {}", x + 20.0, z + 10.0);
    let loaded = load(&[
        &[
            ("classname", "prop_dynamic"),
            ("model", PUPPET),
            ("origin", &origin),
            ("DefaultAnim", "wave"),
        ],
        &[("classname", "prop_dynamic"), ("model", CRATE), PLACE],
    ]);
    let seen: Vec<_> = loaded.frame(0.0);
    let seen: Vec<_> = seen
        .iter()
        .map(|f| (f.pose.is_some(), f.is_distant))
        .collect();
    // The distant ones come last.
    assert_eq!(seen, [(false, false), (true, true)]);
    // The camera that looks at the map says nothing about them.
    let seen = loaded.frame_seen(0.0, |_, _| false);
    assert!(seen.len() == 1 && seen[0].is_distant);
}

#[test]
fn brushes_move_from_where_the_map_has_them() {
    let loaded = load(&[]);
    let mut doors = loaded
        .logic
        .placed(1.0)
        .filter(|thing| thing.motion.is_finite());
    let door = doors.next().expect("the map has a door");
    let way = DVec3::new(1.0, 2.0, 3.0);
    let copy = Placed {
        id: u32::MAX,
        motion: glam::DAffine3::from_translation(way),
        ..door.clone()
    };
    let entity = door.entity;
    let mut figures = loaded.figures.borrow_mut();
    let frame = figures.frame([door, copy].into_iter(), 0.0, |_, _| false);
    let expected = [Vec3::ZERO, way.as_vec3()];
    let expected = expected.map(|way| (glam::Mat4::from_translation(way), Paint::PLAIN));
    assert_eq!(frame.brushes[&entity], expected);
    assert!(frame.figures.is_empty());
}

/// A model that never moves keeps its vertices, whatever a map asks for.
#[test]
fn still_models_are_shown_as_they_are_stored() {
    let entity = [
        ("classname", "prop_dynamic"),
        ("model", CRATE),
        ("DefaultAnim", "wave"),
    ];
    let loaded = load(&[&entity]);
    let model = loaded.models.models.iter().flatten().next().unwrap();
    assert!(model.motion.is_none() && loaded.models.warnings.is_empty());
    assert_eq!(
        model.bodies.as_ref().unwrap().len(),
        crate_model().bodies.len()
    );
}

#[test]
fn random_damage_never_panics() {
    // The seed is fixed, so a failure repeats.
    let mut state = 0x4d6f_7665_6d65_6e74_u64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let dir = temporary();
    let (own, moves) = (puppet(), puppet_moves());
    let ani = moves.rig.as_ref().unwrap().ani().unwrap();
    let whole = [
        (PUPPET, own.mdl()),
        (&PUPPET.replace(".mdl", ".vvd"), own.vvd()),
        (&PUPPET.replace(".mdl", ".phy"), own.phy()),
        (PUPPET_MOVES, moves.mdl()),
        (&PUPPET_MOVES.replace(".mdl", ".ani"), ani),
    ];
    let entity = |class, key, value| [("classname", class), ("model", PUPPET), (key, value)];
    let mut warned = 0;
    for _ in 0..150 {
        let damaged = below(whole.len());
        for (number, (name, data)) in whole.iter().enumerate() {
            let mut data = data.clone();
            for _ in 0..if number == damaged { 1 + below(6) } else { 0 } {
                let at = below(data.len());
                data[at] = [0, 1, 0x7f, 0xff, below(256) as u8][below(5)];
            }
            write_file(&dir.path().join(GAME).join(name), data);
        }
        let loaded = load_from(
            &dir,
            &[
                &entity("npc_someone", "body", "4"),
                &entity("prop_dynamic", "DefaultAnim", "wave"),
                &entity("prop_ragdoll", "angleOverride", "0,1 2 3,1,4 5 6"),
            ],
        );
        assert_eq!(loaded.models.objects.len(), 3);
        warned += usize::from(!loaded.warnings.is_empty());
        let vertices = &loaded.props.vertices;
        let numbers = vertices
            .iter()
            .flat_map(|v| v.position.into_iter().chain(v.normal));
        assert!(numbers.into_iter().all(f32::is_finite));
        for seconds in [0.0, 0.7, 1e6] {
            let frame = loaded.frame(seconds);
            let poses = frame.iter().filter_map(|figure| figure.pose.as_ref());
            let mut numbers = poses.flatten().flatten().flatten();
            assert!(numbers.all(|value| value.is_finite()));
        }
        for corner in loaded.bodies.iter().flatten() {
            assert!(corner.is_finite());
        }
    }
    assert!(warned > 30, "{warned}");
}

/// Things that come and go with signals. Scenarios "Выключенный предмет" and "Вокзал с людьми".
impl Loaded {
    fn wait(&mut self, seconds: f64) {
        // Nobody is in the way of anything.
        let mut player = Player::new(PLACEHOLDERS, DVec3::new(5000.0, 0.0, 0.0));
        player.start_flying();
        for _ in 0..(seconds * 100.0).round() as usize {
            self.logic.tick(&mut player, &Controls::default(), false);
        }
    }

    /// What is seen now.
    fn now(&self) -> Vec<Figure> {
        self.frame(self.logic.time(1.0))
    }

    /// Whether the player could stand here.
    fn is_free(&self, feet: Vec3) -> bool {
        let body = Player::new(PLACEHOLDERS, DVec3::ZERO).body();
        self.logic.world.is_free(body, feet.as_dvec3())
    }
}

const AUTO: (&str, &str) = ("classname", "logic_auto");

#[test]
fn people_from_templates_come_with_their_pose_and_body_and_go_again() {
    let mut loaded = load(&[
        &[
            ("classname", "npc_someone"),
            ("targetname", "guest"),
            ("model", PUPPET),
            // Held above the floor, as maps do.
            ("origin", "100 160 40"),
        ],
        &[
            ("classname", "point_template"),
            ("targetname", "template"),
            ("Template01", "Guest"),
            ("spawnflags", "2"),
        ],
        &[
            ("classname", "env_entity_maker"),
            ("targetname", "maker"),
            ("EntityTemplate", "template"),
            ("origin", "80 40 0"),
        ],
        &[
            AUTO,
            ("OnMapSpawn", "template,ForceSpawn,,0.1,-1"),
            ("OnMapSpawn", "maker,ForceSpawn,,0.2,-1"),
            ("OnMapSpawn", "guest,Kill,,1,-1"),
        ],
    ]);
    assert_eq!(loaded.warnings, [""; 0]);
    let here = vec3(100.0, 160.0, 0.0);
    // The maker stands beside the template, which has no place of its own.
    let there = here + vec3(80.0, 40.0, 0.0);
    assert_eq!(loaded.now().len(), 0);
    assert!(loaded.is_free(here + Vec3::Z) && loaded.is_free(there + Vec3::Z));
    loaded.wait(0.5);
    let frame = loaded.now();
    assert_eq!(frame.len(), 2);
    for (drawn, place) in loaded.drawn(&frame).iter().zip([here, there]) {
        let boxes = loaded.boxes(drawn);
        assert_extent(boxes[0], moved(TORSO, place + HIPS));
        assert_extent(boxes[1], HANGING.map(|corner| corner + place));
        assert!(!loaded.is_free(place + Vec3::Z));
    }
    loaded.wait(1.0);
    assert_eq!(loaded.now().len(), 0);
    assert!(loaded.is_free(here + Vec3::Z) && loaded.is_free(there + Vec3::Z));
}

/// As the crowbar on `d1_trainstation_06`: `docs/behaviour/map-logic.md`, 3.14.
#[test]
fn things_are_made_and_let_go_where_a_hand_is() {
    let mut loaded = load(&[
        &[
            ("classname", "npc_someone"),
            ("targetname", "ann"),
            ("model", ACTOR),
            ("origin", "100 160 0"),
            ("angles", "0 90 0"),
        ],
        &[
            ("classname", "env_entity_maker"),
            ("targetname", "maker"),
            ("parentname", "ann"),
            ("EntityTemplate", "template"),
            ("origin", "300 300 300"),
        ],
        &[
            ("classname", "point_template"),
            ("targetname", "template"),
            ("Template01", "thing"),
            ("spawnflags", "2"),
        ],
        &[
            ("classname", "prop_dynamic"),
            ("targetname", "thing"),
            ("model", CRATE),
        ],
        &[
            AUTO,
            ("OnMapSpawn", "maker,SetParentAttachment,Mouth,0,-1"),
            ("OnMapSpawn", "maker,ForceSpawn,,0.2,-1"),
            ("OnMapSpawn", "hat,SetParentAttachment,mouth,0,-1"),
            ("OnMapSpawn", "hat,ClearParent,,0.2,-1"),
        ],
        &[
            ("classname", "prop_dynamic"),
            ("targetname", "hat"),
            ("parentname", "ann"),
            ("origin", "300 300 300"),
            ("model", CRATE),
        ],
    ]);
    loaded.logic.timing = std::mem::take(&mut loaded.timing);
    loaded.wait(0.5);
    for name in ["thing", "hat"] {
        let [thing] = loaded.logic.find(name)[..] else {
            panic!("not one {name}");
        };
        let mut things = loaded.logic.placed(1.0);
        let thing = things.find(|own| own.id == thing).unwrap();
        // Her mouth is a little ahead of her, along y.
        let mouth = DVec3::new(100.0, 164.0, MOUTH_ABOVE_FEET);
        assert!(
            thing.origin.distance(mouth) < 0.1,
            "{name} {}",
            thing.origin
        );
        let ahead = (thing.turn * DVec3::X).with_z(0.0).normalize();
        assert!(ahead.distance(DVec3::Y) < 0.01, "{name} {ahead}");
        assert!(thing.hangs.is_none());
    }
}

/// Maps hold people above the floor, also those who are there from the beginning.
#[test]
fn people_stand_on_the_floor_and_hanging_ones_do_not() {
    let someone = |class, origin| [("classname", class), ("model", PUPPET), ("origin", origin)];
    let loaded = load(&[
        &someone("npc_someone", "100 160 40"),
        &someone("npc_manhack", "200 160 40"),
        // Too high above the floor.
        &someone("npc_someone", "300 160 140"),
    ]);
    let mut heights: Vec<_> = loaded.now().iter().map(|f| f.instance.origin.z).collect();
    // They come in the order of their looks.
    heights.sort_by(f32::total_cmp);
    let is_near = |n: usize| (heights[n] - [0.0, 40.0, 140.0][n]).abs() < 0.02;
    assert!((0..3).all(is_near), "{heights:?}");
}

#[test]
fn a_prop_that_is_switched_off_neither_shows_nor_stands_in_the_way() {
    for (off, on) in [("TurnOff", "TurnOn"), ("Disable", "Enable")] {
        let first = format!("prop,{on},,0.5,-1");
        let second = format!("prop,{off},,1,-1");
        let mut loaded = load(&[
            &[
                ("classname", "prop_dynamic"),
                ("targetname", "prop"),
                ("model", CRATE),
                ("origin", "100 160 0"),
                ("StartDisabled", "1"),
            ],
            &[AUTO, ("OnMapSpawn", &first), ("OnMapSpawn", &second)],
        ]);
        let mut state = |seconds| {
            loaded.wait(seconds);
            (loaded.now().len(), loaded.is_free(vec3(100.0, 160.0, 1.0)))
        };
        assert_eq!(state(0.2), (0, true));
        assert_eq!(state(0.5), (1, false));
        assert_eq!(state(0.5), (0, true));
    }
}

#[test]
fn a_signal_chooses_the_parts_of_a_model() {
    let mut loaded = load(&[
        &[
            ("classname", "prop_dynamic"),
            ("targetname", "Puppet_1"),
            ("model", PUPPET),
            PLACE,
        ],
        &[
            AUTO,
            ("OnMapSpawn", "puppet_1,Setbodygroup,1,0.1,-1"),
            ("OnMapSpawn", "puppet_1,Setbodygroup,much,0.5,-1"),
            ("OnMapSpawn", "puppet_1,SetAnimation,wave,1.5,-1"),
            ("OnMapSpawn", "puppet_1,Setbodygroup,1,2.5,-1"),
        ],
    ]);
    let shown = |loaded: &Loaded| loaded.now()[0].look.0;
    let first = shown(&loaded);
    loaded.wait(1.0);
    let movements = &loaded.models.objects[0].movements;
    let own = movements
        .iter()
        .find(|own| own.0 == b"bodygroup 1")
        .unwrap();
    let own = own.1;
    assert_eq!(shown(&loaded), own);
    assert_ne!(first, own);
    // What moves goes on with that.
    loaded.wait(1.0);
    let moves = shown(&loaded);
    assert!(moves != own && moves != first);
    loaded.wait(1.0);
    assert_eq!(shown(&loaded), moves);
}

/// A soldier with a shotgun looks different from the others, unless the map says it.
#[test]
fn a_shotgun_has_its_own_skin() {
    let skin = |class, weapon, more: &[(&'static str, &'static str)]| {
        let own = [
            ("classname", class),
            ("additionalequipment", weapon),
            ("model", PUPPET),
            PLACE,
        ];
        load(&[&[&own[..], more].concat()]).models.objects[0].skin
    };
    assert_eq!(skin("npc_combine_s", "weapon_shotgun", &[]), 1);
    assert_eq!(skin("npc_combine_s", "weapon_shotgun", &[("skin", "0")]), 0);
    assert_eq!(skin("npc_combine_s", "weapon_smg1", &[]), 0);
    assert_eq!(skin("npc_citizen", "weapon_shotgun", &[]), 0);
}

#[test]
fn a_skin_that_nobody_foresaw_changes_nothing() {
    // The number comes out of the counter while the game runs.
    let mut loaded = load(&[
        &[
            ("classname", "prop_dynamic"),
            ("targetname", "puppet_1"),
            ("model", PUPPET),
            PLACE,
        ],
        &[
            ("classname", "math_counter"),
            ("targetname", "count"),
            ("OutValue", "puppet_1,Skin,,0,-1"),
        ],
        &[AUTO, ("OnMapSpawn", "count,SetValue,1,0,-1")],
    ]);
    loaded.wait(0.5);
    let told = loaded.logic.placed(1.0).find_map(|thing| thing.skin);
    assert_eq!(told, Some(1), "the signal arrives");
    assert_eq!(loaded.now()[0].look.1, 0);
}

#[test]
fn signals_choose_skins_and_movements_that_are_loaded_with_the_map() {
    let mut loaded = load(&[
        &[
            ("classname", "prop_dynamic"),
            ("targetname", "Puppet_1"),
            ("model", PUPPET),
            PLACE,
        ],
        &[
            AUTO,
            ("OnMapSpawn", "puppet*,Skin,1,0.1,-1"),
            ("OnMapSpawn", "puppet_1,SetAnimation,Fall,1,-1"),
            ("OnMapSpawn", "puppet_1,SetDefaultAnimation,wave,1,-1"),
            ("OnMapSpawn", "puppet_1,SetAnimation,dance,20,-1"),
            ("OnMapSpawn", "somebody,SetAnimation,jump,0,-1"),
            ("OnTrigger", "puppet_1,Setbodygroup,1,0,-1"),
        ],
    ]);
    let names = &loaded.models.objects[0].movements;
    let names: Vec<_> = names.iter().map(|(name, _)| &name[..]).collect();
    assert!(names.contains(&&b"bodygroup 1"[..]));
    // Only what the puppet is asked for and cannot do.
    let [warning] = &loaded.warnings[..] else {
        panic!("{:?}", loaded.warnings);
    };
    assert!(warning.contains("dance"), "{warning}");
    let state = |loaded: &Loaded| {
        let frame = loaded.now();
        let boxes = loaded.boxes(&loaded.drawn(&frame)[0]);
        (frame[0].look.1, frame[0].pose.is_some(), boxes)
    };
    let (skin, moves, boxes) = state(&loaded);
    assert_eq!((skin, moves), (0, false));
    assert_extent(boxes[1], moved(ARM, AT + SHOULDER));
    loaded.wait(0.5);
    assert_eq!(state(&loaded).0, 1);
    // It falls from the moment of the signal, which took a hundredth of a second to arrive.
    loaded.wait(1.0);
    let (skin, moves, boxes) = state(&loaded);
    assert_eq!((skin, moves), (1, true));
    let down = |seconds: f64| -Vec3::Z * (seconds * FALL_SPEED) as f32;
    assert_extent(boxes[0], moved(TORSO, AT + HIPS + down(0.5)));
    // After the end of the fall it waves, from the beginning.
    loaded.wait(FALL_SECONDS - 0.5 + WAVE_SECONDS / 4.0);
    let (_, _, boxes) = state(&loaded);
    assert_extent(boxes[0], moved(TORSO, AT + HIPS));
    let arm = angle(&loaded, loaded.logic.time(1.0));
    assert!((arm + 45.0).abs() < 0.1, "{arm}");
}

#[test]
fn light_follows_a_thing_and_stays_where_the_map_has_none() {
    const SAMPLES: usize = 56;
    let dir = temporary();
    let mut file = map();
    file.static_props = static_props(&[]);
    // Half as bright in one half of the leaves.
    let samples = file.lumps[SAMPLES].as_chunks_mut::<28>().0;
    let half = samples.len() / 2;
    for sample in &mut samples[half..] {
        for color in sample.as_chunks_mut::<4>().0.iter_mut().take(6) {
            color[3] = color[3].wrapping_sub(1);
        }
    }
    let path = dir.path().join(format!("{GAME}/maps/{MAP}.bsp"));
    let entity = format!("{{\n\"classname\" \"prop_dynamic\"\n\"model\" \"{CRATE}\"\n}}\n");
    file.lumps[ENTITIES].pop();
    file.lumps[ENTITIES].extend(entity.repeat(2).into_bytes());
    file.lumps[ENTITIES].push(0);
    write_file(&path, file.encode());
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let mut map = game.open_map(MAP.as_ref()).unwrap();
    let is_piece = (PATTERN.into(), "piece".into());
    map.entities.last_mut().unwrap().pairs.push(is_piece);
    let models = Models::load(&game, &map);
    let materials = Materials::load(&game, &map, &models);
    let mut geometry = Geometry::new(&map, &models, &materials);
    geometry.cubemaps = vec![(Vec3::ZERO, 0), (vec3(500.0, 0.0, 0.0), 1)];
    let mut figures = Figures::new(&map, models, &geometry);
    let [thing, piece] = [2, 1].map(|n| map.entities.len() - n);
    let mut seen_at = |entity: usize, id: u32, origin: [f64; 3]| {
        let placed = Placed {
            id,
            entity,
            turn: glam::DQuat::IDENTITY,
            origin: origin.into(),
            motion: glam::DAffine3::IDENTITY,
            skin: None,
            since: 0.0,
            movement: None,
            idle_movement: None,
            stance: None,
            holds: None,
            hangs: None,
            limp: None,
            dials: Vec::new(),
            told: Told::default(),
        };
        let frame = figures.frame([placed].into_iter(), 0.0, |_, _| true);
        let Figure { instance, cube, .. } = &frame.figures[0];
        assert_eq!(instance.origin.as_dvec3(), DVec3::from(origin));
        (instance.light.cube[4][0], cube.unwrap())
    };
    // A piece of something broken shows the same surroundings all its life, other things the nearest.
    let ends = [[20.0, 60.0, 70.0], [480.0, 60.0, 70.0]];
    assert_eq!(ends.map(|end| seen_at(thing, 3, end).1), [0, 1]);
    assert_eq!(ends.map(|end| seen_at(piece, 4, end).1), [0, 0]);
    let mut light_at = |id, origin| seen_at(thing, id, origin).0;
    // Two places with different light, both in the first room or the second.
    let places = (0..12).flat_map(|x| {
        (0..3).map(move |z| [20.0 + 60.0 * f64::from(x), 60.0, 70.0 + 50.0 * f64::from(z)])
    });
    let lights: Vec<_> = places.clone().map(|place| light_at(1, place)).collect();
    let darkest = lights.iter().copied().fold(f32::MAX, f32::min);
    let bright = lights
        .iter()
        .position(|light| *light > darkest * 1.5)
        .expect("light differs");
    let dark = lights.iter().position(|light| *light == darkest).unwrap();
    let [bright_place, dark_place] = [bright, dark].map(|n| places.clone().nth(n).unwrap());
    let inside_the_floor = [250.0, 20.0, -40.0];
    for (place, light) in [(bright_place, lights[bright]), (dark_place, darkest)] {
        assert_eq!(light_at(2, place), light);
        // Into something solid it takes its light along.
        assert_eq!(light_at(2, inside_the_floor), light);
    }
}

/// A tool with a bone that the puppet has too, and one before it that nobody else has.
fn tool() -> ModelFile {
    let mut file = puppet();
    let rig = file.rig.as_mut().unwrap();
    let arm = rig.bones[1].clone();
    rig.bones = vec![
        BoneFile {
            name: "Root".to_owned(),
            place: [5.0, 6.0, 7.0],
            angles: [0.3, -0.2, 0.9],
            ..rig.bones[0].clone()
        },
        BoneFile {
            place: [1.0, 2.0, 3.0],
            angles: [-0.5, 0.4, 0.1],
            ..arm
        },
    ];
    rig.follows = vec![vec![(1, 1.0)]];
    rig.solids = Vec::new();
    rig.animations.truncate(1);
    rig.sequences.truncate(1);
    rig.sequences[0].animations = vec![0];
    rig.included = Vec::new();
    file.meshes = vec![MeshFile {
        boxes: vec![ARM],
        ..file.meshes[2].clone()
    }];
    file.parts = vec![vec![0..1]];
    file
}

/// Scenario "Охрана вокзала": what someone holds follows the hand, at rest and while it moves.
#[test]
fn a_weapon_is_in_the_hand_of_its_owner() {
    let dir = temporary();
    tool().write(dir.path(), "models/lantern/tool.mdl");
    let script = "WeaponData { playermodel models/lantern/tool.mdl bucket 2 }";
    write_file(
        &dir.path().join(format!("{GAME}/scripts/weapon_tool.txt")),
        script,
    );
    let person = |more: &'static [(&str, &str)]| {
        let own = [
            ("classname", "monster_generic"),
            ("model", PUPPET),
            ("angles", "0 90 0"),
            PLACE,
        ];
        [&own[..], more].concat()
    };
    // The arm hangs down along the box of the tool, whatever the bones of the tool are at rest.
    let turned = |[min, max]: Extent| {
        let turn = |p: Vec3| vec3(-p.y, p.x, p.z) + AT;
        extent([turn(min), turn(max)].into_iter())
    };
    let armed = person(&[("additionalequipment", "Weapon_Tool")]);
    let loaded = load_from(&dir, &[&armed]);
    assert_eq!(loaded.warnings, [""; 0]);
    let frame = loaded.frame(0.0);
    let drawn = loaded.drawn(&frame);
    assert_eq!(frame.len(), 2);
    // The puppet itself comes first.
    let held = drawn.last().unwrap();
    assert_eq!(held.figure, 1);
    assert_extent(loaded.boxes(held)[0], turned(HANGING));
    assert_eq!(frame[0].instance.light, frame[1].instance.light);

    // At the top of the wave the arm points along y.
    let waving = person(&[("additionalequipment", "weapon_tool"), ("sequence", "Wave")]);
    let loaded = load_from(&dir, &[&waving]);
    for seconds in [0.0, WAVE_SECONDS / 2.0] {
        let frame = loaded.frame(seconds);
        let drawn = loaded.drawn(&frame);
        let (held, moving): (Vec<_>, Vec<_>) =
            drawn.iter().partition(|drawn| !drawn.surface.is_moving);
        let boxes: Vec<_> = moving.iter().flat_map(|d| loaded.boxes(d)).collect();
        let seen = loaded.boxes(held[0])[0];
        let is_there = |own: &Extent| (own[0] - seen[0]).abs().max_element() < 0.02;
        assert!(boxes.iter().any(is_there), "{seen:?} {boxes:?}");
    }

    for (weapon, warnings) in [("0", 0), ("", 0), ("weapon_none", 1)] {
        let mut keys = person(&[]);
        keys.push(("additionalequipment", weapon));
        let loaded = load_from(&dir, &[&keys]);
        assert_eq!(
            (loaded.frame(0.0).len(), loaded.warnings.len()),
            (1, warnings)
        );
    }
}

#[test]
fn people_with_a_weapon_hold_it_if_they_can() {
    let dir = temporary();
    let mut file = puppet_moves();
    // The puppet spreads its arms with a small gun, and knows nothing about large ones.
    let rig = file.rig.as_mut().unwrap();
    let calm = rig.sequences.iter().find(|s| s.activity == "ACT_IDLE");
    let calm = calm.unwrap().clone();
    rig.sequences.push(SequenceFile {
        name: "Aim".to_owned(),
        activity: "ACT_IDLE_PISTOL".to_owned(),
        weight: 1,
        // One where it stands a little beside its place.
        animations: vec![3],
        ..calm
    });
    file.write(dir.path(), PUPPET_MOVES);
    let arm = |weapon: &'static str| {
        let entity = [
            ("classname", "npc_someone"),
            ("model", PUPPET),
            ("additionalequipment", weapon),
            PLACE,
        ];
        let loaded = load_from(&dir, &[&entity]);
        let frame = loaded.frame(0.0);
        let drawn = loaded.drawn(&frame);
        loaded.boxes(&drawn[0])[1]
    };
    let calm = arm("0");
    assert_ne!(arm("weapon_pistol"), calm);
    assert_eq!(arm("weapon_rpg"), calm);
}
