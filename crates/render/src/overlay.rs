//! Draws numbers, signs and pictures over the map, and the map itself if it needs a finish. What they
//! are, others decide.

use std::mem::offset_of;
use std::rc::Rc;

use ash::{util::read_spv, vk};
use headwater_world::films::Blend;
use headwater_world::overlay::{Corner, Image, MOST_PICTURES, Overlay, Sheet};

use crate::color::UNPACKED;
use crate::gpu::{Gpu, explain};
use crate::memory::{ImageInfo, SharedBuffer, Storage, Tables, Upload};
use crate::scene::{bytes_of, put, room_for};
use crate::target::Pass;

const SHADERS: [&[u8]; 4] = [
    include_bytes!("../shaders/overlay.vert.spv"),
    include_bytes!("../shaders/overlay.frag.spv"),
    include_bytes!("../shaders/picture.frag.spv"),
    include_bytes!("../shaders/blend.frag.spv"),
];
// Numbers of the pipelines.
const SIGNS: usize = 0;
const PICTURES: usize = 1;
const BLEND: usize = 2;
// Numbers of the textures: the sheet, the map before it is finished, the second picture that is mixed with it,
// then the pictures.
const SHEET: usize = 0;
const RAW: usize = 1;
const SECOND: usize = 2;
const FIRST: usize = 3;
const TEXTURES: usize = FIRST + MOST_PICTURES;
/// Corners of a picture.
const SIX: u32 = 6;
/// More corners get another buffer.
const FEW: usize = 6 * 256;

/// Must match `overlay.vert`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Sizes {
    picture: [f32; 2],
    sheet: [f32; 2],
}

/// Must match `blend.frag`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Mix {
    modes: [u32; 2],
    share: f32,
    has_second: u32,
}

pub struct Painter {
    gpu: Rc<Gpu>,
    /// By the numbers above.
    tables: Tables,
    layout: vk::PipelineLayout,
    shaders: Vec<vk::ShaderModule>,
    pipelines: Vec<vk::Pipeline>,
    sampler: vk::Sampler,
    sheet: Option<(Rc<Sheet>, Storage)>,
    pictures: [Option<(Rc<Image>, Storage)>; MOST_PICTURES],
    /// For each frame that is prepared or drawn, and how many corners it has room for.
    corners: Vec<(SharedBuffer, usize)>,
    /// What [`Self::prepare`] was told last. The corners of the map are the first ones, then come
    /// those of the pictures and so many others.
    frame: usize,
    count: u32,
    /// For each picture, after how many of these it is drawn.
    breaks: Vec<u32>,
}

/// Two triangles.
fn rectangle([x, y, width, height]: [f32; 4], color: [f32; 4]) -> [Corner; SIX as usize] {
    let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    [0, 1, 2, 0, 2, 3].map(|n| Corner {
        place: [x + width * corners[n][0], y + height * corners[n][1]],
        on_sheet: corners[n],
        color,
    })
}

impl Painter {
    pub fn new(gpu: &Rc<Gpu>, pass: &Pass, frames: usize) -> Result<Self, String> {
        // If anything below fails, dropping this frees what is there already.
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let bindings = [(0, kind, 1, vk::ShaderStageFlags::FRAGMENT)];
        let mut painter = Self {
            gpu: gpu.clone(),
            tables: Tables::new(gpu, &bindings, TEXTURES, "preparing the screen")?,
            layout: vk::PipelineLayout::null(),
            shaders: Vec::new(),
            pipelines: Vec::new(),
            sampler: vk::Sampler::null(),
            sheet: None,
            pictures: [const { None }; MOST_PICTURES],
            corners: Vec::new(),
            frame: 0,
            count: 0,
            breaks: Vec::new(),
        };
        for _ in 0..frames {
            painter.corners.push(room_for::<Corner>(gpu, FEW)?);
        }
        painter
            .make(pass)
            .map_err(explain("preparing the screen"))?;
        Ok(painter)
    }

