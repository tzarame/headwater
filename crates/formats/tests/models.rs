//! Files of models: whole, damaged as `docs/formats/models.md` lists in section 9, and random.

use headwater_formats::model::{
    Eye, Fuel, Handling, Mdl, Phy, Shape, Vhv, Vvd, breaks, vtx_checksum,
};
use headwater_test_game::{CRATE_SIZE, EyeFile, ModelFile, crate_model, gate_model};

fn shape_of(mdl: &[u8], vvd: &[u8], vtx: &[u8]) -> Result<Shape, String> {
    Shape::read(&Mdl::read(mdl)?, &Vvd::read(vvd)?, vtx, 0)
}

fn shape(model: &ModelFile) -> Shape {
    shape_of(&model.mdl(), &model.vvd(), &model.vtx()).unwrap()
}

fn minus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|n| a[n] - b[n])
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|n| a[(n + 1) % 3] * b[(n + 2) % 3] - a[(n + 2) % 3] * b[(n + 1) % 3])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|n| a[n] * b[n]).sum()
}

/// The lowest and the highest corner.
fn extent(points: impl Iterator<Item = [f32; 3]> + Clone) -> [[f32; 3]; 2] {
    let pick = |pick: fn(f32, f32) -> f32| {
        let all = points.clone();
        all.reduce(|a, b| [0, 1, 2].map(|n| pick(a[n], b[n])))
            .unwrap()
    };
    [pick(f32::min), pick(f32::max)]
}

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

#[test]
fn the_parts_of_a_model_are_where_they_belong() {
    let model = gate_model();
    let mdl = Mdl::read(&model.mdl()).unwrap();
    assert_eq!(mdl.checksum, model.checksum);
    assert_eq!(mdl.bounds, [[-4.25, -36.25, -0.25], [4.25, 36.25, 104.25]]);
    assert_eq!(mdl.middle, [0.0, 0.0, 50.0]);
    assert_eq!(mdl.materials, [&b"pane"[..], b"unused", b"iron"]);
    assert_eq!(
        mdl.folders,
        [&b"models/lantern/old/"[..], b"models/lantern/"]
    );
    assert_eq!(mdl.skins, [[0, 2]]);
    assert_eq!(mdl.warnings, [""; 0]);

    check_gate(&model);
    // Now the file has the far parts of both meshes first, so only its table tells the order.
    let mut mixed = model;
    mixed.meshes[1].far = 1;
    assert_ne!(mixed.vvd(), gate_model().vvd());
    check_gate(&mixed);
}

fn check_gate(model: &ModelFile) {
    let shape = shape(model);
    assert_eq!((shape.level, shape.warnings.len()), (0, 0));
    let slots: Vec<_> = shape.meshes.iter().map(|mesh| mesh.slot).collect();
    assert_eq!(slots, [1, 0]);
    // The box of each mesh, and each triangle clockwise when seen from where its normals look.
    for (mesh, expected) in shape.meshes.iter().zip([
        [[-4.0, -36.0, 0.0], [4.0, 36.0, 104.0]],
        [[-1.0, -28.0, 80.0], [1.0, 28.0, 96.0]],
    ]) {
        let vertices = shape.vertices[mesh.vertices.clone()].iter();
        assert_eq!(extent(vertices.map(|vertex| vertex.position)), expected);
        let indices = &shape.indices[mesh.indices.clone()];
        assert_eq!(indices.len(), mesh.vertices.len() / 4 * 6);
        for triangle in indices.as_chunks::<3>().0 {
            assert!(
                triangle
                    .iter()
                    .all(|n| mesh.vertices.contains(&(*n as usize)))
            );
            let [a, b, c] = triangle.map(|n| shape.vertices[n as usize]);
            let seen = cross(minus(c.position, a.position), minus(b.position, a.position));
            let length = dot(seen, seen).sqrt();
            for vertex in [a, b, c] {
                assert!((dot(seen, vertex.normal) / length - 1.0).abs() < 1e-6);
            }
        }
    }
}

/// The gate with a pane that is an eye.
fn watching_gate() -> ModelFile {
    let mut model = gate_model();
    model.meshes[1].eye = Some(EyeFile {
        bone: 3,
        middle: [1.0, 2.0, 3.0],
        up: [0.0, 0.0, 1.0],
        back: [0.0, 1.0, 0.0],
        radius: 0.5,
        width: 0.25,
    });
    model
}

