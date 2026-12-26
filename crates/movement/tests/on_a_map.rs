//! Movement through the generated map, read the same way as a real one, and what happens if the
//! collision data of a map is damaged.

use std::path::Path;

use glam::{DVec3, Mat3, Vec3, dvec3};
use headwater_files::Game;
use headwater_formats::bsp::{Map, StaticProps};
use headwater_movement::{Collision, Controls, Landing, PLACEHOLDERS, Player};
use headwater_test_game::rig::PUPPET;
use headwater_test_game::{
    CRATE, CROWD, CROWD_STEP, GAME, GATE, MAP, MapFile, PLAYER_START, Prop, crowded_map, map,
    static_props, temporary, write_file,
};
use headwater_world::models::Models;
use headwater_world::solid::Solids;

const PLANES: usize = 1;
const LEAFBRUSHES: usize = 17;
const BRUSHES: usize = 18;
const BRUSHSIDES: usize = 19;
const DISPLACEMENTS: usize = 26;

/// Everything solid, with the entities where the text of the map puts them.
fn collision(solids: Solids) -> Collision {
    let mut world = Collision::new(solids.pieces);
    for shape in solids.entities {
        world.add(shape.pieces.into(), shape.place, shape.is_solid);
    }
    world
}

/// Without models, whose files lie outside of the map.
fn solids(file: &MapFile) -> Solids {
    let mut map = Map::read(&file.encode()).unwrap();
    map.static_props = StaticProps::default();
    Solids::new(&map, &Models::default())
}

/// The map with these models instead of its own. `change` can damage their files.
fn solids_with(props: &[Prop], change: impl Fn(&Path)) -> Solids {
    let dir = temporary();
    let mut file = map();
    file.static_props = static_props(props);
    let game = dir.path().join(GAME);
    write_file(&game.join(format!("maps/{MAP}.bsp")), file.encode());
    change(&game);
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let map = game.open_map(MAP.as_ref()).unwrap();
    let models = Models::load(&game, &map);
    Solids::new(&map, &models)
}

fn world_with(props: &[Prop]) -> Collision {
    let solids = solids_with(props, |_| {});
    assert_eq!(solids.warnings, [""; 0]);
    collision(solids)
}

fn world(file: &MapFile) -> Collision {
    collision(solids(file))
}

fn stand(world: &Collision, feet: [f64; 3]) -> Player {
    let mut player = Player::new(PLACEHOLDERS, feet.into());
    assert_eq!(player.stop_flying(world), Landing::Here, "{feet:?}");
    go(world, &mut player, None, 1.0);
    player
}

/// Walks in a direction, given in degrees.
fn go(world: &Collision, player: &mut Player, direction: Option<f64>, seconds: f64) -> DVec3 {
    for _ in 0..(seconds * 100.0) as usize {
        let controls = Controls {
            walk: [if direction.is_some() { 1.0 } else { 0.0 }, 0.0],
            look: [0.0, direction.unwrap_or(0.0) as f32],
            ..Controls::default()
        };
        player.tick(&controls, world);
        assert!(world.is_free(player.body(), player.feet()));
    }
    player.feet()
}

/// The map with another text of its entities.
fn with_entities(from: &str, to: &str) -> MapFile {
    let mut file = map();
    let text = String::from_utf8(file.lumps[0].clone()).unwrap();
    assert!(text.contains(from));
    file.lumps[0] = text.replace(from, to).into_bytes();
    file
}

const EAST: f64 = 0.0;
const NORTH: f64 = 90.0;
const WEST: f64 = 180.0;

#[test]
fn everything_solid_stops_the_player_and_nothing_else_does() {
    let world = world(&map());
    let half = PLACEHOLDERS.width / 2.0;
    let start = Vec3::from(PLAYER_START).as_dvec3().to_array();
    for (from, direction, end, what) in [
        ([182.0, 250.0, 1.0], EAST, 200.0, "the grate"),
        ([230.0, 250.0, 1.0], EAST, 260.0, "the glass"),
        ([290.0, 250.0, 1.0], EAST, 320.0, "the invisible barrier"),
        (start, EAST, 432.0, "the closed door of the closet"),
        ([400.0, 220.0, 1.0], EAST, 512.0, "the wall"),
    ] {
        let mut player = stand(&world, from);
        // The start is beside the closet, a little to the south of its door.
        if what.contains("closet") {
            go(&world, &mut player, Some(NORTH), 1.0);
        }
        let feet = go(&world, &mut player, Some(direction), 3.0);
        assert!((feet.x + half - end).abs() < 0.1, "{what}: {feet}");
        assert!(feet.z.abs() < 0.1, "{what}: {feet}");
    }

    // The trigger.
    let mut player = stand(&world, [420.0, 200.0, 1.0]);
    let feet = go(&world, &mut player, Some(NORTH), 3.0);
    assert!((feet.y + half - 340.0).abs() < 0.1, "{feet}");
    // Into the pool: water is not solid, its floor is.
    let mut player = stand(&world, [416.0, 200.0, 1.0]);
    let feet = go(&world, &mut player, Some(-NORTH), 1.0);
    assert!((feet.z + 48.0).abs() < 0.1, "{feet}");
}

