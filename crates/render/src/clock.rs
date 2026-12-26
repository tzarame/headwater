//! How long the card works on a picture.

use std::cell::Cell;
use std::rc::Rc;

use ash::vk;

use crate::gpu::Gpu;

/// Tells when the card begins and ends some commands.
pub struct Clock {
    gpu: Rc<Gpu>,
    pool: vk::QueryPool,
    /// The length of its steps in nanoseconds, and in how many bits it counts them.
    counts: (f32, u32),
    /// Both ends are written once the card has finished, and nobody has read them.
    is_set: Cell<bool>,
}

impl Clock {
    /// `None` if the card has no clock.
    pub fn new(gpu: &Rc<Gpu>) -> Option<Self> {
        let counts = gpu.clock?;
        let info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(2);
        // SAFETY: the card has a clock.
        let pool = unsafe { gpu.device.create_query_pool(&info, None) }.ok()?;
        Some(Self {
            gpu: gpu.clone(),
            pool,
            counts,
            is_set: Cell::new(false),
        })
    }

    /// Begins when the card has finished everything that it was given before, or the time would hold a part
    /// of the picture before.
    ///
    /// # Safety
    /// The commands must be outside of a pass, and the last ones with this clock finished.
    pub unsafe fn start(&self, commands: vk::CommandBuffer) {
        let end = vk::PipelineStageFlags::BOTTOM_OF_PIPE;
        // SAFETY: see above.
        unsafe {
            let device = &self.gpu.device;
            device.cmd_reset_query_pool(commands, self.pool, 0, 2);
            device.cmd_write_timestamp(commands, end, self.pool, 0);
        }
    }

    /// # Safety
    /// Must come after [`Self::start`] in the same commands.
    pub unsafe fn stop(&self, commands: vk::CommandBuffer) {
        let end = vk::PipelineStageFlags::BOTTOM_OF_PIPE;
        // SAFETY: see above.
        unsafe {
            let device = &self.gpu.device;
            device.cmd_write_timestamp(commands, end, self.pool, 1);
        }
        self.is_set.set(true);
    }

    /// The time between both in milliseconds, once for each time that they were set. The card must have
    /// finished the commands.
    pub fn read(&self) -> Option<f32> {
        if !self.is_set.replace(false) {
            return None;
        }
        let mut times = [0_u64; 2];
        let flags = vk::QueryResultFlags::TYPE_64;
        // SAFETY: both were written.
        unsafe {
            let device = &self.gpu.device;
            device.get_query_pool_results(self.pool, 0, &mut times, flags)
        }
        .ok()?;
        let (step, bits) = self.counts;
        // It begins again at 0 when its bits are full.
        let unused = 64 - bits;
        let steps = times[1].wrapping_sub(times[0]) << unused >> unused;
        Some(steps as f32 * step / 1e6)
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        self.gpu.wait();
        // SAFETY: the card is idle.
        unsafe { self.gpu.device.destroy_query_pool(self.pool, None) };
    }
}