#[test]
fn an_eye_tells_where_its_iris_lies() {
    let model = watching_gate();
    let expected = Eye {
        bone: 3,
        middle: [1.0, 2.0, 3.0],
        up: [0.0, 0.0, 1.0],
        back: [0.0, 1.0, 0.0],
        scale: 4.0,
    };
    let eyes = |mdl: &[u8]| -> Vec<Option<Eye>> {
        let shape = shape_of(mdl, &model.vvd(), &model.vtx()).unwrap();
        assert_eq!(shape.warnings, [""; 0]);
        shape.meshes.iter().map(|mesh| mesh.eye).collect()
    };
    let whole = model.mdl();
    assert_eq!(eyes(&whole), [None, Some(expected)]);

    // Damage costs only the iris.
    let parts = int(&whole, 236);
    let variant = parts + int(&whole, parts + 12);
    let mesh = variant + int(&whole, variant + 76) + 116;
    let eye = variant + int(&whole, variant + 104);
    let nan = f32::NAN.to_le_bytes();
    for (at, bytes) in [
        (mesh + 24, little(0)),
        (mesh + 28, little(1)),
        (mesh + 28, little(-1)),
        (variant + 100, little(0)),
        (variant + 100, little(17)),
        (variant + 100, little(-1)),
        (variant + 104, little(i32::MAX)),
        (variant + 104, little(i32::MIN)),
        (eye + 4, little(-1)),
        (eye + 8, nan),
        (eye + 24, little(0)),
        (eye + 28, nan),
        (eye + 44, nan),
        (eye + 60, nan),
        (eye + 60, (-1.0_f32).to_le_bytes()),
    ] {
        let place = at - variant;
        let seen = eyes(&with(whole.clone(), at, &bytes));
        assert_eq!(seen, [None, None], "{place} {bytes:?}");
    }
}

#[test]
fn an_empty_level_gives_way_to_the_next() {
    let model = gate_model();
    let whole = model.vtx();
    // Header, part, variant and two levels, then two meshes of 9 bytes each.
    let meshes = 36 + 8 + 8 + 2 * 12;
    let one_empty = with(whole.clone(), meshes + 9, &little(0));
    let read = |vtx: &[u8]| shape_of(&model.mdl(), &model.vvd(), vtx);
    let shape = read(&one_empty).unwrap();
    assert_eq!((shape.level, shape.meshes.len()), (0, 1));
    assert_eq!(shape.warnings, [""; 0]);
    let level_empty = with(one_empty, meshes, &little(0));
    let shape = read(&level_empty).unwrap();
    assert_eq!((shape.level, shape.meshes.len()), (1, 1));
    assert_eq!(shape.vertices.len(), 24);
    let own = shape.vertices.iter().map(|vertex| vertex.position);
    let post = [[-4.0, -36.0, 0.0], [4.0, -28.0, 96.0]];
    assert_eq!(extent(own), post);
}

#[test]
fn missing_normals_come_from_the_triangles() {
    let model = crate_model();
    let whole = shape(&model);
    let mut vvd = model.vvd();
    let start = int(&vvd, 56);
    for vertex in vvd[start..].chunks_mut(48).take(24).step_by(5) {
        vertex[28..40].fill(0);
    }
    let shape = shape_of(&model.mdl(), &vvd, &model.vtx()).unwrap();
    assert_eq!(shape.vertices, whole.vertices);
}

#[test]
fn tangents_follow_the_picture() {
    let shape = shape(&crate_model());
    let tangents = shape.tangents();
    assert_eq!(tangents.len(), 24);
    for (vertex, [x, y, z, side]) in shape.vertices.iter().zip(tangents) {
        let along_v = cross(vertex.normal, [x, y, z]).map(|value| value * side);
        // On upright sides v goes down and u to the right for who looks at them.
        if vertex.normal[2] == 0.0 {
            let right = cross([0.0, 0.0, 1.0], vertex.normal);
            assert!((dot(right, [x, y, z]) - 1.0).abs() < 1e-6);
            assert!((along_v[2] + 1.0).abs() < 1e-6);
        }
    }
    // The same picture mirrored: only u goes the other way.
    let model = crate_model();
    let mut vvd = model.vvd();
    let start = int(&vvd, 56);
    for vertex in vvd[start..].chunks_mut(48).take(24) {
        let u = f32::from_le_bytes(vertex[40..44].try_into().unwrap());
        vertex[40..44].copy_from_slice(&(1.0 - u).to_le_bytes());
    }
    let mirrored = shape_of(&model.mdl(), &vvd, &model.vtx()).unwrap();
    for (a, b) in shape.tangents().iter().zip(mirrored.tangents()) {
        let opposite = (0..4).all(|n| (a[n] + b[n]).abs() < 1e-6);
        assert!(opposite, "{a:?} {b:?}");
    }
}