    fn make(&mut self, pass: &Pass) -> Result<(), vk::Result> {
        let device = &self.gpu.device;
        // The other one is for the second picture.
        let layouts = [self.tables.layout; 2];
        let sampler = vk::SamplerCreateInfo::default()
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR);
        let constants = [
            vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::VERTEX)
                .size(size_of::<Sizes>() as u32),
            vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
                .offset(size_of::<Sizes>() as u32)
                .size(size_of::<Mix>() as u32),
        ];
        // SAFETY: everything asked for is what the shaders have and what every device can do.
        unsafe {
            self.sampler = device.create_sampler(&sampler, None)?;
            let info = vk::PipelineLayoutCreateInfo::default()
                .set_layouts(&layouts)
                .push_constant_ranges(&constants);
            self.layout = device.create_pipeline_layout(&info, None)?;
            for code in SHADERS {
                let code = read_spv(&mut std::io::Cursor::new(code)).expect("a compiler made it");
                let info = vk::ShaderModuleCreateInfo::default().code(&code);
                self.shaders.push(device.create_shader_module(&info, None)?);
            }
        }
        let stage = |stage, shader| {
            vk::PipelineShaderStageCreateInfo::default()
                .stage(stage)
                .module(shader)
                .name(c"main")
        };
        let stages = [self.shaders[1], self.shaders[2], self.shaders[3]].map(|colors| {
            [
                stage(vk::ShaderStageFlags::VERTEX, self.shaders[0]),
                stage(vk::ShaderStageFlags::FRAGMENT, colors),
            ]
        });
        let bindings =
            [vk::VertexInputBindingDescription::default().stride(size_of::<Corner>() as u32)];
        let pair = vk::Format::R32G32_SFLOAT;
        let attributes = [
            (offset_of!(Corner, place), pair),
            (offset_of!(Corner, on_sheet), pair),
            (offset_of!(Corner, color), vk::Format::R32G32B32A32_SFLOAT),
        ];
        let attribute = |(location, (offset, format)): (u32, (usize, vk::Format))| {
            vk::VertexInputAttributeDescription::default()
                .location(location)
                .format(format)
                .offset(offset as u32)
        };
        let attributes: Vec<_> = (0..).zip(attributes).map(attribute).collect();
        let input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attributes);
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
        // Alpha stays at 1: the picture itself is never transparent.
        let colors =
            vk::ColorComponentFlags::R | vk::ColorComponentFlags::G | vk::ColorComponentFlags::B;
        let blend = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(colors)
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::ONE)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend);
        for stages in &stages {
            let info = vk::GraphicsPipelineCreateInfo::default()
                .stages(stages)
                .vertex_input_state(&input)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .dynamic_state(&dynamic)
                .rasterization_state(&raster)
                .multisample_state(&samples)
                .depth_stencil_state(&depth)
                .color_blend_state(&blend)
                .layout(self.layout)
                .render_pass(pass.pass);
            let cache = vk::PipelineCache::null();
            // SAFETY: all parts are alive and match the shaders.
            let made = unsafe { device.create_graphics_pipelines(cache, &[info], None) };
            self.pipelines.push(made.map_err(|(_, result)| result)?[0]);
        }
        Ok(())
    }

    /// Takes over what lies over the next frame, which the card must not be drawing now. `power` is
    /// that of `Finish`.
    pub fn prepare(&mut self, frame: usize, overlay: &Overlay, power: f32) -> Result<(), String> {
        self.frame = frame;
        // The map fills everything, whatever its size.
        let mut corners = rectangle([0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, power]).to_vec();
        self.breaks.clear();
        for (number, picture) in overlay.pictures.iter().take(MOST_PICTURES).enumerate() {
            let is_same = |(own, _): &(Rc<Image>, Storage)| Rc::ptr_eq(own, &picture.image);
            if !self.pictures[number].as_ref().is_some_and(is_same) {
                self.pictures[number] = None;
                let image = &picture.image;
                let storage = self.load(FIRST + number, UNPACKED, image.size, &image.pixels)?;
                self.pictures[number] = Some((image.clone(), storage));
            }
            let shade = picture.shade;
            corners.extend(rectangle(picture.area, [shade, shade, shade, 1.0]));
            self.breaks.push(picture.after as u32);
        }
        self.count = 0;
        if !overlay.corners.is_empty() && !overlay.sheet.cover.is_empty() {
            let is_same = |(own, _): &(Rc<Sheet>, Storage)| Rc::ptr_eq(own, &overlay.sheet);
            if !self.sheet.as_ref().is_some_and(is_same) {
                self.sheet = None;
                let (format, sheet) = (vk::Format::R8_UNORM, &overlay.sheet);
                let storage = self.load(SHEET, format, sheet.size, &sheet.cover)?;
                self.sheet = Some((sheet.clone(), storage));
            }
            corners.extend(&overlay.corners);
            self.count = overlay.corners.len() as u32;
        }
        put(&self.gpu, &mut self.corners[frame], &corners)
    }

    /// Brings a texture to the card.
    fn load(
        &self,
        number: usize,
        format: vk::Format,
        size: [u32; 2],
        data: &[u8],
    ) -> Result<Storage, String> {
        let largest = self.gpu.max_side;
        let pixel = if format == UNPACKED { 4 } else { 1 };
        let is_whole = data.len() as u64 == u64::from(size[0]) * u64::from(size[1]) * pixel;
        if !is_whole || size.iter().any(|side| !(1..=largest).contains(side)) {
            return Err(format!("the screen needs a texture of {size:?}"));
        }
        let mut storage = Storage::new(&self.gpu);
        let (image, view) = storage.image(&ImageInfo {
            format,
            size,
            levels: 1,
            sides: 1,
            kind: vk::ImageViewType::TYPE_2D,
            usage: vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
            aspect: vk::ImageAspectFlags::COLOR,
        })?;
        let mut upload = Upload::new(&self.gpu, data.len() as u64 + 64)?;
        upload.image(image, 1, [Ok((size, data))].into_iter())?;
        upload.finish()?;
        self.show(number, view);
        Ok(storage)
    }

    /// Where the map is before it is finished.
    pub fn finish(&self, raw: vk::ImageView) {
        self.show(RAW, raw);
    }

    /// Where the second picture is.
    pub fn mix_with(&self, second: vk::ImageView) {
        self.show(SECOND, second);
    }

    fn show(&self, number: usize, view: vk::ImageView) {
        // Other frames may still show the old one.
        self.gpu.wait();
        let info = [vk::DescriptorImageInfo::default()
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image_view(view)
            .sampler(self.sampler)];
        let write = vk::WriteDescriptorSet::default()
            .dst_set(self.tables.sets[number])
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&info);
        // SAFETY: the card is idle, and the image lives as long as it is shown.
        unsafe { self.gpu.device.update_descriptor_sets(&[write], &[]) };
    }

    /// `has_raw`: the map is where [`Self::finish`] was told, and comes first, mixed like this.
    ///
    /// # Safety
    /// Must be inside of a render pass like the one of [`Self::new`], with a picture of this size
    /// and its viewport.
    pub unsafe fn draw(
        &self,
        commands: vk::CommandBuffer,
        picture: [u32; 2],
        has_raw: bool,
        blend: Option<Blend>,
    ) {
        let first = SIX * (1 + self.breaks.len() as u32);
        let sheet = self.sheet.as_ref().map_or([1; 2], |(sheet, _)| sheet.size);
        // Pipeline, texture, sizes and corners.
        let mut parts = Vec::new();
        if has_raw {
            let pipeline = blend.map_or(PICTURES, |_| BLEND);
            parts.push((pipeline, RAW, [[1; 2]; 2], 0..SIX));
        }
        let mut done = 0;
        for (number, after) in self.breaks.iter().enumerate() {
            let after = (*after).clamp(done, self.count);
            parts.push((SIGNS, SHEET, [picture, sheet], first + done..first + after));
            let own = SIX * (1 + number as u32);
            parts.push((PICTURES, FIRST + number, [picture, [1; 2]], own..own + SIX));
            done = after;
        }
        parts.push((
            SIGNS,
            SHEET,
            [picture, sheet],
            first + done..first + self.count,
        ));
        let device = &self.gpu.device;
        let graphics = vk::PipelineBindPoint::GRAPHICS;
        let vertex = vk::ShaderStageFlags::VERTEX;
        // SAFETY: see above; the buffer has room for all corners.
        unsafe {
            let buffer = self.corners[self.frame].0.buffer;
            device.cmd_bind_vertex_buffers(commands, 0, &[buffer], &[0]);
            if let Some(blend) = blend {
                let Blend {
                    modes,
                    share,
                    has_second,
                } = blend;
                let (colors, start) = (vk::ShaderStageFlags::FRAGMENT, size_of::<Sizes>() as u32);
                let mix = [Mix {
                    modes,
                    share,
                    has_second: has_second.into(),
                }];
                // The shader wants one in any case.
                let second = [self.tables.sets[if has_second { SECOND } else { RAW }]];
                let layout = self.layout;
                device.cmd_bind_descriptor_sets(commands, graphics, layout, 1, &second, &[]);
                device.cmd_push_constants(commands, self.layout, colors, start, bytes_of(&mix));
            }
            for (pipeline, texture, sizes, corners) in parts {
                if corners.is_empty() {
                    continue;
                }
                let [picture, sheet] = sizes.map(|size| size.map(|side| 1.0 / side as f32));
                let sizes = [Sizes { picture, sheet }];
                let (layout, sets) = (self.layout, [self.tables.sets[texture]]);
                device.cmd_bind_pipeline(commands, graphics, self.pipelines[pipeline]);
                device.cmd_bind_descriptor_sets(commands, graphics, layout, 0, &sets, &[]);
                device.cmd_push_constants(commands, layout, vertex, 0, bytes_of(&sizes));
                device.cmd_draw(commands, corners.len() as u32, 1, corners.start, 0);
            }
        }
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        self.gpu.wait();
        let device = &self.gpu.device;
        // SAFETY: the card is idle; null handles are ignored.
        unsafe {
            for pipeline in &self.pipelines {
                device.destroy_pipeline(*pipeline, None);
            }
            for shader in &self.shaders {
                device.destroy_shader_module(*shader, None);
            }
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_sampler(self.sampler, None);
        }
    }
}