#[test]
fn stairs_the_slope_and_the_hill_carry_the_player() {
    let world = world(&map());
    let mut player = stand(&world, [40.0, 50.0, 1.0]);
    let mut top: f64 = 0.0;
    for _ in 0..1000 {
        if player.feet().x >= 340.0 {
            break;
        }
        go(&world, &mut player, Some(EAST), 0.01);
        assert!(player.is_on_floor(), "{}", player.feet());
        top = top.max(player.feet().z);
    }
    assert!((top - 48.0).abs() < 0.1);
    assert!(player.feet().z.abs() < 0.1);
    assert!(player.feet().x >= 340.0);

    // The hill is 16 high in its middle, and the player stands on it with a wide body.
    let mut player = stand(&world, [180.0, 288.0, 1.0]);
    let mut top: f64 = 0.0;
    for _ in 0..1000 {
        if player.feet().x <= 20.0 {
            break;
        }
        go(&world, &mut player, Some(WEST), 0.01);
        assert!(player.is_on_floor());
        top = top.max(player.feet().z);
    }
    assert!((top - 16.0).abs() < 0.1, "{top}");
    assert!(player.feet().x <= 20.0);
}

#[test]
fn the_solidity_of_entities_comes_from_their_class_and_materials() {
    let is_free = |file: &MapFile, place: [f64; 3]| {
        let body = Player::new(PLACEHOLDERS, DVec3::ZERO).body();
        world(file).is_free(body, place.into())
    };
    let in_trigger = [440.0, 290.0, 10.0];
    let in_door = [20.0, 150.0, 10.0];
    assert!(is_free(&map(), in_trigger) && !is_free(&map(), in_door));
    // Another class on the same brush: its material still tells that it is only a volume.
    assert!(is_free(
        &with_entities("trigger_multiple", "func_thing"),
        in_trigger
    ));
    // And the other way round.
    let text = "\"func_door\"\n\"targetname\" \"door\"";
    assert!(is_free(&with_entities(text, "\"trigger_door\""), in_door));

    // Moved and turned like the picture of it.
    let text = "\"model\" \"*1\"";
    let moved = format!("{text}\n\"origin\" \"300 20 5\"\n\"angles\" \"0 90 0\"");
    let file = with_entities(text, &moved);
    assert!(is_free(&file, in_door));
    let turn = Mat3::from_rotation_z(90.0_f32.to_radians());
    let inside = turn * Vec3::new(6.0, 150.0, 60.0) + Vec3::new(300.0, 20.0, 5.0);
    assert!(!is_free(&file, inside.as_dvec3().to_array()));

    assert_eq!(solids(&map()).warnings, [""; 0]);
}

