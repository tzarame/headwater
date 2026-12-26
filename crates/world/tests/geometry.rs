//! Triangles made from the faces of the test map, their light, the sky, and the places of things.

use std::ffi::OsStr;

use glam::{Affine3A, DAffine3, DVec3, Vec2, Vec3};
use headwater_files::Game;
use headwater_formats::bsp::{FaceLight, Map};
use headwater_test_game::{
    DIRECTED_LIGHT, EmbeddedFile, GAME, LampFile, MAP, MapFile, PLAYER_START, SKY_CAMERA, Sticker,
    lamps, light, map, stickers, temporary, write_file,
};
use headwater_world::air::Fog;
use headwater_world::direct::{Direct, Luxel};
use headwater_world::figures::Figures;
use headwater_world::films::{Film, Lens, Pane, Showing};
use headwater_world::geometry::{Geometry, NO_LIGHT, Surface, Vertex};
use headwater_world::light::{Atlas, Styles, Wanted};
use headwater_world::materials::Materials;
use headwater_world::models::Models;
use headwater_world::placement::{self, View};
use headwater_world::sky::Openings;

const ENTITIES: usize = 0;
const PLANES: usize = 1;
const VERTEXES: usize = 3;
const VISIBILITY: usize = 4;
const NODES: usize = 5;
const TEXINFO: usize = 6;
const FACES: usize = 7;
const LIGHTING: usize = 8;
const LEAFS: usize = 10;
const EDGES: usize = 12;
const SURFEDGES: usize = 13;
const WORLDLIGHTS: usize = 15;
const LEAFBRUSHES: usize = 17;
const BRUSHES: usize = 18;
const BRUSHSIDES: usize = 19;
const DISPLACEMENTS: usize = 26;
const OVERLAYS: usize = 45;
const DISPLACEMENT_VERTICES: usize = 33;
const PRIMITIVES: usize = 37;
const PRIMINDICES: usize = 39;
const DISPLACEMENT_TRIANGLES: usize = 48;

struct Built {
    map: Map,
    models: Models,
    materials: Materials,
    geometry: Geometry,
}

