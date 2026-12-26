//! Stickers that the map places by a point, what the materials say about reflections, and lights in
//! the air. Scenarios of `openspec/changes/living-map/specs/map-atmosphere/spec.md`, as far as they
//! need no picture.

use std::rc::Rc;

use glam::{Vec2, Vec3, vec3};
use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_game::Game as Logic;
use headwater_test_game::{
    Encoding, GAME, MAP, MapFile, TempDir, TextureFile, map, temporary, write_file,
};
use headwater_world::effects::{Space, Strip, Strips};
use headwater_world::figures::{Figures, Frame};
use headwater_world::geometry::{Geometry, Surface, Vertex};
use headwater_world::materials::{Kind, Mask, Materials};
use headwater_world::models::Models;
use headwater_world::placement::View;
use headwater_world::solid::Solids;

const ENTITIES: usize = 0;
const TEXINFO: usize = 6;
/// Numbers of entities in the text of the test map.
const DOOR: usize = 2;
const ADDED: usize = 8;

/// Sides of the picture `mark`, and of its sticker, which is a quarter of that.
const MARK: Vec2 = Vec2::new(16.0, 8.0);

/// Of an entity, with their values.
type Keys<'a> = &'a [(&'a str, &'a str)];

struct Loaded {
    map: Rc<Map>,
    materials: Materials,
    geometry: Geometry,
}

fn game() -> TempDir {
    let dir = temporary();
    let mut mark = TextureFile::paint(32, Encoding::Bgra8888, |_, _| [255; 4]);
    (mark.width, mark.height, mark.levels) = (64, 32, 1);
    mark.image = [90, 90, 90, 255].repeat(64 * 32);
    let folder = dir.path().join(format!("{GAME}/materials"));
    write_file(&folder.join("test/mark.vtf"), mark.encode());
    for (name, shader) in [("mark", "LightmappedGeneric"), ("dirt", "DecalModulate")] {
        let text = format!("{shader} {{ $basetexture test/mark $decalscale .25 $translucent 1 }}");
        write_file(&folder.join(format!("test/{name}.vmt")), text);
    }
    dir
}

/// Adds entities, each a list of keys and values.
fn with(file: &mut MapFile, entities: &[Keys]) {
    let text = &mut file.lumps[ENTITIES];
    text.pop();
    for entity in entities {
        let pairs = entity
            .iter()
            .map(|(key, value)| format!("\"{key}\" \"{value}\"\n"));
        text.extend(format!("{{\n{}}}\n", pairs.collect::<String>()).into_bytes());
    }
    text.push(0);
}

