//! Checks the files of the test models against `docs/formats/models.md`, without the engine's own
//! reader.

use headwater_test_game::rig::{puppet, puppet_moves};
use headwater_test_game::{GATE, ModelFile, crate_model, gate_model, temporary};

type Point = [f32; 3];

struct File(Vec<u8>);

impl File {
    fn bytes<const N: usize>(&self, at: usize) -> [u8; N] {
        self.0[at..at + N].try_into().unwrap()
    }
    fn int(&self, at: usize) -> i32 {
        i32::from_le_bytes(self.bytes(at))
    }
    /// A count or a place, which is never negative.
    fn size(&self, at: usize) -> usize {
        self.int(at).try_into().unwrap()
    }
    fn u16(&self, at: usize) -> usize {
        u16::from_le_bytes(self.bytes(at)).into()
    }
    fn point(&self, at: usize) -> Point {
        [0, 4, 8].map(|offset| f32::from_le_bytes(self.bytes(at + offset)))
    }
    fn text(&self, at: usize) -> String {
        let bytes = self.0[at..].iter().take_while(|byte| **byte != 0);
        String::from_utf8(bytes.copied().collect()).unwrap()
    }
    /// Places of the records that a table at `from` lists: count, then offset from `from`.
    fn table(&self, from: usize, field: usize, size: usize) -> Vec<usize> {
        let (count, start) = (self.size(from + field), self.size(from + field + 4));
        assert!(from + start + count * size <= self.0.len());
        (0..count).map(|n| from + start + n * size).collect()
    }
}

fn minus(a: Point, b: Point) -> Point {
    [0, 1, 2].map(|n| a[n] - b[n])
}

fn dot(a: Point, b: Point) -> f32 {
    (0..3).map(|n| a[n] * b[n]).sum()
}

/// Looks to the side from which the triangle goes counterclockwise.
fn normal([a, b, c]: [Point; 3]) -> Point {
    let (u, v) = (minus(b, a), minus(c, a));
    [0, 1, 2].map(|n| u[(n + 1) % 3] * v[(n + 2) % 3] - u[(n + 2) % 3] * v[(n + 1) % 3])
}

fn models() -> [ModelFile; 2] {
    [crate_model(), gate_model()]
}

/// Vertices of the VVD file in the order of the MDL file: position, normal, u and v.
fn vertices(vvd: &File) -> Vec<[f32; 8]> {
    let total = vvd.size(16);
    let start = vvd.size(56);
    let vertex = |n: usize| [0, 1, 2, 3, 4, 5, 6, 7].map(|m| start + 48 * n + 16 + 4 * m);
    let vertex = |n: usize| vertex(n).map(|at| f32::from_le_bytes(vvd.bytes(at)));
    let rows = (0..vvd.size(48)).map(|n| vvd.size(52) + 12 * n);
    let rows: Vec<_> = rows
        .map(|at| vvd.size(at + 4)..vvd.size(at + 4) + vvd.size(at + 8))
        .collect();
    let order: Vec<_> = if rows.is_empty() {
        (0..total).collect()
    } else {
        rows.into_iter().flatten().collect()
    };
    let mut sorted = order.clone();
    sorted.sort();
    assert!(sorted.into_iter().eq(0..total), "each vertex comes once");
    order.into_iter().map(vertex).collect()
}

#[test]
fn all_files_of_a_model_belong_together() {
    for model in models() {
        let [mdl, vvd, vtx, phy] = [model.mdl(), model.vvd(), model.vtx(), model.phy()].map(File);
        assert_eq!((mdl.bytes(0), mdl.int(4)), (*b"IDST", 44));
        assert_eq!((vvd.bytes(0), vvd.int(4)), (*b"IDSV", 4));
        assert_eq!((vtx.int(0), phy.int(0), phy.int(8)), (7, 16, 1));
        let sums = [mdl.int(8), vvd.int(8), vtx.int(16), phy.int(12)];
        assert!(sums.iter().all(|sum| *sum == sums[0]), "{sums:?}");
        assert_eq!(mdl.size(76), mdl.0.len());
        assert_eq!(vvd.size(60), vvd.size(56) + 48 * vvd.size(16));
        assert_eq!(vvd.0.len(), vvd.size(60) + 16 * vvd.size(16));
        assert_eq!(mdl.text(mdl.size(308)), "wood");
        assert_ne!(mdl.int(152) & 0x10, 0);
    }
    // They lie in the test game under one name.
    let dir = temporary();
    let path = dir.path().join("lantern").join(GATE);
    for (ending, data) in [
        ("mdl", gate_model().mdl()),
        ("dx90.vtx", gate_model().vtx()),
    ] {
        assert_eq!(std::fs::read(path.with_extension(ending)).unwrap(), data);
    }
}