fn build(file: &MapFile) -> Built {
    let dir = temporary();
    let path = dir.path().join(format!("{GAME}/maps/{MAP}.bsp"));
    write_file(&path, file.encode());
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let map = game.open_map(OsStr::new(MAP)).unwrap();
    let models = Models::load(&game, &map);
    let materials = Materials::load(&game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    Built {
        map,
        models,
        materials,
        geometry,
    }
}

impl Built {
    fn surfaces(&self, material: &str) -> Vec<&Surface> {
        let file = format!("materials/{material}.vmt");
        let has_name = |s: &&Surface| self.materials.materials[s.material].name == file;
        self.geometry.surfaces.iter().filter(has_name).collect()
    }

    fn triangles(&self, surface: &Surface) -> Vec<[Vertex; 3]> {
        let indices = &self.geometry.indices[surface.indices.clone()];
        let vertex = |n: u32| self.geometry.vertices[n as usize];
        let (triangles, rest) = indices.as_chunks::<3>();
        assert!(rest.is_empty());
        triangles.iter().map(|t| t.map(vertex)).collect()
    }
}

/// The normal of the side from which the triangle looks clockwise, as long as twice its area.
fn visible_side([a, b, c]: [Vertex; 3]) -> Vec3 {
    let [a, b, c] = [a, b, c].map(|vertex| Vec3::from(vertex.position));
    (c - a).cross(b - a)
}

/// A map with this text instead of the part of its entities.
fn with_entities(from: &str, to: &str) -> MapFile {
    let mut file = map();
    let text = String::from_utf8(file.lumps[ENTITIES].clone()).unwrap();
    assert!(text.contains(from));
    file.lumps[ENTITIES] = text.replace(from, to).into_bytes();
    file
}

fn displacement_vertex(direction: Vec3, distance: f32, alpha: f32) -> Vec<u8> {
    let [x, y, z] = direction.to_array();
    let numbers = [x, y, z, distance, alpha];
    numbers
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

#[test]
fn only_what_can_be_seen_is_there() {
    let built = build(&map());
    let mut names: Vec<_> = built
        .geometry
        .surfaces
        .iter()
        .map(|surface| built.materials.materials[surface.material].name.as_str())
        .collect();
    names.sort_unstable();
    names.dedup();
    let expected = [
        "brick", "embedded", "floor", "glass", "grate", "ground", "poster", "wall", "water",
    ];
    assert_eq!(
        names,
        expected.map(|n| format!("materials/lantern/{n}.vmt"))
    );
    // The world and the door, each face once, and a sticker on one of them.
    let surfaces = built.geometry.surfaces.iter();
    let (own, stickers): (Vec<_>, Vec<_>) = surfaces.partition(|surface| surface.layer == 0);
    assert_eq!(stickers.len(), 1);
    let mut faces: Vec<_> = own.iter().map(|surface| surface.face).collect();
    let count = faces.len();
    faces.sort_unstable();
    faces.dedup();
    assert_eq!(faces.len(), count);
    let door = built.map.models[1].faces.clone();
    assert_eq!(faces.iter().filter(|face| door.contains(face)).count(), 6);
}

#[test]
fn triangles_cover_the_faces_and_look_the_right_way() {
    let built = build(&map());
    let surfaces = built.geometry.surfaces.iter();
    for surface in surfaces.filter(|surface| surface.layer == 0) {
        let face = &built.map.faces[surface.face];
        let normal = Vec3::from(built.map.planes[face.plane].normal);
        let mut area = 0.0;
        for triangle in built.triangles(surface) {
            let side = visible_side(triangle);
            assert!(side.dot(normal) > 0.0, "{surface:?}");
            area += side.dot(normal) / 2.0;
            for vertex in triangle {
                assert!((Vec3::from(vertex.normal).length() - 1.0).abs() < 1e-4);
            }
        }
        // For the hill this is its shadow on the flat face.
        assert!((area - face.area).abs() < 0.01 * face.area, "{surface:?}");
    }
}

#[test]
fn a_texture_lies_as_the_map_and_the_material_say() {
    let built = build(&map());
    let floor = built.surfaces("lantern/floor")[0];
    for vertex in built.triangles(floor).as_flattened() {
        let [x, y, _] = vertex.position;
        // 4 texels for each unit, 64 in the texture; t goes against y.
        if vertex.normal == [0.0, 0.0, 1.0] {
            assert_eq!(vertex.uv, [x / 16.0, -y / 16.0]);
        }
    }
    // The material scales its texture twice around the middle.
    let top = |triangle: &[Vertex; 3]| triangle[0].normal == [0.0, 0.0, 1.0];
    let brick = built.surfaces("lantern/brick");
    let triangles: Vec<_> = brick.iter().flat_map(|s| built.triangles(s)).collect();
    let step = triangles.iter().find(|triangle| top(triangle)).unwrap();
    for vertex in step {
        let [x, y, _] = vertex.position;
        let expected = [x / 16.0, -y / 16.0].map(|value| (value - 0.5) * 2.0 + 0.5);
        assert_eq!(vertex.uv, expected);
    }
}

#[test]
fn a_material_can_turn_its_texture() {
    let mut file = map();
    let text = "LightmappedGeneric { $basetexture lantern/floor \
                $basetexturetransform \"center 0 0 scale 1 1 rotate -90 translate 0 0\" }";
    file.embedded.push(EmbeddedFile {
        name: "materials/lantern/floor.vmt".to_owned(),
        data: text.into(),
    });
    let (plain, turned) = (build(&map()), build(&file));
    let vertices = |built: &Built| {
        let floor = built.surfaces("lantern/floor")[0].clone();
        built.triangles(&floor).as_flattened().to_vec()
    };
    for (plain, turned) in vertices(&plain).iter().zip(vertices(&turned)) {
        // The right end of the picture comes to where its lower end was: clockwise.
        let [u, v] = plain.uv;
        let is_near = Vec2::from(turned.uv).abs_diff_eq(Vec2::new(v, -u), 1e-4);
        assert!(is_near, "{:?} {:?}", plain.uv, turned.uv);
    }
}

/// A corner on a straight edge gets lost if the triangles are chosen without care.
#[test]
fn ready_triangles_of_the_map_are_used() {
    let whole = build(&map());
    let number = whole.surfaces("lantern/floor")[0].face;
    let face = &whole.map.faces[number];
    let polygon = &whole.map.polygons[face.polygon.clone()];
    let [a, b, c, d] = [0, 1, 2, 3].map(|n| polygon[n]);
    let point = |n: u16| Vec3::from(whole.map.vertices[usize::from(n)]);

    // The same face with another corner in the middle of its first edge.
    let mut file = map();
    let middle = whole.map.vertices.len() as u16;
    let bytes =
        |numbers: &[u16]| -> Vec<u8> { numbers.iter().flat_map(|n| n.to_le_bytes()).collect() };
    let numbers = point(a).midpoint(point(b)).to_array();
    file.lumps[VERTEXES].extend(numbers.map(f32::to_le_bytes).as_flattened());
    let first_edge = (file.lumps[EDGES].len() / 4) as i32;
    file.lumps[EDGES].extend(bytes(&[a, middle, middle, b, b, c, c, d, d, a]));
    let first = (file.lumps[SURFEDGES].len() / 4) as i32;
    let edges = (first_edge..first_edge + 5).flat_map(i32::to_le_bytes);
    file.lumps[SURFEDGES].extend(edges);
    let record = &mut file.lumps[FACES][number * 56..][..56];
    record[4..8].copy_from_slice(&first.to_le_bytes());
    record[8..10].copy_from_slice(&5_u16.to_le_bytes());
    let flat = |built: &Built| {
        let surface = built.geometry.surfaces.iter().find(|s| s.face == number);
        let triangles = built.triangles(surface.unwrap());
        let count = triangles.len();
        let is_flat = |triangle: &[Vertex; 3]| visible_side(*triangle).length() < 1e-3;
        (count, triangles.into_iter().filter(is_flat).count())
    };
    assert_eq!(flat(&build(&file)), (3, 1), "the new corner is lost");

    // The compiler starts at the new corner.
    file.lumps[PRIMITIVES] = bytes(&[0, 0, 9, 0, 0]);
    file.lumps[PRIMINDICES] = bytes(&[1, 2, 3, 1, 3, 4, 1, 4, 0]);
    file.lumps[FACES][number * 56 + 48] = 1;
    let built = build(&file);
    assert_eq!(flat(&built), (3, 0));
    let surface = built.geometry.surfaces.iter().find(|s| s.face == number);
    let sides = built
        .triangles(surface.unwrap())
        .into_iter()
        .map(visible_side);
    let area = sides.map(|side| side.length() / 2.0).sum::<f32>();
    assert!((area - face.area).abs() < 0.01 * face.area);
}

#[test]
fn volumes_and_hidden_entities_are_not_drawn() {
    let door = "\"classname\" \"func_door\"\n\"targetname\" \"door\"";
    let count = |file: &MapFile| {
        let built = build(file);
        let faces = built.map.models[1].faces.clone();
        let surfaces = built.geometry.surfaces.iter();
        surfaces.filter(|s| faces.contains(&s.face)).count()
    };
    for (class, mode, expected) in [
        ("func_door", "0", 6),
        // Some triggers have an ordinary material.
        ("Trigger_Multiple", "0", 0),
        ("func_door", "10", 0),
    ] {
        let text = format!("\"classname\" \"{class}\"\n\"rendermode\" \"{mode}\"");
        assert_eq!(count(&with_entities(door, &text)), expected, "{class}");
    }
}

#[test]
fn entities_stand_where_their_text_says() {
    let text = "\"model\" \"*1\"";
    // Turned to the left around the corner of the map, then moved.
    let moved = format!("{text}\n\"origin\" \"300 20 5\"\n\"angles\" \"0 90 0\"");
    let built = build(&with_entities(text, &moved));
    let door = built.map.models[1].faces.clone();
    let surfaces = built.geometry.surfaces.iter();
    let points: Vec<Vec3> = surfaces
        .filter(|surface| door.contains(&surface.face))
        .flat_map(|surface| built.triangles(surface))
        .flat_map(|triangle| {
            let side = visible_side(triangle).normalize();
            assert!(side.abs_diff_eq(triangle[0].normal.into(), 1e-4));
            triangle.map(|vertex| vertex.position.into())
        })
        .collect();
    let min = points.iter().copied().reduce(Vec3::min).unwrap();
    let max = points.iter().copied().reduce(Vec3::max).unwrap();
    // The door reaches from (2, 120, 0) to (10, 184, 112): x becomes y, y becomes -x.
    assert!(min.abs_diff_eq(Vec3::new(300.0 - 184.0, 22.0, 5.0), 1e-3));
    assert!(max.abs_diff_eq(Vec3::new(300.0 - 120.0, 30.0, 117.0), 1e-3));
}

#[test]
fn the_grid_of_a_displacement_starts_at_its_corner() {
    // Every vertex has its own height, and alpha grows with its number.
    let mut file = map();
    let up = |n: u16| displacement_vertex(Vec3::Z, f32::from(n), f32::from(n) * 10.0);
    file.lumps[DISPLACEMENT_VERTICES] = (0..25).flat_map(up).collect();

    for (x, y) in [(32.0, 224.0), (160.0, 224.0), (160.0, 352.0), (32.0, 352.0)] {
        check_grid(&mut file, Vec3::new(x, y, 0.0));
    }
}

/// `start` is a corner of the face.
fn check_grid(file: &mut MapFile, start: Vec3) {
    let bytes = start.to_array().map(f32::to_le_bytes);
    file.lumps[DISPLACEMENTS][..12].copy_from_slice(bytes.as_flattened());
    let built = build(file);
    let ground = built.surfaces("lantern/ground")[0];
    let face = &built.map.faces[ground.face];
    let corners: Vec<Vec3> = built.map.polygons[face.polygon.clone()]
        .iter()
        .map(|n| built.map.vertices[usize::from(*n)].into())
        .collect();
    let first = corners.iter().position(|corner| *corner == start).unwrap();
    let corner = |n: usize| corners[(first + n) % 4];
    let triangles = built.triangles(ground);
    assert_eq!(triangles.len(), 32);
    let vertex = |height: f32| {
        let mut all = triangles.as_flattened().iter();
        *all.find(|vertex| vertex.position[2] == height).unwrap()
    };
    let flat = |height| Vec3::from(vertex(height).position).with_z(0.0);
    assert_eq!(flat(0.0), start);
    assert_eq!(flat(4.0), corner(3), "the end of the first row");
    assert_eq!(flat(2.0), start.midpoint(corner(3)));
    assert_eq!(flat(20.0), corner(1), "the start of the last row");
    assert_eq!(flat(24.0), corner(2));
    assert_eq!(vertex(12.0).blend, 120.0 / 255.0);

    for triangle in &triangles {
        assert!(visible_side(*triangle).z > 0.0);
    }
    // Which corners of a cell a diagonal joins: the diagonals of neighbouring cells meet.
    let joins = |a: f32, b: f32| {
        let has = |t: &&[Vertex; 3], z| t.iter().any(|v| v.position[2] == z);
        triangles.iter().filter(|t| has(t, a) && has(t, b)).count() == 2
    };
    for row in 0..4 {
        for column in 0..4 {
            let at = |row: i32, column: i32| (row * 5 + column) as f32;
            let one = joins(at(row, column), at(row + 1, column + 1));
            let other = joins(at(row, column + 1), at(row + 1, column));
            let is_even = (row + column) % 2 == 0;
            assert_eq!((one, other), (is_even, !is_even), "{row} {column}");
        }
    }
}

#[test]
fn a_texture_does_not_follow_the_vertices_of_a_displacement() {
    let mut file = map();
    let aside = displacement_vertex(Vec3::X, 8.0, 0.0);
    file.lumps[DISPLACEMENT_VERTICES] = aside.repeat(25);
    let built = build(&file);
    let ground = built.surfaces("lantern/ground")[0];
    for vertex in built.triangles(ground).as_flattened() {
        let [x, y, _] = vertex.position;
        assert_eq!(vertex.uv, [(x - 8.0) / 16.0, -y / 16.0]);
    }
}

#[test]
fn neighbouring_displacements_have_no_visible_border() {
    let plain = build(&map());
    // The piece of floor behind the hill, which shares the whole side y = 352 with it.
    let is_neighbour = |surface: &&&Surface| {
        let triangles = plain.triangles(surface);
        let points = triangles.as_flattened();
        points.iter().all(|vertex| {
            let [x, y, z] = vertex.position;
            (32.0..=160.0).contains(&x) && y >= 352.0 && z == 0.0
        })
    };
    let floors = plain.surfaces("lantern/floor");
    let face = floors.iter().find(is_neighbour).unwrap().face;

    let mut file = map();
    file.lumps[FACES][face * 56 + 12..][..2].copy_from_slice(&1_i16.to_le_bytes());
    let mut info = file.lumps[DISPLACEMENTS].clone();
    // Starts at the first corner of the face.
    let polygon = plain.map.faces[face].polygon.clone();
    let corners = polygon.map(|n| plain.map.vertices[usize::from(plain.map.polygons[n])]);
    let start = corners.clone().next().unwrap();
    for (at, value) in start.into_iter().enumerate() {
        info[at * 4..at * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    info[12..16].copy_from_slice(&25_i32.to_le_bytes());
    info[16..20].copy_from_slice(&32_i32.to_le_bytes());
    info[36..38].copy_from_slice(&(face as u16).to_le_bytes());
    file.lumps[DISPLACEMENTS].extend(info);
    // Tilted: higher at one side than at the other.
    let side = |n: u16| displacement_vertex(Vec3::Z, f32::from(n % 5 * 4), 0.0);
    file.lumps[DISPLACEMENT_VERTICES].extend((0..25).flat_map(side));
    let triangles = file.lumps[DISPLACEMENT_TRIANGLES].clone();
    file.lumps[DISPLACEMENT_TRIANGLES].extend(triangles);

    let built = build(&file);
    assert_eq!(built.map.displacements.iter().flatten().count(), 2);
    let vertices = |face: usize| {
        let surface = built.geometry.surfaces.iter().find(|s| s.face == face);
        built.triangles(surface.unwrap()).as_flattened().to_vec()
    };
    let hill = vertices(built.map.displacements[0].as_ref().unwrap().face);
    let mut shared = 0;
    for a in vertices(face) {
        for b in hill.iter().filter(|b| b.position == a.position) {
            assert_eq!(a.normal, b.normal);
            shared += 1;
        }
    }
    assert!(shared > 0, "the two touch");
}

#[test]
fn the_player_starts_where_the_map_says() {
    let start = placement::start(&build(&map()).map);
    assert_eq!(start, Some((PLAYER_START.into(), [0.0, 270.0, 0.0])));

    // The one marked as the main one wins over the first.
    let text = "{\n\"classname\" \"info_lantern\"\n\"origin\" \"300 340 0\"";
    let marked = "{\n\"classname\" \"info_player_start\"\n\"spawnflags\" \"1\"\n\
                  \"origin\" \"300 340 0\"";
    let built = build(&with_entities(text, marked));
    let (origin, _) = placement::start(&built.map).unwrap();
    assert_eq!(origin, Vec3::new(300.0, 340.0, 0.0));

    let built = build(&with_entities("info_player_start", "info_nothing"));
    assert_eq!(placement::start(&built.map), None);
}

#[test]
fn angles_turn_as_the_description_says() {
    let turn = |angles, axis| placement::rotation(angles) * axis;
    let is_near = |a: Vec3, b: Vec3| assert!(a.abs_diff_eq(b, 1e-5), "{a} {b}");
    is_near(turn([0.0, 90.0, 0.0], Vec3::X), Vec3::Y);
    is_near(turn([90.0, 0.0, 0.0], Vec3::X), -Vec3::Z);
    is_near(turn([0.0, 0.0, 90.0], Vec3::Y), Vec3::Z);
    // Pitch first, then yaw.
    is_near(turn([90.0, 90.0, 0.0], Vec3::X), -Vec3::Z);
    is_near(turn([90.0, 90.0, 0.0], Vec3::Z), Vec3::Y);
}

impl Built {
    /// Everything that can have light: in the map and in the small room of the sky.
    fn all_surfaces(&self) -> impl Iterator<Item = &Surface> {
        self.geometry.surfaces.iter().chain(&self.geometry.distant)
    }

    /// Red, green and blue as the graphics card smooths them, where 255 is full brightness.
    fn light_at(&self, place: [f32; 2]) -> [f32; 3] {
        let Atlas { size, samples, .. } = &self.geometry.light;
        let [x, y] = [0, 1].map(|axis| place[axis] * size[axis] as f32 - 0.5);
        let mut sum = [0.0; 3];
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let share = |value: f32, step| (1.0 - step as f32 - value.fract()).abs();
            let [r, g, b, exponent] = samples[(y as usize + dy) * size[0] + x as usize + dx];
            let share = share(x, dx) * share(y, dy) * f32::from(exponent as i8).exp2();
            for (sum, value) in sum.iter_mut().zip([r, g, b]) {
                *sum += share * f32::from(value);
            }
        }
        sum
    }

    /// Numbers of the faces that have no baked light although their material wants it.
    fn dark_faces(&self) -> Vec<usize> {
        let is_dark = |surface: &&Surface| {
            let triangles = self.triangles(surface);
            let vertices = triangles.as_flattened();
            let dark = vertices.iter().filter(|vertex| vertex.light == NO_LIGHT);
            let count = dark.count();
            assert!(count == 0 || count == vertices.len(), "{surface:?}");
            self.materials.materials[surface.material].is_lit && count > 0
        };
        let dark = self.all_surfaces().filter(is_dark);
        dark.map(|surface| surface.face).collect()
    }
}

#[test]
fn every_place_has_the_light_that_the_map_gives_it() {
    let built = build(&map());
    assert_eq!(built.dark_faces(), [0; 0]);
    let (mut lit, mut unlit) = (0, 0);
    for surface in built.all_surfaces() {
        let face = &built.map.faces[surface.face];
        let normal = Vec3::from(built.map.planes[face.plane].normal);
        for triangle in built.triangles(surface) {
            if !built.materials.materials[surface.material].is_lit {
                assert!(triangle.iter().all(|vertex| vertex.light == NO_LIGHT));
                unlit += 1;
                continue;
            }
            // The corners and a place inside. The light of the hill is that of the flat face.
            let middle = |values: [f32; 3]| values[0] * 0.5 + values[1] * 0.3 + values[2] * 0.2;
            let inside = Vertex {
                position: [0, 1, 2].map(|axis| middle(triangle.map(|v| v.position[axis]))),
                light: [0, 1].map(|axis| middle(triangle.map(|v| v.light[axis]))),
                ..triangle[0]
            };
            for vertex in triangle.into_iter().chain([inside]) {
                let mut point = vertex.position.map(f64::from);
                if face.displacement.is_some() {
                    point[2] = 0.0;
                }
                let expected = light(point, normal.to_array().map(f64::from));
                let seen = built.light_at(vertex.light);
                let is_near = (0..3).all(|n| (seen[n] - expected[n] as f32).abs() < 1.5);
                assert!(is_near, "{point:?}: {seen:?} {expected:?}");
                lit += 1;
            }
        }
    }
    assert!(lit > 500 && unlit == 2, "{lit} {unlit}");
    assert_eq!(built.geometry.warnings, [""; 0]);
}

/// The ceiling has a second, red lamp of the style 1.
#[test]
fn lamps_that_shine_at_the_start_are_added() {
    let red = [200.0, 30.0, 20.0];
    let lamp = |class: &str, style: u32, flags: u32| {
        format!(
            "{{\n\"classname\" \"{class}\"\n\"style\" \"{style}\"\n\"spawnflags\" \"{flags}\"\n}}\n"
        )
    };
    for (lamps, is_on) in [
        (lamp("light", 1, 0), true),
        (lamp("Light_Spot", 1, 2), true),
        (lamp("light", 1, 1), false),
        (lamp("light", 1, 1) + &lamp("light_spot", 1, 0), true),
        (lamp("light", 2, 0), false),
        (lamp("light_dynamic", 1, 0), false),
    ] {
        let mut file = map();
        file.lumps[0].splice(..0, lamps.bytes());
        let built = build(&file);
        let ceiling = built.surfaces("lantern/wall").into_iter().find(|surface| {
            let plane = &built.map.planes[built.map.faces[surface.face].plane];
            plane.normal[2] < -0.9
        });
        for vertex in built.triangles(ceiling.unwrap()).as_flattened() {
            let own = light(vertex.position.map(f64::from), [0.0, 0.0, -1.0]);
            let seen = built.light_at(vertex.light);
            for channel in 0..3 {
                let expected = own[channel] as f32 + if is_on { red[channel] } else { 0.0 };
                assert!(
                    (seen[channel] - expected).abs() < 2.5,
                    "{lamps}: {seen:?} {own:?}"
                );
            }
        }
    }
}

#[test]
fn light_of_different_faces_never_touches() {
    let map = Map::read(&map().encode()).unwrap();
    let faces = map.faces.iter().filter_map(|face| face.light.as_ref());
    let mut faces: Vec<_> = faces.cloned().collect();
    // Much more than one picture can hold. No sample is read, because its lamp is switched off.
    let large = FaceLight {
        styles: [5, 255, 255, 255],
        style_count: 1,
        maps: 1,
        size: [256, 256],
        ..faces[0].clone()
    };
    faces.extend(vec![large; 300]);
    // Every other face with several maps wants all of them.
    let faces = faces.iter().enumerate();
    let faces: Vec<_> = faces
        .map(|(n, face)| Wanted::new(face, n % 2 == 0))
        .collect();
    let directed = faces.iter().filter(|wanted| wanted.step() > 0).count();
    assert!(directed > 5 && directed < 100, "{directed}");
    let (atlas, places) = Atlas::new(&map.light, &faces, &Styles::at_start(&map));
    assert!(
        atlas.size.iter().all(|side| *side <= 4096),
        "{:?}",
        atlas.size
    );
    assert_eq!(atlas.samples.len(), atlas.size[0] * atlas.size[1]);
    let mut is_used = vec![false; atlas.samples.len()];
    let mut placed = 0;
    for (wanted, place) in faces.iter().zip(&places) {
        let Some([first_left, top]) = *place else {
            continue;
        };
        placed += 1;
        let face = wanted.light;
        let maps = if wanted.step() > 0 { 4 } else { 1 };
        for left in (0..maps).map(|map| first_left + map * wanted.step()) {
            // With the border of repeated samples.
            for y in top - 1..=top + face.size[1] {
                for x in left - 1..=left + face.size[0] {
                    assert!(x < atlas.size[0]);
                    let at = |x: usize, y: usize| y * atlas.size[0] + x;
                    assert!(!std::mem::replace(&mut is_used[at(x, y)], true));
                    let nearest = at(
                        x.clamp(left, left + face.size[0] - 1),
                        y.clamp(top, top + face.size[1] - 1),
                    );
                    assert_eq!(atlas.samples[at(x, y)], atlas.samples[nearest]);
                }
            }
        }
    }
    assert!(placed > 200 && placed < faces.len(), "{placed}");
}

#[test]
fn damaged_light_costs_only_its_face() {
    let whole = build(&map());
    let face = whole.surfaces("lantern/floor")[0].face;
    for (offset, bytes, warning) in [
        // The first luxel moves away, the width shrinks, and there is no light at all.
        (28, 1000_i32, "do not fit"),
        (28, i32::MIN, "do not fit"),
        (36, 0, "do not fit"),
        (20, -1, "should have light but have none"),
    ] {
        let mut file = map();
        file.lumps[FACES][face * 56 + offset..][..4].copy_from_slice(&bytes.to_le_bytes());
        let built = build(&file);
        assert_eq!(built.dark_faces(), [face], "{offset} {bytes}");
        let warnings = &built.geometry.warnings;
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains(warning), "{warnings:?}");
        assert_eq!(built.geometry.surfaces.len(), whole.geometry.surfaces.len());
    }

    // The map says that it has no light for these surfaces, so nothing is wrong.
    let mut file = map();
    let info = whole.map.faces[face].texture_info.unwrap();
    for (number, face) in whole.map.faces.iter().enumerate() {
        if face.texture_info == Some(info) {
            file.lumps[FACES][number * 56 + 20..][..4].fill(0xff);
        }
    }
    file.lumps[TEXINFO][info * 72 + 64..][..4].copy_from_slice(&0x400_u32.to_le_bytes());
    let built = build(&file);
    assert!(built.dark_faces().contains(&face));
    assert_eq!(built.geometry.warnings, [""; 0]);

    // Numbers so large that sums of them are no numbers any more.
    let mut file = map();
    for info in file.lumps[TEXINFO].chunks_mut(72) {
        for (at, value) in [(32, f32::MAX), (36, f32::MIN), (40, f32::MAX)] {
            info[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    let built = build(&file);
    let mut vertices = built.geometry.vertices.iter();
    assert!(vertices.all(|v| v.light.iter().all(|value| value.is_finite())));
    assert!(built.dark_faces().len() > 10);

    // A map without any light says so while it is read, and not again for every face.
    let mut file = map();
    file.lumps[LIGHTING].clear();
    let built = build(&file);
    assert_eq!(built.dark_faces().len(), whole.all_surfaces().count() - 1);
    assert_eq!(built.geometry.warnings, [""; 0]);
}

#[test]
fn lamps_of_other_styles_leave_their_faces_black() {
    let whole = build(&map());
    let face = whole.surfaces("lantern/floor")[0].face;
    let mut file = map();
    file.lumps[FACES][face * 56 + 16] = 7;
    let built = build(&file);
    assert_eq!(built.dark_faces(), [0; 0]);
    let surface = built.geometry.surfaces.iter().find(|s| s.face == face);
    for vertex in built.triangles(surface.unwrap()).as_flattened() {
        assert_eq!(built.light_at(vertex.light), [0.0; 3]);
    }
}

#[test]
fn light_on_the_ground_is_spread_evenly_over_the_grid() {
    let corners = [(32.0, 224.0), (160.0, 224.0), (160.0, 352.0), (32.0, 352.0)];
    for (number, (x, y)) in corners.into_iter().enumerate() {
        let start = Vec3::new(x, y, 0.0);
        let mut file = map();
        let bytes = start.to_array().map(f32::to_le_bytes);
        file.lumps[DISPLACEMENTS][..12].copy_from_slice(bytes.as_flattened());
        let face = build(&file).map.displacements[0].as_ref().unwrap().face;
        // Another number of samples than the size of the flat face asks for: 4 x 6.
        let record = &mut file.lumps[FACES][face * 56 + 36..][..8];
        record.copy_from_slice([3_i32, 5].map(i32::to_le_bytes).as_flattened());
        let built = build(&file);
        assert_eq!(built.dark_faces(), [0; 0]);
        let ground = built.surfaces("lantern/ground")[0];
        let polygon = built.map.faces[face].polygon.clone();
        let polygon = &built.map.polygons[polygon];
        let corner = |n: usize| built.map.vertices[usize::from(polygon[n % 4])];
        let first = (0..4).find(|n| Vec3::from(corner(*n)) == start).unwrap();
        let triangles = built.triangles(ground);
        // In luxels, counted from the first corner.
        let place = |point: Vec3| {
            let mut vertices = triangles.as_flattened().iter();
            let is_there = |v: &&Vertex| Vec3::from(v.position).with_z(0.0) == point;
            let vertex = vertices.find(is_there).unwrap();
            let size = built.geometry.light.size;
            Vec2::from([0, 1].map(|axis| vertex.light[axis] * size[axis] as f32))
        };
        let corners = [0, 1, 2, 3].map(|n| Vec3::from(corner(first + n)));
        // s goes to the fourth corner, t to the second.
        for (point, expected) in [
            (corners[1], [0.0, 5.0]),
            (corners[2], [3.0, 5.0]),
            (corners[3], [3.0, 0.0]),
            (corners[0].midpoint(corners[2]), [1.5, 2.5]),
            (corners[0].midpoint(corners[1]), [0.0, 2.5]),
        ] {
            let way = place(point) - place(start);
            assert!(way.abs_diff_eq(expected.into(), 1e-3), "{number}: {way}");
        }
    }
}

/// Lowest and highest corner of everything in the list.
fn extent(built: &Built, surfaces: &[Surface], place: impl Fn(Vec3) -> Vec3) -> (Vec3, Vec3) {
    let triangles = surfaces.iter().flat_map(|s| built.triangles(s));
    let points = triangles.flat_map(|t| t.map(|v| place(v.position.into())));
    let points: Vec<Vec3> = points.collect();
    (
        points.iter().copied().reduce(Vec3::min).unwrap(),
        points.iter().copied().reduce(Vec3::max).unwrap(),
    )
}

#[test]
fn distant_buildings_are_told_from_the_map() {
    let usual = map();
    // The same area everywhere: what the camera of the sky can see decides.
    let mut one_area = map();
    for leaf in one_area.lumps[LEAFS].chunks_mut(32) {
        leaf[6..8].copy_from_slice(&1_u16.to_le_bytes());
    }
    for file in [usual, one_area] {
        let built = build(&file);
        let geometry = &built.geometry;
        assert_eq!(geometry.warnings, [""; 0]);
        let sky = geometry.sky_camera.unwrap();
        assert_eq!((sky.origin, sky.scale), (SKY_CAMERA.into(), 16.0));
        // The tower without its lower side, and the floor around it.
        assert_eq!(geometry.distant.len(), 6);
        let (_, max) = extent(&built, &geometry.surfaces, |point| point);
        assert_eq!(max.x, 728.0);

        let tower = |s: &&Surface| built.materials.materials[s.material].name.contains("brick");
        let tower: Vec<_> = geometry.distant.iter().filter(tower).cloned().collect();
        let enlarged = |point| sky.enlarge().transform_point3(point);
        let expected = (
            Vec3::new(1024.0, 160.0, -64.0),
            Vec3::new(1152.0, 256.0, 192.0),
        );
        assert_eq!(extent(&built, &tower, enlarged), expected);

        // Only those of the map: the ceiling and the wall of the second room.
        assert_eq!(geometry.windows.len(), 2);
        let (min, max) = extent(&built, &geometry.windows, |point| point);
        assert_eq!((min.x, max.x), (600.0, 728.0));
    }

    // A camera exactly on the floor is in the solid leaf below it.
    let built = build(&with_entities("\"764 60 4\"", "\"764 60 0\""));
    assert_eq!(built.geometry.warnings, [""; 0]);
    assert_eq!(built.geometry.sky_camera.unwrap().origin.z, 0.0);
    assert_eq!(built.geometry.distant.len(), 6);

    // An entity counts by its place.
    let text = "\"model\" \"*1\"";
    let moved = format!("{text}\n\"origin\" \"790 -100 8\"");
    let built = build(&with_entities(text, &moved));
    let door = built.map.models[1].faces.clone();
    let distant = built.geometry.distant.iter();
    assert_eq!(distant.filter(|s| door.contains(&s.face)).count(), 6);
}

/// Where nobody can see a window to the sky it is black, unless there is a 3D sky.
#[test]
fn the_sky_is_only_behind_its_windows() {
    let read = |file: &MapFile| Map::read(&file.encode()).unwrap();
    let flat = with_entities("sky_camera", "info_nothing");
    // The sky is seen from everywhere, as the leaves say. The flags are in the upper seven bits.
    let with_flags = |mut file: MapFile, flags: u8| {
        for leaf in file.lumps[LEAFS].chunks_mut(32) {
            leaf[7] = leaf[7] & 0x1 | flags << 1;
        }
        file
    };
    let [first, second] = [Vec3::new(300.0, 60.0, 60.0), Vec3::new(660.0, 64.0, 100.0)];
    let seen = |file: &MapFile, eyes: Vec3, is_in_view: fn(Vec3, f32) -> bool| {
        let (map, openings) = (read(file), Openings::find(&read(file)));
        openings.show_sky(&map, eyes, &openings.seen(is_in_view))
    };
    let (all, none) = (|_, _| true, |_, _| false);
    // The ceiling is a window, and so is the upper part of a wall.
    let above: fn(Vec3, f32) -> bool = |middle, _| middle.z > 110.0;
    let below: fn(Vec3, f32) -> bool = |middle, _| middle.z < 60.0;
    let open = with_flags(flat.clone(), 0x1);
    assert!(seen(&open, second, all) && seen(&open, second, above));
    assert!(!seen(&open, second, none) && !seen(&open, second, below));
    // Walls are between the rooms.
    assert!(!seen(&open, first, all));
    let mut unknown = open.clone();
    unknown.lumps[VISIBILITY].clear();
    assert!(seen(&unknown, first, all) && !seen(&unknown, first, none));
    // Inside of a wall, and where the map says that there is no sky.
    assert!(!seen(&open, Vec3::new(520.0, 100.0, 60.0), all));
    for flags in [0x0, 0x2] {
        assert!(!seen(&with_flags(flat.clone(), flags), second, all));
        assert!(!seen(&with_flags(map(), flags), second, all));
    }
    let distant = with_flags(map(), 0x1);
    assert!(seen(&distant, second, none) && seen(&distant, first, none));
}

/// No list of a leaf has a displacement. One is in the small room if any of its points is in the air there.
#[test]
fn ground_in_the_room_of_the_sky_is_far_away() {
    let mut file = map();
    file.lumps[DISPLACEMENT_VERTICES] = displacement_vertex(Vec3::Z, 0.0, 0.0).repeat(25);
    let places = |built: &Built, list: &[Surface]| {
        let face = built.map.displacements[0].as_ref().unwrap().face;
        let own = list.iter().find(|surface| surface.face == face);
        let vertices = own.map(|own| built.triangles(own).into_flattened());
        let places = vertices.into_iter().flatten();
        places
            .map(|own| Vec3::from(own.position))
            .collect::<Vec<_>>()
    };
    let built = build(&file);
    assert!(places(&built, &built.geometry.distant).is_empty());
    // The first and the last point are at opposite corners.
    let points = places(&built, &built.geometry.surfaces);
    let far = |a: &&Vec3, b: &&Vec3| {
        let [a, b] = [a, b].map(|point| point.distance(points[0]));
        a.total_cmp(&b)
    };
    let last = *points.iter().max_by(far).unwrap();

    let way = Vec3::from(SKY_CAMERA) + Vec3::Z * 2.0 - last;
    let moved = displacement_vertex(way.normalize(), way.length(), 0.0);
    file.lumps[DISPLACEMENT_VERTICES][24 * 20..].copy_from_slice(&moved);
    let built = build(&file);
    assert!(places(&built, &built.geometry.surfaces).is_empty());
    assert_eq!(places(&built, &built.geometry.distant).len(), points.len());
}

#[test]
fn a_damaged_3d_sky_costs_only_itself() {
    let whole = build(&map()).geometry;
    let place = "\"764 60 4\"";
    let without_sets = |mut file: MapFile| {
        for leaf in file.lumps[LEAFS].chunks_mut(32) {
            leaf[6..8].copy_from_slice(&1_u16.to_le_bytes());
        }
        file.lumps[VISIBILITY].clear();
        file
    };
    for (file, reason) in [
        (
            with_entities(place, "\"736 60 4\""),
            "inside something solid",
        ),
        (
            with_entities(place, "\"1e9 0 0\""),
            "inside something solid",
        ),
        (with_entities(place, "\"here\""), "cannot be read"),
        // Where the player is.
        (with_entities(place, "\"300 300 60\""), "the player starts"),
        (without_sets(map()), "cannot be told"),
    ] {
        let geometry = build(&file).geometry;
        assert_eq!((geometry.sky_camera, geometry.distant.len()), (None, 0));
        // The small room is then a part of the map like any other.
        let count = whole.surfaces.len() + whole.distant.len();
        assert_eq!(geometry.surfaces.len(), count);
        assert_eq!(geometry.flat_sky.len(), 6);
        let warnings = geometry.warnings;
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains(reason), "{warnings:?}");
    }

    let scale = "\"scale\" \"16\"";
    let camera = "{\n\"classname\" \"sky_camera\"";
    let second = format!("{camera}\n\"origin\" \"0 0 0\"\n}}\n");
    let end = "\"scale\" \"16\"\n}\n";
    for (from, to, scale, warning) in [
        (scale, "\"scale\" \"8\"", 8.0, ""),
        (scale, "\"scale\" \"0\"", 16.0, "no usable scale"),
        (scale, "\"scale\" \"nan\"", 16.0, "no usable scale"),
        (scale, "\"size\" \"8\"", 16.0, "no usable scale"),
        (end, &format!("{end}{second}"), 16.0, "several cameras"),
    ] {
        let geometry = build(&with_entities(from, to)).geometry;
        let sky = geometry.sky_camera.unwrap();
        assert_eq!((sky.origin, sky.scale), (SKY_CAMERA.into(), scale));
        assert_eq!(geometry.distant.len(), whole.distant.len());
        let warnings = geometry.warnings;
        assert_eq!(warnings.len(), usize::from(!warning.is_empty()));
        assert!(warnings.iter().all(|w| w.contains(warning)), "{warnings:?}");
    }

    // Most maps have none, which needs no warning.
    let geometry = build(&with_entities("sky_camera", "info_nothing")).geometry;
    assert_eq!((geometry.sky_camera, geometry.warnings.len()), (None, 0));
}

#[test]
fn random_damage_to_light_and_sky_never_panics() {
    // The seed is fixed, so a failure repeats.
    let mut state = 0x4865_6164_7761_7465_u64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let Built {
        models, materials, ..
    } = build(&map());
    let mut whole = map();
    // A lamp and the sun, which the crate of the map sees or not.
    let lamp = LampFile::new([400.0, 200.0, 90.0], [1.0; 3]);
    whole.lumps[WORLDLIGHTS] = lamps(&[
        lamp,
        LampFile {
            kind: lamps::SUN,
            direction: [0.0, 0.0, -1.0],
            ..lamp
        },
    ]);
    let lumps = [
        ENTITIES,
        VISIBILITY,
        TEXINFO,
        FACES,
        LIGHTING,
        LEAFS,
        DISPLACEMENTS,
        OVERLAYS,
        PLANES,
        NODES,
        WORLDLIGHTS,
        LEAFBRUSHES,
        BRUSHES,
        BRUSHSIDES,
    ];
    let (mut opened, mut damaged) = (0, 0);
    for _ in 0..400 {
        let mut file = whole.clone();
        for _ in 0..=below(4) {
            let lump = &mut file.lumps[lumps[below(lumps.len())]];
            let at = below(lump.len());
            lump[at] = [0, 1, 0x7f, 0xff, below(256) as u8][below(5)];
        }
        let Ok(map) = Map::read(&file.encode()) else {
            continue;
        };
        let geometry = Geometry::new(&map, &models, &materials);
        opened += 1;
        damaged += usize::from(!geometry.warnings.is_empty());
        for vertex in &geometry.vertices {
            let is_inside = vertex.light.iter().all(|value| (0.0..=1.0).contains(value));
            assert!(is_inside || vertex.light == NO_LIGHT, "{vertex:?}");
        }
        let count = geometry.vertices.len() as u32;
        assert!(geometry.indices.iter().all(|index| *index < count));
        let direct = Direct::new(&map, &geometry.light);
        let [width, height] = geometry.light.size;
        for luxel in &direct.luxels {
            let [x, y] = [luxel.spot & 0xffff, luxel.spot >> 16].map(|side| side as usize);
            assert!(x < width && y < height && (luxel.face as usize) < direct.lamps.len());
        }
    }
    assert!(opened > 100 && damaged > 20, "{opened} {damaged}");
}

/// A lamp counts for the walls that it lights, and its samples lie where the vertices look for them.
#[test]
fn lamps_are_known_for_each_sample_of_a_wall() {
    let mut file = map();
    // Half of the light of the floor below it: 9 is the square of the way times the falloff.
    let below = [110.0, 100.0, 0.0];
    let power = light(below, UP).map(|own| own / 255.0 * 0.5 * 9.0);
    let lamp = |place, power| LampFile {
        falloff: [0.0, 0.0, 0.0004],
        ..LampFile::new(place, power)
    };
    file.lumps[WORLDLIGHTS] = lamps(&[
        // Behind the wall of the room.
        lamp([660.0, 64.0, 60.0], [9.0; 3]),
        lamp([110.0, 100.0, 150.0], power),
    ]);
    let Built { geometry, map, .. } = build(&file);
    let direct = Direct::new(&map, &geometry.light);
    let floor = |luxel: &&Luxel| {
        let [x, y, z] = luxel.place;
        z.abs() < 0.01 && luxel.normal[2] > 0.0 && luxel.normal[0] == 0.0 && x < 250.0 && y < 250.0
    };
    let floor: Vec<_> = direct.luxels.iter().filter(floor).collect();
    assert!(!floor.is_empty());
    let mut checked = 0;
    for luxel in floor {
        assert_eq!(direct.lamps[luxel.face as usize][0], Some(1));
        let place = Vec3::from(luxel.place);
        for corners in geometry.indices.as_chunks::<3>().0 {
            let corners = corners.map(|index| geometry.vertices[index as usize]);
            let [a, b, c] = corners.map(|own| Vec3::from(own.position));
            let whole = (b - a).cross(c - a);
            if whole.z.abs() < 1.0 || corners.iter().any(|own| own.position[2].abs() > 0.01) {
                continue;
            }
            // How near it is to each corner. The border has the places of the edge, so that does not count.
            let shares =
                [(b, c), (c, a), (a, b)].map(|(b, c)| (b - place).cross(c - place).z / whole.z);
            if shares.iter().any(|share| *share < 0.02) || corners[0].light == NO_LIGHT {
                continue;
            }
            let spot = [luxel.spot & 0xffff, luxel.spot >> 16].map(|side| side as f32 + 0.5);
            for (axis, own) in spot.into_iter().enumerate() {
                let sum = corners
                    .iter()
                    .zip(shares)
                    .map(|(own, share)| own.light[axis] * share);
                let looked = sum.sum::<f32>() * geometry.light.size[axis] as f32;
                assert!((looked - own).abs() < 0.05, "{looked} {own} {place}");
            }
            checked += 1;
        }
    }
    assert!(checked > 50, "{checked}");
}

const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// On the floor, half of it on the hill, and turned so that nothing is parallel to an axis.
fn sticker_on_the_hill() -> Sticker {
    Sticker::new("lantern/stain", [158.0, 290.0, 0.0], UP, [0.6, 0.8, 0.0])
}

fn with_stickers(list: &[Sticker]) -> MapFile {
    let mut file = map();
    file.lumps[OVERLAYS] = stickers(list);
    file
}

impl Built {
    fn stickers(&self) -> Vec<&Surface> {
        self.all_surfaces().filter(|s| s.layer > 0).collect()
    }
}

#[test]
fn a_sticker_follows_what_it_lies_on() {
    let built = build(&with_stickers(&[sticker_on_the_hill()]));
    let stickers = built.stickers();
    let names: Vec<_> = stickers
        .iter()
        .map(|s| &built.materials.materials[s.material].name)
        .collect();
    assert!(
        names
            .iter()
            .all(|name| *name == "materials/lantern/stain.vmt")
    );
    // The hill and the floor next to it.
    assert_eq!(stickers.len(), 2);
    let (mut area, mut highest) = (0.0, 0.0_f32);
    for triangle in stickers.iter().flat_map(|s| built.triangles(s)) {
        let side = visible_side(triangle);
        assert!(side.z >= 0.0, "it looks up");
        area += side.z / 2.0;
        for vertex in triangle {
            let [x, y, z] = vertex.position;
            // The hill has its top of 16 units at (96, 288) and falls evenly to every side.
            let far = f32::max((x - 96.0).abs(), (y - 288.0).abs());
            let ground = (16.0 - far / 4.0).max(0.0);
            assert!(
                (0.05..0.2).contains(&(z - ground)),
                "{vertex:?} above {ground}"
            );
            highest = highest.max(ground);
            // Right along (0.6, 0.8), and down is to the right of that when seen from above.
            let from_middle = Vec2::new(x - 158.0, y - 290.0);
            let along = from_middle.dot(Vec2::new(0.6, 0.8)) / 48.0 + 0.5;
            let down = from_middle.dot(Vec2::new(0.8, -0.6)) / 24.0 + 0.5;
            let uv = Vec2::from(vertex.uv);
            assert!(uv.distance(Vec2::new(along, down)) < 1e-3, "{vertex:?}");
            // The light of the flat floor below.
            let expected = light([x, y, 0.0].map(f64::from), UP);
            let seen = built.light_at(vertex.light);
            let is_near = (0..3).all(|n| (seen[n] - expected[n] as f32).abs() < 2.0);
            assert!(is_near, "{vertex:?}: {seen:?} {expected:?}");
            assert_eq!(vertex.light_step, 0.0);
        }
    }
    assert!((area - 48.0 * 24.0).abs() < 1.0, "{area}");
    assert!(highest > 3.0, "{highest}");
}

#[test]
fn a_sticker_on_a_door_goes_with_the_door() {
    let whole = build(&map());
    let door = (whole.geometry.surfaces.iter()).find(|s| s.entity.is_some());
    let door = door.expect("the map has a door");
    let [a, b, c] = whole.triangles(door)[0].map(|corner| Vec3::from(corner.position));
    let side = (c - a).cross(b - a).normalize();
    let place = ((a + b + c) / 3.0).to_array().map(f64::from);
    let [side, right] = [side, (b - a).normalize()].map(|v| v.to_array().map(f64::from));
    let mut file = with_stickers(&[Sticker::new("lantern/stain", place, side, right)]);
    // One face, and it is of the door.
    file.lumps[OVERLAYS][6..8].copy_from_slice(&1_u16.to_le_bytes());
    file.lumps[OVERLAYS][8..12].copy_from_slice(&(door.face as i32).to_le_bytes());
    let built = build(&file);
    let entities: Vec<_> = built.stickers().iter().map(|s| s.entity).collect();
    assert_eq!(entities, [door.entity]);
}

#[test]
fn the_corners_of_a_sticker_can_be_anywhere() {
    let corners = [[-20.0, -11.0], [-24.0, 12.0], [21.0, 9.0], [17.0, -14.0]];
    // Only a part of the texture, mirrored.
    let (u, v) = ([0.75, 0.25], [0.5, 1.5]);
    for is_turned in [false, true] {
        let sticker = Sticker {
            corners,
            u,
            v,
            is_turned,
            origin: [300.0, 150.0, 0.0],
            ..sticker_on_the_hill()
        };
        let built = build(&with_stickers(&[sticker]));
        let vertices: Vec<_> = built
            .stickers()
            .iter()
            .flat_map(|s| built.triangles(s))
            .collect();
        // Without a turn the second axis is the cross product of the normal and the first.
        let second = Vec2::new(-0.8, 0.6) * if is_turned { -1.0 } else { 1.0 };
        let uvs = [[0.75, 0.5], [0.75, 1.5], [0.25, 1.5], [0.25, 0.5]];
        for ([x, y], uv) in corners.into_iter().zip(uvs) {
            let place =
                Vec2::new(300.0, 150.0) + Vec2::new(0.6, 0.8) * x as f32 + second * y as f32;
            let is_there = vertices.as_flattened().iter().any(|vertex| {
                let [x, y, _] = vertex.position;
                let is_same = |a: Vec2, b: Vec2| a.distance(b) < 1e-3;
                is_same(Vec2::new(x, y), place) && is_same(vertex.uv.into(), uv.into())
            });
            assert!(is_there, "{place} {uv:?}: {vertices:?}");
        }
    }
}

#[test]
fn stickers_have_an_order_and_some_lie_in_the_room_of_the_sky() {
    let on_floor = |x: f64, order| Sticker {
        origin: [x, 150.0, 0.0],
        order,
        ..sticker_on_the_hill()
    };
    let far = Sticker {
        origin: [800.0, 64.0, 0.0],
        ..sticker_on_the_hill()
    };
    let built = build(&with_stickers(&[
        on_floor(280.0, 2),
        on_floor(300.0, 0),
        on_floor(320.0, 0),
        far,
    ]));
    let mut seen: Vec<_> = built
        .stickers()
        .iter()
        .map(|s| (s.layer, s.center.x))
        .filter(|(_, x)| *x < 600.0)
        .collect();
    seen.sort_by_key(|(layer, _)| *layer);
    // All three lie on one piece of the floor.
    let near = [(1, 300.0), (2, 320.0), (3, 280.0)];
    for ((layer, x), (expected, near)) in seen.iter().zip(near) {
        assert!(*layer == expected && (x - near).abs() < 15.0, "{seen:?}");
    }
    assert_eq!(seen.len(), 3);
    let distant = built.geometry.distant.iter().filter(|s| s.layer > 0);
    assert_eq!(distant.map(|s| s.layer).collect::<Vec<_>>(), [1]);
}

#[test]
fn damaged_stickers_and_unknown_ones_are_reported() {
    let good = sticker_on_the_hill();
    let bad = [
        Sticker {
            right: [0.0; 3],
            ..good
        },
        Sticker { right: UP, ..good },
        Sticker {
            u: [0.0, 1e30],
            ..good
        },
    ];
    let built = build(&with_stickers(&[bad[0], bad[1], bad[2], good]));
    assert_eq!(built.stickers().len(), 2);
    let warnings = &built.geometry.warnings;
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("stickers that cannot be placed")),
        "{warnings:?}"
    );

    let decal = "\"info_lantern\"\n\"origin\" \"300 340 0\"";
    let warnings = build(&with_entities(
        decal,
        &decal.replace("info_lantern", "infodecal"),
    ))
    .geometry
    .warnings;
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("without a place or a material: 1")),
        "{warnings:?}"
    );
}