#[test]
fn damaged_files_are_refused_with_a_reason() {
    let model = gate_model();
    let (mdl, vvd, vtx) = (model.mdl(), model.vvd(), model.vtx());
    let refused = |mdl: &[u8], vvd: &[u8], vtx: &[u8], reason: &str| {
        let error = shape_of(mdl, vvd, vtx).expect_err(reason);
        assert!(error.contains(reason), "{reason}: {error}");
    };
    let nan = f32::NAN.to_le_bytes();
    let far = 2e6_f32.to_le_bytes();
    let part = int(&mdl, 236);
    let variant = part + int(&mdl, part + 12);
    let mesh = variant + int(&mdl, variant + 76);
    for (at, bytes, reason) in [
        (0, &b"IDSX"[..], "signature"),
        (4, &little(49), "version 49"),
        (4, &little(43), "version 43"),
        (76, &little(1 << 20), "are left of"),
        (104, &nan, "impossible"),
        (116, &far, "impossible"),
        (104, &5.0_f32.to_le_bytes(), "size is impossible"),
        (204, &little(1025), "1025 materials"),
        (204, &little(-1), "-1 materials"),
        (208, &little(-64), "are not there"),
        (208, &little(i32::MAX), "are not there"),
        (212, &little(1025), "folders"),
        (220, &little(1025), "places for materials"),
        (224, &little(1025), "skins"),
        (228, &little(i32::MAX), "are not there"),
        (232, &little(1025), "parts"),
        (part + 4, &little(1025), "variants"),
        (part + 12, &little(i32::MAX), "are not there"),
        (variant + 72, &little(1025), "meshes"),
        (variant + 80, &little(-1), "vertices"),
        (mesh, &little(-1), "place of a material"),
        (mesh + 12, &little(-1), "first vertex"),
        (mesh + 52, &little(1 << 20), "vertices"),
    ] {
        refused(&with(mdl.clone(), at, bytes), &vvd, &vtx, reason);
    }
    refused(&mdl[..200], &vvd, &vtx, "too short");
    // A name without an end.
    let mut endless = mdl.clone();
    let name = int(&mdl, 208);
    endless.extend([b'a'; 2000]);
    let place = little((mdl.len() - name) as i32);
    refused(&with(endless, name, &place), &vvd, &vtx, "no end");

    let first = int(&vvd, 56);
    for (at, bytes, reason) in [
        (4, &little(5)[..], "version 5"),
        (12, &little(0), "levels"),
        (12, &little(9), "levels"),
        (16, &little(1), "levels"),
        (56, &little(-1), "are not there"),
        (60, &little(i32::MAX), "are not there"),
        (first + 16, &nan, "impossible"),
        (first + 28, &nan, "impossible"),
        (first + 44, &nan, "impossible"),
        (48, &little(1 << 30), "table of order"),
        (52, &little(-12), "are not there"),
        // Rows of the table: beyond the end, twice the same, too few.
        (64 + 4, &little(1000), "table of order"),
        (64 + 12 + 4, &little(0), "table of order"),
        (64 + 8, &little(23), "table of order"),
        (64 + 8, &little(-1), "table of order"),
    ] {
        refused(&mdl, &with(vvd.clone(), at, bytes), &vtx, reason);
    }
    refused(&mdl, &vvd[..vvd.len() - 1], &vtx, "are not there");

    for (at, bytes, reason) in [
        (0, 8, "version 8"),
        (20, 9, "levels"),
        (20, 0, "no triangles"),
        (28, 2, "not those of the .mdl"),
        (32, i32::MAX, "are not there"),
        (36, 2, "not those of the .mdl"),
        (44, 1 << 20, "too many"),
        (52, 3, "not those of the .mdl"),
        (56, -1000, "are not there"),
    ] {
        refused(&mdl, &vvd, &with(vtx.clone(), at, &little(bytes)), reason);
    }
    assert!(vtx_checksum(&vtx[..35]).is_err());

    // Longer than it says: just a warning.
    let longer = Mdl::read(&[&mdl[..], &[0]].concat()).unwrap();
    assert_eq!(longer.warnings.len(), 1);
}