/// Scenario "Столкновения с миром" for models.
#[test]
fn models_are_solid_as_the_map_says() {
    let half = PLACEHOLDERS.width / 2.0;
    // Where the player ends who walks to the east along y = 250 into something at x = 100.
    let walk = |world: &Collision, y: f64| {
        let mut player = stand(world, [40.0, y, 1.0]);
        let feet = go(world, &mut player, Some(EAST), 2.0);
        assert!(feet.z.abs() < 17.0, "{feet}");
        feet.x + half
    };
    let place = |model: &'static str, solid: u8, yaw: f64| Prop {
        solid,
        angles: [0.0, yaw, 0.0],
        ..Prop::new(model, [100.0, 130.0, 0.0])
    };
    let grate = 200.0;
    let wall = |props: &[Prop], y: f64| walk(&world_with(props), y);
    // Far from the grate, in front of the wall at 512.
    let free = wall(&[], 130.0);
    assert!(free > grate, "{free}");
    let is_at = |x: f64, expected: f64| (x - expected).abs() < 0.1;
    let crate_side = 100.0 - 16.0;
    assert!(is_at(wall(&[place(CRATE, 6, 0.0)], 130.0), crate_side));
    // The box around it is a little larger than the model.
    let around = wall(&[place(CRATE, 2, 0.0)], 130.0);
    assert!(is_at(around, crate_side - 0.25), "{around}");
    let turned = wall(&[place(CRATE, 6, 45.0)], 130.0);
    let corner = 100.0 - 16.0 * 2.0_f64.sqrt();
    assert!(is_at(turned, corner), "{turned}");
    let turned = wall(&[place(CRATE, 2, 45.0)], 130.0);
    assert!(is_at(turned, 100.0 - 16.25 * 2.0_f64.sqrt()), "{turned}");
    assert!(is_at(wall(&[place(CRATE, 0, 0.0)], 130.0), free));

    // The gate is open: only its posts and the beam are solid, not the hull of all of them.
    let gate = [place(GATE, 6, 0.0)];
    assert!(is_at(wall(&gate, 130.0), free));
    assert!(is_at(wall(&gate, 130.0 + 32.0), 100.0 - 4.0));
    assert!(is_at(wall(&[place(GATE, 2, 0.0)], 130.0), 100.0 - 4.25));
    // Turned by a quarter it lies along the way. Its first post is at (132, 130).
    assert!(is_at(wall(&[place(GATE, 6, 90.0)], 130.0), 100.0 - 36.0));
}

#[test]
fn one_can_stand_on_a_model_but_not_inside() {
    let world = world_with(&[Prop::new(CRATE, [100.0, 130.0, 0.0])]);
    let on_top = stand(&world, [100.0, 130.0, 33.0]).feet();
    assert!((on_top.z - 32.0).abs() < 0.1, "{on_top}");
    let body = Player::new(PLACEHOLDERS, DVec3::ZERO).body();
    assert!(!world.is_free(body, dvec3(100.0, 130.0, 5.0)));
    // Tilted forward its top is no floor to stand on, but the place below it is taken.
    let tilted = Prop {
        angles: [90.0, 0.0, 0.0],
        ..Prop::new(CRATE, [100.0, 130.0, 60.0])
    };
    let world = world_with(&[tilted]);
    // It reached up from its origin, now it reaches along x.
    assert!(!world.is_free(body, dvec3(116.0, 130.0, 1.0)));
    assert!(world.is_free(body, dvec3(80.0, 130.0, 1.0)));
}

#[test]
fn models_without_a_usable_shape_stop_nobody() {
    let whole = world_with(&[]);
    let body = Player::new(PLACEHOLDERS, DVec3::ZERO).body();
    let place = [100.0, 130.0, 1.0].into();
    assert!(whole.is_free(body, place));
    let check = |prop: Prop, file: &str, data: Option<&[u8]>, warning: &str| {
        let solids = solids_with(&[prop, prop], |game| {
            let file = game.join(file);
            match data {
                Some(data) => write_file(&file, data),
                None => std::fs::remove_file(&file).unwrap(),
            }
        });
        if warning.is_empty() {
            assert_eq!(solids.warnings, [""; 0]);
        } else {
            assert_eq!(solids.warnings.len(), 1, "{:?}", solids.warnings);
            assert!(solids.warnings[0].contains(warning));
            assert!(solids.warnings[0].contains("2, first"));
        }
        assert!(collision(solids).is_free(body, place));
    };
    let prop = Prop::new(CRATE, [100.0, 130.0, 0.0]);
    let phy = "models/lantern/crate.phy";
    check(prop, phy, None, "without a shape");
    check(prop, phy, Some(b"damaged"), "without a shape");
    // The box that is shown instead of a missing model.
    check(prop, "models/lantern/crate.mdl", None, "");
    let unknown = Prop { solid: 77, ..prop };
    check(unknown, phy, None, "unknown way");
}