#[test]
fn names_and_skins_are_in_their_tables() {
    let mdl = File(gate_model().mdl());
    let names = mdl.table(0, 204, 64).into_iter();
    let names: Vec<_> = names.map(|at| mdl.text(at + mdl.size(at))).collect();
    assert_eq!(names, ["pane", "unused", "iron"]);
    let folders = mdl.table(0, 212, 4).into_iter();
    let folders: Vec<_> = folders.map(|at| mdl.text(mdl.size(at))).collect();
    assert_eq!(folders, ["models/lantern/old/", "models/lantern/"]);
    assert_eq!((mdl.int(220), mdl.int(224)), (2, 1));
    assert_eq!([0, 2].map(|n| mdl.u16(mdl.size(228) + n)), [0, 2]);
}

#[test]
fn triangles_go_clockwise_around_boxes_at_every_level() {
    for (model, boxes) in models().into_iter().zip([[1, 1], [4, 1]]) {
        let [mdl, vvd, vtx] = [model.mdl(), model.vvd(), model.vtx()].map(File);
        let vertices = vertices(&vvd);
        let [part] = mdl.table(0, 232, 16)[..] else {
            panic!("one part");
        };
        assert_eq!(mdl.int(part + 4), 1);
        let variant = part + mdl.size(part + 12);
        assert_eq!(mdl.size(variant + 80), vertices.len());
        let meshes = mdl.table(variant, 72, 116);

        let [part] = vtx.table(0, 28, 8)[..] else {
            panic!("one part");
        };
        let [place] = vtx.table(part, 0, 8)[..] else {
            panic!("one variant");
        };
        let levels = vtx.table(place, 0, 12);
        assert_eq!((levels.len(), vtx.int(20), vvd.int(12)), (2, 2, 2));
        for (level, (place, boxes)) in levels.into_iter().zip(boxes).enumerate() {
            let mut triangles = Vec::new();
            let mut used = 0;
            let own = vtx.table(place, 0, 9);
            assert_eq!(own.len(), meshes.len());
            for (&mesh, place) in meshes.iter().zip(own) {
                assert_eq!(mesh as i32 + mdl.int(mesh + 4), variant as i32);
                let count = mdl.size(mesh + 52 + 4 * level);
                used += count;
                for group in vtx.table(place, 0, 25) {
                    let own = vtx.table(group, 0, 9).into_iter();
                    let own: Vec<_> = own.map(|at| vtx.u16(at + 4)).collect();
                    assert!(own.iter().all(|number| *number < count));
                    let indices = vtx.table(group, 8, 2);
                    let [strip] = vtx.table(group, 16, 27)[..] else {
                        panic!("one strip");
                    };
                    assert_eq!((vtx.size(strip), vtx.int(strip + 4)), (indices.len(), 0));
                    assert_eq!(vtx.0[strip + 18], 1);
                    let first = mdl.size(mesh + 12);
                    let corner = |at: &usize| vertices[first + own[vtx.u16(*at)]];
                    let corners: Vec<_> = indices.iter().map(corner).collect();
                    triangles.extend(corners.as_chunks::<3>().0.to_vec());
                }
            }
            assert_eq!(used, vvd.size(16 + 4 * level));
            assert_eq!(triangles.len(), 12 * boxes);
            for triangle in triangles {
                let corners = triangle.map(|[x, y, z, ..]| [x, y, z]);
                let normal = normal(corners);
                let length = dot(normal, normal).sqrt();
                for [.., x, y, z, _, _] in triangle {
                    assert!((dot(normal, [x, y, z]) / length + 1.0).abs() < 1e-6);
                }
                for corner in corners {
                    let (mins, maxs) = (mdl.point(104), mdl.point(116));
                    assert!((0..3).all(|n| mins[n] < corner[n] && corner[n] < maxs[n]));
                }
            }
        }
    }
}

