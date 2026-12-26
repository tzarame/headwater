//! Lamps for the lumps WORLDLIGHTS and WORLDLIGHTS_HDR. The test map has none of its own.
//! Layout: `docs/formats/bsp-v20.md`, 12.1.

use super::shape::Point;

/// The kinds that a record can have.
pub const SURFACE: i32 = 0;
pub const LAMP: i32 = 1;
pub const SPOT: i32 = 2;
pub const SUN: i32 = 3;
pub const SKY_LIGHT: i32 = 5;

#[derive(Clone, Copy)]
pub struct LampFile {
    pub kind: i32,
    pub place: Point,
    pub power: Point,
    pub direction: Point,
    pub style: i32,
    /// Cosines of the inner and the outer angle, and the exponent between them.
    pub cone: Point,
    pub falloff: Point,
    pub is_weak: bool,
}

impl LampFile {
    /// Shines to all sides, as bright as `power` at any distance.
    pub fn new(place: Point, power: Point) -> Self {
        Self {
            kind: LAMP,
            place,
            power,
            direction: [0.0; 3],
            style: 0,
            cone: [0.0; 3],
            falloff: [1.0, 0.0, 0.0],
            is_weak: false,
        }
    }
}

pub fn lamps(lamps: &[LampFile]) -> Vec<u8> {
    let mut lump = Vec::new();
    for lamp in lamps {
        let mut record = [0xee; 88];
        let mut put = |at: usize, values: &[f64]| {
            for (n, value) in values.iter().enumerate() {
                record[at + 4 * n..][..4].copy_from_slice(&(*value as f32).to_le_bytes());
            }
        };
        put(0, &lamp.place);
        put(12, &lamp.power);
        put(24, &lamp.direction);
        put(48, &lamp.cone);
        // A limit for the distance, which nothing obeys.
        put(60, &[1.0]);
        put(64, &lamp.falloff);
        for (at, value) in [
            (40, lamp.kind),
            (44, lamp.style),
            (76, i32::from(lamp.is_weak)),
        ] {
            record[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        lump.extend(record);
    }
    lump
}
