//! Models that the map places: their files, materials, places and light, and what happens if
//! something is missing. Scenarios "Недостающий контент" and "Запечённый свет" of
//! `openspec/changes/open-first-map/specs/map-rendering/spec.md`, as far as they need no picture.

use std::fs;

use glam::{DAffine3, DQuat, DVec3, Mat3, Vec3, vec3};
use headwater_files::Game;
use headwater_formats::bsp::Map;
use headwater_test_game::{
    AMBIENT, CRATE, EmbeddedFile, GAME, GATE, LampFile, MAP, MapFile, Prop, SKY_CAMERA, TempDir,
    crate_model, gate_model, lamps, map, static_props, temporary, write_file,
};
use headwater_world::figures::{Figure, Figures, Frame, Placed, Told};
use headwater_world::geometry::Geometry;
use headwater_world::lighting::{Cube, Light};
use headwater_world::materials::{CHECKERBOARD, Kind, Material, Materials, Outcome};
use headwater_world::models::{Model, Models};
use headwater_world::props::{Instance, PropSurface, Props};

const LEAFS: usize = 10;
const LEAF_AMBIENT_INDEX: usize = 52;
const LEAF_AMBIENT_LIGHTING: usize = 56;

/// The test game and its map, both of which a test changes.
struct Place {
    dir: TempDir,
    map: MapFile,
}

struct Loaded {
    models: Models,
    materials: Materials,
    props: Props,
}

const ORIGIN: [f64; 3] = [100.0, 130.0, 0.0];

impl Place {
    fn new(props: &[Prop]) -> Self {
        let mut map = map();
        map.static_props = static_props(props);
        Self {
            dir: temporary(),
            map,
        }
    }

    fn write(&self, name: &str, data: impl AsRef<[u8]>) {
        write_file(&self.dir.path().join(GAME).join(name), data);
    }

    fn remove(&self, name: &str) {
        fs::remove_file(self.dir.path().join(GAME).join(name)).unwrap();
    }

    fn embed(&mut self, name: &str, data: Vec<u8>) {
        let name = name.to_owned();
        self.map.embedded.push(EmbeddedFile { name, data });
    }

    fn load(&self) -> Loaded {
        self.write(&format!("maps/{MAP}.bsp"), self.map.encode());
        let mut game = Game::open(self.dir.path(), GAME).unwrap();
        let map = game.open_map(MAP.as_ref()).unwrap();
        load(&game, &map)
    }
}

fn load(game: &Game, map: &Map) -> Loaded {
    let models = Models::load(game, map);
    let materials = Materials::load(game, map, &models);
    let props = Geometry::new(map, &models, &materials).props;
    Loaded {
        models,
        materials,
        props,
    }
}

impl Loaded {
    fn model(&self) -> &Model {
        self.models.models[0].as_ref().unwrap()
    }

    fn material(&self, surface: &PropSurface) -> &Material {
        &self.materials.materials[surface.material]
    }

    fn material_names(&self) -> Vec<&str> {
        let surfaces = self.props.surfaces.iter();
        surfaces.map(|s| self.material(s).name.as_str()).collect()
    }

    /// Corners of a surface where it stands in the map.
    fn corners(&self, surface: &PropSurface, instance: &Instance) -> Vec<Vec3> {
        let indices = &self.props.indices[surface.indices.clone()];
        let vertex = |n: &u32| &self.props.vertices[surface.first_vertex + *n as usize];
        let corners = indices.iter().map(vertex);
        corners
            .map(|vertex| instance.turn * Vec3::from(vertex.position) + instance.origin)
            .collect()
    }

    fn extent(&self, surface: &PropSurface, instance: &Instance) -> [Vec3; 2] {
        let corners = self.corners(surface, instance);
        [
            corners.iter().copied().reduce(Vec3::min).unwrap(),
            corners.iter().copied().reduce(Vec3::max).unwrap(),
        ]
    }

    #[track_caller]
    fn assert_only_warning(&self, parts: &[&str]) {
        let all = self.models.warnings.iter().chain(&self.materials.warnings);
        let all: Vec<_> = all.collect();
        assert_eq!(all.len(), 1, "{all:?}");
        for part in parts {
            assert!(all[0].contains(part), "{part}: {all:?}");
        }
    }
}

#[test]
fn a_model_is_kept_once_and_stands_in_many_places() {
    let turned = Prop {
        angles: [90.0, 90.0, 0.0],
        ..Prop::new(CRATE, [300.0, 150.0, 40.0])
    };
    let place = Place::new(&[
        Prop::new(CRATE, ORIGIN),
        Prop::new(GATE, [60.0, 200.0, 0.0]),
        turned,
        Prop::new(CRATE, [200.0, 100.0, 0.0]),
    ]);
    let loaded = place.load();
    assert_eq!(loaded.models.warnings, [""; 0]);
    let props = &loaded.props;
    // One box of the crate and four of the gate.
    assert_eq!(props.vertices.len(), 5 * 24);
    assert_eq!(props.indices.len(), 5 * 36);
    assert_eq!(props.instances.len(), 4);
    let names =
        ["crate", "iron", "pane"].map(|name| format!("materials/models/lantern/{name}.vmt"));
    // The folders in the files are written in other ways.
    let seen = loaded.material_names().into_iter();
    assert!(seen.map(str::to_lowercase).eq(names));
    let [crates, iron, pane] = &props.surfaces[..] else {
        panic!("{:?}", props.surfaces);
    };
    assert_eq!((crates.instances.len(), iron.instances.len()), (3, 1));
    assert_eq!(iron.instances, pane.instances);
    assert_eq!((crates.kind, iron.kind), (Kind::Opaque, Kind::Opaque));
    assert!(matches!(pane.kind, Kind::Transparent { .. }));
    assert!(props.surfaces.iter().all(|surface| !surface.is_distant));

    // Three places in the order of the map. The second crate first leans forward, so that it
    // reaches along x and its former front side looks down, then it turns to the left.
    let near = |a: Vec3, b: Vec3| assert!((a - b).abs().max_element() < 1e-3, "{a} {b}");
    for (number, expected) in [
        (0, [vec3(84.0, 114.0, 0.0), vec3(116.0, 146.0, 32.0)]),
        (1, [vec3(284.0, 150.0, 24.0), vec3(316.0, 182.0, 56.0)]),
        (2, [vec3(184.0, 84.0, 0.0), vec3(216.0, 116.0, 32.0)]),
    ] {
        let instance = &props.instances[crates.instances.clone()][number];
        let [min, max] = loaded.extent(crates, instance);
        near(min, expected[0]);
        near(max, expected[1]);
        near(instance.center, expected[0].midpoint(expected[1]));
    }
    let turn = props.instances[crates.instances.start + 1].turn;
    near(turn * Vec3::Z, Vec3::Y);
    near(turn * Vec3::X, -Vec3::Z);
    near(turn * Vec3::Y, -Vec3::X);
}