#[test]
fn bodies_are_closed_and_convex_and_only_the_root_has_a_hull() {
    for (model, count) in models().into_iter().zip([1, 4]) {
        let phy = File(model.phy());
        assert_eq!(phy.bytes(20), *b"VPHY");
        let form = 48;
        let end = 20 + phy.size(16);
        assert_eq!(phy.bytes(form + 44), *b"IVPS");
        assert_eq!(phy.size(form + 28) >> 8, end - form);
        assert!(phy.text(end).starts_with("solid {"));

        let mut leaves = Vec::new();
        let mut above = Vec::new();
        let mut waiting = vec![form + phy.size(form + 32)];
        while let Some(node) = waiting.pop() {
            let body = phy.int(node + 4);
            let body = (body != 0).then(|| node.strict_add_signed(body as isize));
            if phy.int(node) == 0 {
                leaves.push(body.unwrap());
            } else {
                above.extend(body);
                waiting.extend([node + 28, node + phy.size(node)]);
            }
            assert!(node + 28 <= end);
        }
        assert_eq!((leaves.len(), above.len()), (count, usize::from(count > 1)));

        for body in leaves.into_iter().chain(above) {
            let points = body + phy.size(body);
            let triangles = (0..phy.size(body + 12)).map(|n| {
                let at = body + 16 + 16 * n;
                [4, 8, 12].map(|field| phy.u16(at + field))
            });
            let triangles: Vec<_> = triangles.collect();
            let mut used: Vec<_> = triangles.concat();
            used.sort();
            used.dedup();
            let words = 1 + triangles.len() + used.len();
            assert_eq!(phy.size(body + 8) >> 8, words);
            let point = |n: usize| {
                let [x, y, z] = phy.point(points + 16 * n);
                [x, z, -y].map(|metres| metres / 0.0254)
            };
            for &[a, b, c] in &triangles {
                for edge in [[a, b], [b, c], [c, a]] {
                    let is_back = |t: &&[usize; 3]| {
                        let [a, b, c] = **t;
                        [[b, a], [c, b], [a, c]].contains(&edge)
                    };
                    assert_eq!(triangles.iter().filter(is_back).count(), 1);
                }
                let normal = normal([a, b, c].map(point));
                let is_behind = |n: &usize| dot(normal, minus(point(*n), point(a))) < 0.01;
                assert!(used.iter().all(is_behind));
            }
        }
    }
}

#[test]
fn light_has_a_color_for_each_vertex_of_a_group() {
    let model = gate_model();
    let vhv = File(model.vhv(|mesh, [x, _, z]| [mesh as u8, x as i8 as u8, z as u8]));
    assert_eq!((vhv.int(0), vhv.int(4)), (2, model.checksum as i32));
    let records = (0..vhv.size(20)).map(|n| 40 + 28 * n);
    let records = records.map(|at| [0, 4, 8].map(|field| vhv.size(at + field)));
    let records: Vec<_> = records.collect();
    // The glass is gone at the second level.
    let sizes: Vec<_> = records
        .iter()
        .map(|[level, count, _]| (*level, *count))
        .collect();
    assert_eq!(sizes, [(0, 3 * 24), (0, 24), (1, 24)]);
    assert_eq!(vhv.size(16), 5 * 24);
    for pair in records.windows(2) {
        assert_eq!(pair[0][2] + 4 * pair[0][1], pair[1][2]);
    }
    assert_eq!((records[0][2] % 512, vhv.0.len() % 512), (0, 0));
    // The first vertex of the first group is the last corner of the last box: the second post.
    // Blue comes first.
    assert_eq!(vhv.bytes(records[0][2]), [96, 252, 0, 255]);
}

impl File {
    fn float(&self, at: usize) -> f32 {
        f32::from_le_bytes(self.bytes(at))
    }
    fn i16(&self, at: usize) -> i16 {
        i16::from_le_bytes(self.bytes(at))
    }
    /// The name that a field of a record points to.
    fn name(&self, record: usize, field: usize) -> String {
        self.text(record.strict_add_signed(self.int(record + field) as isize))
    }
    /// Rows of three numbers and a shift, one row after another.
    fn matrix(&self, at: usize) -> [[f32; 4]; 3] {
        [0, 1, 2].map(|row| [0, 1, 2, 3].map(|column| self.float(at + 16 * row + 4 * column)))
    }
}

type Matrix = [[f32; 4]; 3];

/// First `b`, then `a`.
fn times(a: Matrix, b: Matrix) -> Matrix {
    a.map(|row| {
        [0, 1, 2, 3].map(|n| {
            let sum: f32 = (0..3).map(|m| row[m] * b[m][n]).sum();
            sum + if n == 3 { row[3] } else { 0.0 }
        })
    })
}

fn matrix([x, y, z, w]: [f32; 4], place: Point) -> Matrix {
    let rows = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    [0, 1, 2].map(|n| [rows[n][0], rows[n][1], rows[n][2], place[n]])
}