#[test]
fn a_damaged_mesh_does_not_cost_the_others() {
    let model = gate_model();
    let vtx = model.vtx();
    let mesh = 36 + 8 + 8 + 2 * 12;
    let group = mesh + int(&vtx, mesh + 4);
    let vertices = group + int(&vtx, group + 4);
    let indices = group + int(&vtx, group + 12);
    let strip = group + int(&vtx, group + 20);
    for (at, bytes) in [
        (mesh, &little(-1)[..]),
        (mesh + 4, &little(i32::MAX)),
        (group, &little(i32::MAX)),
        (group + 4, &little(i32::MIN)),
        (group + 8, &little(1 << 30)),
        (group + 16, &little(1 << 30)),
        // 72 vertices are there.
        (vertices + 4, &72_u16.to_le_bytes()),
        (indices, &72_u16.to_le_bytes()),
        (strip, &little(100)),
        (strip + 4, &little(1)),
        (strip + 4, &little(-3)),
        (strip + 18, &[2]),
    ] {
        let vtx = with(vtx.clone(), at, bytes);
        let shape = shape_of(&model.mdl(), &model.vvd(), &vtx).unwrap();
        // The glass is left.
        let slots: Vec<_> = shape.meshes.iter().map(|mesh| mesh.slot).collect();
        assert_eq!((slots, shape.vertices.len()), (vec![0], 24), "{at}");
        assert_eq!(shape.meshes[0].vertices, 0..24);
        assert_eq!(shape.warnings.len(), 1);
        assert!(shape.warnings[0].contains("skipped meshes: 1"));
    }
}

#[test]
fn a_small_file_cannot_ask_for_endless_work_or_memory() {
    // Many groups that all point to the same triangles.
    let model = crate_model();
    let mut vtx = model.vtx();
    let mesh = 36 + 8 + 8 + 2 * 12;
    let group = mesh + int(&vtx, mesh + 4);
    let record = vtx[group..group + 25].to_vec();
    let start = vtx.len();
    for number in 0..70_000_usize {
        let mut copy = record.clone();
        for field in [4, 12, 20] {
            let place = (group + int(&record, field)) as i32 - (start + 25 * number) as i32;
            copy[field..field + 4].copy_from_slice(&place.to_le_bytes());
        }
        vtx.extend(copy);
    }
    vtx[mesh..mesh + 4].copy_from_slice(&little(70_000));
    vtx[mesh + 4..mesh + 8].copy_from_slice(&little((start - mesh) as i32));
    let error = shape_of(&model.mdl(), &model.vvd(), &vtx).unwrap_err();
    assert!(error.contains("too many"), "{error}");
    // Few enough for the limit of records, but no file has more indices than fit into it.
    let most = vtx.len() / 2 / 36;
    vtx[mesh..mesh + 4].copy_from_slice(&little(most as i32));
    let shape = shape_of(&model.mdl(), &model.vvd(), &vtx).unwrap();
    assert_eq!(shape.indices.len(), most * 36);
    vtx[mesh..mesh + 4].copy_from_slice(&little(most as i32 + 1));
    let error = shape_of(&model.mdl(), &model.vvd(), &vtx).unwrap_err();
    assert!(error.contains("more than the whole file"), "{error}");
}

#[test]
fn bodies_are_taken_from_the_ends_of_the_tree() {
    let phy = Phy::read(&crate_model().phy()).unwrap();
    let is_near = |a: [[f32; 3]; 2], b: [[f64; 3]; 2]| {
        let pairs = a.as_flattened().iter().zip(b.as_flattened());
        pairs
            .into_iter()
            .all(|(a, b)| (f64::from(*a) - b).abs() < 1e-3)
    };
    assert_eq!(phy.checksum, crate_model().checksum);
    let [solid] = &phy.solids[..] else {
        panic!("{phy:?}");
    };
    assert_eq!((solid.bodies.len(), solid.bodies[0].len()), (1, 8));
    assert!(is_near(extent(solid.bodies[0].iter().copied()), CRATE_SIZE));

    let model = gate_model();
    let whole = model.phy();
    let phy = Phy::read(&whole).unwrap();
    let bodies = &phy.solids[0].bodies;
    assert_eq!(bodies.len(), 4);
    for (body, expected) in bodies.iter().zip(&model.bodies) {
        let seen = extent(body.iter().copied());
        assert!(is_near(seen, *expected), "{seen:?} {expected:?}");
    }

    // Two files of the game have no VPHY part: the form starts at once.
    let mut bare = whole.clone();
    bare.drain(20..48);
    let size = int(&whole, 16) - 28;
    let bare = with(bare, 16, &little(size as i32));
    assert_eq!(&Phy::read(&bare).unwrap().solids[0].bodies, bodies);
}