#[test]
fn two_spellings_of_a_name_are_one_model() {
    let props = [
        Prop::new(CRATE, ORIGIN),
        Prop::new("Models/Lantern\\CRATE.mdl", [300.0, 150.0, 0.0]),
    ];
    let place = Place::new(&props);
    let props = place.load().props;
    assert_eq!((props.surfaces.len(), props.vertices.len()), (1, 24));
    assert_eq!(props.surfaces[0].instances.len(), 2);
    place.remove(CRATE);
    place
        .load()
        .assert_only_warning(&["crate.mdl", "not found"]);
}

#[test]
fn a_skin_chooses_the_material_and_a_missing_one_is_replaced() {
    let with_skin = |skin| Prop {
        skin,
        ..Prop::new(CRATE, ORIGIN)
    };
    let loaded = Place::new(&[with_skin(1)]).load();
    let painted = "materials/models/lantern/crate_painted.vmt";
    assert_eq!(loaded.material_names()[0].to_lowercase(), painted);
    let material = loaded.material(&loaded.props.surfaces[0]);
    assert!(material.color[0] < 0.4 && material.color[2] == 1.0);
    // One that nobody looks at is not read.
    assert_eq!(loaded.materials.materials.len(), {
        let first = Place::new(&[with_skin(0)]).load();
        first.materials.materials.len()
    });
    assert_eq!(loaded.models.warnings, [""; 0]);

    // Three wrong ones look like skin 0 and are reported once.
    let props = [
        with_skin(0),
        with_skin(2),
        with_skin(-1),
        with_skin(i32::MAX),
    ];
    let loaded = Place::new(&props).load();
    assert_eq!(loaded.material_names().len(), 1);
    assert_eq!(loaded.props.surfaces[0].instances.len(), 4);
    loaded.assert_only_warning(&["crate.mdl", "no skin 2 among 2"]);
}

/// Scenario "Недостающий контент": a visible substitute, one line with the name.
#[test]
fn a_model_that_cannot_be_shown_becomes_a_box() {
    let props = [
        Prop::new(CRATE, ORIGIN),
        Prop::new(CRATE, [300.0, 150.0, 0.0]),
    ];
    let near = |loaded: &Loaded, size: [Vec3; 2]| {
        let [surface] = &loaded.props.surfaces[..] else {
            panic!("{:?}", loaded.props.surfaces);
        };
        assert_eq!(loaded.material(surface).base, Some(CHECKERBOARD));
        assert!(loaded.model().is_substitute && surface.instances.len() == 2);
        let origin = Vec3::from(ORIGIN.map(|v| v as f32));
        let seen = loaded.extent(surface, &loaded.props.instances[0]);
        assert_eq!(seen, size.map(|corner| corner + origin));
        // Every side looks outwards.
        let corners = loaded.corners(surface, &loaded.props.instances[0]);
        let middle = seen[0].midpoint(seen[1]);
        assert_eq!(corners.len(), 36);
        for [a, b, c] in corners.as_chunks::<3>().0 {
            assert!((c - a).cross(b - a).dot(*a - middle) > 0.0);
        }
        assert_eq!(loaded.materials.material_counts.substituted, 0);
    };
    let unknown = [Vec3::splat(-16.0), Vec3::splat(16.0)];
    let known = [vec3(-16.25, -16.25, -0.25), vec3(16.25, 16.25, 32.25)];
    let name = |ending: &str| format!("models/lantern/crate.{ending}");
    let other = {
        let mut model = crate_model();
        model.checksum = 0xabcd;
        model
    };
    for (ending, data, size, reason) in [
        ("mdl", None, unknown, "not found"),
        // Installed games have empty files, which stand for missing ones.
        ("mdl", Some(vec![]), unknown, "not found"),
        ("mdl", Some(b"IDST".to_vec()), unknown, "too short"),
        ("vvd", None, known, "no .vvd"),
        (
            "vvd",
            Some(vec![1; 100]),
            known,
            ".vvd: it is not such a file",
        ),
        ("vvd", Some(other.vvd()), known, "0000abcd in"),
        ("dx90.vtx", None, known, "no .vtx"),
        ("dx90.vtx", Some(other.vtx()), known, "12345678 in"),
    ] {
        let place = Place::new(&props);
        match data {
            Some(data) => place.write(&name(ending), data),
            None => place.remove(&name(ending)),
        }
        let loaded = place.load();
        near(&loaded, size);
        loaded.assert_only_warning(&["models/lantern/crate.mdl", reason, "a box is shown"]);
    }
}