fn is_near(a: Matrix, b: Matrix) -> bool {
    let pairs = a.as_flattened().iter().zip(b.as_flattened());
    pairs.into_iter().all(|(a, b)| (a - b).abs() < 1e-4)
}

const ONE: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// `docs/formats/animation.md`, 3.1 and 3.3.
#[test]
fn the_chain_of_bones_undoes_their_inverse_matrices() {
    for (model, names) in [
        (puppet(), ["Hips", "Arm", "Sleeve"]),
        (puppet_moves(), ["HIPS", "Tail", "arm"]),
    ] {
        let mdl = File(model.mdl());
        assert_eq!(mdl.int(152) & 0x10, 0);
        let bones = mdl.table(0, 156, 216);
        let mut chain: Vec<Matrix> = Vec::new();
        for (n, (&at, name)) in bones.iter().zip(names).enumerate() {
            assert_eq!(mdl.name(at, 0), name);
            let turn = [0, 4, 8, 12].map(|offset| mdl.float(at + 44 + offset));
            let own = matrix(turn, mdl.point(at + 32));
            // The same turn as angles: around z after y after x.
            let half = |axis: usize| {
                let angle = mdl.point(at + 60)[axis] / 2.0;
                let mut turn = [0.0, 0.0, 0.0, angle.cos()];
                turn[axis] = angle.sin();
                matrix(turn, [0.0; 3])
            };
            let angles = times(half(2), times(half(1), half(0)));
            let place = matrix([0.0, 0.0, 0.0, 1.0], mdl.point(at + 32));
            assert!(is_near(own, times(place, angles)));
            let whole = match mdl.int(at + 4) {
                -1 => own,
                parent => {
                    assert!((parent as usize) < n);
                    times(chain[parent as usize], own)
                }
            };
            chain.push(whole);
            assert!(is_near(times(whole, mdl.matrix(at + 96)), ONE), "{name}");
        }
    }
    let mdl = File(puppet().mdl());
    let sleeve = mdl.table(0, 156, 216)[2];
    assert_eq!(mdl.int(sleeve + 164), 2);
    let rule = sleeve + mdl.size(sleeve + 168);
    assert_eq!((mdl.int(rule), mdl.int(rule + 4)), (1, 2));
    for sample in mdl.table(rule, 4, 48) {
        for at in [sample + 4, sample + 32] {
            let turn = [0, 4, 8, 12].map(|offset| mdl.float(at + offset));
            assert!((turn.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-6);
        }
    }
}

/// `docs/formats/animation.md`, 3.2.
#[test]
fn vertices_follow_bones_that_exist() {
    let model = puppet();
    let (mdl, vvd) = (File(model.mdl()), File(model.vvd()));
    let bones = mdl.table(0, 156, 216).len();
    let mut seen = vec![0; bones];
    for n in 0..vvd.size(16) {
        let at = vvd.size(56) + 48 * n;
        let used = usize::from(vvd.0[at + 15]);
        assert!((1..=3).contains(&used));
        let shares = vvd.point(at);
        assert!((shares.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!(shares[used..].iter().all(|share| *share == 0.0));
        seen[usize::from(vvd.0[at + 12])] += 1;
    }
    // Two hats and two bodies, an arm and a sleeve.
    assert_eq!(seen, [4 * 24, 24, 24]);
}

/// `docs/formats/animation.md`, section 6: one number chooses the variants of all parts.
#[test]
fn parts_count_in_steps_and_share_the_vertices() {
    let model = puppet();
    let (mdl, vvd, vtx) = (File(model.mdl()), File(model.vvd()), File(model.vtx()));
    let parts = mdl.table(0, 232, 16);
    let others = vtx.table(0, 28, 8);
    assert_eq!((parts.len(), others.len()), (2, 2));
    let (mut step, mut vertices) = (1, 0);
    for (&part, other) in parts.iter().zip(others) {
        assert_eq!(mdl.size(part + 8), step);
        let count = mdl.size(part + 4);
        assert_eq!(vtx.size(other), count);
        step *= count;
        for n in 0..count {
            let variant = part + mdl.size(part + 12) + 148 * n;
            assert_eq!(mdl.size(variant + 84), 48 * vertices);
            vertices += mdl.size(variant + 80);
            for mesh in mdl.table(variant, 72, 116) {
                assert_eq!(mesh as i32 + mdl.int(mesh + 4), variant as i32);
            }
        }
    }
    assert_eq!((step, vertices), (6, vvd.size(16)));
}

/// The number of frames that a curve covers.
fn covered(file: &File, mut at: usize, frames: usize) -> usize {
    let mut sum = 0;
    while sum < frames {
        let [count, covered] = file.bytes(at).map(usize::from);
        assert!(0 < count && count <= covered);
        sum += covered;
        at += 2 + 2 * count;
    }
    sum
}

/// `docs/formats/animation.md`, 4.1 to 4.4.
#[test]
fn every_movement_covers_its_frames() {
    let mut kinds = Vec::new();
    for model in [puppet(), puppet_moves()] {
        let mdl = File(model.mdl());
        let ani = model.rig.as_ref().unwrap().ani().map(File);
        let blocks = mdl.table(0, 352, 8);
        if let Some(ani) = &ani {
            assert_eq!((ani.bytes(0), ani.int(4)), (*b"IDAG", 48));
            assert_eq!((ani.int(8), ani.size(76)), (0, ani.0.len()));
            let ranges: Vec<_> = blocks
                .iter()
                .map(|b| [mdl.size(*b), mdl.size(b + 4)])
                .collect();
            assert_eq!(ranges[0], [0, 0]);
            for pair in ranges[1..].windows(2) {
                assert_eq!(pair[0][1], pair[1][0]);
            }
            assert_eq!(ranges.last().unwrap()[1], ani.0.len());
        } else {
            assert!(blocks.is_empty());
        }
        let bones = mdl.table(0, 156, 216).len();
        for at in mdl.table(0, 180, 100) {
            assert_eq!(mdl.int(at), -(at as i32));
            let (frames, part) = (mdl.size(at + 16), mdl.size(at + 84));
            let mut pieces = Vec::new();
            if part == 0 {
                pieces.push((mdl.size(at + 52), mdl.size(at + 56), frames));
            } else {
                for n in 0..frames.div_ceil(part) {
                    let row = at + mdl.size(at + 80) + 8 * n;
                    let length = (frames - n * part).min(part + 1);
                    pieces.push((mdl.size(row), mdl.size(row + 4), length));
                }
            }
            for (block, start, length) in pieces {
                let (file, mut place) = match block {
                    0 => (&mdl, at + start),
                    block => (ani.as_ref().unwrap(), mdl.size(blocks[block]) + start),
                };
                let mut previous = None;
                while file.0[place] != 255 {
                    let (bone, kind) = (usize::from(file.0[place]), file.0[place + 1]);
                    assert!(bone < bones && previous.is_none_or(|p| p < bone));
                    previous = Some(bone);
                    kinds.push(kind);
                    // The turn comes first and takes 6 bytes, or 8 of one kind.
                    let place_field = match kind & 0x2a {
                        0 => place + 4,
                        0x20 => place + 12,
                        _ => place + 10,
                    };
                    for (bit, field) in [(0x08, place + 4), (0x04, place_field)] {
                        for axis in (0..3).filter(|_| kind & bit != 0) {
                            let offset = file.i16(field + 2 * axis);
                            if offset != 0 {
                                let curve = field + offset as usize;
                                assert_eq!(covered(file, curve, length), length);
                            }
                        }
                    }
                    let next = file.i16(place + 2);
                    if next == 0 {
                        break;
                    }
                    assert!(next > 0);
                    place += next as usize;
                }
            }
        }
        for at in mdl.table(0, 188, 212) {
            assert_eq!(mdl.int(at), -(at as i32));
            let count = mdl.int(at + 68) * mdl.int(at + 72);
            assert_eq!(mdl.int(at + 56), count);
            for n in 0..count as usize {
                let number = mdl.u16(at + mdl.size(at + 60) + 2 * n);
                assert!(number < mdl.size(180));
            }
        }
    }
    kinds.sort();
    kinds.dedup();
    assert_eq!(kinds, [2, 3, 8, 12, 32, 33]);
}

/// `docs/formats/animation.md`, section 8.
#[test]
fn solids_of_a_model_with_bones_are_named_after_them() {
    let phy = File(puppet().phy());
    assert_eq!(phy.int(8), 2);
    let mut at = 16;
    for _ in 0..phy.int(8) {
        assert_eq!(phy.bytes(at + 4), *b"VPHY");
        at += 4 + phy.size(at);
    }
    let text = phy.text(at);
    assert!(
        text.contains("\"index\" \"0\"\n\"name\" \"hips\""),
        "{text}"
    );
    assert!(text.contains("\"index\" \"1\"\n\"name\" \"Arm\""), "{text}");
    assert_eq!(at + text.len() + 1, phy.0.len());
}
