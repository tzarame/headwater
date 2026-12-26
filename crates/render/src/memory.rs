//! Buffers, images and the way data gets into them.

use std::rc::Rc;

use ash::vk;

use crate::gpu::{Gpu, explain};

/// Images and buffers share blocks of this size: devices allow only a few thousand blocks.
const BLOCK: u64 = 64 << 20;
/// Data waiting to be copied to the card while a map is loaded. A larger single piece gets a larger
/// buffer.
pub const STAGING: u64 = 32 << 20;

fn memory_type(gpu: &Gpu, allowed: u32, wanted: vk::MemoryPropertyFlags) -> Result<u32, String> {
    let types = gpu.memory.memory_types_as_slice();
    let found = (0..).zip(types).find(|(number, kind)| {
        allowed & (1_u32 << number) != 0 && kind.property_flags.contains(wanted)
    });
    let (number, _) = found.ok_or("the graphics card has no suitable memory")?;
    Ok(number)
}

fn allocate(gpu: &Gpu, size: u64, kind: u32) -> Result<vk::DeviceMemory, String> {
    let mut info = vk::MemoryAllocateInfo::default()
        .allocation_size(size)
        .memory_type_index(kind);
    let mut flags =
        vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
    if gpu.rays.is_ok() {
        info = info.push_next(&mut flags);
    }
    // SAFETY: the type comes from this device.
    unsafe { gpu.device.allocate_memory(&info, None) }
        .map_err(explain(&format!("taking {} KiB", size / 1024)))
}

/// What a buffer is for. If the device has rays, they also read vertices, indices and places.
fn wider(gpu: &Gpu, usage: vk::BufferUsageFlags) -> vk::BufferUsageFlags {
    type Usage = vk::BufferUsageFlags;
    if gpu.rays.is_err() {
        usage
    } else if usage.intersects(Usage::VERTEX_BUFFER | Usage::INDEX_BUFFER) {
        usage
            | Usage::STORAGE_BUFFER
            | Usage::SHADER_DEVICE_ADDRESS
            | Usage::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR
    } else {
        usage | Usage::SHADER_DEVICE_ADDRESS
    }
}

struct Block {
    memory: vk::DeviceMemory,
    kind: u32,
    size: u64,
    used: u64,
}

/// Images and buffers in the memory of the card that live and die together.
pub struct Storage {
    pub gpu: Rc<Gpu>,
    blocks: Vec<Block>,
    images: Vec<vk::Image>,
    views: Vec<vk::ImageView>,
    buffers: Vec<vk::Buffer>,
}

pub struct ImageInfo {
    pub format: vk::Format,
    pub size: [u32; 2],
    pub levels: u32,
    /// 6 for a cube, or how many pictures follow each other.
    pub sides: u32,
    pub kind: vk::ImageViewType,
    pub usage: vk::ImageUsageFlags,
    pub aspect: vk::ImageAspectFlags,
}

impl Storage {
    pub fn new(gpu: &Rc<Gpu>) -> Self {
        Self {
            gpu: gpu.clone(),
            blocks: Vec::new(),
            images: Vec::new(),
            views: Vec::new(),
            buffers: Vec::new(),
        }
    }

    fn place(&mut self, needed: vk::MemoryRequirements) -> Result<(vk::DeviceMemory, u64), String> {
        let wanted = vk::MemoryPropertyFlags::DEVICE_LOCAL;
        let kind = memory_type(&self.gpu, needed.memory_type_bits, wanted)?;
        // Buffers and images may not share a page, so every place starts on a new one.
        let alignment = needed.alignment.max(self.gpu.page);
        for block in &mut self.blocks {
            let start = block.used.next_multiple_of(alignment);
            if block.kind == kind && start + needed.size <= block.size {
                block.used = start + needed.size;
                return Ok((block.memory, start));
            }
        }
        // A block for a single large thing is no larger than needed. Neither is the first one: many
        // storages, such as those of mirrors, never hold anything else.
        let size = if self.blocks.is_empty() || needed.size > BLOCK / 4 {
            needed.size
        } else {
            BLOCK
        };
        let memory = allocate(&self.gpu, size, kind)?;
        self.blocks.push(Block {
            memory,
            kind,
            size,
            used: needed.size,
        });
        Ok((memory, 0))
    }