#[test]
fn another_vtx_file_can_step_in() {
    let place = Place::new(&[Prop::new(CRATE, ORIGIN)]);
    let vtx = crate_model().vtx();
    for ending in ["dx80", "sw"] {
        place.write("models/lantern/crate.dx90.vtx", b"damaged");
        place.write(&format!("models/lantern/crate.{ending}.vtx"), &vtx);
        let loaded = place.load();
        assert!(!loaded.model().is_substitute);
        loaded.assert_only_warning(&[
            ".dx90.vtx: it is too short",
            &format!(".{ending}.vtx is used"),
        ]);
        place.remove(&format!("models/lantern/crate.{ending}.vtx"));
    }
}

#[test]
fn files_of_a_model_come_from_the_map_first_and_each_on_its_own() {
    let mut place = Place::new(&[Prop::new(CRATE, ORIGIN)]);
    let mut wide = crate_model();
    wide.meshes[0].boxes = vec![[[-40.0, -16.0, 0.0], [40.0, 16.0, 32.0]]];
    // Only the vertices differ, so the other files still fit.
    place.embed("Models/Lantern/Crate.vvd", wide.vvd());
    let loaded = place.load();
    assert_eq!(loaded.models.warnings, [""; 0]);
    let surface = &loaded.props.surfaces[0];
    let [min, max] = loaded.extent(surface, &loaded.props.instances[0]);
    assert_eq!((min.x, max.x), (60.0, 140.0));
}

#[test]
fn collisions_from_another_build_are_used_with_a_warning() {
    let place = Place::new(&[Prop::new(CRATE, ORIGIN)]);
    let mut other = crate_model();
    other.checksum = 0xabcd;
    place.write("models/lantern/crate.phy", other.phy());
    let loaded = place.load();
    assert_eq!(loaded.model().bodies.as_ref().unwrap().len(), 1);
    loaded.assert_only_warning(&["crate.mdl .phy", "0000abcd", "12345678"]);
}

#[test]
fn a_missing_material_of_a_model_is_reported_with_its_folders() {
    let place = Place::new(&[
        Prop::new(GATE, ORIGIN),
        Prop::new(GATE, [300.0, 150.0, 0.0]),
    ]);
    place.remove("Materials/models/lantern/iron.vmt");
    let loaded = place.load();
    let bases = loaded
        .props
        .surfaces
        .iter()
        .map(|s| loaded.material(s).base);
    let bases: Vec<_> = bases.collect();
    assert_eq!(bases[0], Some(CHECKERBOARD));
    assert_ne!(bases[1], Some(CHECKERBOARD));
    assert_eq!(loaded.materials.material_counts.substituted, 1);
    loaded.assert_only_warning(&[
        "material iron ← models/lantern/gate.mdl",
        "materials/models/lantern/old/iron.vmt, materials/models/lantern/iron.vmt",
    ]);

    // The first folder wins.
    let text = "VertexLitGeneric { $basetexture lantern/brick }";
    place.write("Materials/models/lantern/old/iron.vmt", text);
    let loaded = place.load();
    let iron = loaded.material(&loaded.props.surfaces[0]);
    assert_eq!(iron.name, "materials/models/lantern/old/iron.vmt");
}

#[test]
fn a_wrong_number_of_a_material_costs_only_its_part() {
    let place = Place::new(&[Prop::new(GATE, ORIGIN)]);
    for change in [
        |model: &mut headwater_test_game::ModelFile| model.meshes[0].slot = 2,
        |model: &mut headwater_test_game::ModelFile| model.skins[0][1] = 3,
    ] {
        let mut model = gate_model();
        change(&mut model);
        place.write("models/lantern/gate.mdl", model.mdl());
        let loaded = place.load();
        let [iron, pane] = &loaded.props.surfaces[..] else {
            panic!("both parts are there");
        };
        assert_eq!(loaded.material(iron).base, Some(CHECKERBOARD));
        assert!(matches!(pane.kind, Kind::Transparent { .. }));
        loaded.assert_only_warning(&["gate.mdl", "no material in skin 0"]);
    }
}

#[test]
fn materials_know_whether_they_lie_on_a_model() {
    let place = Place::new(&[Prop::new(CRATE, ORIGIN)]);
    let file = "Materials/models/lantern/crate.vmt";
    place.write(file, "LightmappedGeneric { $basetexture lantern/wall }");
    place.load().assert_only_warning(&["not meant for models"]);
    // Of glass that only reflects nothing but the reflection is seen.
    place.write(file, "UnlitGeneric { $envmap env_cubemap $model 1 }");
    let loaded = place.load();
    let glass = loaded.material(&loaded.props.surfaces[0]);
    assert_eq!(glass.outcome, Outcome::Resolved);
    assert!(glass.is_mirror && glass.color == [0.0; 3] && glass.reflection.is_some());
    // Hidden parts are not there at all.
    place.write(
        file,
        "VertexLitGeneric { $basetexture lantern/wall $no_draw 1 }",
    );
    let loaded = place.load();
    assert!(loaded.props.surfaces.is_empty());

    let text = "VertexLitGeneric { $basetexture lantern/wall \
                $basetexturetransform \"center 0 0 scale 2 1 rotate 0 translate 0 .5\" }";
    place.write(file, text);
    let uv = |loaded: &Loaded| {
        loaded
            .props
            .vertices
            .iter()
            .map(|v| v.uv)
            .collect::<Vec<_>>()
    };
    let changed = uv(&place.load());
    let plain = uv(&Place::new(&[Prop::new(CRATE, ORIGIN)]).load());
    assert!(
        changed
            .iter()
            .zip(&plain)
            .all(|(a, b)| *a == [b[0] * 2.0, b[1] + 0.5])
    );
}

