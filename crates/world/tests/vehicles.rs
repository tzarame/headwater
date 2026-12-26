//! The boat of the canals, loaded from a small game with a model of its own.
//! `docs/behaviour/vehicles.md`, sections 2 to 4.

use std::f64::consts::FRAC_PI_2;

use glam::{DAffine3, DQuat, DVec3, Vec4, dvec3};
use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_test_game::rig::{
    AnimationFile, Place, RigFile, SequenceFile, Turn, bone, pose, sequence, track,
};
use headwater_test_game::{GAME, MAP, MeshFile, ModelFile, TempDir, map, temporary, write_file};
use headwater_world::figures::{Figures, Placed, Told};
use headwater_world::geometry::Geometry;
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::solid::Solids;
use headwater_world::vehicles::{FAST, FAST_WITH_GUN, STILL, STILL_WITH_GUN, Vehicle};

const MODEL: &str = "models/lantern/boat.mdl";
type Point = [f64; 3];

const HULL: [Point; 2] = [[-40.0, -70.0, 0.0], [40.0, 70.0, 20.0]];
const RUDDER: [Point; 2] = [[-1.0, -10.0, 0.0], [1.0, 0.0, 10.0]];
/// Its gun reaches farther to the right than all else, its propeller up, and the blur in its place more.
const PARTS: [Point; 3] = [[60.0, 5.0, 30.0], [5.0, 5.0, 40.0], [5.0, 5.0, 50.0]];

/// Its eyes come from the left within a second and turn ahead meanwhile, and the rudder turns by half a radian to each side. The
/// first end of that is for the value 1.
fn model() -> ModelFile {
    let mesh = |boxes| MeshFile {
        slot: 0,
        boxes,
        far: 0,
        eye: None,
    };
    let part = |corner| mesh(vec![[[-5.0, -5.0, 20.0], corner]]);
    let comes = (0..=30).map(|n| [-64 * 2 * (30 - n), 0, 0]);
    let turns_ahead = (0..=30).map(|n| [0, 0, (4096.0 * FRAC_PI_2 * f64::from(n) / 30.0) as i16]);
    let turns = |by: f64| AnimationFile {
        flags: 0x4,
        ..pose(vec![track(2, Turn::Long([0.0, 0.0, by]), Place::None)])
    };
    let mut meshes = vec![mesh(vec![HULL, RUDDER])];
    meshes.extend(PARTS.map(part));
    ModelFile {
        checksum: 0x0000_b0a7,
        middle: [0.0; 3],
        materials: vec!["crate".into()],
        folders: vec!["models/lantern/".into()],
        skins: vec![vec![0]],
        meshes,
        parts: vec![
            vec![0..1],
            vec![1..1, 1..2],
            vec![2..2, 2..3],
            vec![3..3, 3..4],
        ],
        bodies: Vec::new(),
        matter: None,
        rig: Some(RigFile {
            bones: vec![
                bone("Boat", None, [0.0; 3], [0.0; 3]),
                bone("Boat.view", Some(0), [0.0, -8.0, 58.0], [0.0; 3]),
                bone("Boat.rudder", Some(0), [0.0, -80.0, 30.0], [0.0; 3]),
            ],
            follows: [0, 2, 0, 0, 0].map(|bone| vec![(bone, 1.0)]).into(),
            solids: vec![("Boat".into(), vec![HULL])],
            animations: vec![
                pose(Vec::new()),
                AnimationFile {
                    frames: 31,
                    ..pose(vec![track(
                        1,
                        Turn::Curves(turns_ahead.collect()),
                        Place::Curves(comes.collect()),
                    )])
                },
                turns(0.5),
                turns(-0.5),
            ],
            sequences: vec![
                sequence("idle", "", 0, 0),
                sequence("enter1", "", 0, 1),
                SequenceFile {
                    flags: 0x4 | 0x8,
                    animations: vec![2, 3],
                    range: [1.0, -1.0],
                    ..sequence("turn", "", 0, 0)
                },
            ],
            parameters: vec!["Vehicle_Steer".into()],
            points: vec![
                ("vehicle_driver_eyes".into(), 1, [0.0, -1.0, 2.0]),
                ("vehicle_feet_passenger0".into(), 0, [1.0, -10.0, 33.0]),
                ("raytrace_fl".into(), 0, [-30.0, 60.0, 10.0]),
                ("enter1".into(), 0, [-60.0, 1.0, 60.0]),
            ],
            ..RigFile::default()
        }),
    }
}

