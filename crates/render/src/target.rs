//! Images to draw into.

use std::rc::Rc;

use ash::vk;

use crate::gpu::{Gpu, explain};
use crate::memory::{ImageInfo, Storage};

/// What drawing starts with and ends in. The same for a file and a window except for the format of
/// the colors and what happens to them afterwards.
pub struct Pass {
    gpu: Rc<Gpu>,
    pub pass: vk::RenderPass,
    pub format: vk::Format,
}

type Stage = vk::PipelineStageFlags;
type Access = vk::AccessFlags;
/// Which part of the drawing a pass is. The same pipelines and framebuffers fit all of them.
#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Whole,
    /// Leaves the colors and the depth ready to be copied.
    First,
    /// Goes on from there.
    Rest,
    /// Lies over what [`Pass::of_solids`] has drawn: it covers all colors and keeps the depth. `true`:
    /// both are copied afterwards, as after `First`.
    Over(bool),
}

/// What happens to an image of a pass.
fn described(
    format: vk::Format,
    (load, store): (vk::AttachmentLoadOp, vk::AttachmentStoreOp),
    [start, end]: [vk::ImageLayout; 2],
) -> vk::AttachmentDescription {
    vk::AttachmentDescription::default()
        .format(format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(load)
        .store_op(store)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(start)
        .final_layout(end)
}

impl Pass {
    pub fn new(
        gpu: &Rc<Gpu>,
        color: vk::Format,
        final_layout: vk::ImageLayout,
    ) -> Result<Self, String> {
        Self::part(gpu, color, final_layout, Part::Whole)
    }

    /// `final_layout` counts for the last part.
    pub fn part(
        gpu: &Rc<Gpu>,
        color: vk::Format,
        final_layout: vk::ImageLayout,
        part: Part,
    ) -> Result<Self, String> {
        type Layout = vk::ImageLayout;
        type Load = vk::AttachmentLoadOp;
        let depth = Layout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL;
        let copied = Layout::TRANSFER_SRC_OPTIMAL;
        let [(load, start), (load_depth, start_depth)] = match part {
            Part::Rest => [(Load::LOAD, copied); 2],
            Part::Over(_) => [(Load::DONT_CARE, Layout::UNDEFINED), (Load::LOAD, depth)],
            _ => [(Load::CLEAR, Layout::UNDEFINED); 2],
        };
        let (final_layout, final_depth, store_depth) = match part {
            Part::First | Part::Over(true) => (
                Layout::TRANSFER_SRC_OPTIMAL,
                Layout::TRANSFER_SRC_OPTIMAL,
                vk::AttachmentStoreOp::STORE,
            ),
            _ => (final_layout, depth, vk::AttachmentStoreOp::DONT_CARE),
        };
        let store = vk::AttachmentStoreOp::STORE;
        let attachments = [
            described(color, (load, store), [start, final_layout]),
            described(
                gpu.depth_format,
                (load_depth, store_depth),
                [start_depth, final_depth],
            ),
        ];
        Self::make(gpu, &attachments)
    }

    /// For what is solid, with several colors at once that shaders read afterwards. The depth stays for
    /// [`Part::Over`].
    pub fn of_solids(gpu: &Rc<Gpu>, colors: [vk::Format; 3]) -> Result<Self, String> {
        type Layout = vk::ImageLayout;
        let anew = (vk::AttachmentLoadOp::CLEAR, vk::AttachmentStoreOp::STORE);
        let color = |format| {
            let layouts = [Layout::UNDEFINED, Layout::SHADER_READ_ONLY_OPTIMAL];
            described(format, anew, layouts)
        };
        let [a, b, c] = colors.map(color);
        let layouts = [Layout::UNDEFINED, Layout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL];
        Self::make(gpu, &[a, b, c, described(gpu.depth_format, anew, layouts)])
    }

    /// The last image is the depth, the others hold colors.
    fn make(gpu: &Rc<Gpu>, attachments: &[vk::AttachmentDescription]) -> Result<Self, String> {
        let depth = attachments.len() as u32 - 1;
        let color = |number| {
            vk::AttachmentReference::default()
                .attachment(number)
                .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
        };
        let colors: Vec<_> = (0..depth).map(color).collect();
        let depth = vk::AttachmentReference::default()
            .attachment(depth)
            .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
        let subpasses = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&colors)
            .depth_stencil_attachment(&depth)];

        let depth_stages = Stage::EARLY_FRAGMENT_TESTS | Stage::LATE_FRAGMENT_TESTS;
        let depth_access =
            Access::DEPTH_STENCIL_ATTACHMENT_READ | Access::DEPTH_STENCIL_ATTACHMENT_WRITE;
        let color_access = Access::COLOR_ATTACHMENT_READ | Access::COLOR_ATTACHMENT_WRITE;
        let dependencies = [
            // The frame before uses the same depth image and reads the same mirror, and a window
            // hands out its image only when colors are about to be written.
            vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(
                    Stage::FRAGMENT_SHADER | Stage::COLOR_ATTACHMENT_OUTPUT | depth_stages,
                )
                .src_access_mask(Access::DEPTH_STENCIL_ATTACHMENT_WRITE)
                .dst_stage_mask(Stage::COLOR_ATTACHMENT_OUTPUT | depth_stages)
                .dst_access_mask(color_access | depth_access),
            // The colors may be copied afterwards, or read as those of a mirror, and the depth too.
            vk::SubpassDependency::default()
                .src_subpass(0)
                .dst_subpass(vk::SUBPASS_EXTERNAL)
                .src_stage_mask(Stage::COLOR_ATTACHMENT_OUTPUT | Stage::LATE_FRAGMENT_TESTS)
                .src_access_mask(
                    Access::COLOR_ATTACHMENT_WRITE | Access::DEPTH_STENCIL_ATTACHMENT_WRITE,
                )
                .dst_stage_mask(Stage::TRANSFER | Stage::FRAGMENT_SHADER)
                .dst_access_mask(Access::TRANSFER_READ | Access::SHADER_READ),
        ];
        let info = vk::RenderPassCreateInfo::default()
            .attachments(attachments)
            .subpasses(&subpasses)
            .dependencies(&dependencies);
        // SAFETY: the formats are supported as attachments.
        let pass = unsafe { gpu.device.create_render_pass(&info, None) }
            .map_err(explain("preparing to draw"))?;
        Ok(Self {
            gpu: gpu.clone(),
            pass,
            format: attachments[0].format,
        })
    }

    /// Without colors. The depth is read by shaders afterwards.
    pub fn of_depth(
        gpu: &Rc<Gpu>,
        format: vk::Format,
        layout: vk::ImageLayout,
    ) -> Result<Self, String> {
        let attachments = [vk::AttachmentDescription::default()
            .format(format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .final_layout(layout)];
        let depth = vk::AttachmentReference::default()
            .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
        let subpasses = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .depth_stencil_attachment(&depth)];
        let stages = Stage::EARLY_FRAGMENT_TESTS | Stage::LATE_FRAGMENT_TESTS;
        let dependencies = [
            // The frame before still reads it.
            vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(Stage::FRAGMENT_SHADER | stages)
                .src_access_mask(Access::DEPTH_STENCIL_ATTACHMENT_WRITE)
                .dst_stage_mask(stages)
                .dst_access_mask(
                    Access::DEPTH_STENCIL_ATTACHMENT_READ | Access::DEPTH_STENCIL_ATTACHMENT_WRITE,
                ),
            vk::SubpassDependency::default()
                .src_subpass(0)
                .dst_subpass(vk::SUBPASS_EXTERNAL)
                .src_stage_mask(stages)
                .src_access_mask(Access::DEPTH_STENCIL_ATTACHMENT_WRITE)
                .dst_stage_mask(Stage::FRAGMENT_SHADER)
                .dst_access_mask(Access::SHADER_READ),
        ];
        let info = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpasses)
            .dependencies(&dependencies);
        // SAFETY: the format is supported as such an attachment.
        let pass = unsafe { gpu.device.create_render_pass(&info, None) }
            .map_err(explain("preparing shadows"))?;
        Ok(Self {
            gpu: gpu.clone(),
            pass,
            format,
        })
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        self.gpu.wait();
        // SAFETY: the card is idle.
        unsafe { self.gpu.device.destroy_render_pass(self.pass, None) };
    }
}

