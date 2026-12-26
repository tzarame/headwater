//! A map with as many brushes as anyone asks for, to measure how the engine copes with large ones.

use super::file::MapFile;
use super::{SOLID, map};

/// Corner of the field where the pillars stand, on a floor at height 0.
pub const CROWD: [f32; 3] = [2048.0, 0.0, 0.0];
/// From one pillar to the next. Each is half as wide.
pub const CROWD_STEP: f32 = 96.0;

const PLANES: usize = 1;
const LEAFS: usize = 10;
const LEAFBRUSHES: usize = 17;
const BRUSHES: usize = 18;
const BRUSHSIDES: usize = 19;

/// The test map with a square field of pillars outside of its walls: `side * side` more brushes
/// and a floor. The pillars cannot be seen, and all belong to one leaf.
pub fn crowded_map(side: u16) -> MapFile {
    let mut file = map();
    let [x, y, z] = CROWD;
    let place = |n: u16| f32::from(n) * CROWD_STEP;
    let far = place(side) + CROWD_STEP;
    let mut boxes = vec![([x - 512.0, y - 512.0, z - 32.0], [x + far, y + far, z])];
    for n in 0..side * side {
        let (x, y) = (x + place(n % side), y + place(n / side));
        let height = f32::from(n % 13 + 1) * 8.0;
        let width = CROWD_STEP / 2.0;
        boxes.push(([x, y, z], [x + width, y + width, z + height]));
    }

    let mut planes = Vec::new();
    let count = |lump: &Vec<u8>, size: usize| lump.len() / size;
    let first_plane = count(&file.lumps[PLANES], 20);
    let first_brush = count(&file.lumps[BRUSHES], 12);
    let mut brushes = brushes_of_first_leaf(&file);
    for (number, (mins, maxs)) in boxes.into_iter().enumerate() {
        let first_side = count(&file.lumps[BRUSHSIDES], 8) as i32;
        for axis in 0..3 {
            for (direction, distance) in [(-1.0_f32, -mins[axis]), (1.0, maxs[axis])] {
                let plane = (axis, direction, distance);
                let known = planes.iter().position(|other| *other == plane);
                let plane = known.unwrap_or_else(|| {
                    planes.push(plane);
                    planes.len() - 1
                });
                let sides = &mut file.lumps[BRUSHSIDES];
                sides.extend(short(first_plane + plane));
                sides.extend((-1_i16).to_le_bytes());
                sides.extend([0; 4]);
            }
        }
        for value in [first_side, 6, SOLID as i32] {
            file.lumps[BRUSHES].extend(value.to_le_bytes());
        }
        brushes.push(short(first_brush + number));
    }
    for (axis, direction, distance) in planes {
        let mut numbers = [0.0; 4];
        numbers[axis] = direction;
        numbers[3] = distance;
        let numbers = numbers.iter().flat_map(|number| number.to_le_bytes());
        file.lumps[PLANES].extend(numbers.chain((axis as i32).to_le_bytes()));
    }

    let first = short(count(&file.lumps[LEAFBRUSHES], 2));
    file.lumps[LEAFS][24..26].copy_from_slice(&first);
    file.lumps[LEAFS][26..28].copy_from_slice(&short(brushes.len()));
    file.lumps[LEAFBRUSHES].extend(brushes.as_flattened());
    file
}

fn brushes_of_first_leaf(file: &MapFile) -> Vec<[u8; 2]> {
    let leaf = &file.lumps[LEAFS];
    let number = |at: usize| usize::from(u16::from_le_bytes([leaf[at], leaf[at + 1]]));
    let (all, _) = file.lumps[LEAFBRUSHES].as_chunks();
    all[number(24)..number(24) + number(26)].to_vec()
}

fn short(value: usize) -> [u8; 2] {
    let value = u16::try_from(value).expect("the field has a size that the format allows");
    value.to_le_bytes()
}