#[test]
fn damaged_bodies_cost_only_themselves() {
    let whole = gate_model().phy();
    let form = 48;
    let root = form + int(&whole, form + 32);
    let first = root + 28 + 28;
    let body = (first as i32 + int(&whole, first + 4) as i32) as usize;
    for (at, bytes, reason) in [
        (16, &little(i32::MAX)[..], "is cut"),
        (16, &little(-1), "is cut"),
        (16, &little(40), "too short"),
        (form + 28, &little(0), "two different sizes"),
        (form + 32, &little(-28), "not there"),
        (form + 32, &little(i32::MAX), "not there"),
        (form + 44, b"IVPX", "unknown kind"),
        (root, &little(29), "out of line"),
        (root, &little(28), "a circle"),
        (root, &little(i32::MAX), "not there"),
    ] {
        let error = Phy::read(&with(whole.clone(), at, bytes)).unwrap_err();
        assert!(error.contains(reason), "{reason}: {error}");
    }
    assert!(Phy::read(&whole[..10]).is_err());
    for (at, value) in [
        (first + 4, i32::MIN),
        (body, i32::MAX),
        (body + 12, 0),
        (body + 12, -1),
        (body + 12, i32::MAX),
    ] {
        let phy = Phy::read(&with(whole.clone(), at, &little(value))).unwrap();
        assert_eq!(
            (phy.solids[0].bodies.len(), phy.warnings.len()),
            (3, 1),
            "{at}"
        );
    }
    let nan = f32::NAN.to_le_bytes();
    let points = body + int(&whole, body);
    let phy = Phy::read(&with(whole.clone(), points + 4, &nan)).unwrap();
    assert_eq!((phy.solids[0].bodies.len(), phy.warnings.len()), (3, 1));
}

#[test]
fn light_of_vertices_fits_its_own_shape_only() {
    let model = gate_model();
    let shape = shape(&model);
    let color = |mesh: usize, [x, _, z]: [f64; 3]| [mesh as u8 * 100, (x + 4.0) as u8, z as u8];
    let data = model.vhv(color);
    let vhv = Vhv::read(&data).unwrap();
    assert_eq!(vhv.checksum, model.checksum);
    let ranges = || shape.meshes.iter().map(|mesh| mesh.vertices.clone());
    let colors = vhv.colors(0, ranges()).unwrap();
    assert_eq!(colors.len(), shape.vertices.len());
    for (number, mesh) in shape.meshes.iter().enumerate() {
        for place in mesh.vertices.clone() {
            let position = shape.vertices[place].position.map(f64::from);
            assert_eq!(colors[place], color(number, position), "{position:?}");
        }
    }
    // Another level, another number of vertices.
    assert!(vhv.colors(1, ranges()).is_none());
    assert!(vhv.colors(1, ranges().take(1)).is_none());
    assert_eq!(vhv.colors(1, std::iter::once(0..24)).unwrap().len(), 24);
    let refused = |at: usize, value: i32, reason: &str| {
        let error = Vhv::read(&with(data.clone(), at, &little(value))).unwrap_err();
        assert!(error.contains(reason), "{reason}: {error}");
    };
    refused(0, 3, "version 3");
    refused(20, -1, "meshes");
    refused(20, 60_000, "not there");
    refused(40, 9, "level");
    refused(40 + 4, i32::MAX, "not there");
    refused(40 + 8, -4, "not there");
    assert!(Vhv::read(&data[..39]).is_err());
    // Two records with the same colors, more of them than the file has bytes.
    let mut shared = data.clone();
    for record in 0..3 {
        let at = 40 + 28 * record;
        shared = with(shared, at + 4, &little((data.len() / 4) as i32));
        shared = with(shared, at + 8, &little(0));
    }
    assert!(Vhv::read(&shared).unwrap_err().contains("overlap"));
}