    pub fn image(&mut self, info: &ImageInfo) -> Result<(vk::Image, vk::ImageView), String> {
        let gpu = self.gpu.clone();
        let [width, height] = info.size;
        let flags = match info.kind {
            vk::ImageViewType::CUBE => vk::ImageCreateFlags::CUBE_COMPATIBLE,
            _ => vk::ImageCreateFlags::empty(),
        };
        let create = vk::ImageCreateInfo::default()
            .flags(flags)
            .image_type(vk::ImageType::TYPE_2D)
            .format(info.format)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(info.levels)
            .array_layers(info.sides)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(info.usage);
        // SAFETY: the size and the format were checked against what the device can do.
        let image = unsafe { gpu.device.create_image(&create, None) }
            .map_err(explain("making an image"))?;
        self.images.push(image);
        // SAFETY: the image is new and has no memory yet.
        unsafe {
            let (memory, offset) = self.place(gpu.device.get_image_memory_requirements(image))?;
            gpu.device
                .bind_image_memory(image, memory, offset)
                .map_err(explain("placing an image"))?;
        }
        let view = self.view_as(info.kind, image, info.format, info.aspect)?;
        Ok((image, view))
    }

    /// The view is destroyed with the rest, the image only if it came from [`Self::image`].
    pub fn view(
        &mut self,
        image: vk::Image,
        format: vk::Format,
        aspect: vk::ImageAspectFlags,
    ) -> Result<vk::ImageView, String> {
        self.view_as(vk::ImageViewType::TYPE_2D, image, format, aspect)
    }

    fn view_as(
        &mut self,
        kind: vk::ImageViewType,
        image: vk::Image,
        format: vk::Format,
        aspect: vk::ImageAspectFlags,
    ) -> Result<vk::ImageView, String> {
        let create = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(kind)
            .format(format)
            .subresource_range(whole(aspect));
        // SAFETY: the image is alive and has this format.
        let view = unsafe { self.gpu.device.create_image_view(&create, None) }
            .map_err(explain("making an image view"))?;
        self.views.push(view);
        Ok(view)
    }

    pub fn buffer(&mut self, size: u64, usage: vk::BufferUsageFlags) -> Result<vk::Buffer, String> {
        let gpu = self.gpu.clone();
        let create = vk::BufferCreateInfo::default()
            .size(size)
            .usage(wider(&gpu, usage));
        // SAFETY: the size is not zero, callers see to that.
        let buffer = unsafe { gpu.device.create_buffer(&create, None) }
            .map_err(explain("making a buffer"))?;
        self.buffers.push(buffer);
        // SAFETY: the buffer is new and has no memory yet.
        unsafe {
            let (memory, offset) = self.place(gpu.device.get_buffer_memory_requirements(buffer))?;
            gpu.device
                .bind_buffer_memory(buffer, memory, offset)
                .map_err(explain("placing a buffer"))?;
        }
        Ok(buffer)
    }
}

impl Drop for Storage {
    fn drop(&mut self) {
        self.gpu.wait();
        let device = &self.gpu.device;
        // SAFETY: the card is idle, and nobody else destroys these.
        unsafe {
            for view in &self.views {
                device.destroy_image_view(*view, None);
            }
            for image in &self.images {
                device.destroy_image(*image, None);
            }
            for buffer in &self.buffers {
                device.destroy_buffer(*buffer, None);
            }
            for block in &self.blocks {
                device.free_memory(block.memory, None);
            }
        }
    }
}

pub fn whole(aspect: vk::ImageAspectFlags) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(aspect)
        .level_count(vk::REMAINING_MIP_LEVELS)
        .layer_count(vk::REMAINING_ARRAY_LAYERS)
}

/// A buffer that both the program and the card can use.
pub struct SharedBuffer {
    gpu: Rc<Gpu>,
    pub buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    size: usize,
}

