//! How much of each lamp has reached each sample of the light that a map has baked. The card finds that out
//! with rays, once for a map, and then `map.frag` shows the shadows of lamps as they are now.

use std::rc::Rc;

use ash::vk;
use headwater_world::direct::{Direct, Luxel, MOST_LAMPS};
use headwater_world::lighting::Lamp;

use crate::compute::Compute;
use crate::gpu::Gpu;
use crate::memory::{Storage, Upload};
use crate::scene::bytes_of;

const SHADER: &[u8] = include_bytes!("../shaders/reach.rays.comp.spv");
/// `local_size_x` there.
const AT_ONCE: u32 = 64;
/// Every device takes so many groups in one command.
const MOST_GROUPS: u32 = 65535;

/// Must match `reach.comp`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Reach {
    first: u32,
    count: u32,
    width: u32,
}

/// Its numbers must match `NUMBERS_OF_LUXEL` in `reach.comp`.
const _: () = assert!(size_of::<Luxel>() == 4 * 12);
/// A lamp of a wall: its place, its kind and its number. Must match `NUMBERS_OF_WALL` in `tree.glsl`.
type WallLamp = [f32; 5];
const _: () = assert!(size_of::<[WallLamp; MOST_LAMPS]>() == 4 * 20);

pub struct Walls {
    gpu: Rc<Gpu>,
    _storage: Storage,
    /// Samples, lamps of the walls, and how much of these reached the samples.
    pub buffers: [vk::Buffer; 3],
    count: u32,
    width: u32,
    reach: Compute,
    pub is_measured: bool,
}

impl Walls {
    /// `None` if no lamp shines on any wall. `lamps` are all of the map, `size` is that of the picture with
    /// the baked light, and the layouts are an empty one and that of the tables of the rays.
    pub fn new(
        gpu: &Rc<Gpu>,
        direct: &Direct,
        lamps: &[Lamp],
        size: [usize; 2],
        tables: [vk::DescriptorSetLayout; 2],
    ) -> Result<Option<Self>, String> {
        if direct.luxels.is_empty() {
            return Ok(None);
        }
        // The number of a wall shares its place with another one.
        if direct.lamps.len() >= 1 << 24 {
            return Err("too many walls have lamps".into());
        }
        let of_wall = |own: &[Option<usize>; MOST_LAMPS]| {
            own.map(|number| -> WallLamp {
                number.map_or([-1.0; 5], |number| {
                    let ([x, y, z], kind) = (lamps[number].place, lamps[number].kind);
                    [x, y, z, kind, number as f32]
                })
            })
        };
        let walls: Vec<_> = direct.lamps.iter().map(of_wall).collect();
        let parts = [bytes_of(&direct.luxels), bytes_of(&walls)];
        // Two numbers for each sample.
        let results = 8 * (size[0] * size[1]) as u64;
        let mut storage = Storage::new(gpu);
        let usage = vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST;
        let buffers = [
            storage.buffer(parts[0].len() as u64, usage)?,
            storage.buffer(parts[1].len() as u64, usage)?,
            storage.buffer(results, usage)?,
        ];
        let mut upload = Upload::new(gpu, 1 << 20)?;
        for (buffer, part) in buffers.iter().zip(parts) {
            upload.buffer(*buffer, 0, part)?;
        }
        upload.finish()?;
        let what = "preparing lamps on walls";
        Ok(Some(Self {
            gpu: gpu.clone(),
            _storage: storage,
            buffers,
            count: direct.luxels.len() as u32,
            width: size[0] as u32,
            reach: Compute::new(gpu, SHADER, size_of::<Reach>(), Some(tables), what)?,
            is_measured: false,
        }))
    }

    /// Adds the commands that find out what has reached the samples. `set` holds the tables of the rays with
    /// all that stands still.
    ///
    /// # Safety
    /// Commands must be recorded, and the set and its tree must be ready for this shader.
    pub unsafe fn measure(&mut self, commands: vk::CommandBuffer, set: vk::DescriptorSet) {
        type Stage = vk::PipelineStageFlags;
        type Access = vk::AccessFlags;
        let device = &self.gpu.device;
        let wait = |[from, to]: [Stage; 2], [written, used]: [Access; 2]| {
            let barrier = vk::MemoryBarrier::default()
                .src_access_mask(written)
                .dst_access_mask(used);
            let none = vk::DependencyFlags::empty();
            // SAFETY: the caller sees to it that commands are recorded.
            unsafe { device.cmd_pipeline_barrier(commands, from, to, none, &[barrier], &[], &[]) };
        };
        // SAFETY: the buffers are alive and large enough, the rest is up to the caller.
        unsafe {
            device.cmd_fill_buffer(commands, self.buffers[2], 0, vk::WHOLE_SIZE, 0);
            wait(
                [Stage::TRANSFER, Stage::COMPUTE_SHADER],
                [Access::TRANSFER_WRITE, Access::SHADER_WRITE],
            );
            for first in (0..self.count).step_by((MOST_GROUPS * AT_ONCE) as usize) {
                let count = (self.count - first).min(MOST_GROUPS * AT_ONCE);
                let reach = Reach {
                    first,
                    count,
                    width: self.width,
                };
                let groups = count.div_ceil(AT_ONCE);
                self.reach.run(commands, Some(set), &reach, groups);
            }
            wait(
                [Stage::COMPUTE_SHADER, Stage::FRAGMENT_SHADER],
                [Access::SHADER_WRITE, Access::SHADER_READ],
            );
        }
        self.is_measured = true;
    }
}
