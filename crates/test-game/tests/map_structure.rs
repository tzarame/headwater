//! Checks the structure of the generated map by the description alone, `docs/formats/bsp-v20.md`.
//! Shares no code with the generator or with the reader in `headwater-formats`.

use headwater_test_game::{
    EMBEDDED_MATERIAL, EMBEDDED_TEXT, PLAYER_START, REPLACED_MATERIAL, SKY_CAMERA, WALL_IN_MAP, map,
};

/// A map file, read number by number at places taken from the tables of the description.
struct File(Vec<u8>);

type Point = [f32; 3];

impl File {
    fn bytes<const N: usize>(&self, at: usize) -> [u8; N] {
        self.0[at..at + N].try_into().unwrap()
    }
    fn u16(&self, at: usize) -> usize {
        u16::from_le_bytes(self.bytes(at)).into()
    }
    fn i16(&self, at: usize) -> i16 {
        i16::from_le_bytes(self.bytes(at))
    }
    fn i32(&self, at: usize) -> i32 {
        i32::from_le_bytes(self.bytes(at))
    }
    /// A number that must not be negative.
    fn size(&self, at: usize) -> usize {
        self.i32(at).try_into().unwrap()
    }
    fn f32(&self, at: usize) -> f32 {
        f32::from_le_bytes(self.bytes(at))
    }
    fn point(&self, at: usize) -> Point {
        [self.f32(at), self.f32(at + 4), self.f32(at + 8)]
    }
    fn lump(&self, number: usize) -> (usize, usize) {
        (self.size(8 + number * 16), self.size(12 + number * 16))
    }
    /// Places of all elements of an array.
    fn elements(&self, number: usize, size: usize) -> Vec<usize> {
        let (start, length) = self.lump(number);
        assert_eq!(length % size, 0, "lump {number}");
        (start..start + length).step_by(size).collect()
    }
    fn plane(&self, number: usize) -> (Point, f32) {
        let at = self.elements(1, 20)[number];
        (self.point(at), self.f32(at + 12))
    }
    fn texture_name(&self, texinfo: usize) -> String {
        let info = self.elements(6, 72)[texinfo];
        let data = self.elements(2, 32)[self.size(info + 68)];
        let start = self.size(self.elements(44, 4)[self.size(data + 12)]);
        let (text, length) = self.lump(43);
        let name = &self.0[text + start..text + length];
        let end = name.iter().position(|&byte| byte == 0).unwrap();
        String::from_utf8(name[..end].to_vec()).unwrap()
    }
    fn polygon(&self, face: usize) -> Vec<Point> {
        let (vertices, edges, surfedges) = (
            self.elements(3, 12),
            self.elements(12, 4),
            self.elements(13, 4),
        );
        let first = self.size(face + 4);
        let ends: Vec<_> = (0..self.u16(face + 8))
            .map(|n| {
                let value = self.i32(surfedges[first + n]);
                let edge = edges[value.unsigned_abs() as usize];
                let (a, b) = (self.u16(edge), self.u16(edge + 2));
                if value < 0 { (b, a) } else { (a, b) }
            })
            .collect();
        for (n, (_, end)) in ends.iter().enumerate() {
            assert_eq!(*end, ends[(n + 1) % ends.len()].0, "edges join");
        }
        ends.iter().map(|(a, _)| self.point(vertices[*a])).collect()
    }
    fn leaf_at(&self, headnode: i32, point: Point) -> usize {
        let nodes = self.elements(5, 32);
        let mut child = headnode;
        while child >= 0 {
            let node = nodes[child as usize];
            let (normal, distance) = self.plane(self.size(node));
            let is_front = dot(normal, point) > distance;
            child = self.i32(node + if is_front { 4 } else { 8 });
        }
        (-1 - child) as usize
    }
    /// All leaves below a node. Fails if a node is met twice.
    fn leaves_below(&self, headnode: i32, seen: &mut [bool]) -> Vec<usize> {
        let nodes = self.elements(5, 32);
        let (mut waiting, mut leaves) = (vec![headnode], Vec::new());
        while let Some(child) = waiting.pop() {
            if child < 0 {
                leaves.push((-1 - child) as usize);
                continue;
            }
            assert!(!std::mem::replace(&mut seen[child as usize], true));
            waiting.extend([4, 8].map(|at| self.i32(nodes[child as usize] + at)));
        }
        leaves
    }
    fn contents_at(&self, point: Point) -> i32 {
        self.i32(self.elements(10, 32)[self.leaf_at(0, point)])
    }
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Lump numbers with the sizes of their elements.
const ARRAYS: &[(usize, usize)] = &[
    (1, 20),
    (2, 32),
    (3, 12),
    (5, 32),
    (6, 72),
    (7, 56),
    (8, 4),
    (10, 32),
    (12, 4),
    (13, 4),
    (14, 48),
    (16, 2),
    (17, 2),
    (18, 12),
    (19, 8),
    (26, 176),
    (27, 56),
    (33, 20),
    (36, 12),
    (42, 16),
    (44, 4),
    (45, 352),
    (48, 2),
    (52, 4),
    (56, 28),
];

fn file() -> File {
    File(map().encode())
}

#[test]
fn table_of_lumps_is_valid() {
    let packed = map().encode_packed();
    for (file, is_packed) in [(file(), false), (File(packed), true)] {
        assert_eq!(file.bytes(0), *b"VBSP");
        assert_eq!(file.i32(4), 20);
        let mut places = Vec::new();
        for number in 0..64 {
            let (start, length) = file.lump(number);
            let version = i32::from(number == 10);
            assert_eq!(file.i32(16 + number * 16), version, "lump {number}");
            let unpacked = file.size(20 + number * 16);
            if length == 0 {
                assert_eq!((start, unpacked), (0, 0));
                continue;
            }
            assert!(start >= 1036 && start % 4 == 0 && start + length <= file.0.len());
            places.push((start, start + length));
            if is_packed && number != 35 && number != 40 {
                assert_eq!(file.bytes(start), *b"LZMA");
                assert_eq!(file.size(start + 4), unpacked);
                assert_eq!(17 + file.size(start + 8), length);
                assert!(file.0[start + 12] < 225);
            } else {
                assert_eq!(unpacked, 0, "lump {number}");
            }
        }
        places.sort();
        assert!(places.windows(2).all(|pair| pair[0].1 <= pair[1].0));
        assert_eq!(places.last().unwrap().1, file.0.len());
    }
    let file = file();
    for &(number, size) in ARRAYS {
        assert!(!file.elements(number, size).is_empty(), "lump {number}");
    }
}

#[test]
fn faces_are_convex_and_clockwise_on_their_planes() {
    let file = file();
    let faces = file.elements(7, 56);
    assert_eq!(faces.len(), file.elements(27, 56).len());
    let planes = file.elements(1, 20).len();
    for (a, b) in (0..planes)
        .step_by(2)
        .map(|n| (file.plane(n), file.plane(n + 1)))
    {
        assert_eq!((a.0.map(|v| -v), -a.1), b, "planes come in pairs");
    }
    for &face in &faces {
        let (normal, distance) = file.plane(file.u16(face));
        assert!((dot(normal, normal) - 1.0).abs() < 1e-5);
        let points = file.polygon(face);
        assert!(points.len() >= 3);
        for n in 0..points.len() {
            assert!((dot(normal, points[n]) - distance).abs() < 0.1);
            let [a, b, c] = [0, 1, 2].map(|next| points[(n + next) % points.len()]);
            let turn = cross(minus(b, a), minus(c, b));
            assert!(dot(turn, normal) < 0.0, "clockwise and convex");
        }
        assert!(file.f32(face + 24) > 0.0);
        assert_eq!(file.elements(7, 56)[file.size(face + 44)], face);
    }
}

#[test]
fn light_matches_the_faces_and_fills_its_lump() {
    let file = file();
    let (light, light_length) = file.lump(8);
    let sample = |at: usize| {
        let [r, g, b, exponent] = file.bytes(light + at);
        [r, g, b].map(|value| f32::from(value) * f32::from(exponent as i8).exp2())
    };
    let mean = |samples: std::ops::Range<usize>| {
        let count = samples.len() as f32 / 4.0;
        let sum = samples.step_by(4).map(sample).fold([0.0; 3], |sum, s| {
            [sum[0] + s[0], sum[1] + s[1], sum[2] + s[2]]
        });
        sum.map(|value| value / count)
    };
    let is_near = |a: Point, b: Point| (0..3).all(|n| (a[n] - b[n]).abs() < 1.0);
    let mut places = Vec::new();
    let mut levels = Vec::new();
    let (mut directed, mut styled) = (0, 0);
    for face in file.elements(7, 56) {
        let info = file.elements(6, 72)[file.u16(face + 10)];
        let points = file.polygon(face);
        for axis in 0..2 {
            let vector = info + 32 + axis * 16;
            let along = |p: &Point| dot(file.point(vector), *p) + file.f32(vector + 12);
            let min = points.iter().map(along).fold(f32::MAX, f32::min).floor();
            let max = points.iter().map(along).fold(f32::MIN, f32::max).ceil();
            assert_eq!(file.i32(face + 28 + axis * 4), min as i32);
            assert_eq!(file.i32(face + 36 + axis * 4), (max - min) as i32);
        }
        let styles: Vec<_> = (16..20).map(|at| file.0[face + at]).collect();
        let styles = styles.iter().take_while(|&&style| style != 255).count();
        if file.i32(face + 20) == -1 {
            assert_eq!(styles, 0);
            continue;
        }
        let maps = if file.i32(info + 64) & 0x800 != 0 {
            4
        } else {
            1
        };
        let luxels = (file.size(face + 36) + 1) * (file.size(face + 40) + 1);
        let start = file.size(face + 20);
        places.push((start - 4 * styles, start + 4 * styles * luxels * maps));
        for style in 0..styles {
            // The average lies before the samples, that of the last style first.
            let average = sample(start - 4 * (style + 1));
            let map = |number: usize| {
                let first = start + 4 * (style * maps + number) * luxels;
                mean(first..first + 4 * luxels)
            };
            assert!(is_near(map(0), average));
            if maps == 4 {
                // The three directions together are as bright as the map without one.
                let directed = [map(1), map(2), map(3)];
                assert!(directed.iter().all(|mean| !is_near(*mean, average)));
                let all = [0, 1, 2].map(|n| directed.iter().map(|m| m[n]).sum::<f32>() / 3.0);
                assert!(is_near(all, average));
            }
        }
        // The first and the last sample, which would change places in a wrong order.
        levels.extend([sample(start), sample(start + 4 * (luxels - 1))]);
        directed += usize::from(maps == 4);
        styled += usize::from(styles > 1);
    }
    places.sort();
    assert_eq!(places[0].0, 0);
    assert!(places.windows(2).all(|pair| pair[0].1 == pair[1].0));
    assert_eq!(places.last().unwrap().1, light_length);
    assert!(directed > 0 && styled > 0);
    let has = |is_wanted: fn(f32) -> bool| levels.iter().any(|level| is_wanted(level[1]));
    assert!(has(|level| level < 40.0) && has(|level| level > 100.0));
    // Uneven on every face, apart from tiny ones and those of a lamp that is off.
    let uneven = levels.chunks(2).filter(|pair| pair[0] != pair[1]).count();
    assert!(uneven * 10 > levels.len() / 2 * 9, "{uneven}");
}

#[test]
fn trees_are_whole_and_describe_the_place() {
    let file = file();
    let leaves = file.elements(10, 32);
    let (faces, brushes) = (file.elements(7, 56).len(), file.elements(18, 12).len());
    let (leaf_faces, leaf_brushes) = (file.elements(16, 2), file.elements(17, 2));
    assert!(leaf_faces.iter().all(|&at| file.u16(at) < faces));
    assert!(leaf_brushes.iter().all(|&at| file.u16(at) < brushes));

    let models = file.elements(14, 48);
    assert_eq!(models.len(), 4);
    let mut seen = vec![false; file.elements(5, 32).len()];
    let mut met_leaves = Vec::new();
    let mut next_face = 0;
    for &model in &models {
        let (mins, maxs) = (file.point(model), file.point(model + 12));
        assert!((0..3).all(|axis| mins[axis] < maxs[axis]));
        assert_eq!(file.size(model + 40), next_face);
        let own = next_face..next_face + file.size(model + 44);
        next_face = own.end;
        let below = file.leaves_below(file.i32(model + 36), &mut seen);
        // Every face of the model is in one of its leaves, and no other face is.
        let mut found = vec![false; faces];
        for &leaf in &below {
            let first = file.u16(leaves[leaf] + 20);
            for at in &leaf_faces[first..first + file.u16(leaves[leaf] + 22)] {
                found[file.u16(*at)] = true;
            }
        }
        for (face, is_found) in found.into_iter().enumerate() {
            assert_eq!(is_found, own.contains(&face), "face {face}");
        }
        met_leaves.extend(below);
    }
    assert_eq!(next_face, faces);
    assert!(seen.into_iter().all(|is_seen| is_seen));
    met_leaves.sort();
    assert_eq!(met_leaves, (0..leaves.len()).collect::<Vec<_>>());

    // The nodes hold each face once, on their own plane or, if `side` says so, on its pair.
    let mut on_nodes = vec![0; faces];
    let mut sides = [0; 2];
    for node in file.elements(5, 32) {
        let first = file.u16(node + 24);
        let own = first..first + file.u16(node + 26);
        for (face, count) in file.elements(7, 56)[own.clone()]
            .iter()
            .zip(&mut on_nodes[own])
        {
            *count += 1;
            let side = usize::from(file.0[face + 2]);
            sides[side] += 1;
            assert_eq!(file.u16(*face), file.size(node) ^ side);
        }
        for axis in 0..3 {
            assert!(file.i16(node + 12 + axis * 2) < file.i16(node + 18 + axis * 2));
        }
    }
    assert!(on_nodes.into_iter().all(|count| count == 1));
    assert!(sides.iter().all(|count| *count > 10), "{sides:?}");

    for (point, contents) in [
        (PLAYER_START, 0),
        ([-8.0, 100.0, 100.0], 0x1),
        ([80.0, 50.0, 8.0], 0x1),
        ([80.0, 50.0, 24.0], 0),
        ([160.0, 50.0, 40.0], 0x1),
        ([256.0, 50.0, 23.0], 0x1), // The slope is 24 high here.
        ([256.0, 50.0, 25.0], 0),
        ([400.0, 100.0, -20.0], 0x20),
        ([400.0, 100.0, -4.0], 0),
        ([202.0, 250.0, 50.0], 0x8),
        ([262.0, 250.0, 50.0], 0x2),
        ([324.0, 250.0, 50.0], 0x10000),
        ([250.0, 150.0, 60.0], 0x1), // The slab.
        ([250.0, 150.0, 50.0], 0),
        ([476.0, 364.0, 50.0], 0), // The closet.
        ([436.0, 364.0, 150.0], 0x1),
        ([660.0, 60.0, 60.0], 0),
        ([560.0, 60.0, 60.0], 0x1),
        (SKY_CAMERA, 0),
        ([752.0, 60.0, 60.0], 0x1),
        ([832.0, 73.0, 15.0], 0x1),
        ([832.0, 73.0, 17.0], 0),
    ] {
        assert_eq!(file.contents_at(point), contents, "{point:?}");
    }
}

#[test]
fn leaves_agree_with_their_brushes() {
    let file = file();
    let leaf_brushes = file.elements(17, 2);
    let (brushes, sides) = (file.elements(18, 12), file.elements(19, 8));
    let texinfos = file.elements(6, 72).len() as i16;
    for &side in &sides {
        assert!((-1..texinfos).contains(&file.i16(side + 2)));
        assert_eq!(file.i16(side + 4), 0);
    }
    for leaf in file.elements(10, 32) {
        let first = file.u16(leaf + 24);
        let own = &leaf_brushes[first..first + file.u16(leaf + 26)];
        let corner = |at: usize| [0, 2, 4].map(|axis| f32::from(file.i16(leaf + at + axis)));
        let (mins, maxs) = (corner(8), corner(14));
        let mut contents = 0;
        for &at in own {
            let brush = brushes[file.u16(at)];
            contents |= file.i32(brush + 8);
            let count = file.size(brush + 4);
            assert!((4..=128).contains(&count));
            // The brush reaches the leaf: no side has the whole leaf in front of it.
            for side in &sides[file.size(brush)..file.size(brush) + count] {
                let (normal, distance) = file.plane(file.u16(*side));
                let nearest = [0, 1, 2].map(|axis| {
                    if normal[axis] > 0.0 {
                        mins[axis]
                    } else {
                        maxs[axis]
                    }
                });
                assert!(dot(normal, nearest) < distance);
            }
        }
        assert_eq!(file.i32(leaf), contents);
        assert_eq!(file.i16(leaf + 28) == 0, contents & 0x20 != 0);
    }
}

#[test]
fn visibility_separates_the_rooms() {
    let file = file();
    let (start, length) = file.lump(4);
    let count = file.size(start);
    let leaves = file.elements(10, 32);
    let clusters: Vec<_> = leaves.iter().map(|leaf| file.i16(leaf + 4)).collect();
    assert_eq!(
        clusters.iter().filter(|&&cluster| cluster >= 0).count(),
        count
    );
    let see = |from: Point, to: Point| {
        let [from, to] = [from, to].map(|point| clusters[file.leaf_at(0, point)] as usize);
        let mut at = start + file.size(start + 4 + from * 8);
        let mut cluster = 0;
        while cluster < count {
            let byte = file.0[at];
            if byte == 0 {
                at += 1;
                assert!(file.0[at] > 0);
                let skipped = 8 * usize::from(file.0[at]);
                if (cluster..cluster + skipped).contains(&to) {
                    return false;
                }
                cluster += skipped;
            } else {
                if (cluster..cluster + 8).contains(&to) {
                    return byte >> (to - cluster) & 1 == 1;
                }
                cluster += 8;
            }
            at += 1;
            assert!(at <= start + length);
        }
        unreachable!()
    };
    assert!(!see(SKY_CAMERA, PLAYER_START) && see(SKY_CAMERA, SKY_CAMERA));
    let (far, pool) = ([660.0, 60.0, 60.0], [400.0, 100.0, -20.0]);
    assert!(see(PLAYER_START, pool) && see(pool, PLAYER_START) && see(far, far));
    assert!(!see(PLAYER_START, far) && !see(far, pool));
}

#[test]
fn displacement_lies_on_its_face() {
    let file = file();
    let displacements = file.elements(26, 176);
    assert_eq!(displacements.len(), 1);
    let at = displacements[0];
    let side = 1 << file.size(at + 20);
    assert_eq!(side, 4);
    assert_eq!((file.size(at + 12), file.size(at + 16)), (0, 0));
    let vertices = file.elements(33, 20);
    assert_eq!(vertices.len(), (side + 1) * (side + 1));
    assert_eq!(file.elements(48, 2).len(), 2 * side * side);
    let face = file.elements(7, 56)[file.u16(at + 36)];
    assert_eq!(file.i16(face + 12), 0);
    let corners = file.polygon(face);
    assert_eq!(corners.len(), 4);
    assert!(corners.contains(&file.point(at)));
    let heights: Vec<_> = vertices.iter().map(|at| file.f32(at + 12)).collect();
    assert!(heights.contains(&0.0) && heights.contains(&16.0));
    // No other face refers to it.
    let others = file.elements(7, 56).into_iter();
    assert_eq!(others.filter(|face| file.i16(face + 12) != -1).count(), 1);
}

#[test]
fn everything_the_plan_asks_for_is_there() {
    let file = file();
    let mut names: Vec<_> = file
        .elements(7, 56)
        .into_iter()
        .map(|face| file.texture_name(file.u16(face + 10)))
        .collect();
    names.sort();
    names.dedup();
    for name in ["water", "grate", "glass", "ground", "wall", "embedded"] {
        assert!(names.contains(&format!("lantern/{name}")), "{names:?}");
    }
    assert!(!names.contains(&"tools/toolsnodraw".to_owned()));

    let (start, length) = file.lump(0);
    let text = std::str::from_utf8(&file.0[start..start + length]).unwrap();
    assert!(text.ends_with('\0'));
    let blocks: Vec<_> = text.split('{').skip(1).collect();
    assert!(blocks[0].contains(r#""classname" "worldspawn""#));
    for (class, model) in [("func_door", "*1"), ("trigger_multiple", "*2")] {
        let block = blocks.iter().find(|block| block.contains(class)).unwrap();
        assert!(block.contains(&format!(r#""model" "{model}""#)));
    }
    for (class, [x, y, z]) in [
        ("info_player_start", PLAYER_START),
        ("sky_camera", SKY_CAMERA),
    ] {
        let block = blocks.iter().find(|block| block.contains(class)).unwrap();
        assert!(block.contains(&format!(r#""origin" "{x} {y} {z}""#)));
    }
    // An area for each room.
    let area = |point| {
        let leaf = file.elements(10, 32)[file.leaf_at(0, point)];
        file.u16(leaf + 6) & 0x1ff
    };
    let areas = [PLAYER_START, [660.0, 60.0, 60.0], SKY_CAMERA].map(area);
    assert_eq!(areas, [1, 2, 3]);

    let (index, leaves) = (file.elements(52, 4), file.elements(10, 32));
    assert_eq!(index.len(), leaves.len());
    let samples = file.elements(56, 28).len();
    for at in index {
        assert!(file.u16(at + 2) + file.u16(at) <= samples);
    }

    let overlay = file.elements(45, 352)[0];
    assert_eq!(file.u16(overlay + 6), 1);
    let face = file.elements(7, 56)[file.size(overlay + 8)];
    assert_eq!(file.texture_name(file.u16(face + 10)), "lantern/wall");
}

#[test]
fn static_prop_is_valid() {
    let file = file();
    let (start, length) = file.lump(35);
    assert_eq!(file.i32(start), 1);
    assert_eq!(file.bytes(start + 4), *b"prps");
    assert_eq!((file.u16(start + 8), file.u16(start + 10)), (0, 6));
    let part = file.size(start + 12);
    assert_eq!(part + file.size(start + 16), start + length);
    assert_eq!(file.i32(part), 1);
    assert!(file.0[part + 4..].starts_with(b"models/lantern/crate.mdl\0"));
    let leaves = part + 4 + 128;
    assert_eq!(file.i32(leaves), 1);
    let origin = file.point(leaves + 4 + 2 + 4);
    let above = [origin[0], origin[1], origin[2] + 1.0];
    assert_eq!(file.u16(leaves + 4), file.leaf_at(0, above));
    assert_eq!(file.contents_at(above), 0);
    assert_eq!(leaves + 4 + 2 + 4 + 64, start + length);
}

#[test]
fn embedded_files_are_a_zip_archive() {
    let file = file();
    let (start, length) = file.lump(40);
    let end = start + length - 22;
    assert_eq!(file.bytes(end), *b"PK\x05\x06");
    assert_eq!(file.u16(end + 10), 3);
    let mut entry = start + file.size(end + 16);
    assert_eq!(entry + file.size(end + 12), end);
    let mut found = Vec::new();
    while entry < end {
        assert_eq!(file.bytes(entry), *b"PK\x01\x02");
        assert_eq!(file.u16(entry + 10), 0);
        let (size, name) = (file.size(entry + 24), file.u16(entry + 28));
        assert_eq!(file.size(entry + 20), size);
        let local = start + file.size(entry + 42);
        assert_eq!(file.bytes(local), *b"PK\x03\x04");
        assert_eq!(file.u16(local + 26), name);
        let data = local + 30 + name + file.u16(local + 28);
        let slice = |at: usize, length: usize| file.0[at..at + length].to_vec();
        assert_eq!(slice(entry + 46, name), slice(local + 30, name));
        found.push((
            String::from_utf8(slice(entry + 46, name))
                .unwrap()
                .to_lowercase(),
            slice(data, size),
        ));
        entry += 46 + name;
    }
    let (texture, content) = found.pop().unwrap();
    assert_eq!(texture, "materials/lantern/embedded.vtf");
    assert!(content.starts_with(b"VTF\0"));
    let expected = [
        (REPLACED_MATERIAL, WALL_IN_MAP),
        (EMBEDDED_MATERIAL, EMBEDDED_TEXT),
    ];
    assert_eq!(found, expected.map(|(a, b)| (a.to_owned(), b.into())));
}
