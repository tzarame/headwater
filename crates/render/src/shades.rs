//! Where lamps can have their light kept off by something that moves. To ask that of every thing for each
//! pixel costs more than the rays themselves, so it is worked out once for each frame, for large cells
//! around the eyes.

use glam::{IVec3, Vec3};
use headwater_world::lighting::{Lamp, SUN};

// Must match `rays.glsl`.
/// The side of a cell, in units.
const CELL: f32 = 128.0;
const CELLS: IVec3 = IVec3::new(32, 32, 16);
/// Each cell has a bit for each lamp, and the last one tells that a thing is near.
pub const MOST_LAMPS: usize = 63;
/// Things that are nearer than this keep the light away that comes from everywhere.
const TOUCH: f32 = 28.0;
/// The size of a lamp, and what the sun, which is so far away, adds for each unit of the way.
const PIECE: f32 = 12.0;
const SUN_SPREAD: f32 = 0.01;

/// Nobody sees a shadow in a weaker light. OUR CHOICE.
const LEAST_LIGHT: f32 = 0.003;
/// More than the way through all cells.
const LONGEST: f32 = 6000.0;

/// Something that can move and may keep light away from what is around it: a ball that holds it, and numbers
/// of the lamps that light it.
pub struct Caster {
    pub center: Vec3,
    pub radius: f32,
    pub lamps: [Option<usize>; 4],
}

pub struct Shades {
    /// The lowest corner of the first cell.
    pub corner: Vec3,
    /// What the bits mean.
    pub lamps: Vec<u32>,
    /// Along x first, then along y.
    pub cells: Vec<u64>,
}

impl Shades {
    /// `lamps` are all of the map. Casters come nearest first: if there are too many lamps, those of far
    /// things find no room.
    pub fn new(eyes: Vec3, casters: &[Caster], lamps: &[Lamp]) -> Self {
        let first = (eyes / CELL).floor().as_ivec3() - CELLS / 2;
        let mut shades = Self {
            corner: first.as_vec3() * CELL,
            lamps: Vec::new(),
            cells: vec![0; CELLS.element_product() as usize],
        };
        for caster in casters {
            shades.mark(caster.center, caster.radius + TOUCH, MOST_LAMPS);
            for number in caster.lamps.into_iter().flatten() {
                let known = shades.lamps.iter().position(|own| *own == number as u32);
                let bit = known.unwrap_or(shades.lamps.len());
                if bit == MOST_LAMPS {
                    continue;
                }
                if known.is_none() {
                    shades.lamps.push(number as u32);
                }
                shades.follow(caster, &lamps[number], bit);
            }
        }
        shades
    }

    /// Marks where the shadow of a thing can be: from the thing on, away from the lamp, and ever wider.
    fn follow(&mut self, caster: &Caster, lamp: &Lamp, bit: usize) {
        let (way, wider) = if lamp.kind == SUN {
            (Vec3::from(lamp.direction), SUN_SPREAD)
        } else {
            let line = caster.center - Vec3::from(lamp.place);
            let far = line.length().max(1.0);
            (line / far, (caster.radius + PIECE) / far)
        };
        let mut along = -caster.radius;
        while along < LONGEST {
            let width = |along: f32| caster.radius + wider * along.max(0.0);
            let step = width(along).max(CELL / 2.0);
            let place = caster.center + way * (along + step / 2.0);
            // Light grows weaker on the way, so nothing more comes after this.
            if along > 0.0 && lamp.light(place).1.max_element() < LEAST_LIGHT {
                break;
            }
            self.mark(place, width(along + step) + step / 2.0, bit);
            along += step;
        }
    }

    /// Sets a bit in all cells that a ball touches.
    fn mark(&mut self, center: Vec3, radius: f32, bit: usize) {
        let center = (center - self.corner) / CELL;
        let radius = radius / CELL;
        // Of the cells along one axis those that lie so near.
        let range = |center: f32, radius: f32, count: i32| {
            let first = (center - radius).floor().clamp(0.0, count as f32) as usize;
            let end = (center + radius).floor().clamp(-1.0, (count - 1) as f32) as i32 + 1;
            first..end as usize
        };
        // How far a cell is from the middle, along one axis.
        let gap = |cell: usize, center: f32| (cell as f32 - center).max(center - cell as f32 - 1.0);
        for z in range(center.z, radius, CELLS.z) {
            let high = gap(z, center.z).max(0.0);
            for y in range(center.y, radius, CELLS.y) {
                let aside = gap(y, center.y).max(0.0);
                let left = radius * radius - high * high - aside * aside;
                if left < 0.0 {
                    continue;
                }
                let row = CELLS.x as usize * (y + CELLS.y as usize * z);
                for x in range(center.x, left.sqrt(), CELLS.x) {
                    self.cells[row + x] |= 1 << bit;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits_at(shades: &Shades, place: Vec3) -> u64 {
        let [x, y, z] = ((place - shades.corner) / CELL).floor().as_ivec3().into();
        shades.cells[(x + CELLS.x * (y + CELLS.y * z)) as usize]
    }

    #[test]
    fn a_shadow_goes_away_from_its_lamp() {
        let lamp = Lamp {
            place: [0.0, 0.0, 100.0],
            kind: headwater_world::lighting::POINT,
            color: [1000.0; 3],
            exponent: 1.0,
            direction: [0.0; 3],
            inner: 0.0,
            falloff: [0.0, 0.0, 1.0],
            outer: 0.0,
        };
        let caster = Caster {
            center: Vec3::new(200.0, 0.0, 100.0),
            radius: 10.0,
            lamps: [Some(3), None, None, None],
        };
        let mut lamps = vec![lamp; 4];
        let at = |shades: &Shades, x: f32, y: f32| bits_at(shades, Vec3::new(x, y, 100.0));
        let shades = Shades::new(Vec3::ZERO, &[caster], &lamps);
        assert_eq!(shades.lamps, [3]);
        let near = 1 << MOST_LAMPS;
        assert_eq!(at(&shades, 200.0, 0.0), 1 | near);
        assert_eq!(at(&shades, 450.0, 0.0), 1);
        assert_eq!(
            [at(&shades, -200.0, 0.0), at(&shades, 200.0, 400.0)],
            [0, 0]
        );
        // 1000 / 577² is as weak as can be seen.
        assert_eq!(at(&shades, 900.0, 0.0), 0);

        // The sun never grows weaker, and nothing is marked beyond the cells.
        (lamps[3].kind, lamps[3].direction) = (SUN, [1.0, 0.0, 0.0]);
        let caster = Caster {
            center: Vec3::new(200.0, 0.0, 100.0),
            radius: 10.0,
            lamps: [Some(3), None, None, None],
        };
        let shades = Shades::new(Vec3::ZERO, &[caster], &lamps);
        assert_eq!([at(&shades, 2000.0, 0.0), at(&shades, 0.0, 0.0)], [1, 0]);
        assert_eq!(shades.corner, Vec3::new(-2048.0, -2048.0, -1024.0));
    }
}
