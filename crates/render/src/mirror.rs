//! A picture that is drawn to be used in another one: what a level surface of water mirrors, the whole
//! scene once more, seen from below, or the whole scene before it is finished.

use std::rc::Rc;

use ash::vk;

use crate::gpu::Gpu;
use crate::memory::{ImageInfo, Storage};
use crate::target::{Pass, Target};

/// How many times smaller the sides of what water mirrors are than those of the picture. On a weak
/// card it costs a quarter of the pixels, but thin things get steps that calm water does not hide.
pub fn smaller(is_weak: bool) -> u32 {
    if is_weak { 2 } else { 1 }
}

pub struct Mirror {
    pub target: Target,
    pub image: vk::Image,
    pub view: vk::ImageView,
    /// Of the picture that it belongs to.
    pub size: [u32; 2],
    /// Nothing was drawn into it yet.
    pub is_new: bool,
    /// Holds the image, so it goes after the target.
    _storage: Storage,
}

impl Mirror {
    /// `format` and `size` are those of the picture, so that the same pipelines fit both, `own` is
    /// the size of this one. `is_copied` tells whether its colors and its depth are copied.
    pub fn new(
        gpu: &Rc<Gpu>,
        format: vk::Format,
        size: [u32; 2],
        own: [u32; 2],
        is_copied: bool,
    ) -> Result<Self, String> {
        let more = if is_copied {
            vk::ImageUsageFlags::TRANSFER_SRC
        } else {
            vk::ImageUsageFlags::empty()
        };
        let mut storage = Storage::new(gpu);
        let (image, view) = storage.image(&ImageInfo {
            format,
            size: own,
            levels: 1,
            sides: 1,
            kind: vk::ImageViewType::TYPE_2D,
            usage: vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED | more,
            aspect: vk::ImageAspectFlags::COLOR,
        })?;
        let layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        let pass = Rc::new(Pass::new(gpu, format, layout)?);
        Ok(Self {
            target: Target::with(&pass, own, format, &[image], more)?,
            image,
            view,
            size,
            is_new: true,
            _storage: storage,
        })
    }
}
