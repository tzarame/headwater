//! What rays bring to a picture, smoothed. Everything solid is drawn into three pictures at once: its
//! colors, the light that comes back from it, and how much of it is in the shade. One ray for each
//! pixel leaves grain in the last two. They are smoothed while all three become one.

use std::rc::Rc;

use ash::{util::read_spv, vk};

use crate::gpu::{Gpu, explain};
use crate::memory::{ImageInfo, Storage, Tables};
use crate::mirror::Mirror;
use crate::scene::bytes_of;
use crate::target::{Part, Pass};

const SHADERS: [&[u8]; 2] = [
    include_bytes!("../shaders/soft.vert.spv"),
    include_bytes!("../shaders/soft.frag.spv"),
];
/// Light has no upper end. Every device can draw into it and read it.
const LIGHT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
/// In the picture of the shade: nothing is darker, and it is farther than all that is there.
pub const CLEAR_SHADE: [f32; 4] = [1.0, 0.0, 0.0, 1e6];

/// The pass for everything solid, in a picture of this format.
pub fn solids(gpu: &Rc<Gpu>, format: vk::Format) -> Result<Pass, String> {
    Pass::of_solids(gpu, [format, LIGHT, LIGHT])
}

pub struct Soft {
    gpu: Rc<Gpu>,
    pub size: [u32; 2],
    /// For everything solid.
    pub solids: Pass,
    pub framebuffer: vk::Framebuffer,
    /// For what lies over that. The second one leaves the picture ready to be copied.
    pub over: [Pass; 2],
    tables: Tables,
    sampler: vk::Sampler,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    _storage: Storage,
}

impl Soft {
    /// `raw` is where all of it comes together. Its depth is used from the beginning.
    pub fn new(gpu: &Rc<Gpu>, raw: &Mirror) -> Result<Self, String> {
        let format = raw.target.pass.format;
        let size = raw.target.size;
        let mut storage = Storage::new(gpu);
        let mut views = Vec::new();
        for format in [format, LIGHT, LIGHT] {
            let (_, view) = storage.image(&ImageInfo {
                format,
                size,
                levels: 1,
                sides: 1,
                kind: vk::ImageViewType::TYPE_2D,
                usage: vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
                aspect: vk::ImageAspectFlags::COLOR,
            })?;
            views.push(view);
        }
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let bindings = [0, 1, 2].map(|n| (n, kind, 1, vk::ShaderStageFlags::FRAGMENT));
        let shown = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        let over = |is_copied| Pass::part(gpu, format, shown, Part::Over(is_copied));
        // If anything below fails, dropping this frees what is there already.
        let mut soft = Self {
            gpu: gpu.clone(),
            size,
            solids: solids(gpu, format)?,
            framebuffer: vk::Framebuffer::null(),
            over: [over(false)?, over(true)?],
            tables: Tables::new(gpu, &bindings, 1, "preparing to smooth")?,
            sampler: vk::Sampler::null(),
            layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
            _storage: storage,
        };
        soft.make(&views, raw)
            .map_err(explain("preparing to smooth"))?;
        Ok(soft)
    }

    fn make(&mut self, views: &[vk::ImageView], raw: &Mirror) -> Result<(), vk::Result> {
        let device = &self.gpu.device;
        let attachments = [views, &[raw.target.depth_view]].concat();
        let framebuffer = vk::FramebufferCreateInfo::default()
            .render_pass(self.solids.pass)
            .attachments(&attachments)
            .width(self.size[0])
            .height(self.size[1])
            .layers(1);
        let layouts = [self.tables.layout];
        let constants = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            .size(size_of::<u32>() as u32)];
        let layout = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&layouts)
            .push_constant_ranges(&constants);
        // SAFETY: the views fit the pass, and the bindings are those of the shader.
        unsafe {
            self.framebuffer = device.create_framebuffer(&framebuffer, None)?;
            // The shader reads whole pixels.
            self.sampler = device.create_sampler(&vk::SamplerCreateInfo::default(), None)?;
            self.layout = device.create_pipeline_layout(&layout, None)?;
            let image = |view: &vk::ImageView| {
                vk::DescriptorImageInfo::default()
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .image_view(*view)
                    .sampler(self.sampler)
            };
            let images: Vec<_> = views.iter().map(image).collect();
            let write = vk::WriteDescriptorSet::default()
                .dst_set(self.tables.sets[0])
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&images);
            device.update_descriptor_sets(&[write], &[]);
            let mut shaders = Vec::new();
            for code in SHADERS {
                let code = read_spv(&mut std::io::Cursor::new(code)).expect("a compiler made it");
                let info = vk::ShaderModuleCreateInfo::default().code(&code);
                shaders.push(device.create_shader_module(&info, None)?);
            }
            let made = self.make_pipeline([shaders[0], shaders[1]]);
            for shader in shaders {
                device.destroy_shader_module(shader, None);
            }
            self.pipeline = made?;
        }
        Ok(())
    }

    fn make_pipeline(&self, shaders: [vk::ShaderModule; 2]) -> Result<vk::Pipeline, vk::Result> {
        let kinds = [vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT];
        let stages = [0, 1].map(|n| {
            vk::PipelineShaderStageCreateInfo::default()
                .stage(kinds[n])
                .module(shaders[n])
                .name(c"main")
        });
        let input = vk::PipelineVertexInputStateCreateInfo::default();
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&states);
        let raster = vk::PipelineRasterizationStateCreateInfo::default().line_width(1.0);
        let samples = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default();
        let blend = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .dynamic_state(&dynamic)
            .rasterization_state(&raster)
            .multisample_state(&samples)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .layout(self.layout)
            .render_pass(self.over[0].pass);
        let cache = vk::PipelineCache::null();
        // SAFETY: all parts are alive and match the shaders.
        let made = unsafe {
            let device = &self.gpu.device;
            device.create_graphics_pipelines(cache, &[info], None)
        };
        made.map(|pipelines| pipelines[0])
            .map_err(|(_, result)| result)
    }

    /// Puts the three pictures together, over the whole of the one that is being drawn. `has_shade`:
    /// rays look for shadows.
    ///
    /// # Safety
    /// Must be inside of one of the passes [`Self::over`], after everything solid was drawn.
    pub unsafe fn draw(&self, commands: vk::CommandBuffer, has_shade: bool) {
        let device = &self.gpu.device;
        let graphics = vk::PipelineBindPoint::GRAPHICS;
        let sets = [self.tables.sets[0]];
        let constants = [u32::from(has_shade)];
        let stage = vk::ShaderStageFlags::FRAGMENT;
        // SAFETY: see above.
        unsafe {
            device.cmd_bind_pipeline(commands, graphics, self.pipeline);
            device.cmd_bind_descriptor_sets(commands, graphics, self.layout, 0, &sets, &[]);
            device.cmd_push_constants(commands, self.layout, stage, 0, bytes_of(&constants));
            device.cmd_draw(commands, 3, 1, 0, 0);
        }
    }
}

impl Drop for Soft {
    fn drop(&mut self) {
        self.gpu.wait();
        let device = &self.gpu.device;
        // SAFETY: the card is idle; null handles are ignored.
        unsafe {
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_sampler(self.sampler, None);
            device.destroy_framebuffer(self.framebuffer, None);
        }
    }
}