impl SharedBuffer {
    pub fn new(gpu: &Rc<Gpu>, size: u64, usage: vk::BufferUsageFlags) -> Result<Self, String> {
        Self::with(gpu, size, usage, None)
    }

    /// One that only the card uses, with memory of its own: [`Self::bytes`] fails.
    pub fn on_card(gpu: &Rc<Gpu>, size: u64, usage: vk::BufferUsageFlags) -> Result<Self, String> {
        Self::with(
            gpu,
            size,
            usage,
            Some(vk::MemoryPropertyFlags::DEVICE_LOCAL),
        )
    }

    fn with(
        gpu: &Rc<Gpu>,
        size: u64,
        usage: vk::BufferUsageFlags,
        own: Option<vk::MemoryPropertyFlags>,
    ) -> Result<Self, String> {
        let create = vk::BufferCreateInfo::default()
            .size(size)
            .usage(wider(gpu, usage));
        let mut result = Self {
            gpu: gpu.clone(),
            buffer: vk::Buffer::null(),
            memory: vk::DeviceMemory::null(),
            size: usize::try_from(size).map_err(|_| "a buffer is too large")?,
        };
        let device = &gpu.device;
        // SAFETY: the buffer is new; if anything fails, `result` cleans up.
        unsafe {
            result.buffer = device
                .create_buffer(&create, None)
                .map_err(explain("making a buffer"))?;
            let needed = device.get_buffer_memory_requirements(result.buffer);
            let wanted = own.unwrap_or(
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            );
            let find = |wanted| memory_type(gpu, needed.memory_type_bits, wanted);
            // What the card writes is read here, and that takes a hundred times longer without a cache.
            let is_read = usage.contains(vk::BufferUsageFlags::TRANSFER_DST);
            let cached = is_read.then(|| find(wanted | vk::MemoryPropertyFlags::HOST_CACHED).ok());
            let kind = cached.flatten().map_or_else(|| find(wanted), Ok)?;
            result.memory = allocate(gpu, needed.size, kind)?;
            device
                .bind_buffer_memory(result.buffer, result.memory, 0)
                .map_err(explain("placing a buffer"))?;
        }
        Ok(result)
    }

    /// The card must not use the buffer meanwhile.
    pub fn bytes<T>(&mut self, work: impl FnOnce(&mut [u8]) -> T) -> Result<T, String> {
        let device = &self.gpu.device;
        // SAFETY: the memory holds at least `size` bytes, is not mapped elsewhere, and any bytes
        // are valid `u8`.
        unsafe {
            let flags = vk::MemoryMapFlags::empty();
            let start = device
                .map_memory(self.memory, 0, vk::WHOLE_SIZE, flags)
                .map_err(explain("reaching the memory of the graphics card"))?;
            let result = work(std::slice::from_raw_parts_mut(start.cast(), self.size));
            device.unmap_memory(self.memory);
            Ok(result)
        }
    }
}

impl Drop for SharedBuffer {
    fn drop(&mut self) {
        self.gpu.wait();
        // SAFETY: the card is idle; null handles are ignored.
        unsafe {
            self.gpu.device.destroy_buffer(self.buffer, None);
            self.gpu.device.free_memory(self.memory, None);
        }
    }
}

/// Commands for the card and a way to wait for them.
pub struct Commands {
    gpu: Rc<Gpu>,
    pool: vk::CommandPool,
    pub buffer: vk::CommandBuffer,
    pub fence: vk::Fence,
}

