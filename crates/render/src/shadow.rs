//! What a beam of light reaches: how far it is from its lamp to the first thing in each direction. That is a
//! picture seen from the lamp, of which only the depth counts.

use std::rc::Rc;

use ash::vk;

use crate::gpu::{Gpu, explain};
use crate::memory::{ImageInfo, Storage};
use crate::target::Pass;

/// Its sides in pixels. OUR CHOICE: with it a pixel of the shadow is as wide as one of a picture of 1080
/// lines, if the beam is about as wide as the picture is high.
const SIZE: u32 = 1024;

pub const LAYOUT: vk::ImageLayout = vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL;

pub struct Shadow {
    pub pass: Pass,
    pub framebuffer: vk::Framebuffer,
    pub view: vk::ImageView,
    /// Tells how much of a place is lit and not how far it is.
    pub sampler: vk::Sampler,
    pub size: u32,
    /// Nothing was drawn into it yet.
    pub is_new: bool,
    storage: Storage,
}

impl Shadow {
    /// On a card that shall not draw shadows it is as small as can be, and stays empty: the shaders need
    /// one in any case.
    pub fn new(gpu: &Rc<Gpu>) -> Result<Self, String> {
        type Feature = vk::FormatFeatureFlags;
        let support = |format: vk::Format| {
            let instance = &gpu.host.instance;
            // SAFETY: the handles are alive.
            let all =
                unsafe { instance.get_physical_device_format_properties(gpu.physical, format) };
            all.optimal_tiling_features
        };
        // Every device can read the last one.
        let formats = [
            vk::Format::D32_SFLOAT,
            vk::Format::X8_D24_UNORM_PACK32,
            vk::Format::D16_UNORM,
        ];
        let needed = Feature::DEPTH_STENCIL_ATTACHMENT | Feature::SAMPLED_IMAGE;
        let format = formats
            .into_iter()
            .find(|own| support(*own).contains(needed));
        let format = format.ok_or("the graphics card cannot read any depth")?;
        let size = if gpu.has_shadows { SIZE } else { 1 };
        let mut storage = Storage::new(gpu);
        let (_, view) = storage.image(&ImageInfo {
            format,
            size: [size; 2],
            levels: 1,
            sides: 1,
            kind: vk::ImageViewType::TYPE_2D,
            usage: vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            aspect: vk::ImageAspectFlags::DEPTH,
        })?;
        let mut result = Self {
            pass: Pass::of_depth(gpu, format, LAYOUT)?,
            framebuffer: vk::Framebuffer::null(),
            view,
            sampler: vk::Sampler::null(),
            size,
            is_new: true,
            storage,
        };
        let failed = explain("preparing shadows");
        let attachments = [view];
        let info = vk::FramebufferCreateInfo::default()
            .render_pass(result.pass.pass)
            .attachments(&attachments)
            .width(size)
            .height(size)
            .layers(1);
        // SAFETY: the view fits the pass and has this size. If anything fails, `result` cleans up.
        result.framebuffer =
            unsafe { gpu.device.create_framebuffer(&info, None) }.map_err(&failed)?;
        let filter = if support(format).contains(Feature::SAMPLED_IMAGE_FILTER_LINEAR) {
            vk::Filter::LINEAR
        } else {
            vk::Filter::NEAREST
        };
        let info = vk::SamplerCreateInfo::default()
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .mag_filter(filter)
            .min_filter(filter)
            .compare_enable(true)
            // Nearer is larger, see `camera`.
            .compare_op(vk::CompareOp::GREATER_OR_EQUAL);
        // SAFETY: nothing but what every device can do is asked for.
        result.sampler = unsafe { gpu.device.create_sampler(&info, None) }.map_err(&failed)?;
        Ok(result)
    }
}

impl Drop for Shadow {
    fn drop(&mut self) {
        let gpu = &self.storage.gpu;
        gpu.wait();
        // SAFETY: the card is idle; null handles are ignored.
        unsafe {
            gpu.device.destroy_framebuffer(self.framebuffer, None);
            gpu.device.destroy_sampler(self.sampler, None);
        }
    }
}
