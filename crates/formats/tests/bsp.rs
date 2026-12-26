use headwater_formats::GamePath;
use headwater_formats::bsp::{Child, LampKind, Leaf, Map};
use headwater_test_game::{
    CRATE, EMBEDDED_MATERIAL, EmbeddedFile, GATE, LampFile, MapFile, PLAYER_START, Prop, lamps,
    map, static_props, zip,
};

// Numbers of lumps, as in the description.
const ENTITIES: usize = 0;
const PLANES: usize = 1;
const TEXDATA: usize = 2;
const VERTEXES: usize = 3;
const VISIBILITY: usize = 4;
const NODES: usize = 5;
const TEXINFO: usize = 6;
const FACES: usize = 7;
const LIGHTING: usize = 8;
const LEAFS: usize = 10;
const EDGES: usize = 12;
const SURFEDGES: usize = 13;
const MODELS: usize = 14;
const WORLDLIGHTS: usize = 15;
const LEAFFACES: usize = 16;
const LEAFBRUSHES: usize = 17;
const BRUSHES: usize = 18;
const BRUSHSIDES: usize = 19;
const DISPINFO: usize = 26;
const ORIGINALFACES: usize = 27;
const DISP_VERTS: usize = 33;
const GAME_LUMP: usize = 35;
const LEAFWATERDATA: usize = 36;
const PRIMITIVES: usize = 37;
const PRIMINDICES: usize = 39;
const PAKFILE: usize = 40;
const CUBEMAPS: usize = 42;
const TEXDATA_STRING_DATA: usize = 43;
const TEXDATA_STRING_TABLE: usize = 44;
const OVERLAYS: usize = 45;
const LEAF_AMBIENT_INDEX_HDR: usize = 51;
const LEAF_AMBIENT_INDEX: usize = 52;
const LIGHTING_HDR: usize = 53;
const WORLDLIGHTS_HDR: usize = 54;
const LEAF_AMBIENT_LIGHTING_HDR: usize = 55;
const LEAF_AMBIENT_LIGHTING: usize = 56;
const FACES_HDR: usize = 58;

fn read(map: &MapFile) -> Map {
    Map::read(&map.encode()).unwrap()
}

/// The test map with some bytes of a lump replaced.
fn changed(lump: usize, at: usize, bytes: &[u8]) -> MapFile {
    let mut map = map();
    map.lumps[lump][at..at + bytes.len()].copy_from_slice(bytes);
    map
}

fn error(map: &MapFile) -> String {
    Map::read(&map.encode()).expect_err("the map is refused")
}