/// What the test map has in its leaves, with the exponent of its samples.
fn ambient() -> [[f32; 3]; 6] {
    AMBIENT.map(|side| side.map(|value| f32::from(value) / 256.0))
}

fn is_near(a: &[[f32; 3]; 6], b: &[[f32; 3]; 6]) -> bool {
    let pairs = a.as_flattened().iter().zip(b.as_flattened());
    pairs.into_iter().all(|(a, b)| (a - b).abs() < 1e-3)
}

#[test]
fn light_comes_from_the_leaf_around_the_chosen_point() {
    // The leaves of the second room get a light of their own.
    let mut file = map();
    let leaves = file.lumps[LEAFS].as_chunks::<32>().0.to_vec();
    let index = file.lumps[LEAF_AMBIENT_INDEX].as_chunks::<4>().0.to_vec();
    let samples = &mut file.lumps[LEAF_AMBIENT_LIGHTING];
    for (leaf, index) in leaves.iter().zip(index) {
        let first = usize::from(u16::from_le_bytes([index[2], index[3]]));
        let area = u16::from_le_bytes([leaf[6], leaf[7]]) & 0x1ff;
        if index[0] == 1 && area == 2 {
            samples[first * 28..][..24].copy_from_slice(&[128, 64, 32, 0].repeat(6));
        }
    }
    // The tree of a door has leaves too, dark ones around everything, which are not in the world.
    let mut of_door = [0; 32];
    of_door[4..6].copy_from_slice(&(-1_i16).to_le_bytes());
    for (corner, side) in of_door[8..20].chunks_mut(6).zip([-31073_i16, 31073]) {
        corner.copy_from_slice(&side.to_le_bytes().repeat(3));
    }
    of_door[30..].copy_from_slice(&(-1_i16).to_le_bytes());
    let first = (samples.len() / 28) as u16;
    samples.extend([0; 28]);
    file.lumps[LEAFS].extend(of_door);
    let index = [1, first].map(u16::to_le_bytes);
    file.lumps[LEAF_AMBIENT_INDEX].extend(index.as_flattened());
    let other = [[128.0, 64.0, 32.0]; 6];
    let light = |place: &Place| place.load().props.instances[0].light.cube;
    let in_second = [660.0, 64.0, 10.0];
    let with = |prop: Prop| {
        let mut place = Place::new(&[prop]);
        let props = std::mem::take(&mut place.map.static_props);
        place.map = file.clone();
        place.map.static_props = props;
        place
    };
    assert!(is_near(&light(&with(Prop::new(CRATE, ORIGIN))), &ambient()));
    assert_eq!(light(&with(Prop::new(CRATE, in_second))), other);
    // The map chooses the point.
    let chosen = Prop {
        lighting_origin: Some(in_second),
        ..Prop::new(CRATE, ORIGIN)
    };
    assert_eq!(light(&with(chosen)), other);

    // The file of the model chooses it: a point 560 units ahead of the model, which looks to -x.
    let place = with(Prop {
        angles: [0.0, 180.0, 0.0],
        ..Prop::new(CRATE, ORIGIN)
    });
    let mut model = crate_model();
    model.middle = [-560.0, 66.0, 16.0];
    place.write("models/lantern/crate.mdl", model.mdl());
    assert_eq!(light(&place), other);

    // Inside the wall between the rooms, nearer to the second one, which starts at x = 600.
    for (x, expected) in [(590.0, other), (520.0, ambient())] {
        let inside = Prop {
            lighting_origin: Some([x, 64.0, 60.0]),
            ..Prop::new(CRATE, ORIGIN)
        };
        assert!(is_near(&light(&with(inside)), &expected), "{x}");
    }
    let mut dark = with(chosen);
    dark.map.lumps[LEAF_AMBIENT_LIGHTING].clear();
    assert_eq!(light(&dark), [[0.5; 3]; 6]);
}

/// `docs/formats/bsp-v20.md`, 12.3.
#[test]
fn nearer_samples_of_a_leaf_count_more() {
    let mut place = Place::new(&[Prop::new(CRATE, ORIGIN)]);
    // Every leaf gets two samples, in its lowest and in its highest corner.
    let dark = [[10, 10, 10, 0].repeat(6), vec![0, 0, 0, 0]].concat();
    let bright = [[200, 200, 200, 0].repeat(6), vec![255, 255, 255, 0]].concat();
    place.map.lumps[LEAF_AMBIENT_LIGHTING] = [dark, bright].concat();
    for index in place.map.lumps[LEAF_AMBIENT_INDEX].as_chunks_mut::<4>().0 {
        *index = [index[0] * 2, 0, 0, 0];
    }
    let leaves = place.map.lumps[LEAFS].as_chunks::<32>().0.iter();
    let index = place.map.lumps[LEAF_AMBIENT_INDEX].as_chunks::<4>().0;
    let boxes = leaves.zip(index).filter(|(_, index)| index[0] > 0);
    let boxes = boxes.map(|(leaf, _)| {
        [8, 14].map(|at| {
            let side = |n: usize| i16::from_le_bytes([leaf[at + 2 * n], leaf[at + 2 * n + 1]]);
            DVec3::from([0, 1, 2].map(|n| f64::from(side(n))))
        })
    });
    let boxes: Vec<_> = boxes.collect();
    // Near the lowest corner of the room, in the middle and high up.
    let points = [
        [20.0, 30.0, 10.0],
        [300.0, 150.0, 1.0],
        [300.0, 150.0, 250.0],
    ]
    .map(DVec3::from);
    for point in points {
        let prop = Prop {
            lighting_origin: Some(point.into()),
            ..Prop::new(CRATE, ORIGIN)
        };
        place.map.static_props = static_props(&[prop]);
        let seen = place.load().props.instances[0].light.cube[0][0];
        let around = |[min, max]: &&[DVec3; 2]| point.clamp(*min, *max) == point;
        let own: Vec<_> = boxes.iter().filter(around).collect();
        let [corners] = own[..] else {
            panic!("{point} is in {own:?}");
        };
        let [low, high] =
            corners.map(|corner| 1.0 / (point.distance_squared(corner) + 32.0 * 32.0));
        let expected = (10.0 * low + 200.0 * high) / (low + high);
        assert!(
            (f64::from(seen) - expected).abs() < 0.01,
            "{seen} {expected}"
        );
    }
}