impl Commands {
    pub fn new(gpu: &Rc<Gpu>) -> Result<Self, String> {
        let failed = explain("preparing commands");
        let mut result = Self {
            gpu: gpu.clone(),
            pool: vk::CommandPool::null(),
            buffer: vk::CommandBuffer::null(),
            fence: vk::Fence::null(),
        };
        let device = &gpu.device;
        // SAFETY: if anything fails, `result` cleans up.
        unsafe {
            let pool = vk::CommandPoolCreateInfo::default().queue_family_index(gpu.family);
            result.pool = device.create_command_pool(&pool, None).map_err(&failed)?;
            let buffer = vk::CommandBufferAllocateInfo::default()
                .command_pool(result.pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            result.buffer = device.allocate_command_buffers(&buffer).map_err(&failed)?[0];
            // As if commands had just been finished, so that the first wait does not hang.
            let fence = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
            result.fence = device.create_fence(&fence, None).map_err(&failed)?;
        }
        Ok(result)
    }

    /// Waits for the commands given last.
    pub fn wait(&self) -> Result<(), String> {
        // SAFETY: the fence is alive.
        unsafe {
            let device = &self.gpu.device;
            device.wait_for_fences(&[self.fence], true, u64::MAX)
        }
        .map_err(explain("waiting for the graphics card"))
    }

    /// Starts new commands. The ones given last must be finished.
    pub fn begin(&self) -> Result<vk::CommandBuffer, String> {
        let info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        let device = &self.gpu.device;
        // SAFETY: the card does not use the pool any more.
        unsafe {
            device
                .reset_command_pool(self.pool, vk::CommandPoolResetFlags::empty())
                .and_then(|()| device.begin_command_buffer(self.buffer, &info))
        }
        .map_err(explain("starting commands"))?;
        Ok(self.buffer)
    }

    /// Hands the commands over. `after` must be signaled before anything begins, or a [`Clock`] would count
    /// how long the card waits for the window. `signals` is signaled at the end.
    ///
    /// [`Clock`]: crate::clock::Clock
    pub fn submit(&self, after: &[vk::Semaphore], signals: &[vk::Semaphore]) -> Result<(), String> {
        let device = &self.gpu.device;
        let buffers = [self.buffer];
        let stages = [vk::PipelineStageFlags::ALL_COMMANDS];
        let info = vk::SubmitInfo::default()
            .command_buffers(&buffers)
            .wait_semaphores(after)
            .wait_dst_stage_mask(&stages[..after.len()])
            .signal_semaphores(signals);
        // SAFETY: the buffer is recorded and not in use; the fence is reset only right before it
        // is used, so nobody waits for it in vain.
        unsafe {
            device
                .end_command_buffer(self.buffer)
                .and_then(|()| device.reset_fences(&[self.fence]))
                .and_then(|()| device.queue_submit(self.gpu.queue, &[info], self.fence))
        }
        .map_err(explain("drawing"))
    }
}

impl Drop for Commands {
    fn drop(&mut self) {
        self.gpu.wait();
        // SAFETY: the card is idle; null handles are ignored.
        unsafe {
            self.gpu.device.destroy_fence(self.fence, None);
            self.gpu.device.destroy_command_pool(self.pool, None);
        }
    }
}

/// What a table has in one binding: its number, what is there and how many, and who reads it.
pub type Binding = (u32, vk::DescriptorType, u32, vk::ShaderStageFlags);

/// Tables that tell shaders where their data are, all with the same bindings.
pub struct Tables {
    gpu: Rc<Gpu>,
    pub layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    pub sets: Vec<vk::DescriptorSet>,
}

impl Tables {
    /// The bindings must be those of the shaders. `count` may be 0. `what` is for messages.
    pub fn new(
        gpu: &Rc<Gpu>,
        bindings: &[Binding],
        count: usize,
        what: &str,
    ) -> Result<Self, String> {
        let failed = explain(what);
        let device = &gpu.device;
        let mut tables = Self {
            gpu: gpu.clone(),
            layout: vk::DescriptorSetLayout::null(),
            pool: vk::DescriptorPool::null(),
            sets: Vec::new(),
        };
        let own = bindings.iter().map(|&(number, kind, size, stages)| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(number)
                .descriptor_type(kind)
                .descriptor_count(size)
                .stage_flags(stages)
        });
        let own: Vec<_> = own.collect();
        let info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&own);
        // SAFETY: see above; if anything fails, `tables` cleans up.
        tables.layout =
            unsafe { device.create_descriptor_set_layout(&info, None) }.map_err(&failed)?;
        if count == 0 {
            return Ok(tables);
        }
        let sizes = bindings.iter().map(|&(_, kind, size, _)| {
            vk::DescriptorPoolSize::default()
                .ty(kind)
                .descriptor_count(size * count as u32)
        });
        let sizes: Vec<_> = sizes.collect();
        let info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(count as u32)
            .pool_sizes(&sizes);
        // SAFETY: no size is zero.
        tables.pool = unsafe { device.create_descriptor_pool(&info, None) }.map_err(&failed)?;
        let layouts = vec![tables.layout; count];
        let info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(tables.pool)
            .set_layouts(&layouts);
        // SAFETY: the pool has room for exactly these.
        tables.sets = unsafe { device.allocate_descriptor_sets(&info) }.map_err(&failed)?;
        Ok(tables)
    }
}