/// Scenario "Ящик на пути" of `openspec/changes/living-map/specs/map-objects/spec.md`, and that a
/// crate that is switched off does not stand in the way.
#[test]
fn things_that_can_move_stop_the_player_if_they_are_there() {
    let stops_at = |keys: &str| {
        let dir = temporary();
        let mut file = map();
        file.static_props = static_props(&[]);
        file.lumps[0].pop();
        let entity = format!("{{\n\"origin\" \"100 130 0\"\n{keys}\n}}\0");
        file.lumps[0].extend(entity.into_bytes());
        let path = dir.path().join(GAME).join(format!("maps/{MAP}.bsp"));
        write_file(&path, file.encode());
        let mut game = Game::open(dir.path(), GAME).unwrap();
        let map = game.open_map(MAP.as_ref()).unwrap();
        let models = Models::load(&game, &map);
        let solids = Solids::new(&map, &models);
        assert_eq!(solids.warnings, [""; 0]);
        // What is switched off only the logic of the map knows.
        let world = headwater_game::Game::new(map.into(), solids, true).world;
        let mut player = stand(&world, [40.0, 130.0, 1.0]);
        go(&world, &mut player, Some(EAST), 0.7).x + PLACEHOLDERS.width / 2.0
    };
    let model = format!("\"model\" \"{CRATE}\"");
    let physics = format!("\"classname\" \"prop_physics\"\n{model}");
    assert!((stops_at(&physics) - 84.0).abs() < 0.1);
    assert!(stops_at(&format!("{physics}\n\"StartDisabled\" \"1\"")) > 120.0);
    let dynamic = format!("\"classname\" \"prop_dynamic\"\n{model}");
    assert!((stops_at(&format!("{dynamic}\n\"solid\" \"6\"")) - 84.0).abs() < 0.1);
    assert!(stops_at(&format!("{dynamic}\n\"solid\" \"0\"")) > 120.0);
    // The torso of a person reaches 4 units to the west if the person looks to the north.
    let person = format!("\"classname\" \"npc_someone\"\n\"model\" \"{PUPPET}\"");
    let edge = stops_at(&format!("{person}\n\"angles\" \"0 270 0\""));
    assert!((edge - 96.0).abs() < 0.1, "{edge}");
}

#[test]
fn a_flat_body_still_stops_the_player() {
    let flat = |game: &Path| {
        let mut model = headwater_test_game::crate_model();
        // A sheet of paper that stands upright across the way.
        model.bodies = vec![[[0.0, -16.0, 0.0], [0.0, 16.0, 32.0]]];
        write_file(&game.join("models/lantern/crate.phy"), model.phy());
    };
    let solids = solids_with(&[Prop::new(CRATE, [100.0, 130.0, 0.0])], flat);
    let world = collision(solids);
    let mut player = stand(&world, [40.0, 130.0, 1.0]);
    let feet = go(&world, &mut player, Some(EAST), 2.0);
    let edge = feet.x + PLACEHOLDERS.width / 2.0;
    assert!((edge - 100.0).abs() < 0.1, "{feet}");
}

#[test]
fn a_brush_below_a_displacement_stays_solid_and_is_reported() {
    // The whole hill lower than its flat face, inside the brush below it.
    let sunken = |depth: f32| {
        let mut file = map();
        for vertex in file.lumps[33].as_chunks_mut::<20>().0 {
            vertex[12..16].copy_from_slice(&(-depth).to_le_bytes());
        }
        file
    };
    let is_report = |line: &String| line.contains("inside a solid brush: 1, first: 0 at [");
    // Up to 8 units make no difference to the player.
    for (depth, is_reported) in [(30.0, true), (8.0, false)] {
        let solids = solids(&sunken(depth));
        let warnings = &solids.warnings;
        assert_eq!(warnings.iter().any(is_report), is_reported, "{warnings:?}");
        let world = collision(solids);
        let mut player = stand(&world, [96.0, 288.0, 1.0]);
        assert!(go(&world, &mut player, None, 0.5).z.abs() < 0.1);
    }
    // The ground itself is solid too: without the brush below the player falls down to it.
    let mut file = sunken(30.0);
    let map_as_read = Map::read(&file.encode()).unwrap();
    let base = map_as_read.faces[map_as_read.displacements[0].as_ref().unwrap().face].plane;
    let has_corner = |brush: &headwater_formats::bsp::Brush| {
        let sides = &map_as_read.brush_sides[brush.sides.clone()];
        let has = |normal: [f32; 3], distance: f32| {
            sides.iter().any(|side| {
                let plane = map_as_read.planes[side.plane];
                plane.normal == normal && plane.distance == distance
            })
        };
        sides.iter().any(|side| side.plane == base)
            && has([0.0, 1.0, 0.0], 352.0)
            && has([0.0, -1.0, 0.0], -224.0)
    };
    let brush = map_as_read.brushes.iter().position(has_corner).unwrap();
    file.lumps[BRUSHES][brush * 12 + 8..][..4].fill(0);
    let world = world(&file);
    let mut player = stand(&world, [96.0, 288.0, 1.0]);
    assert!((go(&world, &mut player, None, 0.5).z + 30.0).abs() < 0.1);
}