struct Loaded {
    _dir: TempDir,
    game: Game,
    map: Map,
    /// Number of the boat.
    boat: usize,
}

fn load(script: &str) -> Loaded {
    load_with(script, "")
}

fn load_with(script: &str, others: &str) -> Loaded {
    let dir = temporary();
    model().write(dir.path(), MODEL);
    model().write(dir.path(), "models/combine_helicopter.mdl");
    let own = r#""Vehicle" { "body" { "massoverride" "700" } "engine" { "maxspeed" "20" } }"#;
    let file = dir.path().join(GAME).join("scripts/vehicles/boat.txt");
    write_file(&file, own.as_bytes());
    write_file(&dir.path().join(GAME).join("secret.txt"), own.as_bytes());
    let mut file = map();
    file.embedded.clear();
    let boat = Map::read(&file.encode()).unwrap().entities.len();
    let text = &mut file.lumps[0];
    text.pop();
    let entity = format!(
        "{{\n\"classname\" \"prop_vehicle_airboat\"\n\"model\" \"{MODEL}\"\n\
         \"vehiclescript\" \"{script}\"\n\"origin\" \"0 0 0\"\n}}\n{others}\0"
    );
    text.extend(entity.into_bytes());
    let path = dir.path().join(format!("{GAME}/maps/{MAP}.bsp"));
    write_file(&path, file.encode());
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let map = game.open_map(MAP.as_ref()).unwrap();
    Loaded {
        _dir: dir,
        game,
        map,
        boat,
    }
}

#[test]
fn its_points_and_movements_come_from_the_model_and_its_numbers_from_the_script() {
    let loaded = load("scripts/vehicles/boat.txt");
    let models = Models::load(&loaded.game, &loaded.map);
    assert_eq!(models.warnings, [""; 0]);
    let own = &models.vehicles[&loaded.boat];
    let usual = Vehicle::default();
    assert_eq!((own.mass, own.top_speed[0]), (700.0, 352.0));
    assert_eq!(own.top_speed[1], usual.top_speed[1]);
    let is_near = |a: DVec3, b: DVec3| assert!(a.distance(b) < 0.05, "{a} is not {b}");
    is_near(own.eyes, dvec3(0.0, -9.0, 60.0));
    is_near(own.seat, dvec3(1.0, -10.0, 33.0));
    // Felt for from above, but it lies on its bottom.
    is_near(own.supports[0], dvec3(-30.0, 60.0, 0.0));
    is_near(own.supports[1], usual.supports[1]);
    let way = &own.enters[0];
    is_near(way.place, dvec3(-60.0, 1.0, 60.0));
    assert!((way.seconds - 1.0).abs() < 1e-6);
    for (share, x) in [(0.0, -60.0), (0.25, -45.0), (1.0, 0.0)] {
        // The eyes are a bit away from what turns.
        let (aside, back) = (share * FRAC_PI_2).sin_cos();
        is_near(way.at(share), dvec3(x + aside, -8.0 - back, 60.0));
        let [pitch, yaw] = way.look_at(share);
        assert!(
            pitch.abs() < 0.1 && (yaw - 90.0 * share).abs() < 0.5,
            "{yaw}"
        );
    }
    // It has no other movements.
    assert_eq!(own.enters[1..], usual.enters[1..]);
    let solids = Solids::new(&loaded.map, &models);
    assert_eq!(solids.vehicles[&loaded.boat], *own);
    // Its file with bodies says nothing about a mass here.
    let matter = solids.matter.get(&loaded.boat);
    assert_eq!(matter.map(|matter| matter.mass), Some(700.0));
}

