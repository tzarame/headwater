//! What a camera of the map sees, for all surfaces that show it: `docs/behaviour/screens.md`, section 4.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use ash::vk;
use headwater_world::films::{Film, SIDE};
use headwater_world::materials::{Materials, Screen};

use crate::gpu::Gpu;
use crate::mirror::Mirror;

/// A weak card draws a smaller picture, and that only every other time, but so often that lips do not fall
/// behind the words. Every card does the second for a screen that is small in the picture.
const SIDES: [u32; 2] = [SIDE, SIDE / 2];
const SLOWEST: f32 = 1.0 / 15.0;

pub struct Screens {
    /// One is drawn while screens in it show the other.
    pub pictures: [Mirror; 2],
    /// The one that screens show.
    now: Cell<usize>,
    /// By number of the material.
    materials: HashMap<usize, (Screen, [vk::DescriptorSet; 2])>,
    is_weak: bool,
    turns: Turns,
}

/// In which frames the picture is drawn.
#[derive(Default)]
struct Turns {
    /// The camera that was drawn last, and when.
    drawn: Option<(u32, f32)>,
    /// The last frame has only shown the picture of the one before.
    has_waited: bool,
}

impl Turns {
    fn is_due(&mut self, camera: u32, seconds: f32, may_wait: bool) -> bool {
        let is_early = self.drawn.is_some_and(|(id, last)| {
            id == camera && (0.0..SLOWEST).contains(&(seconds - last)) && !self.has_waited
        });
        self.has_waited = may_wait && is_early;
        if !self.has_waited {
            self.drawn = Some((camera, seconds));
        }
        !self.has_waited
    }
}

impl Screens {
    /// `None` if none of these materials shows a camera. `format` is that of the picture of the map, so that
    /// the same pipelines fit both.
    pub fn new(
        gpu: &Rc<Gpu>,
        format: vk::Format,
        materials: &Materials,
        used: &[usize],
    ) -> Result<Option<Self>, String> {
        let own = used.iter().filter_map(|&number| {
            let screen = materials.materials[number].screen?;
            Some((number, (screen, [vk::DescriptorSet::null(); 2])))
        });
        let materials: HashMap<_, _> = own.collect();
        if materials.is_empty() {
            return Ok(None);
        }
        let size = [SIDES[usize::from(gpu.is_weak)]; 2];
        let picture = || Mirror::new(gpu, format, size, size, false);
        Ok(Some(Self {
            pictures: [picture()?, picture()?],
            now: Cell::new(0),
            materials,
            is_weak: gpu.is_weak,
            turns: Turns::default(),
        }))
    }

    /// How many tables they need besides those of all materials.
    pub fn count(&self) -> usize {
        self.materials.len()
    }

    /// Of the pictures.
    pub fn size(&self) -> [u32; 2] {
        self.pictures[0].size
    }

    pub fn views(&self) -> [vk::ImageView; 2] {
        [&self.pictures[0], &self.pictures[1]].map(|picture| picture.view)
    }

    /// The tables of a material, one for each picture.
    pub fn set_tables(&mut self, material: usize, tables: [vk::DescriptorSet; 2]) {
        if let Some((_, own)) = self.materials.get_mut(&material) {
            *own = tables;
        }
    }

    /// How a material looks now, and its table.
    pub fn of(&self, material: usize) -> (&Screen, vk::DescriptorSet) {
        let (screen, tables) = &self.materials[&material];
        (screen, tables[self.now.get()])
    }

    /// Whether to draw what a camera sees in this frame. Another camera does not wait for its turn: a wrong
    /// picture would flash up.
    pub fn is_due(&mut self, film: &Film, seconds: f32) -> bool {
        let may_wait = self.is_weak || film.is_small;
        self.turns.is_due(film.id, seconds, may_wait)
    }

    /// The picture that no screen shows now.
    pub fn next(&self) -> &Mirror {
        &self.pictures[1 - self.now.get()]
    }

    /// Screens show that one from now on.
    pub fn turn(&self) {
        self.now.set(1 - self.now.get());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_screens_and_weak_cards_wait_for_every_other_frame() {
        // The camera and the time of each frame.
        let frames = [
            (7, 0.0),
            (7, 0.02),
            (7, 0.04),
            (7, 0.06),
            // Another camera.
            (8, 0.08),
            (8, 0.10),
            (8, 0.12),
            // So slow that lips would fall behind.
            (8, 0.20),
            (8, 0.28),
            // Another map, which begins anew.
            (8, 0.0),
        ];
        let all = |may_wait| {
            let mut turns = Turns::default();
            frames.map(|(camera, seconds)| turns.is_due(camera, seconds, may_wait))
        };
        assert_eq!(all(false), [true; 10]);
        let expected = [
            true, false, true, false, true, false, true, true, true, true,
        ];
        assert_eq!(all(true), expected);
    }
}