fn open(dir: &TempDir, file: &MapFile) -> Loaded {
    let path = dir.path().join(format!("{GAME}/maps/{MAP}.bsp"));
    write_file(&path, file.encode());
    let mut game = Game::open(dir.path(), GAME).unwrap();
    let map = game.open_map(MAP.as_ref()).unwrap();
    let models = Models::load(&game, &map);
    let materials = Materials::load(&game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    Loaded {
        map: map.into(),
        materials,
        geometry,
    }
}

/// The test map with only these stickers: material, place and other keys.
fn decals(list: &[(&str, &str, Keys)]) -> MapFile {
    let mut file = map();
    file.lumps[45].clear();
    for (material, origin, more) in list {
        let own = [
            ("classname", "infodecal"),
            ("texture", material),
            ("origin", origin),
        ];
        with(&mut file, &[&[&own[..], more].concat()]);
    }
    file
}

impl Loaded {
    fn stickers(&self) -> Vec<&Surface> {
        let all = self.geometry.surfaces.iter();
        all.filter(|surface| surface.layer > 0).collect()
    }

    fn corners(&self, surface: &Surface) -> Vec<Vertex> {
        let indices = &self.geometry.indices[surface.indices.clone()];
        let vertices = &self.geometry.vertices;
        indices.iter().map(|n| vertices[*n as usize]).collect()
    }

    fn normal(&self, surface: &Surface) -> Vec3 {
        self.corners(surface)[0].normal.into()
    }
}

/// The part of a sticker with this normal, right and upper side.
#[track_caller]
fn check(loaded: &Loaded, middle: Vec3, normal: Vec3, right: Vec3, up: Vec3) {
    let is_wanted = |s: &&Surface| loaded.normal(s).dot(normal) > 0.999;
    let surfaces = loaded.stickers().into_iter().filter(is_wanted);
    let corners: Vec<_> = surfaces.flat_map(|s| loaded.corners(s)).collect();
    assert!(!corners.is_empty(), "nothing lies there");
    let mut reach = [Vec2::INFINITY, Vec2::NEG_INFINITY];
    for corner in &corners {
        let way = Vec3::from(corner.position) - middle;
        // A little above the surface.
        assert!((0.01..0.5).contains(&way.dot(normal)), "{way}");
        let place = Vec2::new(way.dot(right), way.dot(up));
        let expected = Vec2::new(0.5 + place.x / MARK.x, 0.5 - place.y / MARK.y);
        assert!(expected.distance(corner.uv.into()) < 1e-3, "{corner:?}");
        assert!(corner.light[0] >= 0.0 && corner.light_step == 0.0);
        reach = [reach[0].min(place), reach[1].max(place)];
    }
    assert!(reach[0].distance(-MARK / 2.0) < 0.01, "{reach:?}");
    assert!(reach[1].distance(MARK / 2.0) < 0.01, "{reach:?}");
}

/// `docs/formats/bsp-v20.md`, 17.1, rules 1 to 5.
#[test]
fn a_decal_has_its_size_and_turn_on_every_kind_of_surface() {
    let dir = game();
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    let slope = vec3(48.0, 0.0, 128.0).normalize();
    // Rises towards x: up is y, and that leaves its right side along the slope.
    let along = y.cross(slope);
    for (origin, middle, normal, right, up) in [
        // Walls, then across the border between two pieces of the floor, and the ceiling.
        ("1 200 60", [0.0, 200.0, 60.0], x, y, z),
        ("100 1 200", [100.0, 0.0, 200.0], y, -x, z),
        ("400 383 60", [400.0, 384.0, 60.0], -y, x, z),
        ("160 180 -2", [160.0, 180.0, 0.0], z, x, y),
        ("300 200 255", [300.0, 200.0, 256.0], -z, x, -y),
        ("256 48 24", [256.0, 48.0, 24.0], slope, along, y),
    ] {
        // Its own angles mean nothing.
        for more in [&[][..], &[("angles", "10 90 0")]] {
            let loaded = open(&dir, &decals(&[("test/mark", origin, more)]));
            check(&loaded, middle.into(), normal, right, up);
        }
    }
}

#[test]
fn a_decal_lies_on_all_that_is_nearer_than_four_units() {
    let dir = game();
    let normals = |origin: &str| {
        let loaded = open(&dir, &decals(&[("test/mark", origin, &[])]));
        let stickers = loaded.stickers().into_iter();
        let mut normals: Vec<_> = stickers.map(|s| loaded.normal(s).to_array()).collect();
        normals.sort_by(|a, b| a.partial_cmp(b).unwrap());
        normals.dedup();
        normals
    };
    let (wall, floor) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    assert_eq!(normals("3.9 210 60"), [wall]);
    // From inside of the wall.
    assert_eq!(normals("-3.9 210 60"), [wall]);
    for origin in ["4 210 60", "4.1 210 60", "-4.1 210 60"] {
        assert_eq!(normals(origin), [[0.0; 3]; 0], "{origin}");
    }
    // In a corner, but not where the sticker does not reach any more.
    assert_eq!(normals("3 100 3"), [floor, wall]);
    assert_eq!(normals("3 210 5"), [wall]);
    // Neither water nor what the map protects gets any.
    assert_eq!(normals("416 96 -8"), [[0.0; 3]; 0]);
    let mut file = decals(&[("test/mark", "1 210 60", &[])]);
    for record in file.lumps[TEXINFO].as_chunks_mut::<72>().0 {
        record[65] |= 0x20;
    }
    assert!(open(&dir, &file).stickers().is_empty());
}

/// Rule 7: the ground is where it was moved to, and not where its flat face was.
#[test]
fn a_decal_covers_the_ground_as_it_is() {
    let dir = game();
    let bare = open(&dir, &decals(&[]));
    let is_hill = |s: &&Surface| bare.map.faces[s.face].displacement.is_some();
    let hill = bare.geometry.surfaces.iter().find(is_hill).unwrap();
    let corners = bare.corners(hill);
    let top = corners.iter().map(|v| Vec3::from(v.position));
    let top = top.max_by(|a, b| a.z.total_cmp(&b.z)).unwrap();
    assert!(top.z > 8.0);
    let at = |height: f32| {
        let origin = format!("{} {} {}", top.x, top.y, top.z + height);
        open(&dir, &decals(&[("test/mark", &origin, &[])]))
    };
    let loaded = at(3.0);
    let stickers = loaded.stickers();
    let [sticker] = stickers[..] else {
        panic!("{stickers:?}");
    };
    assert_eq!(sticker.face, hill.face);
    let corners = loaded.corners(sticker);
    let area = |corners: &[Vertex]| {
        let [a, b, c] = [0, 1, 2].map(|n| Vec3::from(corners[n].position).truncate());
        (b - a).perp_dot(c - a).abs() / 2.0
    };
    let area: f32 = corners.chunks(3).map(area).sum();
    // All of it, although the hill falls away. It leans a little.
    assert!((area / (MARK.x * MARK.y) - 1.0).abs() < 0.2, "{area}");
    assert!(at(5.0).stickers().is_empty());

    // Everywhere on it, whichever triangle is the first.
    let corners = bare.corners(hill).into_iter();
    let above = corners.map(|v| Vec3::from(v.position) + Vec3::from(v.normal) * 2.0);
    let above: Vec<_> = above
        .map(|point| format!("{} {} {}", point.x, point.y, point.z))
        .collect();
    let list: Vec<_> = above
        .iter()
        .map(|origin| ("test/mark", origin.as_str(), &[][..]))
        .collect();
    let loaded = open(&dir, &decals(&list));
    let on_hill = loaded.stickers().into_iter();
    let on_hill = on_hill.filter(|s| s.face == hill.face);
    assert_eq!(on_hill.count(), above.len());
}

#[test]
fn decals_have_their_order_and_wait_for_their_signal() {
    let dir = game();
    let named = [("targetname", "blood")];
    let place = "1 220 60";
    let list = [
        ("test/dirt", place, &[][..]),
        ("test/mark", place, &named),
        ("test/mark", place, &[]),
        // On the door, on glass and on nothing.
        ("test/mark", "11 150 60", &[]),
        ("test/mark", "265 250 60", &[]),
        ("test/none", place, &[]),
    ];
    let loaded = open(&dir, &decals(&list));
    let stickers = loaded.stickers();
    let mut on_wall: Vec<_> = stickers
        .iter()
        .filter(|s| loaded.normal(s) == Vec3::X && s.center.x < 1.0)
        .map(|s| (s.layer, s.entity, matches!(s.kind, Kind::Modulated { .. })))
        .collect();
    on_wall.sort_unstable();
    let expected = [
        (1, Some(ADDED + 1), false),
        (2, None, false),
        (3, None, true),
    ];
    assert_eq!(on_wall, expected);
    let on_door = stickers.iter().filter(|s| s.entity == Some(DOOR));
    assert_eq!(on_door.count(), 1);
    // It comes right after the glass, wherever on it it lies.
    let on_glass: Vec<_> = stickers.iter().filter(|s| s.is_on_glass).collect();
    let [on_glass] = on_glass[..] else {
        panic!("{on_glass:?}");
    };
    let glass = loaded.geometry.surfaces.iter();
    let mut glass = glass.filter(|s| s.layer == 0 && s.face == on_glass.face);
    assert_eq!(glass.next().unwrap().center, on_glass.center);
    assert_eq!(stickers.len(), 5);
}

#[test]
fn damaged_decals_cost_only_themselves() {
    let dir = game();
    let folder = dir.path().join(format!("{GAME}/materials/test"));
    for (name, scale) in [("huge", "100"), ("strange", "nothing"), ("none", "-1")] {
        let text = format!("LightmappedGeneric {{ $basetexture test/mark $decalscale {scale} }}");
        write_file(&folder.join(format!("{name}.vmt")), text);
    }
    let place = "1 220 60";
    let list = [
        ("test/huge", place, &[][..]),
        ("test/mark", "1 nan 3", &[]),
        ("", place, &[]),
        ("test/mark", "1e30 0 0", &[]),
    ];
    let loaded = open(&dir, &decals(&list));
    assert!(loaded.stickers().is_empty());
    let warnings = loaded.geometry.warnings.join("\n");
    assert!(
        warnings.contains("without a place or a material: 2"),
        "{warnings}"
    );
    assert!(
        warnings.contains("stickers that are too large: 1"),
        "{warnings}"
    );
    // Without a usable scale it is as large as its texture.
    for name in ["test/strange", "test/none"] {
        let loaded = open(&dir, &decals(&[(name, "1 220 60", &[])]));
        let corners = loaded
            .stickers()
            .into_iter()
            .flat_map(|s| loaded.corners(s));
        let heights: Vec<_> = corners.map(|corner| corner.position[2]).collect();
        let highest = heights.iter().copied().fold(f32::MIN, f32::max);
        assert!((highest - 60.0 - 16.0).abs() < 0.01, "{highest}");
    }
}

/// `docs/formats/materials.md`, 10.2.
#[test]
fn materials_say_what_they_reflect() {
    let dir = game();
    let material = |text: &str| {
        let folder = dir.path().join(format!("{GAME}/materials"));
        write_file(&folder.join("lantern/floor.vmt"), text);
        let mut file = map();
        file.embedded.clear();
        let loaded = open(&dir, &file);
        let materials = loaded.materials.materials.iter();
        let mut floor = materials.filter(|m| m.name.ends_with("floor.vmt"));
        let floor = floor.next().unwrap().clone();
        (floor, loaded.materials)
    };
    let base = "$basetexture lantern/floor $bumpmap lantern/brick_normal $envmap env_cubemap";
    let (plain, _) = material("LightmappedGeneric { $basetexture lantern/floor $nofog 1 }");
    assert!(plain.reflection.is_none() && !plain.has_fog);
    for (more, mask) in [
        ("", Mask::None),
        ("$basealphaenvmapmask 1", Mask::Base),
        ("$normalmapalphaenvmapmask 1", Mask::Normals),
        ("$envmapmask lantern/wall", Mask::Texture),
    ] {
        let text = format!(
            "LightmappedGeneric {{ {base} $envmaptint \"[.5 .25 1]\" $envmapcontrast 1 \
             $envmapsaturation \"[.2 .2 .2]\" {more} }}"
        );
        let (floor, _) = material(&text);
        let reflection = floor.reflection.unwrap();
        assert_eq!((reflection.mask, reflection.cube), (mask, None));
        assert_eq!(reflection.tint, [0.5, 0.25, 1.0]);
        assert_eq!((reflection.contrast, reflection.saturation), (1.0, 0.2));
        assert_eq!(floor.mask.is_some(), mask == Mask::Texture);
        assert!(floor.has_fog);
    }
    // Without the texture that tells which parts shine none does.
    for more in [
        "$envmapmask lantern/none",
        "$normalmapalphaenvmapmask 1 $nodiffusebumplighting 1",
    ] {
        let (floor, _) = material(&format!("LightmappedGeneric {{ {base} {more} }}"));
        assert!(floor.reflection.is_none(), "{more}");
    }
    // A texture that is no cube.
    let (floor, materials) =
        material("LightmappedGeneric { $basetexture lantern/floor $envmap lantern/wall }");
    assert_eq!(floor.reflection.unwrap().cube, None);
    let warnings = materials.warnings.join("\n");
    assert!(warnings.contains("it is no cube"), "{warnings}");
}

/// Everything in the air that is seen from here, a second after the start.
fn strips(dir: &TempDir, view: View, entities: &[Keys]) -> (Strips, Frame) {
    let mut file = map();
    with(&mut file, entities);
    let loaded = open(dir, &file);
    let map = loaded.map;
    let mut game = Game::open(dir.path(), GAME).unwrap();
    game.open_map(MAP.as_ref()).unwrap();
    let models = Models::load(&game, &map);
    let logic = Logic::new(map.clone(), Solids::new(&map, &models), true);
    let mut figures = Figures::new(&map, models, &loaded.geometry);
    let mut frame = figures.frame(logic.placed(1.0), 1.0, |_, _| true);
    let hides = |eyes, lamp, near| logic.hides(eyes, lamp, near);
    figures.add_air(&mut frame, logic.fog(), &view, 0.001, 1.0, hides);
    (frame.strips.clone(), frame)
}

fn extent(strips: &Strips, strip: &Strip) -> [Vec3; 2] {
    let corners = strips.vertices[strip.vertices.clone()].iter();
    let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
    corners.fold(start, |[min, max], vertex| {
        let place = Vec3::from(vertex.position);
        [min.min(place), max.max(place)]
    })
}

/// `docs/formats/materials.md`, 10.11.
#[test]
fn lights_have_their_size_color_and_strength() {
    let dir = game();
    let folder = dir.path().join(format!("{GAME}/materials/sprites"));
    for name in ["glow", "light_glow03"] {
        write_file(
            &folder.join(format!("{name}.vmt")),
            "Sprite { $basetexture test/mark }",
        );
    }
    // Along x, from the middle of the room.
    let view = View {
        position: vec3(100.0, 320.0, 100.0),
        angles: [0.0; 3],
    };
    let sprite = [
        ("classname", "env_sprite"),
        ("model", "sprites/glow.spr"),
        ("origin", "300 320 100"),
        ("rendercolor", "255 51 0"),
        ("renderamt", "102"),
        ("scale", "0.5"),
    ];
    let see = |more: &[(&str, &str)]| {
        let entity = [&sprite[..], more].concat();
        strips(&dir, view, &[&entity]).0
    };
    let seen = see(&[("rendermode", "5")]);
    let [strip] = &seen.list[..] else {
        panic!("{seen:?}");
    };
    // 64 x 32 pixels, half as large, across the way one looks.
    let expected = [vec3(300.0, 304.0, 92.0), vec3(300.0, 336.0, 108.0)];
    let extent_of = extent(&seen, strip);
    assert!(extent_of[0].distance(expected[0]) < 0.01, "{extent_of:?}");
    assert!(extent_of[1].distance(expected[1]) < 0.01, "{extent_of:?}");
    assert_eq!((strip.color, strip.opacity), ([1.0, 0.2, 0.0], 0.4));
    assert!(strip.is_added && !strip.is_in_front && strip.space == Space::Map);
    // That of a mine lies flat and hides what is below.
    let circle = see(&[("headwater_circle", "4"), ("angles", "0 90 0")]);
    let strip = &circle.list[0];
    let [min, max] = extent(&circle, strip);
    assert!(min.distance(vec3(296.0, 316.0, 100.1)) < 0.01, "{min}");
    assert!(max.distance(vec3(304.0, 324.0, 100.1)) < 0.01, "{max}");
    assert!(!strip.is_added && strip.color == [1.0, 0.2, 0.0]);
    // The glow of a lamp is seen whole, but only if nothing is between.
    let glow = see(&[("rendermode", "9")]);
    assert!(glow.list[0].is_in_front && glow.list[0].opacity == 0.4);
    let behind = |origin: &str| {
        let mut entity = sprite.to_vec();
        entity[2].1 = origin;
        entity.push(("rendermode", "9"));
        strips(&dir, view, &[&entity]).0.list[0].opacity
    };
    // In the closet, whose wall is 4 thick, and inside of the far wall of the room: a lamp that stands in a wall
    // is not hidden by that one.
    assert_eq!(behind("470 360 200"), 0.0);
    assert_eq!(behind("513 320 100"), 0.4);
    assert_eq!(behind("516 320 100"), 0.4);
    // Behind the closed door of the closet, and right at it: such a lamp hangs on the door.
    let across = |origin: &str| {
        let view = View {
            position: vec3(300.0, 364.0, 60.0),
            ..view
        };
        let mut entity = sprite.to_vec();
        entity[2].1 = origin;
        entity.push(("rendermode", "9"));
        strips(&dir, view, &[&entity]).0.list[0].opacity
    };
    assert_eq!([across("490 364 60"), across("442 364 60")], [0.0, 0.4]);
    // Behind the hill, which is no wall of the tree of the map, and above it.
    let loaded = open(&dir, &map());
    let is_hill = |s: &&Surface| loaded.map.faces[s.face].displacement.is_some();
    let hill = loaded.geometry.surfaces.iter().find(is_hill).unwrap();
    let corners = loaded.corners(hill).into_iter();
    let corners: Vec<_> = corners.map(|own| Vec3::from(own.position)).collect();
    let top = corners.iter().copied().max_by(|a, b| a.z.total_cmp(&b.z));
    let top = top.unwrap();
    let row = corners.iter().filter(|own| (own.y - top.y).abs() < 1.0);
    let ends = [f32::min, f32::max].map(|pick| row.clone().map(|own| own.x).reduce(pick).unwrap());
    let over = |height: f32| {
        let view = View {
            position: vec3(ends[0], top.y, height),
            ..view
        };
        let origin = format!("{} {} {height}", ends[1], top.y);
        let mut entity = sprite.to_vec();
        entity[2].1 = &origin;
        entity.push(("rendermode", "9"));
        strips(&dir, view, &[&entity]).0.list[0].opacity
    };
    assert_eq!([over(top.z - 3.0), over(top.z + 3.0)], [0.0, 0.4]);
    // One that waits for a signal is not there.
    assert!(see(&[("targetname", "lamp")]).list.is_empty());
    let named = [("targetname", "lamp"), ("spawnflags", "1")];
    assert_eq!(see(&named).list.len(), 1);

    // The nearer one comes, the weaker it gets.
    let flare = |distance: f32, more: &[(&str, &str)]| {
        let origin = format!("{} 320 100", 100.0 + distance);
        let own = [
            ("classname", "env_lightglow"),
            ("origin", origin.as_str()),
            ("HorizontalGlowSize", "20"),
            ("VerticalGlowSize", "40"),
            ("MinDist", "100"),
            ("MaxDist", "200"),
            ("OuterMaxDist", "400"),
        ];
        let seen = strips(&dir, view, &[&[&own[..], more].concat()]).0;
        seen.list.first().map_or(0.0, |strip| strip.opacity)
    };
    for (distance, opacity) in [(90.0, 0.0), (150.0, 0.5), (200.0, 1.0), (300.0, 0.5)] {
        let seen = flare(distance, &[]);
        assert!((seen - opacity).abs() < 1e-3, "{distance}: {seen}");
    }
    let one_sided = |angles| flare(200.0, &[("spawnflags", "1"), ("angles", angles)]);
    assert_eq!([one_sided("0 0 0"), one_sided("0 180 0")], [0.0, 1.0]);

    // A lamp from its side has a beam, from the front a glow.
    let lamp = |angles, flags| {
        let own = [
            ("classname", "point_spotlight"),
            ("origin", "300 320 100"),
            ("spotlightlength", "120"),
            ("spotlightwidth", "30"),
            ("angles", angles),
            ("spawnflags", flags),
        ];
        strips(&dir, view, &[&own]).0
    };
    let beam = lamp("90 0 0", "1");
    let [strip] = &beam.list[..] else {
        panic!("{beam:?}");
    };
    let [low, high] = extent(&beam, strip);
    assert!((high.z - low.z - 120.0).abs() < 0.01 && (high.y - low.y - 30.0).abs() < 0.01);
    let faded = |vertex: &Vertex| (vertex.blend > 0.5) == (vertex.position[2] < 50.0);
    assert!(
        beam.vertices.iter().all(faded),
        "it fades away from the lamp"
    );
    let glow = lamp("0 180 0", "1");
    let strengths: Vec<_> = glow.list.iter().map(|strip| strip.opacity).collect();
    assert!(
        (strengths[0] - 1.0).abs() < 1e-3 && strengths[1] < 1e-3,
        "{strengths:?}"
    );
    assert!(lamp("90 0 0", "0").list.is_empty());
}

#[test]
fn ropes_and_beams_go_from_one_thing_to_another() {
    let dir = game();
    let folder = dir.path().join(format!("{GAME}/materials"));
    write_file(
        &folder.join("cable/cable.vmt"),
        "Cable { $basetexture test/mark $minlight 0 }",
    );
    let view = View {
        position: vec3(100.0, 320.0, 100.0),
        angles: [0.0; 3],
    };
    let start = |slack| {
        [
            ("classname", "move_rope"),
            ("origin", "200 250 150"),
            ("NextKey", "Hook"),
            ("RopeMaterial", "cable/cable.vmt"),
            ("Width", "2"),
            ("Slack", slack),
        ]
    };
    let end = [
        ("classname", "keyframe_rope"),
        ("targetname", "hook"),
        ("origin", "200 350 150"),
        ("RopeMaterial", "cable/cable"),
    ];
    let hangs = |slack| {
        let seen = strips(&dir, view, &[&start(slack), &end]).0;
        let [strip] = &seen.list[..] else {
            panic!("{seen:?}");
        };
        assert!(!strip.is_added);
        extent(&seen, strip)
    };
    let [low, high] = hangs("100");
    assert!((low.y - 250.0).abs() < 0.01 && (high.y - 350.0).abs() < 0.01);
    // It is 2 wide, and one looks up to it.
    assert!((1.6..2.0).contains(&(high.z - low.z)), "{low} {high}");
    // 20 longer than the way: it hangs down by about 28.
    let [low, _] = hangs("120");
    assert!((low.z - 121.0).abs() < 3.0, "{low}");

    let beam = |keys: &[(&str, &str)], ends: bool| {
        let own = [
            ("classname", "env_beam"),
            ("targetname", "ray"),
            ("LightningStart", "ray"),
            ("LightningEnd", "hook"),
            ("origin", "200 250 100"),
            ("texture", "test/mark.vmt"),
            ("BoltWidth", "3"),
        ];
        let own = [&own[..], keys].concat();
        let all: &[&[(&str, &str)]] = if ends { &[&own, &end] } else { &[&own] };
        strips(&dir, view, all).0
    };
    let on = ("spawnflags", "1");
    let seen = beam(&[on], true);
    let [low, high] = extent(&seen, &seen.list[0]);
    assert!((high.y - low.y - 100.0).abs() < 5.0 && (high.z - low.z - 50.0).abs() < 6.0);
    assert!(beam(&[], true).list.is_empty(), "it was not switched on");
    assert!(beam(&[on], false).list.is_empty(), "it has no end");
    // It strikes for a tenth of a second and rests for half of one: at 1 second it is dark.
    let strike = [on, ("life", "0.1"), ("StrikeTime", "0.5")];
    assert!(beam(&strike, true).list.is_empty());
    let strike = [on, ("life", "0.6"), ("StrikeTime", "0.5")];
    assert!(beam(&strike, true).list.is_empty());
    let strike = [on, ("life", "0.3"), ("StrikeTime", "0.1")];
    assert_eq!(beam(&strike, true).list.len(), 1);
}

/// The beam of a sniper is a strip whose material the renderer gets with the others. No other map has it.
#[test]
fn a_map_with_a_sniper_has_the_material_of_his_beam() {
    let dir = game();
    let beam = dir
        .path()
        .join(format!("{GAME}/materials/effects/bluelaser1.vmt"));
    write_file(&beam, "UnlitGeneric { $basetexture test/mark $additive 1 }");
    let known = |entities: &[Keys]| {
        let mut file = map();
        with(&mut file, entities);
        let loaded = open(&dir, &file);
        let own = loaded.geometry.beam;
        own.map(|own| loaded.geometry.effects.materials.contains(&own))
    };
    let sniper = [("classname", "npc_sniper"), ("origin", "200 250 100")];
    assert_eq!(known(&[&sniper]), Some(true));
    assert_eq!(known(&[]), None);
}

#[test]
fn the_fog_is_that_of_the_map_or_of_the_water_around_the_eyes() {
    let dir = game();
    let water = dir
        .path()
        .join(format!("{GAME}/Materials/lantern/water.vmt"));
    let text = "Water { $fogcolor \"{20 60 70}\" $fogstart -10 $fogend 90 $abovewater 1 }";
    write_file(&water, text);
    let fog = [
        ("classname", "env_fog_controller"),
        ("fogenable", "1"),
        ("fogcolor", "255 0 0"),
        ("fogstart", "10"),
        ("fogend", "1000"),
    ];
    let off = [("classname", "env_fog_controller"), ("fogcolor", "0 255 0")];
    let see = |position: Vec3| {
        let view = View {
            position,
            angles: [0.0; 3],
        };
        strips(&dir, view, &[&off, &fog]).1.fog
    };
    let [near, distant] = see(vec3(416.0, 96.0, 50.0));
    let near = near.unwrap();
    assert_eq!((near.color, near.start), ([1.0, 0.0, 0.0], 10.0));
    assert!(distant.is_none() && !near.covers_sky);
    let [near, distant] = see(vec3(416.0, 96.0, -20.0));
    let seen = near.unwrap();
    assert_eq!((seen.start, seen.end), (-10.0, 90.0));
    assert_eq!(seen.color, [20.0, 60.0, 70.0].map(|v| v / 255.0));
    assert!(seen.covers_sky && distant == near);
}

#[test]
fn the_sun_stands_where_its_light_comes_from() {
    let dir = game();
    let sun = |yaw| {
        [
            ("classname", "env_sun"),
            ("material", "test/mark"),
            ("pitch", "-30"),
            ("angles", yaw),
            ("size", "16"),
        ]
    };
    let view = View {
        position: vec3(100.0, 320.0, 100.0),
        angles: [0.0; 3],
    };
    // Only the first of two is shown. Its yaw is the way that the light goes.
    let seen = strips(&dir, view, &[&sun("0 90 0"), &sun("0 0 0")]).0;
    let [strip] = &seen.list[..] else {
        panic!("{seen:?}");
    };
    assert!(strip.space == Space::Sky && strip.is_added);
    let [low, high] = extent(&seen, strip);
    let toward = low.midpoint(high).normalize();
    let expected = vec3(0.0, -(30.0_f32.to_radians().cos()), 0.5);
    assert!(toward.distance(expected) < 1e-3, "{toward}");
}
