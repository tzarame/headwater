/// A piece of a file whose size is already checked. Offsets are the ones in the tables of
/// `docs/formats/`; all numbers are little-endian.
#[derive(Clone, Copy)]
pub struct Record<'a>(pub &'a [u8]);

impl<'a> Record<'a> {
    pub fn bytes<const N: usize>(self, at: usize) -> [u8; N] {
        std::array::from_fn(|index| self.0[at + index])
    }

    pub fn u8(self, at: usize) -> u8 {
        self.0[at]
    }

    pub fn u16(self, at: usize) -> u16 {
        u16::from_le_bytes(self.bytes(at))
    }

    pub fn i16(self, at: usize) -> i16 {
        i16::from_le_bytes(self.bytes(at))
    }

    pub fn u32(self, at: usize) -> u32 {
        u32::from_le_bytes(self.bytes(at))
    }

    pub fn i32(self, at: usize) -> i32 {
        i32::from_le_bytes(self.bytes(at))
    }

    pub fn f32(self, at: usize) -> f32 {
        f32::from_le_bytes(self.bytes(at))
    }

    pub fn vec3(self, at: usize) -> [f32; 3] {
        [0, 4, 8].map(|offset| self.f32(at + offset))
    }

    pub fn i16x3(self, at: usize) -> [i16; 3] {
        [0, 2, 4].map(|offset| self.i16(at + offset))
    }
}
