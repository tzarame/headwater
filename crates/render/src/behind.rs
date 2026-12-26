//! What lies behind the water of a picture: a copy of its colors and of its depth from the moment
//! before water is drawn. So waves can bend what is seen through them.

use std::rc::Rc;

use ash::vk;

use crate::gpu::Gpu;
use crate::memory::{Commands, ImageInfo, Storage, whole};
use crate::target::{Part, Pass};

pub struct Behind {
    gpu: Rc<Gpu>,
    pub size: [u32; 2],
    /// First the colors, then the depth, both ready for shaders except while they are copied.
    images: [vk::Image; 2],
    pub views: [vk::ImageView; 2],
    /// What is drawn before the copy, and what after it.
    pub passes: [Pass; 2],
    _storage: Storage,
}

const ASPECTS: [vk::ImageAspectFlags; 2] =
    [vk::ImageAspectFlags::COLOR, vk::ImageAspectFlags::DEPTH];

impl Behind {
    /// For pictures of this format and size.
    pub fn new(gpu: &Rc<Gpu>, format: vk::Format, size: [u32; 2]) -> Result<Self, String> {
        let mut storage = Storage::new(gpu);
        let mut make = |format, aspect| {
            storage.image(&ImageInfo {
                format,
                size,
                levels: 1,
                sides: 1,
                kind: vk::ImageViewType::TYPE_2D,
                usage: vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
                aspect,
            })
        };
        let (colors, color_view) = make(format, ASPECTS[0])?;
        let (depth, depth_view) = make(gpu.depth_format, ASPECTS[1])?;
        let layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        let pass = |part| Pass::part(gpu, format, layout, part);
        let behind = Self {
            gpu: gpu.clone(),
            size,
            images: [colors, depth],
            views: [color_view, depth_view],
            passes: [pass(Part::First)?, pass(Part::Rest)?],
            _storage: storage,
        };
        // Water can be drawn before the first copy, for example in the room of the 3D sky.
        let commands = Commands::new(gpu)?;
        let buffer = commands.begin()?;
        let ready = [0, 1].map(|n| behind.turn(n, [vk::ImageLayout::UNDEFINED, layout]));
        let (start, end) = (
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
        );
        let none = vk::DependencyFlags::empty();
        // SAFETY: the commands are being recorded, and the images are new.
        unsafe {
            gpu.device
                .cmd_pipeline_barrier(buffer, start, end, none, &[], &[], &ready);
        }
        commands.submit(&[], &[])?;
        commands.wait()?;
        Ok(behind)
    }

    /// Makes one of the images ready for something else.
    fn turn(&self, n: usize, [old, new]: [vk::ImageLayout; 2]) -> vk::ImageMemoryBarrier<'static> {
        vk::ImageMemoryBarrier::default()
            .image(self.images[n])
            .subresource_range(whole(ASPECTS[n]))
            .old_layout(old)
            .new_layout(new)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
    }

    /// Copies the colors and the depth of a picture that was left ready for it. After that it can be
    /// drawn on.
    ///
    /// # Safety
    /// Commands must be recorded, outside of any picture.
    pub unsafe fn copy(&self, commands: vk::CommandBuffer, from: [vk::Image; 2]) {
        type Stage = vk::PipelineStageFlags;
        type Layout = vk::ImageLayout;
        let device = &self.gpu.device;
        let before = Layout::SHADER_READ_ONLY_OPTIMAL;
        let written = vk::AccessFlags::TRANSFER_WRITE;
        let open = [0, 1].map(|n| {
            self.turn(n, [before, Layout::TRANSFER_DST_OPTIMAL])
                .dst_access_mask(written)
        });
        let layouts = [
            Layout::TRANSFER_DST_OPTIMAL,
            Layout::SHADER_READ_ONLY_OPTIMAL,
        ];
        let close = [0, 1].map(|n| {
            self.turn(n, layouts)
                .src_access_mask(written)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)
        });
        let [width, height] = self.size;
        // SAFETY: both images have the size and the format of what is copied into them.
        unsafe {
            let none = vk::DependencyFlags::empty();
            // The frame before may still read them.
            let (start, end) = (Stage::FRAGMENT_SHADER, Stage::TRANSFER);
            device.cmd_pipeline_barrier(commands, start, end, none, &[], &[], &open);
            for n in 0..2 {
                let layers = vk::ImageSubresourceLayers::default()
                    .aspect_mask(ASPECTS[n])
                    .layer_count(1);
                let area = vk::ImageCopy::default()
                    .src_subresource(layers)
                    .dst_subresource(layers)
                    .extent(vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    });
                device.cmd_copy_image(
                    commands,
                    from[n],
                    Layout::TRANSFER_SRC_OPTIMAL,
                    self.images[n],
                    Layout::TRANSFER_DST_OPTIMAL,
                    &[area],
                );
            }
            let start = Stage::TRANSFER;
            let end = Stage::FRAGMENT_SHADER
                | Stage::COLOR_ATTACHMENT_OUTPUT
                | Stage::EARLY_FRAGMENT_TESTS;
            device.cmd_pipeline_barrier(commands, start, end, none, &[], &[], &close);
        }
    }
}
