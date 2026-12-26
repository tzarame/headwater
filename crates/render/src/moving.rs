//! Models that follow bones: their vertices, and the matrices that they get anew for each frame.

use std::mem::offset_of;
use std::rc::Rc;

use ash::vk;
use headwater_world::Matrix;
use headwater_world::props::{MovingVertex, Props};

use crate::gpu::Gpu;
use crate::memory::{SharedBuffer, Tables};

pub const SHADER: &[u8] = include_bytes!("../shaders/moving.vert.spv");

/// Must match `moving.vert`. Files of models have no more, and every device takes a block of this
/// size.
const MAX_BONES: usize = 256;
const BLOCK: usize = MAX_BONES * size_of::<Matrix>();
const _: () = assert!(BLOCK <= 16_384);
const KIND: vk::DescriptorType = vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC;

/// A vertex the way the shader takes it.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// For the base texture and for the second one.
    pub uvs: [[f32; 2]; 2],
    pub tangent: [f32; 4],
    pub shares: [f32; 3],
    /// Three numbers of one byte each, and that of the matrix for the eyes.
    pub bones: u32,
}

impl From<&MovingVertex> for Vertex {
    fn from(vertex: &MovingVertex) -> Self {
        let [a, b, c] = vertex.binding.bones;
        Self {
            position: vertex.position,
            normal: vertex.normal,
            uvs: [vertex.uv, vertex.second_uv],
            tangent: vertex.tangent,
            shares: vertex.binding.shares,
            bones: u32::from_ne_bytes([a, b, c, vertex.eyes]),
        }
    }
}

/// Places of the numbers that `moving.vert` takes from its vertices, in order, except for `bones`.
pub const FIELDS: [(usize, usize); 5] = [
    (offset_of!(Vertex, position), 3),
    (offset_of!(Vertex, normal), 3),
    (offset_of!(Vertex, uvs), 4),
    (offset_of!(Vertex, tangent), 4),
    (offset_of!(Vertex, shares), 3),
];

/// The matrices of all models that move, once for each frame that is being prepared or drawn.
pub struct Moving {
    gpu: Rc<Gpu>,
    pub tables: Tables,
    /// With the size of each buffer in bytes.
    frames: Vec<(SharedBuffer, usize, vk::DescriptorSet)>,
    /// What [`Self::prepare`] was told last: the frame, and where the matrices of each model start
    /// in its buffer.
    frame: usize,
    starts: Vec<u32>,
}

impl Moving {
    /// `None` if nothing in the map can ever move.
    pub fn new(gpu: &Rc<Gpu>, props: &Props, frames: usize) -> Result<Option<Self>, String> {
        if props.moving_vertices.is_empty() {
            return Ok(None);
        }
        let bindings = [(0, KIND, 1, vk::ShaderStageFlags::VERTEX)];
        let tables = Tables::new(gpu, &bindings, frames, "preparing models that move")?;
        let sets = tables.sets.clone();
        let mut result = Self {
            gpu: gpu.clone(),
            tables,
            frames: Vec::new(),
            starts: Vec::new(),
            frame: 0,
        };
        for set in sets {
            let buffer = result.buffer_for(BLOCK, set)?;
            result.frames.push((buffer, BLOCK, set));
        }
        Ok(Some(result))
    }

    /// A buffer of this size, which the set shows to the shader from now on.
    fn buffer_for(&self, size: usize, set: vk::DescriptorSet) -> Result<SharedBuffer, String> {
        let usage = vk::BufferUsageFlags::UNIFORM_BUFFER;
        let buffer = SharedBuffer::new(&self.gpu, size as u64, usage)?;
        let info = [vk::DescriptorBufferInfo::default()
            .buffer(buffer.buffer)
            .range(BLOCK as u64)];
        let write = vk::WriteDescriptorSet::default()
            .dst_set(set)
            .descriptor_type(KIND)
            .buffer_info(&info);
        // SAFETY: the card does not use the set now, and the buffer is alive as long as the set.
        unsafe { self.gpu.device.update_descriptor_sets(&[write], &[]) };
        Ok(buffer)
    }

    /// Stores the matrices of these models for one frame, which the card must not be drawing now.
    pub fn prepare(&mut self, frame: usize, poses: &[&[Matrix]]) -> Result<(), String> {
        self.frame = frame;
        self.starts.clear();
        let mut size = 0;
        for pose in poses {
            assert!(pose.len() <= MAX_BONES, "checked while the file is read");
            let start = u32::try_from(size).map_err(|_| "too many models move")?;
            self.starts.push(start);
            size = (size + size_of_val(*pose)).next_multiple_of(self.gpu.uniform_alignment);
        }
        let Some(last) = self.starts.last() else {
            return Ok(());
        };
        // The shader may always see a whole block.
        let size = *last as usize + BLOCK;
        let (_, room, set) = self.frames[frame];
        if room < size {
            // Twice as much, or it would be too small again soon.
            let buffer = self.buffer_for(size * 2, set)?;
            self.frames[frame] = (buffer, size * 2, set);
        }
        let (buffer, ..) = &mut self.frames[frame];
        buffer.bytes(|bytes| {
            for (start, pose) in self.starts.iter().zip(poses) {
                let numbers = pose.iter().flatten().flatten();
                let (places, _) = bytes[*start as usize..].as_chunks_mut::<4>();
                for (place, number) in places.iter_mut().zip(numbers) {
                    *place = number.to_ne_bytes();
                }
            }
        })
    }

    /// The matrices of a model for the shader, by its number in [`Self::prepare`].
    pub fn pose(&self, number: usize) -> (vk::DescriptorSet, u32) {
        (self.frames[self.frame].2, self.starts[number])
    }

    /// The same for shaders that read them by their address.
    pub fn address(&self, number: usize) -> u64 {
        let (buffer, ..) = &self.frames[self.frame];
        self.gpu.address(buffer.buffer) + u64::from(self.starts[number])
    }
}
