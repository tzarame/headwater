//! What lies flat over the picture: numbers, signs and colors, as triangles that are cut out of one
//! sheet, and whole pictures between them.

use std::rc::Rc;

/// How much each pixel is covered, in rows from the top.
#[derive(Debug, Default, PartialEq)]
pub struct Sheet {
    pub size: [u32; 2],
    pub cover: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Corner {
    /// In pixels of the picture, from its upper left corner.
    pub place: [f32; 2],
    /// In pixels of the sheet.
    pub on_sheet: [f32; 2],
    /// What is added to the picture, as the screen shows it, and how much of the picture is taken
    /// away before. Each is multiplied by the sheet.
    pub color: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct Overlay {
    /// The card keeps it for as long as it is the same one.
    pub sheet: Rc<Sheet>,
    /// Three for each triangle, in the order of drawing.
    pub corners: Vec<Corner>,
    /// In the order of drawing, no more than [`MOST_PICTURES`].
    pub pictures: Vec<Picture>,
}

pub const MOST_PICTURES: usize = 2;

/// Colors as the screen shows them.
#[derive(Debug, PartialEq)]
pub struct Image {
    pub size: [u32; 2],
    /// Red, green, blue and a byte without a meaning, in rows from the top.
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Picture {
    /// The card keeps it for as long as it is the same one.
    pub image: Rc<Image>,
    /// Upper left corner and size in pixels.
    pub area: [f32; 4],
    /// Its colors are multiplied with this.
    pub shade: f32,
    /// So many of the corners are drawn before it.
    pub after: usize,
}
