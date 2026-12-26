//! Shaders that draw nothing.

use std::rc::Rc;

use ash::{util::read_spv, vk};

use crate::gpu::{Gpu, explain};
use crate::scene::bytes_of;

/// Where all shaders look for the tables of the rays.
const SET: usize = 3;

pub struct Compute {
    gpu: Rc<Gpu>,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
}

impl Compute {
    /// `constants` is the size of those that [`Self::run`] gets. If the shader asks for rays, `tables` holds
    /// the layout of a set without anything and that of the tables of the rays. `what` is for messages.
    pub fn new(
        gpu: &Rc<Gpu>,
        code: &[u8],
        constants: usize,
        tables: Option<[vk::DescriptorSetLayout; 2]>,
        what: &str,
    ) -> Result<Self, String> {
        let failed = explain(what);
        // If anything below fails, dropping this frees what is there already.
        let mut result = Self {
            gpu: gpu.clone(),
            layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
        };
        let code = read_spv(&mut std::io::Cursor::new(code))
            .map_err(|error| format!("a shader is damaged: {error}"))?;
        let constants = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .size(constants as u32)];
        let layouts = tables.map(|[empty, tables]| {
            let mut layouts = [empty; SET + 1];
            layouts[SET] = tables;
            layouts
        });
        let layout = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(layouts.as_ref().map_or(&[], |layouts| &layouts[..]))
            .push_constant_ranges(&constants);
        let shader = vk::ShaderModuleCreateInfo::default().code(&code);
        let device = &gpu.device;
        // SAFETY: the code was made by a compiler and is part of the program, and the layouts are its own.
        unsafe {
            result.layout = device
                .create_pipeline_layout(&layout, None)
                .map_err(&failed)?;
            let shader = device
                .create_shader_module(&shader, None)
                .map_err(&failed)?;
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(shader)
                .name(c"main");
            let info = vk::ComputePipelineCreateInfo::default()
                .stage(stage)
                .layout(result.layout);
            let made = device.create_compute_pipelines(vk::PipelineCache::null(), &[info], None);
            device.destroy_shader_module(shader, None);
            result.pipeline = made.map_err(|(_, result)| failed(result))?[0];
        }
        Ok(result)
    }

    /// Adds the commands that run so many groups. `set` holds the tables of the rays, if it needs them.
    ///
    /// # Safety
    /// Commands must be recorded, `constants` must be those of the shader, and all that it reads and writes
    /// must be ready for it.
    pub unsafe fn run<T: Copy>(
        &self,
        commands: vk::CommandBuffer,
        set: Option<vk::DescriptorSet>,
        constants: &T,
        groups: u32,
    ) {
        let device = &self.gpu.device;
        let kind = vk::PipelineBindPoint::COMPUTE;
        let stage = vk::ShaderStageFlags::COMPUTE;
        let constants = bytes_of(std::slice::from_ref(constants));
        // SAFETY: see above.
        unsafe {
            device.cmd_bind_pipeline(commands, kind, self.pipeline);
            if let Some(set) = set {
                let sets = [set];
                device.cmd_bind_descriptor_sets(
                    commands,
                    kind,
                    self.layout,
                    SET as u32,
                    &sets,
                    &[],
                );
            }
            device.cmd_push_constants(commands, self.layout, stage, 0, constants);
            device.cmd_dispatch(commands, groups, 1, 1);
        }
    }
}

impl Drop for Compute {
    fn drop(&mut self) {
        self.gpu.wait();
        // SAFETY: the card is idle; null handles are ignored.
        unsafe {
            self.gpu.device.destroy_pipeline(self.pipeline, None);
            self.gpu.device.destroy_pipeline_layout(self.layout, None);
        }
    }
}