impl Drop for Tables {
    fn drop(&mut self) {
        self.gpu.wait();
        // SAFETY: the card is idle; null handles are ignored.
        unsafe {
            let device = &self.gpu.device;
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_descriptor_set_layout(self.layout, None);
        }
    }
}

/// Copies data into images and buffers of a [`Storage`], many pieces at once.
pub struct Upload {
    gpu: Rc<Gpu>,
    commands: Commands,
    staging: SharedBuffer,
    used: u64,
}

impl Upload {
    /// `room` is for the data that wait to be copied. If more come, it works in several steps.
    pub fn new(gpu: &Rc<Gpu>, room: u64) -> Result<Self, String> {
        let commands = Commands::new(gpu)?;
        commands.begin()?;
        Ok(Self {
            gpu: gpu.clone(),
            commands,
            staging: SharedBuffer::new(gpu, room, vk::BufferUsageFlags::TRANSFER_SRC)?,
            used: 0,
        })
    }

    fn flush(&mut self) -> Result<(), String> {
        self.commands.submit(&[], &[])?;
        self.commands.wait()?;
        self.commands.begin()?;
        self.used = 0;
        Ok(())
    }

    /// Puts data into the staging buffer and returns its place there.
    fn stage(&mut self, data: &[u8]) -> Result<u64, String> {
        let size = data.len() as u64;
        // The largest block of a compressed texture.
        let mut start = self.used.next_multiple_of(16);
        if start + size > self.staging.size as u64 {
            self.flush()?;
            start = 0;
            if size > self.staging.size as u64 {
                let usage = vk::BufferUsageFlags::TRANSFER_SRC;
                self.staging = SharedBuffer::new(&self.gpu, size, usage)?;
            }
        }
        let at = start as usize;
        self.staging
            .bytes(|bytes| bytes[at..at + data.len()].copy_from_slice(data))?;
        self.used = start + size;
        Ok(start)
    }

    /// Puts data into a buffer, from this place on.
    pub fn buffer(&mut self, target: vk::Buffer, start: u64, data: &[u8]) -> Result<(), String> {
        let mut done = start;
        for part in data.chunks(STAGING as usize) {
            let copy = vk::BufferCopy::default()
                .src_offset(self.stage(part)?)
                .dst_offset(done)
                .size(part.len() as u64);
            // SAFETY: both ranges lie inside their buffers.
            unsafe {
                let (device, buffer) = (&self.gpu.device, self.commands.buffer);
                device.cmd_copy_buffer(buffer, self.staging.buffer, target, &[copy]);
            }
            done += part.len() as u64;
        }
        Ok(())
    }

    /// Fills every level of a new image and makes it ready for shaders. The sides of a cube follow
    /// each other in the data of each level.
    pub fn image<D: AsRef<[u8]>>(
        &mut self,
        target: vk::Image,
        sides: u32,
        levels: impl Iterator<Item = Result<([u32; 2], D), String>>,
    ) -> Result<(), String> {
        self.open(target, vk::ImageLayout::UNDEFINED);
        for (number, level) in (0..).zip(levels) {
            let (size, data) = level?;
            self.part(target, (number, sides), [0; 2], size, data.as_ref())?;
        }
        self.close(target);
        Ok(())
    }