/// Images of one size with a common depth image. The images themselves belong to others.
pub struct Target {
    storage: Storage,
    pub pass: Rc<Pass>,
    pub size: [u32; 2],
    pub framebuffers: Vec<vk::Framebuffer>,
    pub depth: vk::Image,
    pub depth_view: vk::ImageView,
}

impl Target {
    pub fn new(
        pass: &Rc<Pass>,
        size: [u32; 2],
        format: vk::Format,
        images: &[vk::Image],
    ) -> Result<Self, String> {
        Self::with(pass, size, format, images, vk::ImageUsageFlags::empty())
    }

    /// `more` is what else its depth is for.
    pub fn with(
        pass: &Rc<Pass>,
        size: [u32; 2],
        format: vk::Format,
        images: &[vk::Image],
        more: vk::ImageUsageFlags,
    ) -> Result<Self, String> {
        let gpu = &pass.gpu;
        let mut target = Self {
            storage: Storage::new(gpu),
            pass: pass.clone(),
            size,
            framebuffers: Vec::new(),
            depth: vk::Image::null(),
            depth_view: vk::ImageView::null(),
        };
        let (image, depth) = target.storage.image(&ImageInfo {
            format: gpu.depth_format,
            size,
            levels: 1,
            sides: 1,
            kind: vk::ImageViewType::TYPE_2D,
            usage: vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | more,
            aspect: vk::ImageAspectFlags::DEPTH,
        })?;
        (target.depth, target.depth_view) = (image, depth);
        for image in images {
            let color = target
                .storage
                .view(*image, format, vk::ImageAspectFlags::COLOR)?;
            let attachments = [color, depth];
            let info = vk::FramebufferCreateInfo::default()
                .render_pass(pass.pass)
                .attachments(&attachments)
                .width(size[0])
                .height(size[1])
                .layers(1);
            // SAFETY: the views fit the pass and have this size.
            let framebuffer = unsafe { gpu.device.create_framebuffer(&info, None) }
                .map_err(explain("preparing to draw"))?;
            target.framebuffers.push(framebuffer);
        }
        Ok(target)
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        let gpu = &self.storage.gpu;
        gpu.wait();
        for framebuffer in &self.framebuffers {
            // SAFETY: the card is idle.
            unsafe { gpu.device.destroy_framebuffer(*framebuffer, None) };
        }
    }
}