#[test]
fn damaged_brushes_are_reported_and_left_out() {
    let whole = solids(&map()).pieces.len();
    let check = |file: &MapFile, reason: &str| {
        let solids = solids(file);
        let has = solids.warnings.iter().any(|line| line.contains(reason));
        assert!(has, "{reason}: {:?}", solids.warnings);
        assert!(
            solids
                .pieces
                .iter()
                .flatten()
                .all(|corner| corner.is_finite())
        );
        // Whatever is left can be walked on.
        let world = collision(solids);
        let mut player = Player::new(PLACEHOLDERS, dvec3(256.0, 336.0, 16.0));
        player.stop_flying(&world);
        for _ in 0..50 {
            player.tick(&Controls::default(), &world);
        }
        assert!(player.feet().is_finite());
    };

    // The first brush loses the plane of one side to its neighbour.
    let mut open = map();
    open.lumps[BRUSHSIDES].copy_within(8..10, 0);
    check(&open, "do not close it");
    // Two opposite sides in one plane.
    let mut flat = map();
    let first_plane = usize::from(u16::from_le_bytes([
        flat.lumps[BRUSHSIDES][0],
        flat.lumps[BRUSHSIDES][1],
    ]));
    let start = first_plane * 20;
    let mut opposite = flat.lumps[PLANES][start..start + 20].to_vec();
    for value in opposite.as_chunks_mut::<4>().0.iter_mut().take(4) {
        *value = (-f32::from_le_bytes(*value)).to_le_bytes();
    }
    let number = (flat.lumps[PLANES].len() / 20) as u16;
    flat.lumps[PLANES].extend(opposite);
    flat.lumps[BRUSHSIDES][8..10].copy_from_slice(&number.to_le_bytes());
    check(&flat, "no volume");

    let mut empty = map();
    empty.lumps[DISPLACEMENTS].clear();
    for lump in [BRUSHES, BRUSHSIDES, LEAFBRUSHES, 33, 48] {
        empty.lumps[lump].clear();
    }
    for leaf in empty.lumps[10].as_chunks_mut::<32>().0 {
        leaf[24..28].fill(0);
    }
    for face in empty.lumps[7].as_chunks_mut::<56>().0 {
        face[12..14].fill(0xff);
    }
    check(&empty, "nothing in the map is solid");

    // Vertices of the ground beyond any map.
    let mut wild = map();
    for vertex in wild.lumps[33].as_chunks_mut::<20>().0.iter_mut().step_by(2) {
        for value in &mut vertex.as_chunks_mut::<4>().0[..4] {
            *value = 9e5_f32.to_le_bytes();
        }
    }
    check(&wild, "triangles of displacements");
    assert_eq!(solids(&map()).pieces.len(), whole);
}

#[test]
fn brushes_that_would_take_forever_are_left_out() {
    let mut file = map();
    // Every brush has all of 60000 sides.
    let sides = file.lumps[BRUSHSIDES].repeat(300);
    let count = (sides.len() / 8) as i32;
    assert!(count > 50000);
    file.lumps[BRUSHSIDES] = sides;
    for brush in file.lumps[BRUSHES].as_chunks_mut::<12>().0 {
        brush[..4].copy_from_slice(&0_i32.to_le_bytes());
        brush[4..8].copy_from_slice(&count.to_le_bytes());
    }
    let warnings = solids(&file).warnings;
    assert!(
        warnings.iter().any(|w| w.contains("too many sides")),
        "{warnings:?}"
    );
}

#[test]
fn a_crowd_of_brushes_is_walked_through() {
    const SIDE: u16 = 100;
    let file = crowded_map(SIDE);
    let solids = solids(&file);
    assert!(solids.pieces.len() > 10_000);
    let world = collision(solids);
    let [x, y, _] = Vec3::from(CROWD).as_dvec3().to_array();
    let step = f64::from(CROWD_STEP);
    let mut player = stand(&world, [x - 100.0, y + step * 0.75, 1.0]);
    // Between the pillars, then across them.
    let feet = go(&world, &mut player, Some(EAST), 5.0);
    assert!(feet.x > x + 600.0 && feet.z < 0.1, "{feet}");
    go(&world, &mut player, Some(60.0), 5.0);
}