/// Its parts turn like those of a boat, but nobody can sit in it.
#[test]
fn a_helicopter_is_no_vehicle() {
    let heli = "{\n\"classname\" \"npc_helicopter\"\n\"origin\" \"0 0 500\"\n}\n";
    let loaded = load_with("scripts/vehicles/boat.txt", heli);
    let models = Models::load(&loaded.game, &loaded.map);
    let is_there = |own: &headwater_world::objects::Object| own.entity == loaded.boat + 1;
    assert!(models.objects.iter().any(is_there));
    let vehicles: Vec<_> = models.vehicles.keys().copied().collect();
    assert_eq!(vehicles, [loaded.boat]);
}

#[test]
fn no_script_is_read_from_elsewhere() {
    for script in [
        "secret.txt",
        "scripts/../secret.txt",
        "scripts/none.txt",
        "",
    ] {
        let loaded = load(script);
        let models = Models::load(&loaded.game, &loaded.map);
        let own = &models.vehicles[&loaded.boat];
        assert_eq!(own.mass, Vehicle::default().mass, "{script}");
        let tells = |warning: &&String| warning.contains("drives with the usual numbers");
        assert_eq!(models.warnings.iter().filter(tells).count(), 1, "{script}");
    }
}

/// Which parts are seen, and that its rudder turns.
#[test]
fn it_looks_as_the_logic_says() {
    let loaded = load("scripts/vehicles/boat.txt");
    let models = Models::load(&loaded.game, &loaded.map);
    let object = models.objects.iter().find(|own| own.entity == loaded.boat);
    let object = object.unwrap();
    let ends = |number: usize| {
        let [right, _, top] = models.models[number].as_ref().unwrap().bounds[1].to_array();
        [right, top]
    };
    let seen = |look: &str| {
        let mut looks = object.movements.iter();
        let found = looks.find(|(name, _)| name == look.as_bytes());
        ends(found.unwrap().1)
    };
    assert_eq!(seen(STILL), [40.0, 40.0]);
    assert_eq!(seen(STILL_WITH_GUN), [60.0, 40.0]);
    assert_eq!(seen(FAST), [40.0, 50.0]);
    assert_eq!(seen(FAST_WITH_GUN), [60.0, 50.0]);
    assert_eq!(ends(object.model), seen(STILL));

    let materials = Materials::load(&loaded.game, &loaded.map, &models);
    let geometry = Geometry::new(&loaded.map, &models, &materials);
    let mut figures = Figures::new(&loaded.map, models, &geometry);
    let mut end_of_rudder = |steers: f64| {
        let placed = Placed {
            id: 1,
            entity: loaded.boat,
            turn: DQuat::IDENTITY,
            origin: DVec3::ZERO,
            motion: DAffine3::IDENTITY,
            skin: None,
            since: 0.0,
            movement: Some((STILL, 0.0)),
            idle_movement: None,
            stance: None,
            holds: None,
            hangs: None,
            limp: None,
            dials: vec![("vehicle_steer", steers), ("gauge", 0.5)],
            told: Told::default(),
        };
        let frame = figures.frame(std::iter::once(placed), 0.0, |_, _| true);
        let pose = frame.figures[0].pose.clone().expect("it moves");
        let end = Vec4::new(0.0, -90.0, 30.0, 1.0);
        // The first matrix is not for a bone, and nothing follows the second bone.
        pose[2].map(|row| Vec4::from(row).dot(end))
    };
    let [x, y, z] = end_of_rudder(0.0);
    assert!(x.abs() < 0.01 && (y + 90.0).abs() < 0.01 && (z - 30.0).abs() < 0.01);
    // Half a radian around the vertical axis moves its end aside.
    let aside = 10.0 * 0.5_f32.sin();
    let [right, left] = [1.0, -1.0].map(|steers| end_of_rudder(steers)[0]);
    assert!((right - aside).abs() < 0.05, "{right}");
    assert!((left + aside).abs() < 0.05, "{left}");
    let half = end_of_rudder(0.5)[0];
    assert!((half - 10.0 * 0.25_f32.sin()).abs() < 0.05, "{half}");
}