#[test]
fn random_damage_never_panics() {
    // The seed is fixed, so a failure repeats.
    let mut state = 0x4865_6164_7761_7465_u64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let whole = [crate_model(), watching_gate()].map(|model| {
        let light = model.vhv(|_, _| [1, 2, 3]);
        [model.mdl(), model.vvd(), model.vtx(), model.phy(), light]
    });
    let (mut fine, mut damaged) = (0, 0);
    for round in 0..4000 {
        let mut files = whole[round % 2].clone();
        for _ in 0..=below(3) {
            let file = &mut files[below(5)];
            if below(20) == 0 {
                file.truncate(below(file.len()));
            } else if !file.is_empty() {
                // Most numbers that matter are near the start.
                let end = [file.len(), file.len().min(500)][below(2)];
                let at = below(end);
                file[at] = [0, 1, 0x7f, 0xff, below(256) as u8][below(5)];
            }
        }
        let [mdl, vvd, vtx, phy, light] = &files;
        let shape = shape_of(mdl, vvd, vtx);
        if let Ok(shape) = &shape {
            let count = shape.vertices.len() as u32;
            assert!(shape.indices.iter().all(|index| *index < count));
            assert!(shape.meshes.iter().all(|m| !m.indices.is_empty()));
            let numbers = shape
                .vertices
                .iter()
                .flat_map(|v| v.position.iter().chain(&v.normal));
            assert!(numbers.into_iter().all(|value| value.is_finite()));
            assert_eq!(shape.tangents().len(), shape.vertices.len());
            if let Ok(light) = Vhv::read(light) {
                let meshes = shape.meshes.iter().map(|mesh| mesh.vertices.clone());
                let colors = light.colors(shape.level, meshes);
                assert!(colors.is_none_or(|colors| colors.len() == shape.vertices.len()));
            }
        }
        let phy = Phy::read(phy);
        if let Ok(phy) = &phy {
            let mut bodies = phy.solids.iter().flat_map(|solid| &solid.bodies);
            assert!(bodies.clone().all(|body| body.len() >= 3));
            let mut numbers = bodies.by_ref().flatten().flatten();
            assert!(numbers.all(|value| value.is_finite()));
        }
        if shape.is_ok() && phy.is_ok() {
            fine += 1;
        } else {
            damaged += 1;
        }
    }
    assert!(fine > 400 && damaged > 400, "{fine} {damaged}");
}