#[test]
fn only_materials_with_normals_have_light_from_three_directions() {
    let built = build(&map());
    let mut directed = 0;
    for surface in built.all_surfaces().filter(|surface| surface.layer == 0) {
        let material = &built.materials.materials[surface.material];
        for vertex in built.triangles(surface).as_flattened() {
            // The map can lack such light although the material wants it.
            let light = built.map.faces[surface.face].light.as_ref();
            let is_directed = light.is_some_and(|light| light.maps == 4);
            let is_wanted = material.normals.is_some() && is_directed;
            assert_eq!(vertex.light_step > 0.0, is_wanted, "{}", material.name);
            // Brick and its copy scale the base texture, but not the normals.
            let scale = if material.transform.is_some() {
                2.0
            } else {
                1.0
            };
            let [uv, normal_uv] = [vertex.uv, vertex.normal_uv].map(Vec2::from);
            let expected = (normal_uv - 0.5) * scale + 0.5;
            assert!(uv.distance(expected) < 1e-3, "{vertex:?}");
            if vertex.light_step == 0.0 {
                continue;
            }
            directed += 1;
            // The maps of the test map differ only in their brightness.
            let own = built.light_at(vertex.light);
            for (number, factor) in (1..4).zip(&DIRECTED_LIGHT[1..]) {
                let [x, y] = vertex.light;
                let seen = built.light_at([x + number as f32 * vertex.light_step, y]);
                let is_near = |n: usize| (seen[n] - own[n] * *factor as f32).abs() < 2.5;
                assert!((0..3).all(is_near), "{number}: {own:?} {seen:?}");
            }
        }
    }
    assert!(directed > 100, "{directed}");
}