    /// Replaces parts of an image that shaders use: the upper left corner, the size and the data.
    pub fn areas<D: AsRef<[u8]>>(
        &mut self,
        target: vk::Image,
        areas: impl Iterator<Item = ([u32; 2], [u32; 2], D)>,
    ) -> Result<(), String> {
        self.open(target, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
        for (corner, size, data) in areas {
            self.part(target, (0, 1), corner, size, data.as_ref())?;
        }
        self.close(target);
        Ok(())
    }

    fn part(
        &mut self,
        target: vk::Image,
        (level, sides): (u32, u32),
        corner: [u32; 2],
        [width, height]: [u32; 2],
        data: &[u8],
    ) -> Result<(), String> {
        let [x, y] = corner.map(|side| side as i32);
        let copy = vk::BufferImageCopy::default()
            .buffer_offset(self.stage(data)?)
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: level,
                base_array_layer: 0,
                layer_count: sides,
            })
            .image_offset(vk::Offset3D { x, y, z: 0 })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            });
        // SAFETY: the part lies in the level, and exactly this much data was staged for it.
        unsafe {
            self.gpu.device.cmd_copy_buffer_to_image(
                self.commands.buffer,
                self.staging.buffer,
                target,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[copy],
            );
        }
        Ok(())
    }

    /// Makes an image ready to be written. The card must not be reading it.
    fn open(&self, target: vk::Image, from: vk::ImageLayout) {
        let barrier = vk::ImageMemoryBarrier::default()
            .old_layout(from)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
        let start = vk::PipelineStageFlags::TOP_OF_PIPE;
        self.barrier(target, barrier, start, vk::PipelineStageFlags::TRANSFER);
    }

    /// Makes it ready for shaders.
    fn close(&self, target: vk::Image) {
        let barrier = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        let shaders = vk::PipelineStageFlags::FRAGMENT_SHADER;
        self.barrier(target, barrier, vk::PipelineStageFlags::TRANSFER, shaders);
    }

    fn barrier(
        &self,
        target: vk::Image,
        barrier: vk::ImageMemoryBarrier,
        from: vk::PipelineStageFlags,
        to: vk::PipelineStageFlags,
    ) {
        let barrier = barrier
            .image(target)
            .subresource_range(whole(vk::ImageAspectFlags::COLOR))
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
        let flags = vk::DependencyFlags::empty();
        // SAFETY: the image is alive and the commands are being recorded.
        unsafe {
            let (device, buffer) = (&self.gpu.device, self.commands.buffer);
            device.cmd_pipeline_barrier(buffer, from, to, flags, &[], &[], &[barrier]);
        }
    }

    /// Waits until everything has arrived. After that no other commands have to care about it.
    pub fn finish(self) -> Result<(), String> {
        let barrier = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(
                vk::AccessFlags::VERTEX_ATTRIBUTE_READ
                    | vk::AccessFlags::INDEX_READ
                    | vk::AccessFlags::SHADER_READ,
            );
        // SAFETY: the commands are being recorded.
        unsafe {
            self.gpu.device.cmd_pipeline_barrier(
                self.commands.buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::VERTEX_INPUT | vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
        }
        self.commands.submit(&[], &[])?;
        self.commands.wait()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;

    #[test]
    fn a_single_small_image_takes_little_memory_and_many_share_a_block() {
        let gpu = Rc::new(Gpu::open(Options::default(), None).unwrap());
        let mut storage = Storage::new(&gpu);
        let info = ImageInfo {
            format: vk::Format::R8G8B8A8_UNORM,
            size: [64, 64],
            levels: 1,
            sides: 1,
            kind: vk::ImageViewType::TYPE_2D,
            usage: vk::ImageUsageFlags::SAMPLED,
            aspect: vk::ImageAspectFlags::COLOR,
        };
        storage.image(&info).unwrap();
        assert!(storage.blocks[0].size < 1 << 20);
        for _ in 0..20 {
            storage.image(&info).unwrap();
        }
        assert_eq!((storage.blocks.len(), storage.blocks[1].size), (2, BLOCK));
    }
}