/// `docs/behaviour/map-physics.md`, 2.1 and 2.5.
#[test]
fn a_model_tells_what_it_weighs_and_how_strong_it_is() {
    let mut model = headwater_test_game::crate_model();
    model.matter = Some((30.0, "\"base\" \"Plank.Thin\"\n\"health\" \"7\"".to_owned()));
    let phy = Phy::read(&model.phy()).unwrap();
    let substance = phy.solids[0].substance.clone().unwrap();
    assert_eq!((substance.mass, &*substance.surface), (30.0, "wood"));
    assert_eq!((substance.inertia, substance.damping), (1.0, 0.0));
    // A mistake further down, as some files of the game have it, does not matter.
    let mut file = model.phy();
    file.pop();
    file.extend(b"break break {\n\"model\" \"x\"\n}\n\0");
    let phy = Phy::read(&file).unwrap();
    assert_eq!(phy.warnings, [""; 0]);
    assert_eq!(phy.solids[0].substance.as_ref().unwrap().mass, 30.0);

    let good = model.mdl();
    let mdl = Mdl::read(&good).unwrap();
    let strength = mdl.strength.unwrap();
    assert_eq!(
        (&*strength.kind, strength.health),
        ("plank.thin", Some(7.0))
    );
    assert_eq!((strength.blast, strength.fuel), ([0.0; 2], Fuel::default()));

    // Whether it burns stands in a block of its own next to it.
    let text = "\"explosive_damage\" \"120\"\n\"explosive_radius\" \"256\"\n}\n\
        \"fire_interactions\" {\n\"flammable\" \"yes\"\n\"explosive_resist\" \"yes\"\n\
        \"ignite\" \"halfhealth\"";
    let mut barrel = headwater_test_game::crate_model();
    barrel.matter = Some((35.0, text.to_owned()));
    let strength = Mdl::read(&barrel.mdl()).unwrap().strength.unwrap();
    assert_eq!(strength.blast, [120.0, 256.0]);
    let fuel = Fuel {
        burns: true,
        resists_blasts: true,
        ignites_at_half: true,
    };
    assert_eq!(strength.fuel, fuel);
    assert_eq!(strength.handling, Handling::default());

    // The same for what happens in the hands and after a throw.
    let handling = |words: &str| {
        let mut thing = headwater_test_game::crate_model();
        thing.matter = Some((7.0, format!("}}\n\"physgun_interactions\" {{\n{words}")));
        let mdl = Mdl::read(&thing.mdl()).unwrap();
        mdl.strength.unwrap().handling
    };
    let usual = Handling::default;
    let saw =
        "\"OnLaunch\" \"Spin_ZAxis\" \"onfirstimpact\" \"lose_energy\" \"onworldimpact\" \"stick\"";
    let blade = Handling {
        spins: true,
        sticks: true,
        ..usual()
    };
    assert_eq!(handling(saw), blade);
    let tank = Handling {
        is_brittle: true,
        ignites: true,
        carried: Some([-90.0, 0.0, 0.0]),
        ..usual()
    };
    let words =
        "\"onbreak\" \"explode_fire\" \"onfirstimpact\" \"break\" \"preferred_carryangles\" ";
    assert_eq!(handling(&format!("{words}\"-90 0 0\"")), tank);
    for bad in ["1 2", "1 2 3 4", "a b c", "inf 0 0", ""] {
        let tank = Handling {
            carried: None,
            ..tank
        };
        assert_eq!(handling(&format!("{words}\"{bad}\"")), tank, "{bad}");
    }
    let can = Handling {
        splashes: true,
        ..usual()
    };
    assert_eq!(handling("\"onfirstimpact\" \"paintsplat\""), can);

    // A text that is not there, or is something else, costs only the strength.
    let strength = |change: fn(&mut Vec<u8>)| {
        let mut file = good.clone();
        change(&mut file);
        let mdl = Mdl::read(&file).unwrap();
        (mdl.strength, mdl.warnings.len())
    };
    assert_eq!(strength(|file| file[312..316].fill(0xff)), (None, 1));
    assert_eq!(strength(|file| file[316..320].fill(0x7f)), (None, 1));
    assert_eq!(strength(|file| file[312..320].fill(0)), (None, 0));
    assert_eq!(
        strength(|file| {
            let start = u32::from_le_bytes(file[312..316].try_into().unwrap()) as usize;
            file[start] = b'x';
        }),
        (None, 0)
    );
}

/// `docs/behaviour/map-physics.md`, 2.8. The bodies before the text are only passed over.
#[test]
fn a_file_of_bodies_tells_what_the_thing_breaks_into() {
    let with = |text: &str| {
        let mut phy = crate_model().phy();
        phy.pop();
        phy.extend(text.bytes().chain([0]));
        phy
    };
    let data = with(
        "break { \"model\" \"gibs\\a\" \"fadetime\" \"20\" \"health\" \"10\" \"burst\" \"100\" }\n\
         BREAK { \"ragdoll\" \" b \" \"offset\" \"1 -2.5 3\" \"debris\" \"0\" }\n\
         break { \"model\" \"c\" \"offset\" \"1 2\" \"fadetime\" \"nan\" \"health\" \"-1\" }\n\
         break { \"model\" \"\" }\nbreak { \"health\" \"1\" }\nbreak break { \"model\" \"d\" }",
    );
    let found = breaks(&data).unwrap();
    let names: Vec<_> = found.iter().map(|piece| &piece.model[..]).collect();
    assert_eq!(&names[..3], ["gibs\\a", "b", "c"]);
    let first = &found[0];
    assert_eq!(
        (first.fades, first.health, first.burst),
        (20.0, 10.0, 100.0)
    );
    assert!(first.is_debris && !found[1].is_debris);
    assert_eq!(found[1].offset, [1.0, -2.5, 3.0]);
    let last = &found[2];
    assert_eq!((last.fades, last.health, last.offset), (0.0, 0.0, [0.0; 3]));
    assert!(breaks(&with("")).unwrap().is_empty());
    for end in [0, 10, 17, 40, data.len() / 2] {
        let _ = breaks(&data[..end]);
    }
    assert!(breaks(&data[..15]).is_err());
    let mut wrong = data.clone();
    wrong[8..12].copy_from_slice(&i32::MAX.to_le_bytes());
    assert!(breaks(&wrong).is_err());
}