#[test]
fn vertices_take_their_own_light_from_the_map() {
    let props = [
        Prop::new(CRATE, [300.0, 150.0, 0.0]),
        Prop::new(GATE, ORIGIN),
    ];
    let color = |mesh: usize, [_, y, z]: [f64; 3]| [mesh as u8 + 1, (y + 40.0) as u8, z as u8];
    let light = gate_model().vhv(color);
    let own = |loaded: &Loaded| {
        let vertices = loaded.props.vertices.iter();
        vertices.filter(|vertex| vertex.light.is_some()).count()
    };

    let mut place = Place::new(&props);
    place.embed("sp_1.vhv", light.clone());
    // For the other kind of light, which this map does not use.
    place.embed("sp_hdr_0.vhv", crate_model().vhv(|_, _| [9; 3]));
    let loaded = place.load();
    assert_eq!(loaded.models.warnings, [""; 0]);
    assert_eq!(own(&loaded), 4 * 24);
    for (number, surface) in loaded.props.surfaces[1..].iter().enumerate() {
        for &index in &loaded.props.indices[surface.indices.clone()] {
            let vertex = &loaded.props.vertices[surface.first_vertex + index as usize];
            let position = vertex.position.map(f64::from);
            assert_eq!(vertex.light, Some(color(number, position)));
        }
    }

    // The game leaves this light out where there is a normal map.
    let text = "VertexLitGeneric { $basetexture lantern/wall $bumpmap lantern/wall }";
    place.write("Materials/models/lantern/iron.vmt", text);
    assert_eq!(own(&place.load()), 24);

    // The number is that of the record, also if another one before it is damaged.
    let mut place = Place::new(&props);
    let first = place.map.static_props.len() - 2 * 64;
    place.map.static_props[first..first + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    place.embed("sp_1.vhv", light);
    assert_eq!(own(&place.load()), 4 * 24);

    // The light of another model, and of another number of vertices.
    let mut other = crate_model();
    other.checksum = gate_model().checksum;
    for (model, reason) in [
        (crate_model(), "belongs to another model"),
        (other, "does not fit"),
    ] {
        let mut place = Place::new(&props);
        place.embed("sp_1.vhv", model.vhv(|_, _| [9; 3]));
        let loaded = place.load();
        assert_eq!(own(&loaded), 0);
        loaded.assert_only_warning(&["sp_1.vhv ← models/lantern/gate.mdl", reason, "1, first"]);
    }

    // The vertices of the third kind of VTX have another order.
    let mut place = Place::new(&props);
    place.embed("sp_1.vhv", gate_model().vhv(color));
    let folder = place.dir.path().join(GAME).join("models/lantern");
    fs::rename(folder.join("gate.dx90.vtx"), folder.join("gate.sw.vtx")).unwrap();
    let loaded = place.load();
    assert!(!loaded.models.models[1].as_ref().unwrap().is_substitute);
    assert_eq!((own(&loaded), loaded.models.warnings.len()), (0, 0));
}

#[test]
fn equal_models_with_and_without_their_own_light_do_not_mix() {
    let props = [0.0, 60.0, 120.0].map(|y| Prop::new(CRATE, [100.0, 100.0 + y, 0.0]));
    let mut place = Place::new(&props);
    place.embed("sp_1.vhv", crate_model().vhv(|_, _| [9; 3]));
    let props = place.load().props;
    let counts: Vec<_> = props.surfaces.iter().map(|s| s.instances.len()).collect();
    assert_eq!(counts, [2, 1]);
    // The triangles are there once, the vertices with light are a copy.
    assert_eq!((props.indices.len(), props.vertices.len()), (36, 48));
}

#[test]
fn models_in_the_room_of_the_sky_are_told_apart() {
    let [x, y, z] = SKY_CAMERA.map(f64::from);
    let small = Prop::new(CRATE, [x + 40.0, y, z]);
    let props = Place::new(&[Prop::new(CRATE, ORIGIN), small]).load().props;
    let distant: Vec<_> = props.surfaces.iter().map(|s| s.is_distant).collect();
    assert_eq!(distant, [false, true]);
    let instance = &props.instances[props.surfaces[1].instances.clone()][0];
    assert_eq!(instance.origin, vec3(x as f32 + 40.0, y as f32, z as f32));
    assert_eq!(instance.turn, Mat3::IDENTITY);
}

const WORLDLIGHTS: usize = 15;

/// Where the crates of the tests below get their light from, in the first room.
const LIT: [f64; 3] = [400.0, 200.0, 60.0];

fn place_with_lamps(point: [f64; 3], all: &[LampFile]) -> Place {
    let mut place = Place::new(&[Prop {
        lighting_origin: Some(point),
        ..Prop::new(CRATE, ORIGIN)
    }]);
    place.map.lumps[WORLDLIGHTS] = lamps(all);
    place
}

/// Lamps that light a crate, as their brightness in the map, and its cube.
fn lamps_at(place: &Place) -> (Vec<f32>, Cube) {
    let props = place.load().props;
    let light = props.instances[0].light;
    let all = &props.lamps;
    let numbers = light.lamps.iter().flatten();
    (
        numbers.map(|number| all[*number].color[0]).collect(),
        light.cube,
    )
}

#[test]
fn lamps_light_a_model_unless_something_solid_is_between() {
    let lamp = |place: [f64; 3], red: f64| LampFile::new(place, [red, 0.5, 0.25]);
    let down = [0.0, 0.0, -1.0];
    let (seen, cube) = lamps_at(&place_with_lamps(
        LIT,
        &[
            lamp([300.0, 60.0, 90.0], 1.0),
            // In the second room, behind the wall, and inside of a wall.
            lamp([660.0, 64.0, 60.0], 9.0),
            lamp([400.0, -8.0, 60.0], 9.0),
            // The slab in the first room is between.
            lamp([200.0, 145.0, 60.0], 9.0),
            // It lies in the ceiling, where a ray would end in the wall.
            LampFile {
                kind: lamps::SURFACE,
                direction: down,
                ..lamp([400.0, 200.0, 256.0], 90_000.0)
            },
        ],
    ));
    // The brightest comes first: 90000 / 196 squared.
    assert_eq!(seen, [90_000.0, 1.0]);
    assert!(is_near(&cube, &ambient()));

    // What the samples hold already, and what does not reach it.
    let spot = LampFile {
        kind: lamps::SPOT,
        cone: [0.9, 0.8, 1.0],
        direction: down,
        ..lamp([400.0, 200.0, 200.0], 1.0)
    };
    let (seen, cube) = lamps_at(&place_with_lamps(
        LIT,
        &[
            LampFile {
                kind: lamps::SKY_LIGHT,
                ..spot
            },
            LampFile {
                kind: lamps::SURFACE,
                is_weak: true,
                power: [1300.0; 3],
                ..spot
            },
            // Beside its cone, behind it, and too far away.
            LampFile {
                place: [300.0, 200.0, 100.0],
                ..spot
            },
            LampFile {
                place: [400.0, 200.0, 20.0],
                ..spot
            },
            LampFile {
                falloff: [0.0, 0.0, 1.0],
                ..spot
            },
            // The sum is not positive.
            LampFile {
                falloff: [0.0, -1.0, 0.0],
                ..spot
            },
            LampFile {
                power: [2.0; 3],
                ..spot
            },
        ],
    ));
    assert_eq!(seen, [2.0]);
    assert!(is_near(&cube, &ambient()));
}

/// A model can be on both sides of a surface that glows. The cube is only for the middle of it.
#[test]
fn a_surface_that_glows_lights_what_is_partly_behind_it() {
    let [x, y, z] = LIT;
    let glowing = |direction| LampFile {
        kind: lamps::SURFACE,
        direction,
        ..LampFile::new([x, y, z + 20.0], [4000.0; 3])
    };
    let [up, down] = [1.0, -1.0].map(|z| [0.0, 0.0, z]);
    for direction in [up, down] {
        assert_eq!(
            lamps_at(&place_with_lamps(LIT, &[glowing(direction)])).0,
            [4000.0]
        );
    }
    let strong = LampFile::new([x - 50.0, y, z], [20.0; 3]);
    let cubes = [up, down].map(|direction| {
        let (seen, cube) = lamps_at(&place_with_lamps(
            LIT,
            &[strong, strong, glowing(direction)],
        ));
        assert_eq!(seen, [20.0, 20.0]);
        cube
    });
    assert!(is_near(&cubes[0], &ambient()));
    let mut lit = ambient();
    lit[4] = lit[4].map(|own| own + 10.0);
    assert!(is_near(&cubes[1], &lit), "{:?}", cubes[1]);
}

/// The leaves of many walls are empty, and only a brush in them is solid. So is the slab in the
/// first room here.
#[test]
fn walls_that_are_only_brushes_cast_shadows_too() {
    const BRUSHES: usize = 18;
    let lamp = LampFile::new([200.0, 145.0, 60.0], [1.0; 3]);
    let mut place = place_with_lamps(LIT, &[lamp]);
    let map = Map::read(&place.map.encode()).unwrap();
    let mut slab = None;
    for (number, leaf) in map.leaves.iter().enumerate() {
        let Some([min, max]) = leaf.bounds else {
            continue;
        };
        let is_inside = min[0] >= 215 && max[0] <= 285 && min[2] >= 56 && max[2] <= 64;
        if leaf.contents == 1 && is_inside && min[1] >= 110 && max[1] <= 180 {
            place.map.lumps[LEAFS][number * 32] = 0;
            slab = Some(usize::from(map.leaf_brushes[leaf.brushes.start]));
        }
    }
    let slab = slab.expect("the slab is there");
    assert_eq!(lamps_at(&place).0, [0.0; 0]);
    // Someone inside of such a brush sees out of it.
    place.map.static_props = place_with_lamps([250.0, 145.0, 60.0], &[]).map.static_props;
    assert_eq!(lamps_at(&place).0, [1.0]);
    // Glass lets light through.
    place.map.static_props = place_with_lamps(LIT, &[]).map.static_props;
    place.map.lumps[BRUSHES][slab * 12 + 8] = 2;
    assert_eq!(lamps_at(&place).0, [1.0]);
}

#[test]
fn the_sun_lights_what_the_sky_can_be_seen_from() {
    // Above 72 the wall of the second room at x = 728 is a window to the sky, and so is its
    // ceiling. The first room has none.
    let above = [0.0, 0.0, -1.0];
    let west = [-1.0, 0.0, 0.0];
    for (point, direction, is_lit) in [
        ([660.0, 64.0, 30.0], above, true),
        ([660.0, 64.0, 100.0], west, true),
        ([660.0, 64.0, 60.0], west, false),
        (LIT, above, false),
        (LIT, west, false),
    ] {
        let sun = LampFile {
            kind: lamps::SUN,
            direction,
            falloff: [0.0; 3],
            ..LampFile::new([0.0; 3], [3.0; 3])
        };
        let (seen, _) = lamps_at(&place_with_lamps(point, &[sun]));
        assert_eq!(!seen.is_empty(), is_lit, "{point:?} {direction:?}");
    }
}

#[test]
fn the_weakest_of_many_lamps_join_the_cube() {
    let [x, y, z] = LIT;
    let lamp = |[along, across, up]: [f64; 3], power| {
        LampFile::new([x + along, y + across, z + up], power)
    };
    let weak = [[0.5, 0.25, 0.75], [0.1, 0.4, 0.2]];
    let (seen, cube) = lamps_at(&place_with_lamps(
        LIT,
        &[
            lamp([-50.0, 0.0, 0.0], [2.0, 1.0, 1.0]),
            lamp([30.0, -40.0, 0.0], weak[0]),
            lamp([0.0, 50.0, 0.0], [3.0, 1.0, 1.0]),
            lamp([0.0, 0.0, 50.0], weak[1]),
        ],
    ));
    assert_eq!(seen, [3.0, 2.0]);
    let mut expected = ambient();
    // Towards +x, -y and +z.
    for (side, share, power) in [(0, 0.6, weak[0]), (3, 0.8, weak[0]), (4, 1.0, weak[1])] {
        for channel in 0..3 {
            expected[side][channel] += share * power[channel] as f32;
        }
    }
    assert!(is_near(&cube, &expected), "{cube:?}");
}

#[test]
fn a_model_in_a_wall_is_lit_as_if_it_stood_before_it() {
    // The wall between the rooms ends at x = 512, and its light point is 5 units inside.
    let lamp = LampFile::new([400.0, 100.0, 60.0], [1.0; 3]);
    let (seen, _) = lamps_at(&place_with_lamps([517.0, 100.0, 60.0], &[lamp]));
    assert_eq!(seen, [1.0]);
}

#[test]
fn a_lamp_with_a_name_lights_models_only_while_it_shines() {
    for (flags, is_on) in [("0", true), ("1", false)] {
        let lamp = LampFile {
            style: 33,
            ..LampFile::new([400.0, 100.0, 60.0], [1.0; 3])
        };
        let mut place = place_with_lamps(LIT, &[lamp]);
        let entity = format!(
            "{{\n\"classname\" \"light\"\n\"style\" \"33\"\n\"spawnflags\" \"{flags}\"\n}}\n"
        );
        place.map.lumps[0].splice(..0, entity.bytes());
        assert_eq!(!lamps_at(&place).0.is_empty(), is_on, "{flags}");
    }
}

/// Named lamps of the style 1, which the ceiling and the steps of the first room have. One shines
/// where the first crate gets its light from. The second crate stands behind a wall.
fn with_named_lamp(keys: &str) -> Place {
    let mut place = place_with_lamps(
        LIT,
        &[
            LampFile {
                style: 1,
                ..LampFile::new([400.0, 100.0, 60.0], [2.0; 3])
            },
            LampFile::new([400.0, 250.0, 60.0], [1.0; 3]),
        ],
    );
    let near = Prop {
        lighting_origin: Some(LIT),
        ..Prop::new(CRATE, ORIGIN)
    };
    place.map.static_props = static_props(&[Prop::new(CRATE, [660.0, 64.0, 0.0]), near]);
    let entity = format!(
        "{{\n\"classname\" \"light\"\n\"targetname\" \"lamp\"\n\"style\" \"1\"\n{keys}\n}}\n"
    );
    place.map.lumps[0].splice(..0, entity.bytes());
    place
}

impl Place {
    /// The map as it starts, and what is drawn after each of these changes of the style 1.
    fn switched(&self, changes: &[(bool, &str)]) -> (Geometry, Vec<Frame>) {
        self.write(&format!("maps/{MAP}.bsp"), self.map.encode());
        let mut game = Game::open(self.dir.path(), GAME).unwrap();
        let map = game.open_map(MAP.as_ref()).unwrap();
        let models = Models::load(&game, &map);
        let materials = Materials::load(&game, &map, &models);
        let geometry = Geometry::new(&map, &models, &materials);
        let mut figures = Figures::new(&map, models, &geometry);
        let mut frame = |&change: &(bool, &str)| {
            figures.switch([(1, change)]);
            figures.frame([].into_iter(), 0.0, |_, _| true)
        };
        let frames = changes.iter().map(&mut frame).collect();
        (geometry, frames)
    }
}

#[test]
fn a_switched_lamp_changes_what_it_reaches_and_nothing_else() {
    let dark = with_named_lamp("\"spawnflags\" \"1\"");
    let (start, frames) = dark.switched(&[(false, ""), (true, ""), (true, ""), (true, "az")]);
    let is_changed: Vec<_> = frames
        .iter()
        .map(|frame| frame.switched.is_some())
        .collect();
    assert_eq!(is_changed, [false, true, false, true]);
    // The ceiling, the steps and the lower sides of a few things.
    let count = start.light.changing.len();
    assert!(count > 4 && count * 4 < start.surfaces.len(), "{count}");

    let lit_from_start = with_named_lamp("").switched(&[]).0;
    let half_from_start = with_named_lamp("\"pattern\" \"az\"").switched(&[]).0;
    for (frame, expected) in [(1, &lit_from_start), (3, &half_from_start)] {
        let switched = frames[frame].switched.as_ref().unwrap();
        let mut atlas = start.light.samples.clone();
        assert_ne!(atlas, expected.light.samples);
        assert_eq!(switched.areas.len(), count);
        for area in &switched.areas {
            for (y, row) in area.samples.chunks(area.size[0]).enumerate() {
                let from = (area.corner[1] + y) * start.light.size[0] + area.corner[0];
                atlas[from..from + row.len()].copy_from_slice(row);
            }
        }
        assert_eq!(atlas, expected.light.samples);
        assert_eq!(switched.lamps, expected.props.lamps);
        // Only the crate that it reaches.
        let near = |light: &(usize, Light)| start.props.instances[light.0].origin.x < 512.0;
        assert_eq!(switched.instances.len(), 1);
        assert!(switched.instances.iter().all(near));
        let (number, light) = switched.instances[0];
        assert_eq!(light, expected.props.instances[number].light);
        assert_eq!(light.lamps, [Some(0), Some(1)]);
    }
    let names = |geometry: &Geometry| {
        let near = geometry
            .props
            .instances
            .iter()
            .find(|own| own.origin.x < 512.0);
        near.unwrap().light.lamps
    };
    assert_eq!(names(&start), [Some(1), None]);
}

/// A picture may be given up before anybody sees it.
#[test]
fn nothing_is_forgotten_between_two_pictures() {
    let place = with_named_lamp("");
    place.write(&format!("maps/{MAP}.bsp"), place.map.encode());
    let mut game = Game::open(place.dir.path(), GAME).unwrap();
    let map = game.open_map(MAP.as_ref()).unwrap();
    let models = Models::load(&game, &map);
    let materials = Materials::load(&game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    let mut figures = Figures::new(&map, models, &geometry);
    figures.switch([(1, (false, ""))]);
    figures.switch([(1, (true, "z"))]);
    let switched = figures.frame([].into_iter(), 0.0, |_, _| true).switched;
    let switched = switched.unwrap();
    assert_eq!(switched.lamps[0].color, [2.0; 3]);
    // Both times, the later one last.
    let count = 2 * geometry.light.changing.len();
    assert_eq!((switched.areas.len(), switched.instances.len()), (count, 2));
    let light = switched.instances[1].1;
    assert_eq!(light.lamps, [Some(0), Some(1)]);
}

/// The work for the light of one picture is limited. What does not fit must not stay dark.
#[test]
fn even_a_crowd_gets_all_its_light() {
    const CROWD: usize = 210;
    let mut place = with_named_lamp("");
    let crowd = vec![
        Prop {
            lighting_origin: Some(LIT),
            ..Prop::new(CRATE, ORIGIN)
        };
        CROWD
    ];
    place.map.static_props = static_props(&crowd);
    // Too weak to count, but each takes work. This kind is the quickest for the test.
    let weak = LampFile {
        kind: lamps::SUN,
        direction: [0.0, 0.0, -1.0],
        ..LampFile::new(LIT, [0.0001; 3])
    };
    let weak = vec![weak; 20_000];
    place.map.lumps[WORLDLIGHTS].extend(lamps::lamps(&weak));
    let entity = format!("{{\n\"classname\" \"prop_dynamic\"\n\"model\" \"{CRATE}\"\n}}\n\0");
    place.map.lumps[0].pop();
    place.map.lumps[0].extend(entity.bytes());
    place.write(&format!("maps/{MAP}.bsp"), place.map.encode());
    let mut game = Game::open(place.dir.path(), GAME).unwrap();
    let map = game.open_map(MAP.as_ref()).unwrap();
    let models = Models::load(&game, &map);
    let materials = Materials::load(&game, &map, &models);
    let geometry = Geometry::new(&map, &models, &materials);
    let mut figures = Figures::new(&map, models, &geometry);
    let is_lit = |light: &Light| light.lamps == [Some(0), Some(1)];
    let instances = &geometry.props.instances;
    assert!(instances.iter().all(|own| is_lit(&own.light)));

    let things = || {
        (0..CROWD as u32).map(|id| Placed {
            id,
            entity: map.entities.len() - 1,
            turn: DQuat::IDENTITY,
            origin: LIT.into(),
            motion: DAffine3::IDENTITY,
            skin: None,
            since: 0.0,
            movement: None,
            idle_movement: None,
            stance: None,
            holds: None,
            hangs: None,
            limp: None,
            told: Told::default(),
            dials: Vec::new(),
        })
    };
    figures.switch([(1, (false, ""))]);
    let dark = figures.frame(things().take(1), 0.0, |_, _| true).figures;
    assert_eq!(dark[0].instance.light.lamps, [Some(1), None]);
    figures.switch([(1, (true, ""))]);
    let first = figures.frame(things(), 0.0, |_, _| true);
    let switched = first.switched.unwrap().instances;
    assert_eq!(switched.len(), CROWD);
    assert!(switched.iter().all(|(_, light)| is_lit(light)));
    let second = figures.frame(things(), 0.0, |_, _| true);
    let count = |figures: &[Figure]| {
        let lights = figures.iter().map(|figure| &figure.instance.light);
        lights.filter(|light| is_lit(light)).count()
    };
    // Otherwise this tests nothing.
    assert!(count(&first.figures) < CROWD);
    assert_eq!(count(&second.figures), CROWD);
}