/// The doors of the test map as screens. Rules: `docs/behaviour/screens.md`, 3.
#[test]
fn the_nearest_screen_that_is_seen_tells_which_camera_is_drawn() {
    const DOOR: usize = 2;
    const CLOSET: usize = 4;
    // A 3D sky would be seen from everywhere.
    let mut file = with_entities("sky_camera", "info_nothing");
    file.embedded.push(EmbeddedFile {
        name: "materials/lantern/brick.vmt".to_owned(),
        data: b"UnlitGeneric { $basetexture _rt_Camera }".to_vec(),
    });
    let built = build(&file);
    let mut screens: Vec<_> = built.geometry.screens.keys().copied().collect();
    screens.sort_unstable();
    // Steps of the same material belong to the world.
    assert_eq!(screens, [DOOR, CLOSET]);

    let fog = |is_on, color| Fog {
        is_on,
        color,
        other: None,
        toward: Vec3::X,
        start: 0.0,
        end: 100.0,
        most: 1.0,
        is_radial: false,
    };
    let of_map = fog(true, [1.0; 3]);
    let lens = |id, position: [f32; 3], is_foggy| Lens {
        id,
        view: View {
            position: position.into(),
            angles: [0.0; 3],
        },
        field: 60.0,
        fog: fog(is_foggy, [0.5; 3]),
        hides: None,
    };
    let here = |entity, lens| Showing {
        entity,
        way: DAffine3::IDENTITY,
        lens,
    };
    let far = |entity, lens| Showing {
        way: DAffine3::from_translation(DVec3::new(0.0, 0.0, 5000.0)),
        ..here(entity, lens)
    };
    // One stands in the first room, where no sky is seen, and one in the second.
    let inside = Some(lens(7, [300.0, 60.0, 60.0], true));
    let outside = Some(lens(8, [660.0, 64.0, 100.0], false));
    let mut figures = Figures::new(&built.map, built.models, &built.geometry);
    let mut film = |showings: Vec<Showing>, eyes: [f32; 3], sees: fn(Vec3, f32) -> bool| {
        let films = |_: &Film, _, _| true;
        figures.film(
            showings.into_iter(),
            Some(&of_map),
            (eyes.into(), 0.01),
            sees,
            films,
        )
    };
    let all = |_, _| true;
    let by_door = [100.0, 150.0, 60.0];
    let both = || vec![here(CLOSET, outside), here(DOOR, inside)];
    let of_door = film(both(), by_door, all).unwrap();
    assert_eq!((of_door.id, of_door.field), (7, 60.0));
    // 130 units from corner to corner, seen from 90 and from 400.
    let far_away = film(vec![here(DOOR, inside)], [410.0, 150.0, 60.0], all).unwrap();
    assert!(!of_door.is_small && far_away.is_small);
    // Its own fog, and a sky that nobody can see from there.
    assert_eq!(of_door.fog[0].unwrap().color, [0.5; 3]);
    assert!(of_door.hides_sky);
    let of_closet = film(both(), [400.0, 360.0, 60.0], all).unwrap();
    assert_eq!(of_closet.id, 8);
    assert_eq!(of_closet.fog[0].unwrap().color, [1.0; 3]);
    assert!(!of_closet.hides_sky);

    // The nearest one is not in the picture, or has gone, or is hidden.
    let id = |film: Option<Film>| film.map(|film| film.id);
    assert_eq!(
        id(film(both(), by_door, |middle, _| middle.x > 200.0)),
        Some(8)
    );
    let moved = vec![here(CLOSET, outside), far(DOOR, inside)];
    assert_eq!(id(film(moved, by_door, all)), Some(8));
    assert_eq!(id(film(vec![here(CLOSET, outside)], by_door, all)), Some(8));
    // Without a camera it keeps what it has, and no other one is drawn.
    let without = vec![here(CLOSET, outside), here(DOOR, None)];
    assert_eq!(film(without, by_door, all), None);
    // Nobody sees any, or only through walls. Other entities show nothing.
    assert_eq!(film(both(), by_door, |_, _| false), None);
    let from_next_room = film(vec![here(DOOR, inside)], [660.0, 64.0, 100.0], all);
    assert_eq!(from_next_room, None);
    assert_eq!(film(vec![here(3, inside)], by_door, all), None);
}