/// Reads a map that must open with exactly one kind of warning.
fn read_with_warning(file: &MapFile, warning: &str) -> Map {
    let map = read(file);
    assert_eq!(map.warnings.len(), 1, "{warning}: {:?}", map.warnings);
    assert!(map.warnings[0].contains(warning), "{:?}", map.warnings);
    map
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn leaf_at(map: &Map, point: [f32; 3]) -> &Leaf {
    let mut child = map.models[0].root;
    loop {
        match child {
            Child::Leaf(leaf) => return &map.leaves[leaf],
            Child::Node(node) => {
                let node = &map.nodes[node];
                let plane = &map.planes[node.plane];
                let is_front = dot(plane.normal, point) > plane.distance;
                child = node.children[usize::from(!is_front)];
            }
        }
    }
}

/// Follows every reference the way later code will, without any checks of its own.
/// Returns something that depends on all of it.
fn use_everything(map: &Map) -> f32 {
    let mut sum = 0.0;
    for face in &map.faces {
        if let Some(triangles) = &face.triangles
            && !face.polygon.is_empty()
        {
            for &corner in &map.triangles[triangles.clone()] {
                let corner = map.polygons[face.polygon.clone()][usize::from(corner)];
                sum += map.vertices[usize::from(corner)][1];
            }
        }
        for &vertex in &map.polygons[face.polygon.clone()] {
            sum += map.vertices[usize::from(vertex)][0];
        }
        sum += map.planes[face.plane].distance;
        if let Some(info) = face.texture_info {
            let info = &map.texture_infos[info];
            sum += info.texture[0][0] + info.lightmap[1][3];
            let data = &map.texture_data[info.data];
            sum += map.material(data).map_or(0, |name| name.parts().len()) as f32;
        }
        if let Some(displacement) = face.displacement {
            sum += f32::from(map.displacements[displacement].is_some());
        }
        if let Some(light) = &face.light {
            let samples = light.style_count * light.maps * light.size[0] * light.size[1];
            let before = if light.has_averages {
                light.style_count
            } else {
                0
            };
            let place = light.offset - 4 * before..light.offset + 4 * samples;
            sum += f32::from(map.light[place][0]);
        }
    }
    for displacement in map.displacements.iter().flatten() {
        assert_eq!(map.faces[displacement.face].polygon.len(), 4);
        let side = 1 << displacement.power;
        let vertices = &map.displacement_vertices[displacement.vertices.clone()];
        assert_eq!(vertices.len(), (side + 1) * (side + 1));
        sum += vertices[0].distance + vertices[0].alpha;
        let triangles = &map.displacement_triangles[displacement.triangles.clone()];
        assert_eq!(triangles.len(), 2 * side * side);
    }
    for brush in &map.brushes {
        for side in &map.brush_sides[brush.sides.clone()] {
            sum += map.planes[side.plane].distance;
            sum += side.texture_info.map_or(0, |n| map.texture_infos[n].flags) as f32;
        }
    }
    for leaf in &map.leaves {
        for &face in &map.leaf_faces[leaf.faces.clone()] {
            sum += map.faces[usize::from(face)].area;
        }
        for &brush in &map.leaf_brushes[leaf.brushes.clone()] {
            sum += map.brushes[usize::from(brush)].contents as f32;
        }
        sum += f32::from(leaf.water.map_or(0, |water| map.leaf_water[water][0]));
        sum += map.ambient_samples[leaf.ambient_samples.clone()].len() as f32;
        if let (Some(visibility), Some(cluster)) = (&map.visibility, leaf.cluster)
            && let Ok(set) = visibility.visible_from(cluster)
        {
            assert!(set.contains(cluster) && !set.contains(visibility.clusters()));
        }
    }
    for lamp in &map.lamps {
        let numbers = [lamp.place, lamp.power, lamp.direction, lamp.falloff];
        assert!(numbers.as_flattened().iter().all(|value| value.is_finite()));
        sum += lamp.inner + lamp.outer + lamp.exponent;
    }
    for model in &map.models {
        sum += map.faces[model.faces.clone()].len() as f32;
        // Every way down ends within the stated depth.
        let mut waiting = vec![(model.root, 0)];
        while let Some((child, depth)) = waiting.pop() {
            assert!(depth <= map.tree_depth);
            match child {
                Child::Leaf(leaf) => sum += map.leaves[leaf].contents as f32,
                Child::Node(node) => {
                    let node = &map.nodes[node];
                    sum += map.planes[node.plane].distance;
                    sum += map.faces[node.faces.clone()].len() as f32;
                    waiting.extend(node.children.map(|child| (child, depth + 1)));
                }
            }
        }
    }
    let props = &map.static_props;
    for prop in &props.props {
        sum += props.models[prop.model].as_ref().unwrap().parts().len() as f32;
        for &leaf in &props.leaves[prop.leaves.clone()] {
            sum += map.leaves[usize::from(leaf)].contents as f32;
        }
    }
    for overlay in &map.overlays {
        for &face in &overlay.faces {
            sum += map.faces[face].area;
        }
    }
    for entity in &map.entities {
        assert!(!entity.class().is_empty());
        sum += entity.model.map_or(0.0, |model| map.models[model].mins[0]);
        sum += entity
            .numbers("origin")
            .map_or(0.0, |[x, _, _]: [f32; 3]| x);
    }
    for name in [EMBEDDED_MATERIAL, "materials/lantern/wall.vmt"] {
        let file = map.embedded.get(&GamePath::new(name).unwrap());
        sum += file.map_or(0, |file| file.map_or(0, |data| data.len())) as f32;
    }
    sum
}

#[test]
fn reads_the_whole_map() {
    let map = read(&map());
    assert_eq!(map.warnings, [""; 0]);
    assert_eq!(map.revision, 7);
    use_everything(&map);

    assert_eq!(map.models.len(), 4);
    let last = map.models.last().unwrap();
    assert_eq!(last.faces.end, map.faces.len());
    assert_eq!(
        (last.mins, last.maxs),
        ([432.0, 344.0, 0.0], [440.0, 384.0, 112.0])
    );
    assert!(map.tree_depth > 5 && map.tree_depth < map.nodes.len());

    assert_eq!(leaf_at(&map, PLAYER_START).contents, 0);
    let pool = leaf_at(&map, [400.0, 100.0, -20.0]);
    assert_eq!((pool.contents, pool.water, pool.area), (0x20, Some(0), 1));
    let [[height @ .., b0, b1, b2, b3, _, _, _, _]] = map.leaf_water[..] else {
        panic!("{:?}", map.leaf_water);
    };
    assert_eq!(f32::from_le_bytes(height), -8.0);
    assert_eq!(f32::from_le_bytes([b0, b1, b2, b3]), -48.0);
    assert_eq!(leaf_at(&map, [256.0, 50.0, 23.0]).contents, 1);
    assert_eq!(leaf_at(&map, [256.0, 50.0, 25.0]).contents, 0);
    assert_eq!(leaf_at(&map, [-8.0, 50.0, 25.0]).cluster, None);

    let visibility = map.visibility.as_ref().unwrap();
    let start = leaf_at(&map, PLAYER_START).cluster.unwrap();
    let far = leaf_at(&map, [660.0, 60.0, 60.0]).cluster.unwrap();
    let seen = visibility.visible_from(start).unwrap();
    assert!(seen.contains(pool.cluster.unwrap()) && !seen.contains(far));

    let overlay = &map.overlays[0];
    assert_eq!(
        (overlay.id, overlay.origin, overlay.normal),
        (5, [400.0, 0.0, 128.0], [0.0, 1.0, 0.0])
    );
    assert_eq!((overlay.u, overlay.v), ([0.0, 1.0], [0.0, 1.0]));
    assert_eq!(
        (map.cubemaps[0].origin, map.cubemaps[0].side),
        ([256, 192, 128], 32)
    );
}

#[test]
fn faces_have_their_shape_material_and_light() {
    let map = read(&map());
    let mut kinds = Vec::new();
    for face in &map.faces {
        let plane = &map.planes[face.plane];
        let points: Vec<_> = map.polygons[face.polygon.clone()]
            .iter()
            .map(|&n| map.vertices[usize::from(n)])
            .collect();
        for point in &points {
            assert!((dot(plane.normal, *point) - plane.distance).abs() < 0.1);
        }
        let edge = |a: usize, b: usize| [0, 1, 2].map(|axis| points[b][axis] - points[a][axis]);
        let (a, b) = (edge(0, 1), edge(1, 2));
        let turn = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        assert!(dot(turn, plane.normal) < 0.0, "clockwise");

        let info = &map.texture_infos[face.texture_info.unwrap()];
        let data = &map.texture_data[info.data];
        assert_eq!((data.size, data.view_size), (Some([64, 64]), [64, 64]));
        let name = map.material(data).unwrap().to_string();
        let light = face.light.as_ref();
        if let Some(light) = light {
            // The average of the first style lies right before its samples.
            assert!(light.has_averages);
            let red = |at: usize| {
                let sample = &map.light[at..at + 4];
                f32::from(sample[0]) * f32::from(sample[3] as i8).exp2()
            };
            let count = light.size[0] * light.size[1];
            let samples = (0..count).map(|number| red(light.offset + 4 * number));
            let average = samples.sum::<f32>() / count as f32;
            assert!((average - red(light.offset - 4)).abs() < 1.0);
            let left = dot(
                [
                    info.lightmap[0][0],
                    info.lightmap[0][1],
                    info.lightmap[0][2],
                ],
                points[0],
            );
            let left = left - light.start[0] as f32;
            assert!((0.0..=light.size[0] as f32).contains(&left));
        }
        let light = light.map(|light| (light.style_count, light.maps));
        kinds.push((name, light));
    }
    for (name, light) in [
        ("wall", Some((1, 1))),
        ("wall", Some((2, 1))),
        ("brick", Some((1, 4))),
        ("glass", Some((1, 1))),
    ] {
        let kind = (format!("materials/lantern/{name}.vmt"), light);
        assert!(kinds.contains(&kind), "{kind:?}");
    }
    assert!(kinds.contains(&("materials/tools/toolstrigger.vmt".to_owned(), None)));
}

#[test]
fn displacement_and_brushes_are_read() {
    let map = read(&map());
    let hill = map.displacements[0].as_ref().unwrap();
    assert_eq!(
        (hill.power, hill.contents, hill.smoothing_angle),
        (2, 1, 45.0)
    );
    assert_eq!(hill.allowed_vertices, [u32::MAX; 10]);
    assert_eq!(hill.neighbours, [0; 88]);
    let middle = &map.displacement_vertices[hill.vertices.clone()][12];
    assert_eq!(
        (middle.direction, middle.distance, middle.alpha),
        ([0.0, 0.0, 1.0], 16.0, 255.0)
    );
    assert_eq!(map.displacement_triangles[0], 3);

    let contents: Vec<_> = map.brushes.iter().map(|brush| brush.contents).collect();
    for kind in [0x1, 0x2, 0x8, 0x20, 0x10000] {
        assert!(contents.contains(&kind));
    }
    let barrier = &map.brushes[contents.iter().position(|c| *c == 0x10000).unwrap()];
    let sides = &map.brush_sides[barrier.sides.clone()];
    assert_eq!(sides.len(), 6);
    assert!(
        sides
            .iter()
            .all(|side| side.texture_info.is_none() && !side.is_bevel)
    );
}

#[test]
fn a_packed_map_reads_the_same() {
    let plain = map().encode();
    let packed = map().encode_packed();
    assert_ne!(plain.len(), packed.len());
    let [plain, packed] = [plain, packed].map(|file| {
        let map = Map::read(&file).unwrap();
        assert_eq!(map.warnings, [""; 0]);
        let sum = use_everything(&map);
        // Everything but the archive, which stays packed.
        let text = format!("{map:?}");
        (
            sum,
            text.split("embedded: Pakfile").next().unwrap().to_owned(),
        )
    });
    assert!(plain == packed);
}

#[test]
fn every_truncation_is_an_error() {
    for file in [map().encode(), map().encode_packed()] {
        assert_eq!(Map::read(&[]).unwrap_err(), "the file is empty");
        for length in 1..file.len() {
            let error = Map::read(&file[..length]).unwrap_err();
            assert!(
                error.contains("the map is damaged") && error.contains("truncated"),
                "cut to {length} bytes: {error}"
            );
        }
    }
}

#[test]
fn other_files_and_versions_are_refused_by_name() {
    for version in [18, 21, -1] {
        let mut map = map();
        map.version = version;
        let expected =
            format!("map version {version} is not supported, supported versions: 19, 20");
        assert_eq!(error(&map), expected);
    }
    let mut file = map().encode();
    file[..4].copy_from_slice(b"PSBV");
    assert!(Map::read(&file).unwrap_err().contains("signature"));
}

#[test]
fn the_table_of_lumps_is_checked() {
    let with_entry = |lump: usize, field: usize, value: i32| {
        let mut file = map().encode();
        let at = 8 + lump * 16 + field * 4;
        file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        Map::read(&file)
    };
    let size = map().encode().len() as i32;
    for (lump, field, value, reason) in [
        (PLANES, 0, -4, "PLANES (lump 1) has a negative place"),
        (PLANES, 1, -20, "negative"),
        (PLANES, 1, i32::MAX, "truncated: PLANES"),
        (PLANES, 0, size, "truncated"),
        (PLANES, 0, 1032, "inside the header"),
        (PLANES, 1, 30, "not a multiple of 20"),
        (PLANES, 1, 0, "PLANES (lump 1) is empty"),
        (PLANES, 3, 20, "partly marked as packed"),
        (FACES, 1, 0, "both empty"),
        (63, 1, i32::MAX, "truncated: lump 63"),
    ] {
        let error = with_entry(lump, field, value).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
    for (lump, field, value, warning) in [
        (CUBEMAPS, 0, 1037, "misaligned"),
        (ENTITIES, 3, 5, "partly marked as packed"),
        (PAKFILE, 3, 5, "partly marked as packed"),
    ] {
        let warnings = with_entry(lump, field, value).unwrap().warnings;
        assert!(warnings.iter().any(|w| w.contains(warning)), "{warnings:?}");
    }
    // Two lumps in the same place are odd, but readable.
    let mut file = map().encode();
    file.copy_within(8 + FACES * 16..8 + FACES * 16 + 16, 8 + ORIGINALFACES * 16);
    assert!(Map::read(&file).unwrap().warnings[0].contains("overlap"));
}

#[test]
fn damaged_references_are_errors() {
    let last = |lump: usize, size: usize| (map().lumps[lump].len() / size) as i32;
    let long = |value: i32| value.to_le_bytes().to_vec();
    let short = |value: i32| (value as u16).to_le_bytes().to_vec();
    for (lump, at, bytes, reason) in [
        (PLANES, 0, vec![0; 12], "normal is zero"),
        (PLANES, 0, f32::NAN.to_le_bytes().to_vec(), "NaN"),
        (
            VERTEXES,
            0,
            f32::INFINITY.to_le_bytes().to_vec(),
            "coordinate inf",
        ),
        (
            VERTEXES,
            4,
            2e6_f32.to_le_bytes().to_vec(),
            "coordinate 2000000",
        ),
        (EDGES, 6, short(last(VERTEXES, 12)), "VERTEXES"),
        (SURFEDGES, 0, long(last(EDGES, 4)), "EDGES"),
        (SURFEDGES, 0, long(i32::MIN), "EDGES"),
        (TEXINFO, 68, long(last(TEXDATA, 32)), "TEXDATA"),
        (TEXINFO, 68, long(-1), "TEXDATA"),
        (TEXINFO, 40, f32::NAN.to_le_bytes().to_vec(), "NaN"),
        (
            TEXDATA,
            12,
            long(last(TEXDATA_STRING_TABLE, 4)),
            "TEXDATA_STRING_TABLE",
        ),
        (
            TEXDATA_STRING_TABLE,
            0,
            long(last(TEXDATA_STRING_DATA, 1)),
            "TEXDATA_STRING_DATA",
        ),
        (FACES, 0, short(last(PLANES, 20)), "PLANES"),
        (FACES, 4, long(-1), "SURFEDGES"),
        (FACES, 4, long(last(SURFEDGES, 4) - 3), "SURFEDGES"),
        (FACES, 4, long(i32::MAX), "SURFEDGES"),
        (FACES, 8, short(2), "2 edges"),
        (FACES, 8, short(-4), "-4 edges"),
        (FACES, 10, short(last(TEXINFO, 72)), "TEXINFO"),
        (FACES, 10, short(-2), "TEXINFO"),
        (FACES, 12, short(1), "DISPINFO"),
        (MODELS, 36, long(last(NODES, 32)), "NODES"),
        (MODELS, 36, long(-1 - last(LEAFS, 32)), "LEAFS"),
        (MODELS, 36, long(i32::MIN), "LEAFS"),
        (MODELS, 44, long(last(FACES, 56) + 1), "FACES"),
        (BRUSHES, 0, long(last(BRUSHSIDES, 8) - 5), "BRUSHSIDES"),
        (BRUSHSIDES, 0, short(last(PLANES, 20)), "PLANES"),
        (BRUSHSIDES, 2, short(last(TEXINFO, 72)), "TEXINFO"),
        (NODES, 0, long(last(PLANES, 20)), "PLANES"),
        (NODES, 4, long(last(NODES, 32)), "NODES"),
        (NODES, 8, long(-1 - last(LEAFS, 32)), "LEAFS"),
        (NODES, 26, short(-1), "FACES"),
        (LEAFS, 22, short(-1), "LEAFFACES"),
        (LEAFS, 26, short(-1), "LEAFBRUSHES"),
        (LEAFFACES, 0, short(last(FACES, 56)), "FACES"),
        (LEAFBRUSHES, 0, short(last(BRUSHES, 12)), "BRUSHES"),
    ] {
        let error = error(&changed(lump, at, &bytes));
        assert!(
            error.contains("the map is damaged") && error.contains(reason),
            "lump {lump}: {error}"
        );
    }
    // The last name of a material without its zero byte.
    let mut unfinished = map();
    unfinished.lumps[TEXDATA_STRING_DATA].pop();
    assert!(error(&unfinished).contains("cut off"));
}

#[test]
fn small_damage_costs_only_the_damaged_thing() {
    let short = |value: i16| value.to_le_bytes();
    let whole = read(&map());

    let map_1 = read_with_warning(&changed(SURFEDGES, 0, &[0; 4]), "edges do not join");
    let broken = map_1
        .faces
        .iter()
        .filter(|face| face.polygon.is_empty())
        .count();
    assert_eq!(broken, 1);

    let lit = |map: &Map| map.faces.iter().filter(|face| face.light.is_some()).count();
    for (at, value) in [
        (20, i32::MAX),
        (20, -5),
        (36, -1),
        (40, 256),
        (36, i32::MAX),
    ] {
        let map = read_with_warning(
            &changed(FACES, at, &value.to_le_bytes()),
            "without their baked light",
        );
        assert_eq!(lit(&map), lit(&whole) - 1);
    }
    let map_2 = read_with_warning(&changed(FACES, 20, &[0; 4]), "without average light");
    assert!(!map_2.faces[0].light.as_ref().unwrap().has_averages);
    read_with_warning(
        &changed(FACES, 16, &[0, 255, 3, 255]),
        "styles after the last one",
    );

    for (at, value) in [(0, -1), (0, 3)] {
        let file = changed(BRUSHES, 4 + at, &i32::to_le_bytes(value));
        assert!(
            read_with_warning(&file, "less than 4 sides").brushes[0]
                .sides
                .is_empty()
        );
    }
    let side = &read_with_warning(&changed(BRUSHSIDES, 6, &[0, 1]), "unknown bits").brush_sides[0];
    assert!(!side.is_bevel);

    let first =
        &read_with_warning(&changed(NODES, 12, &short(9999)), "nodes with swapped").nodes[0];
    assert_eq!(first.bounds, None);
    let first =
        &read_with_warning(&changed(LEAFS, 8, &short(9999)), "leaves with swapped").leaves[0];
    assert_eq!(first.bounds, None);
    let first = &read_with_warning(&changed(LEAFS, 4, &short(9999)), "unknown cluster").leaves[0];
    assert_eq!(first.cluster, None);
    let first = &read_with_warning(&changed(LEAFS, 28, &short(1)), "about water").leaves[0];
    assert_eq!(first.water, None);
    let first = &read_with_warning(
        &changed(LEAF_AMBIENT_INDEX, 0, &short(9999)),
        "light for models",
    )
    .leaves[0];
    assert!(first.ambient_samples.is_empty());

    let data = &read_with_warning(&changed(TEXDATA, 16, &[0; 4]), "without a size").texture_data[0];
    assert_eq!(data.size, None);
    for name in [&b"../"[..], b"/"] {
        let outside = read_with_warning(&changed(TEXDATA_STRING_DATA, 0, name), "unusable names");
        assert!(outside.material(&outside.texture_data[0]).is_none());
        assert!(outside.material(&outside.texture_data[1]).is_some());
    }
    let leaf = &read(&changed(LEAFS, 6, &[0x81, 0x0b])).leaves[0];
    assert_eq!((leaf.area, leaf.flags), (0x181, 5));

    let sizes = read_with_warning(&changed(CUBEMAPS, 12, &[14, 0, 0, 0]), "impossible size");
    assert_eq!(sizes.cubemaps[0].side, 32);
    for (at, value) in [(6, 65), (8, i16::MAX), (4, i16::MAX)] {
        let map = read_with_warning(&changed(OVERLAYS, at, &short(value)), "skipped overlays");
        assert!(map.overlays.is_empty());
    }
    read_with_warning(&changed(FACES, 44, &[0xff, 0xff, 0]), "wrong original face");
    let mut far = map();
    // The start of a displacement, 3 units below its corner.
    far.lumps[DISPINFO][8..12].copy_from_slice(&(-3.0_f32).to_le_bytes());
    assert!(read_with_warning(&far, "start at no corner").displacements[0].is_some());

    let mut water = map();
    water.lumps[LEAFWATERDATA].pop();
    let water = read(&water);
    assert!(water.leaf_water.is_empty() && water.leaves.iter().all(|leaf| leaf.water.is_none()));

    for (at, value, reason) in [
        (20, 5, "power 5"),
        (20, -1, "power -1"),
        (20, 40, "power 40"),
        (20, 3, "DISP_VERTS"),
        (12, -1, "DISP_VERTS"),
        (12, 1, "DISP_VERTS"),
        (16, 1, "DISP_TRIS"),
        // The first two bytes hold the face, the others are padding.
        (36, 0xffff, "FACES"),
        (36, 0, "face 0 does not refer back"),
        (0, i32::from_le_bytes(f32::NAN.to_le_bytes()), "NaN"),
    ] {
        let map = read_with_warning(&changed(DISPINFO, at, &i32::to_le_bytes(value)), reason);
        assert!(map.warnings[0].contains("skipped displacements"));
        assert!(map.displacements[0].is_none() && map.faces.len() == whole.faces.len());
    }
    let nan = f32::NAN.to_le_bytes();
    for at in [0, 12, 16] {
        let map = read_with_warning(&changed(DISP_VERTS, at, &nan), "skipped displacements");
        assert!(map.displacements[0].is_none());
    }
}

#[test]
fn a_repeated_displacement_is_skipped() {
    let mut file = map();
    let again = file.lumps[DISPINFO].clone();
    file.lumps[DISPINFO].extend(again);
    let map = read_with_warning(&file, "skipped displacements");
    assert!(map.displacements[0].is_some() && map.displacements[1].is_none());
}

/// Every walk over such a tree would be endless or could take ages.
#[test]
fn trees_with_cycles_or_shared_parts_are_refused() {
    let nodes = map().lumps[NODES].len() / 32;
    let last = (nodes as i32 - 1).to_le_bytes();
    let child = |node: usize, side: usize| node * 32 + 4 + side * 4;
    for (at, target) in [
        (child(0, 0), 0_i32.to_le_bytes()),
        (child(1, 1), 0_i32.to_le_bytes()),
        (child(2, 0), 1_i32.to_le_bytes()),
        (child(2, 0), 2_i32.to_le_bytes()),
        // `last` belongs to the tree of another model, which is entered again from there.
        (child(nodes - 1, 0), last),
    ] {
        let error = error(&changed(NODES, at, &target));
        assert!(error.contains("twice"), "{error}");
    }
    let mut shared = map();
    let copy: [u8; 4] = shared.lumps[NODES][4..8].try_into().unwrap();
    assert!(i32::from_le_bytes(copy) > 0, "the first child is a node");
    shared.lumps[NODES][8..12].copy_from_slice(&copy);
    assert!(error(&shared).contains("twice"));
}

/// Checking each model on its own would take a billion steps here.
#[test]
fn many_models_in_one_deep_tree_are_checked_quickly() {
    const COUNT: usize = 32_000;
    let mut file = map();
    let (node, model) = (
        file.lumps[NODES][..32].to_vec(),
        file.lumps[MODELS][..48].to_vec(),
    );
    file.lumps[NODES].clear();
    file.lumps[MODELS].clear();
    for number in 0..COUNT {
        let mut node = node.clone();
        let next = if number + 1 == COUNT {
            -1
        } else {
            number as i32 + 1
        };
        node[4..8].copy_from_slice(&next.to_le_bytes());
        node[8..12].copy_from_slice(&(-1_i32).to_le_bytes());
        file.lumps[NODES].extend(node);
        let mut model = model.clone();
        // Backwards, so that each model starts one node above the one before it.
        model[36..40].copy_from_slice(&((COUNT - 1 - number) as i32).to_le_bytes());
        file.lumps[MODELS].extend(model);
    }
    let map = read(&file);
    assert_eq!((map.models.len(), map.tree_depth), (COUNT, COUNT));
}

#[test]
fn models_may_have_the_same_tree() {
    let mut file = map();
    file.lumps[MODELS].copy_within(48 + 36..48 + 40, 96 + 36);
    let map = read(&file);
    assert_eq!(map.models[1].root, map.models[2].root);
}

#[test]
fn a_model_may_be_a_single_leaf() {
    let map = read_with_warning(
        &changed(MODELS, 48 + 36, &(-1_i32).to_le_bytes()),
        "without a tree",
    );
    assert_eq!(map.models[1].root, Child::Leaf(0));
}

/// All of this is in the files of Half-Life 2, see 1.4 of the description.
#[test]
fn oddities_of_the_game_are_no_damage() {
    let mut file = map();
    file.lumps[FACES][44..48].copy_from_slice(&(-1_i32).to_le_bytes());
    // Numbers of longer tables, and a length that is no whole number of faces.
    file.lumps[ORIGINALFACES].fill(0xfe);
    file.lumps[ORIGINALFACES].push(0);
    // The whole way of a vertex lies in its direction, and the start is a little off.
    for (at, value) in [(0, 1000.0_f32), (12, 1.0)] {
        file.lumps[DISP_VERTS][at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    file.lumps[DISPINFO][8..12].copy_from_slice(&1.09_f32.to_le_bytes());
    // A brush with 202 sides.
    let side = file.lumps[BRUSHSIDES][..8].to_vec();
    let first = (file.lumps[BRUSHSIDES].len() / 8) as i32;
    file.lumps[BRUSHSIDES].extend(side.repeat(202));
    file.lumps[BRUSHES][..4].copy_from_slice(&first.to_le_bytes());
    file.lumps[BRUSHES][4..8].copy_from_slice(&202_i32.to_le_bytes());

    let map = read(&file);
    assert_eq!(map.warnings, [""; 0]);
    let vertex = map.displacement_vertices[0];
    assert_eq!((vertex.direction[0], vertex.distance), (1000.0, 1.0));
    assert!(map.displacements[0].is_some());
    assert_eq!(map.brushes[0].sides.len(), 202);
}

#[test]
fn a_map_of_version_19_reads_the_same() {
    let [old, new] = [map().into_version_19(), map()].map(|file| read(&file));
    assert_eq!(old.warnings, [""; 0]);
    use_everything(&old);
    let text = |leaves: &[Leaf]| -> Vec<_> {
        let texts = leaves.iter().map(|leaf| format!("{leaf:?}"));
        // The last field holds the light, which lies elsewhere.
        texts
            .map(|text| text.split("ambient").next().unwrap().to_owned())
            .collect()
    };
    assert_eq!(text(&old.leaves), text(&new.leaves));
    // One sample for each leaf, in its middle.
    assert_eq!(old.ambient_samples.len(), old.leaves.len());
    let light = |map: &Map| {
        let place = leaf_at(map, PLAYER_START).ambient_samples.clone();
        assert_eq!(place.len(), 1);
        map.ambient_samples[place.start].clone()
    };
    assert_eq!(light(&old), light(&new));
    assert_eq!(light(&old).position, [128; 3]);
    let props = [&old, &new].map(|map| &map.static_props.props);
    assert_eq!(props[0].len(), props[1].len());
    assert_eq!(props[0][0].origin, props[1][0].origin);
}

/// The version of the map and that of the lump both name the layout.
#[test]
fn the_layout_of_leaves_is_not_guessed() {
    for (file, version) in [(map(), 0_u8), (map(), 2), (map().into_version_19(), 1)] {
        let mut file = file.encode();
        file[8 + LEAFS * 16 + 8] = version;
        let error = Map::read(&file).unwrap_err();
        assert!(error.contains("LEAFS (lump 10) has version"), "{error}");
    }
    for mut file in [map(), map().into_version_19()] {
        file.lumps[LEAFS].pop();
        let error = error(&file);
        assert!(error.contains("of LEAFS (lump 10) is not"), "{error}");
    }
}

#[test]
fn faces_may_bring_their_own_triangles() {
    // One primitive with two triangles for the first face, which has four corners.
    let with = |primitive: [u16; 5], corners: &[u16], count: u16, first: u16| {
        let mut file = map();
        let bytes = |numbers: &[u16]| numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
        file.lumps[PRIMITIVES] = bytes(&primitive);
        file.lumps[PRIMINDICES] = bytes(corners);
        file.lumps[FACES][48..50].copy_from_slice(&count.to_le_bytes());
        file.lumps[FACES][50..52].copy_from_slice(&first.to_le_bytes());
        file
    };
    const CORNERS: &[u16] = &[9, 1, 2, 3, 1, 3, 0];
    let map = read(&with([0, 1, 6, 0, 0], CORNERS, 1, 0));
    assert_eq!(map.warnings, [""; 0]);
    assert_eq!(map.faces[0].polygon.len(), 4);
    assert_eq!(map.faces[0].triangles, Some(1..7));
    assert_eq!(map.triangles, CORNERS);
    assert!(map.faces[1..].iter().all(|face| face.triangles.is_none()));

    for (primitive, count, first, reason) in [
        ([1, 1, 6, 0, 0], 1, 0, "kind 1"),
        ([0, 1, 5, 0, 0], 1, 0, "5 corners"),
        ([0, 1, 0, 0, 0], 1, 0, "0 corners"),
        ([0, 2, 6, 0, 0], 1, 0, "PRIMINDICES"),
        ([0, 0, 6, 0, 0], 1, 0, "corner 9 of 4"),
        ([0, 1, 6, 0, 0], 1, 1, "PRIMITIVES"),
        ([0, 1, 6, 0, 0], 2, 0, "it has 2"),
    ] {
        let file = with(primitive, CORNERS, count, first);
        let map = read_with_warning(&file, "without their own triangles");
        assert!(map.warnings[0].contains(reason), "{:?}", map.warnings);
        assert_eq!(map.faces[0].triangles, None);
    }
}

#[test]
fn light_comes_from_one_pair_of_lumps() {
    let mut file = map();
    for (ordinary, hdr) in [
        (LIGHTING, LIGHTING_HDR),
        (LEAF_AMBIENT_INDEX, LEAF_AMBIENT_INDEX_HDR),
        (LEAF_AMBIENT_LIGHTING, LEAF_AMBIENT_LIGHTING_HDR),
    ] {
        file.lumps[hdr] = std::mem::take(&mut file.lumps[ordinary]);
    }
    let whole = read(&map());
    assert!(!whole.is_hdr);
    let hdr = read_with_warning(&file, "HDR light is used");
    assert!(hdr.is_hdr && hdr.light == whole.light && hdr.ambient_samples == whole.ambient_samples);

    // Own faces for HDR: the first one has no light there.
    file.lumps[FACES_HDR] = file.lumps[FACES].clone();
    file.lumps[FACES_HDR][20..24].copy_from_slice(&[0xff; 4]);
    let hdr = read(&file);
    let lit = |map: &Map| map.faces.iter().filter(|face| face.light.is_some()).count();
    assert!(hdr.faces[0].light.is_none() && lit(&hdr) == lit(&whole) - 1);
    // Leaves use the numbers of the ordinary faces, so another count cannot be right.
    let shorter = file.lumps[FACES_HDR].len() - 56;
    file.lumps[FACES_HDR].truncate(shorter);
    let dark = read(&file);
    assert!(!dark.is_hdr && dark.light.is_empty());
    assert!(dark.warnings[0].contains("no usable baked light"));

    // Ordinary light wins if both are there.
    let mut both = map();
    both.lumps[LIGHTING_HDR] = vec![0; 40];
    assert!(!read(&both).is_hdr);
}

/// Two lamps of the same kind that shine down.
fn two_spots() -> [LampFile; 2] {
    [3.0, 4.0].map(|x| LampFile {
        kind: lamps::SPOT,
        direction: [0.0, 0.0, -1.0],
        style: 32,
        cone: [0.75, 0.5, 2.0],
        falloff: [0.5, 0.25, 0.125],
        ..LampFile::new([x, 5.0, 6.0], [7.0, 8.0, 9.0])
    })
}

#[test]
fn lamps_are_read_from_the_lump_that_goes_with_the_light() {
    let mut file = map();
    let kinds = [
        (lamps::SURFACE, false, LampKind::Surface { is_weak: false }),
        (lamps::SURFACE, true, LampKind::Surface { is_weak: true }),
        (lamps::LAMP, false, LampKind::Point),
        (lamps::SPOT, false, LampKind::Spot),
        (lamps::SUN, false, LampKind::Sun),
        (lamps::SKY_LIGHT, false, LampKind::Sky),
    ];
    let all = kinds.map(|(kind, is_weak, _)| LampFile {
        kind,
        is_weak,
        ..two_spots()[0]
    });
    file.lumps[WORLDLIGHTS] = lamps(&all);
    file.lumps[WORLDLIGHTS_HDR] = lamps(&two_spots());
    let map = read(&file);
    assert_eq!(map.warnings, [""; 0]);
    let read_kinds: Vec<_> = map.lamps.iter().map(|lamp| lamp.kind).collect();
    assert_eq!(read_kinds, kinds.map(|(.., kind)| kind));
    let lamp = &map.lamps[3];
    assert_eq!((lamp.place, lamp.power), ([3.0, 5.0, 6.0], [7.0, 8.0, 9.0]));
    assert_eq!((lamp.direction, lamp.style), ([0.0, 0.0, -1.0], 32));
    assert_eq!([lamp.inner, lamp.outer, lamp.exponent], [0.75, 0.5, 2.0]);
    assert_eq!(lamp.falloff, [0.5, 0.25, 0.125]);

    for (ordinary, hdr) in [
        (LIGHTING, LIGHTING_HDR),
        (LEAF_AMBIENT_INDEX, LEAF_AMBIENT_INDEX_HDR),
        (LEAF_AMBIENT_LIGHTING, LEAF_AMBIENT_LIGHTING_HDR),
    ] {
        file.lumps[hdr] = std::mem::take(&mut file.lumps[ordinary]);
    }
    assert_eq!(read_with_warning(&file, "HDR").lamps.len(), 2);
}

#[test]
fn a_damaged_lamp_costs_only_itself() {
    let whole = lamps(&two_spots());
    let nan = f32::NAN.to_le_bytes();
    for (at, bytes, reason) in [
        (0, nan, "impossible"),
        (4, 1e9_f32.to_le_bytes(), "impossible"),
        (12, nan, "impossible"),
        (52, f32::INFINITY.to_le_bytes(), "impossible"),
        (68, nan, "impossible"),
        (24, 0.5_f32.to_le_bytes(), "direction"),
        (32, 0.0_f32.to_le_bytes(), "direction"),
        (40, 4_i32.to_le_bytes(), "kind 4"),
        (40, (-1_i32).to_le_bytes(), "kind -1"),
    ] {
        let mut file = map();
        file.lumps[WORLDLIGHTS] = whole.clone();
        file.lumps[WORLDLIGHTS][at..at + 4].copy_from_slice(&bytes);
        let map = read_with_warning(&file, "skipped lamps: 1, first: 0: ");
        assert!(map.warnings[0].contains(reason), "{:?}", map.warnings);
        assert_eq!(map.lamps.len(), 1);
        assert_eq!(map.lamps[0].place[0], 4.0);
    }
    let mut file = map();
    file.lumps[WORLDLIGHTS] = whole[..whole.len() - 1].to_vec();
    assert!(
        read_with_warning(&file, "lamps are not used")
            .lamps
            .is_empty()
    );
}

// Packed lumps.

#[test]
fn damaged_packing_is_an_error() {
    let file = map().encode_packed();
    let entry = 8 + VERTEXES * 16;
    let start = u32::from_le_bytes(file[entry..entry + 4].try_into().unwrap()) as usize;
    let with = |changes: &[(usize, u32)]| {
        let mut file = file.clone();
        for (at, value) in changes {
            file[*at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        Map::read(&file).unwrap_err()
    };
    let size = map().lumps[VERTEXES].len() as u32;
    for (changes, reason) in [
        (&[(entry + 12, 0)][..], "partly marked"),
        (&[(start, 0)], "partly marked"),
        (&[(entry + 12, size + 12)], "two different unpacked sizes"),
        (&[(start + 8, u32::MAX)], "cut off"),
        (&[(entry + 4, 16)], "cut off"),
        (&[(start + 8, 10)], "cannot unpack"),
        (&[(start + 12, u32::MAX)], "cannot unpack"),
        // More than the file can give, and far more than it may.
        (
            &[(start + 4, size + 1200), (entry + 12, size + 1200)],
            "cannot unpack",
        ),
        (
            &[(start + 4, 0xffff_fffc), (entry + 12, 0xffff_fffc)],
            "too many",
        ),
    ] {
        let error = with(changes);
        assert!(
            error.contains("VERTEXES") && error.contains(reason),
            "{error}"
        );
    }
}

#[test]
fn a_huge_dictionary_costs_nothing() {
    let mut file = map().encode_packed();
    let entry = 8 + VERTEXES * 16;
    let start = u32::from_le_bytes(file[entry..entry + 4].try_into().unwrap()) as usize;
    file[start + 13..start + 17].copy_from_slice(&[0xff; 4]);
    assert!(Map::read(&file).is_ok());
}

// Visibility.

/// A VISIBILITY lump whose clusters all have the same set.
fn visibility(clusters: i32, set: &[u8]) -> Vec<u8> {
    let mut lump = clusters.to_le_bytes().to_vec();
    for _ in 0..clusters * 2 {
        lump.extend((4 + clusters * 8).to_le_bytes());
    }
    lump.extend(set);
    lump
}

#[test]
fn visibility_sets_are_unpacked() {
    let mut file = map();
    file.lumps[VISIBILITY] = visibility(70, &[0b101, 0, 2, 0x80, 0xff, 0, 200]);
    let map = read(&file);
    let set = map.visibility.as_ref().unwrap().visible_from(40).unwrap();
    let seen: Vec<_> = (0..80).filter(|&cluster| set.contains(cluster)).collect();
    // Cluster 40 always sees itself.
    assert_eq!(seen, [0, 2, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40]);

    // Bits after the last cluster are dropped.
    file.lumps[VISIBILITY] = visibility(70, &[0xff; 9]);
    let map = read(&file);
    let set = map.visibility.as_ref().unwrap().visible_from(0).unwrap();
    assert!(set.contains(69) && !set.contains(70) && !set.contains(71));
}

#[test]
fn damaged_visibility_does_not_refuse_the_map() {
    let mut file = map();
    for set in [
        &[1, 2][..],
        &[0],
        &[0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1],
        &[0, 8],
    ] {
        file.lumps[VISIBILITY] = visibility(70, set);
        assert!(
            read(&file).visibility.unwrap().visible_from(0).is_err(),
            "{set:?}"
        );
    }
    for lump in [
        vec![1],
        (-1_i32).to_le_bytes().to_vec(),
        i32::MAX.to_le_bytes().to_vec(),
    ] {
        file.lumps[VISIBILITY] = lump;
        assert!(
            read_with_warning(&file, "visibility is not used")
                .visibility
                .is_none()
        );
    }
    file.lumps[VISIBILITY].clear();
    let without = read(&file);
    assert!(without.visibility.is_none() && without.warnings.is_empty());

    let map = read_with_warning(&changed(VISIBILITY, 4, &[0; 4]), "data about visibility");
    let visibility = map.visibility.unwrap();
    assert!(visibility.visible_from(0).is_err() && visibility.visible_from(1).is_ok());
}

// Static props.

const PROP: usize = 4 + 128 + 4 + 2 + 4;

/// The test map with `count` equal props of another version. Records are cut or filled with 0xEE.
fn with_props(version: u16, size: usize, count: usize) -> MapFile {
    let mut file = map();
    let mut record = file.static_props.split_off(PROP);
    record.resize(size, 0xee);
    file.static_props_version = version;
    file.static_props[PROP - 4..].copy_from_slice(&(count as i32).to_le_bytes());
    file.static_props.extend(record.repeat(count));
    file
}

#[test]
fn static_props_of_known_versions_are_read() {
    for (version, size, has_flags, has_scale, has_levels) in [
        (4, 56, true, false, false),
        (5, 60, true, true, false),
        (6, 64, true, true, true),
        (7, 72, false, true, false),
        (10, 72, false, true, false),
    ] {
        let map = read(&with_props(version, size, 3));
        assert_eq!(map.warnings, [""; 0]);
        assert_eq!(map.static_props.props.len(), 3);
        let prop = &map.static_props.props[2];
        assert_eq!(
            (prop.origin, prop.angles),
            ([420.0, 300.0, 0.0], [0.0, 45.0, 0.0])
        );
        assert_eq!((prop.solid, prop.skin, prop.fade), (6, 0, [0.0; 2]));
        // Garbage lies there, which costs nothing.
        assert_eq!((prop.number, prop.lighting_origin), (2, None));
        assert_eq!(prop.flags, has_flags.then_some(0));
        assert_eq!(prop.fade_scale, has_scale.then_some(1.0));
        assert_eq!(prop.directx_levels, has_levels.then_some([0; 2]));
        let model = map.static_props.models[prop.model].as_ref().unwrap();
        assert_eq!(model.to_string(), "models/lantern/crate.mdl");
        let leaf = map.static_props.leaves[prop.leaves.clone()][0];
        assert!(std::ptr::eq(
            &map.leaves[usize::from(leaf)],
            leaf_at(&map, [420.0, 300.0, 8.0])
        ));
    }
    for (version, size) in [(6, 72), (11, 80), (99, 56)] {
        let map = read_with_warning(&with_props(version, size, 2), "unknown kind");
        assert_eq!(map.static_props.props.len(), 2);
        assert_eq!(map.static_props.props[1].fade_scale, None);
    }
}

#[test]
fn a_prop_can_have_its_own_place_for_light() {
    let own = Prop {
        lighting_origin: Some([300.0, 200.0, 50.0]),
        ..Prop::new(CRATE, [420.0, 300.0, 0.0])
    };
    let mut file = map();
    file.static_props = static_props(&[own, Prop::new(GATE, [100.0, 100.0, 0.0])]);
    let props = read(&file).static_props.props;
    assert_eq!(props[0].lighting_origin, Some([300.0, 200.0, 50.0]));
    assert_eq!(props[1].lighting_origin, None);
    // Unusable, but the model itself is fine.
    for value in [f32::NAN, 1e14] {
        let first = file.static_props.len() - 2 * 64;
        file.static_props[first + 44..][..4].copy_from_slice(&value.to_le_bytes());
        let props = read_with_warning(&file, "impossible place").static_props;
        assert_eq!((props.props.len(), props.skipped), (2, 0));
        assert_eq!(props.props[0].lighting_origin, None);
    }
}

#[test]
fn damaged_static_props_do_not_refuse_the_map() {
    let props =
        |file: &MapFile, warning: &str| read_with_warning(file, warning).static_props.props.len();
    // One bad record of three.
    for (at, bytes) in [
        (0, &f32::NAN.to_le_bytes()[..]),
        (16, &f32::INFINITY.to_le_bytes()),
        (24, &[1, 0]),
        (26, &[1, 0]),
        (28, &[2, 0]),
    ] {
        let mut file = with_props(6, 64, 3);
        let at = PROP + 64 + at;
        file.static_props[at..at + bytes.len()].copy_from_slice(bytes);
        let props = read_with_warning(&file, "skipped static props").static_props;
        // The others keep their numbers.
        let numbers: Vec<_> = props.props.iter().map(|prop| prop.number).collect();
        assert_eq!((numbers, props.skipped), (vec![0, 2], 1));
    }
    let mut file = with_props(6, 64, 3);
    file.static_props[PROP - 6..PROP - 4].copy_from_slice(&[0xff; 2]);
    assert_eq!(props(&file, "skipped static props: 3"), 0);
    let mut file = with_props(6, 64, 3);
    file.static_props[4..8].copy_from_slice(b"../x");
    let map = read(&file);
    assert!(map.static_props.props.is_empty() && map.static_props.models == [None]);

    let mut file = with_props(6, 64, 3);
    file.static_props.push(0);
    assert_eq!(props(&file, "unused data after static props"), 3);
    // The size cannot be told: the version has two, or the records do not fit.
    let mut file = with_props(10, 72, 3);
    file.static_props.push(0);
    assert_eq!(props(&file, "static props are not used"), 0);
    assert_eq!(props(&with_props(4, 55, 3), "static props are not used"), 0);
    for at in [0, 132, PROP - 4] {
        for value in [-1, i32::MAX] {
            let mut file = with_props(6, 64, 3);
            file.static_props[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert_eq!(props(&file, "static props are not used"), 0);
        }
    }
    let mut file = map_without_props();
    file.static_props.push(1);
    assert!(read(&file).static_props.props.is_empty());
}

fn map_without_props() -> MapFile {
    let mut file = with_props(6, 64, 0);
    file.static_props.truncate(PROP);
    file
}

#[test]
fn a_damaged_directory_of_game_data_does_not_refuse_the_map() {
    let read = |lump: &[i32]| {
        let mut file = map();
        file.lumps[GAME_LUMP] = lump.iter().flat_map(|n| n.to_le_bytes()).collect();
        read(&file)
    };
    const PROPS: i32 = 1_936_749_168;
    for lump in [
        &[-1][..],
        &[i32::MAX],
        &[1, PROPS, 6 << 16, -1, 4],
        &[1, PROPS, 6 << 16, 1036, i32::MAX],
        // Packed, but nothing tells where it ends.
        &[1, PROPS, 6 << 16 | 1, 1036, 4],
        &[2, PROPS, 6 << 16 | 1, 1040, 4, 0, 0, 1036, 0],
        &[2, PROPS, 6 << 16 | 1, 1036, 4, 0, 0, 1080, 0],
    ] {
        let map = read(lump);
        assert!(map.static_props.props.is_empty());
        let is_reported = |line: &String| line.contains("static props are not used");
        assert!(map.warnings.iter().any(is_reported), "{:?}", map.warnings);
    }
    // Only other kinds of data.
    let other = read(&[1, 7, 0, 1036, 4]);
    assert_eq!(other.warnings, [""; 0]);
}

// Entities.

fn with_entities(text: &[u8]) -> MapFile {
    let mut file = map();
    file.lumps[ENTITIES] = text.to_vec();
    file
}

#[test]
fn entities_keep_their_text() {
    let whole = read(&map());
    let classes: Vec<_> = whole.entities.iter().map(|e| e.class()).collect();
    assert_eq!(
        classes[..3],
        [&b"worldspawn"[..], b"info_player_start", b"func_door"]
    );
    assert_eq!(whole.entities[1].numbers("Origin"), Some(PLAYER_START));
    assert_eq!(whole.entities[2].model, Some(1));
    let trigger = &whole.entities[3];
    assert_eq!(trigger.model, Some(2));
    let outputs = trigger.pairs.iter().filter(|(key, _)| key == b"OnTrigger");
    assert_eq!(outputs.count(), 2);

    let text = b"{\"classname\" \"worldspawn\" \"a\\n\" \"\xff{}\\\"\"b\"\"\"}\0\0";
    let map = read(&with_entities(text));
    assert_eq!(map.warnings, [""; 0]);
    let pairs = &map.entities[0].pairs;
    assert_eq!(pairs[1], (b"a\\n".to_vec(), b"\xff{}\\".to_vec()));
    assert_eq!(pairs[2], (b"b".to_vec(), Vec::new()));
}

#[test]
fn numbers_in_entities_are_strict() {
    let mut text = b"{\"classname\" \"worldspawn\"".to_vec();
    for (index, value) in [
        "1 2", "1 2 3 4", "1 2 x", "1 2 nan", "1 2 inf", "1 2 3x", "",
    ]
    .iter()
    .enumerate()
    {
        text.extend(format!("\"{index}\" \"{value}\"").bytes());
    }
    text.extend(b"\"good\" \" -1  2.5 3e1 \"}");
    let map = read(&with_entities(&text));
    let entity = &map.entities[0];
    for index in 0..7 {
        assert_eq!(entity.numbers::<3>(&index.to_string()), None, "{index}");
    }
    assert_eq!(entity.numbers("good"), Some([-1.0, 2.5, 30.0]));
}

#[test]
fn damaged_entities_are_reported() {
    let world = b"{\"classname\" \"worldspawn\"}";
    let with = |rest: &[u8]| with_entities(&[world, rest].concat());
    for (rest, reason) in [
        (&b"{"[..], "entity 1, byte 27: a key or `}` is missing"),
        (b"{\"a\"}", "a value is missing"),
        (b"{\"a\" \"b}", "a quote is not closed"),
        (b"{\"a\" {}}", "a value is missing"),
        (b"{a b}", "a key"),
        (b"}", "`{` is missing"),
    ] {
        let error = error(&with(rest));
        assert!(
            error.contains("entity 1") && error.contains(reason),
            "{error}"
        );
    }
    for (rest, warning, count) in [
        (&b"{}{\"model\" \"x\"}"[..], "without a class: 2", 1),
        (b"\0{", "unused data", 1),
        (
            b"{\"classname\" \"a\" \"model\" \"*0\"}",
            "without their model",
            2,
        ),
        (
            b"{\"classname\" \"a\" \"model\" \"*4\"}",
            "without their model",
            2,
        ),
        (
            b"{\"classname\" \"a\" \"model\" \"*x\"}",
            "without their model",
            2,
        ),
    ] {
        let map = read_with_warning(&with(rest), warning);
        assert_eq!(map.entities.len(), count);
        assert!(map.entities.iter().all(|entity| entity.model.is_none()));
    }
    let map = read_with_warning(&with_entities(b"{\"classname\" \"a\"}"), "not worldspawn");
    assert_eq!(map.entities.len(), 1);
    let huge = with_entities(&vec![b' '; (16 << 20) + 1]);
    assert!(error(&huge).contains("the text of entities has"));
}

// Embedded files.

fn embedded(name: &str, data: &str) -> EmbeddedFile {
    EmbeddedFile {
        name: name.to_owned(),
        data: data.into(),
    }
}

fn get(map: &Map, name: &str) -> Option<Result<Vec<u8>, String>> {
    map.embedded.get(&GamePath::new(name).unwrap())
}

#[test]
fn embedded_files_are_read_stored_and_packed() {
    for is_packed in [false, true] {
        let mut file = map();
        file.lumps[PAKFILE] = zip(
            &[
                embedded(r"Materials\A.vmt", "first"),
                embedded("empty.txt", ""),
                embedded("materials/a.VMT", "second"),
                embedded("../out.txt", "outside"),
            ],
            is_packed,
        );
        let mut map = read(&file);
        assert_eq!(map.embedded.len(), 2);
        assert_eq!(get(&map, "materials/a.vmt").unwrap().unwrap(), b"first");
        assert_eq!(get(&map, "empty.txt").unwrap().unwrap(), b"");
        assert!(get(&map, "out.txt").is_none());
        map.warnings.sort();
        assert_eq!(map.warnings.len(), 2, "{:?}", map.warnings);
        assert!(map.warnings[0].contains("repeated names of embedded files"));
        assert!(map.warnings[1].contains("unsafe names"));
    }
    let mut file = map();
    file.embedded.clear();
    assert!(read(&file).embedded.is_empty());
}

#[test]
fn damaged_embedded_files_are_skipped() {
    let files = [embedded("a", "first"), embedded("b", "second")];
    let good = zip(&files, false);
    // The two local files, then the directory with its entries of 47 bytes, then the end.
    let directory = 30 + 1 + 5 + 30 + 1 + 6;
    let end = directory + 2 * 47;
    assert_eq!(good.len(), end + 22);
    let with = |at: usize, bytes: &[u8]| {
        let mut file = map();
        file.lumps[PAKFILE] = good.clone();
        file.lumps[PAKFILE][at..at + bytes.len()].copy_from_slice(bytes);
        read(&file)
    };
    for (at, bytes, reason) in [
        (directory + 8, &[1][..], "encrypted"),
        (directory + 10, &[8], "method 8 is not supported"),
        (directory + 20, &[4], "sizes differ"),
        (directory + 42, &[0xff; 4], "outside the archive"),
        (directory + 42, &[1], "header is damaged"),
        (26, &[0xff; 2], "outside the archive"),
        (
            directory + 20,
            &[0xff, 0xff, 0, 0, 0xff, 0xff, 0, 0],
            "outside the archive",
        ),
        (directory + 20, &[0xff; 8], "too many"),
    ] {
        let map = with(at, bytes);
        assert_eq!(map.warnings.len(), 1);
        assert!(map.warnings[0].contains(reason), "{:?}", map.warnings);
        assert!(get(&map, "a").is_none());
        assert_eq!(get(&map, "b").unwrap().unwrap(), b"second");
    }
    for (at, bytes) in [
        (end, &[0][..]),
        (end + 10, &[3]),
        (end + 10, &[0xff; 2]),
        (end + 12, &[0xff; 4]),
        (end + 16, &[0xff; 4]),
        (directory, &[0]),
        (directory + 47, &[0]),
        (directory + 28, &[0xff; 2]),
    ] {
        let map = with(at, bytes);
        assert!(
            map.warnings[0].contains("embedded files are not used"),
            "byte {at}"
        );
        assert!(map.embedded.is_empty());
    }
    assert!(
        get(&with(31, b"F"), "a")
            .unwrap()
            .unwrap_err()
            .contains("checksum")
    );
}

#[test]
fn embedded_files_cannot_unpack_to_more_than_they_say() {
    let content = "x".repeat(5000);
    let good = zip(&[embedded("a", &content)], true);
    let entry = good.len() - 22 - 47;
    for (size, reason) in [
        (4999_u32, "checksum"),
        (5001, "cannot unpack"),
        (200 << 20, "cannot unpack"),
    ] {
        let mut file = map();
        file.lumps[PAKFILE] = good.clone();
        file.lumps[PAKFILE][entry + 24..entry + 28].copy_from_slice(&size.to_le_bytes());
        let map = read(&file);
        let error = get(&map, "a").unwrap().unwrap_err();
        assert!(error.contains(reason), "{size}: {error}");
    }
    // Too much for a single file.
    let mut file = map();
    file.lumps[PAKFILE] = good.clone();
    let size = (300_u32 << 20).to_le_bytes();
    file.lumps[PAKFILE][entry + 24..entry + 28].copy_from_slice(&size);
    assert!(read_with_warning(&file, "too many").embedded.is_empty());

    // Together they promise more than one map may have.
    let mut archive = zip(&vec![embedded("a", "x"); 5], false);
    for number in 0..5 {
        let entry = 5 * 32 + number * 47;
        archive[entry + 10] = 14;
        archive[entry + 24..entry + 28].copy_from_slice(&(250_u32 << 20).to_le_bytes());
        archive[entry + 46] = b'a' + number as u8;
    }
    let mut file = map();
    file.lumps[PAKFILE] = archive;
    assert_eq!(read_with_warning(&file, "too many").embedded.len(), 4);
}

// Random damage. The seed is fixed, so a failure repeats.

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn damage(&mut self, data: &mut [u8]) {
        let at = self.below(data.len());
        data[at] = [0, 1, 0x7f, 0xff, self.below(256) as u8][self.below(5)];
    }
}

#[test]
fn random_damage_never_panics() {
    let mut random = Random(0x4865_6164_7761_7465);
    let mut whole = map();
    whole.lumps[WORLDLIGHTS] = lamps(&two_spots());
    let filled: Vec<_> = (0..64).filter(|&n| !whole.lumps[n].is_empty()).collect();
    let old = whole.clone().into_version_19();
    let archive = zip(&whole.embedded, true);
    let (mut opened, mut refused) = (0, 0);
    for round in 0..1500 {
        // Damage inside the data, before it is packed, or anywhere in the file.
        let file = if round % 2 == 0 {
            let mut map = if round % 8 == 0 { &old } else { &whole }.clone();
            for _ in 0..=random.below(3) {
                match random.below(filled.len() + 2) {
                    0 => random.damage(&mut map.static_props),
                    1 => {
                        map.lumps[PAKFILE] = archive.clone();
                        random.damage(&mut map.lumps[PAKFILE]);
                    }
                    // Version 19 has no lumps with light for models.
                    n if map.lumps[filled[n - 2]].is_empty() => {}
                    n => random.damage(&mut map.lumps[filled[n - 2]]),
                }
            }
            map.encode()
        } else {
            let mut file = whole.encode();
            for _ in 0..=random.below(3) {
                let end = if random.below(2) == 0 {
                    1036
                } else {
                    file.len()
                };
                random.damage(&mut file[4..end]);
            }
            file
        };
        match Map::read(&file) {
            Ok(map) => {
                use_everything(&map);
                opened += 1;
            }
            Err(_) => refused += 1,
        }
    }
    assert!(opened > 100 && refused > 100, "{opened} {refused}");
}

#[test]
fn random_damage_to_packed_data_never_panics() {
    let mut random = Random(0x4c61_6e74_6572_6e21);
    let content = "abcabcabcabc and so on ".repeat(10);
    let archive = zip(&[embedded("a", &content)], true);
    let end = archive.len() - 22 - 47;
    let mut file = map();
    let mut refused = 0;
    for _ in 0..500 {
        file.lumps[PAKFILE] = archive.clone();
        random.damage(&mut file.lumps[PAKFILE][31..end]);
        let map = read(&file);
        match get(&map, "a").unwrap() {
            Ok(data) => assert_eq!(data, content.as_bytes()),
            Err(_) => refused += 1,
        }
    }
    assert!(refused > 400, "{refused}");
}

/// `docs/behaviour/map-physics.md`, 2.2 and 6.3.
#[test]
fn weights_of_models_are_read_as_far_as_they_are_whole() {
    const PHYSCOLLIDE: usize = 29;
    let masses = |file: &MapFile| {
        let map = read(file);
        let masses = map.substances.iter().map(|(n, own)| (*n, own.mass));
        (masses.collect::<Vec<_>>(), map.warnings)
    };
    let mut file = map();
    assert_eq!(masses(&file), (vec![], vec![]));
    file.weigh(&[(0, 5.0, "wood"), (1, 30.0, "metal"), (3, 0.25, "wood")]);
    let whole = vec![(1, 30.0), (3, 0.25)];
    assert_eq!(masses(&file), (whole.clone(), vec![]));
    // Cut anywhere, the others stay.
    for length in 1..file.lumps[PHYSCOLLIDE].len() {
        let mut cut = file.clone();
        cut.lumps[PHYSCOLLIDE].truncate(length);
        let (left, warnings) = masses(&cut);
        assert!(whole.starts_with(&left[..]), "{left:?}");
        assert_eq!(warnings.len(), 1, "{length}: {warnings:?}");
    }
    let damaged = |at: usize, value: i32| {
        let mut file = file.clone();
        file.lumps[PHYSCOLLIDE][at..at + 4].copy_from_slice(&value.to_le_bytes());
        masses(&file)
    };
    for (at, value) in [
        (0, 99),
        (0, -2),
        (4, -1),
        (4, i32::MAX),
        (8, i32::MIN),
        (12, 1025),
    ] {
        let (left, warnings) = damaged(at, value);
        assert_eq!((left.len(), warnings.len()), (0, 1), "{at} {value}");
    }
    let mut twice = file.clone();
    twice.weigh(&[(1, 30.0, "metal"), (1, 40.0, "metal")]);
    let (left, warnings) = masses(&twice);
    assert_eq!((left, warnings.len()), (vec![(1, 30.0)], 1));
}