#[test]
fn a_screen_is_seen_from_its_front() {
    let vertex = |y: f32, z: f32| Vertex {
        position: [10.0, y, z],
        normal: [1.0, 0.0, 0.0],
        uv: [0.0; 2],
        normal_uv: [0.0; 2],
        light: NO_LIGHT,
        light_step: 0.0,
        blend: 0.0,
    };
    let corners = [vertex(-3.0, -4.0), vertex(3.0, 4.0)];
    let pane = |is_two_sided| Pane::new(Vec3::X * 10.0, corners.into_iter(), is_two_sided);
    let still = Affine3A::IDENTITY;
    let (front, behind) = (Vec3::X * 50.0, Vec3::ZERO);
    assert_eq!(pane(false).radius, 5.0);
    assert_eq!(pane(false).toward(&still, front), Some(Vec3::X * 11.0));
    assert_eq!(pane(false).toward(&still, behind), None);
    assert_eq!(pane(true).toward(&still, behind), Some(Vec3::X * 9.0));
    // It has turned around with its television.
    let turned = Affine3A::from_rotation_z(std::f32::consts::PI);
    let seen = pane(false).toward(&turned, Vec3::X * -50.0).unwrap();
    assert!(seen.distance(Vec3::X * -11.0) < 1e-4);
}
