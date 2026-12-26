//! What everything that is seen from one place shares: the camera, the fog and what shiny things
//! reflect.

use std::rc::Rc;

use ash::vk;
use glam::{Mat4, Vec3};
use headwater_world::air::Haze;
use headwater_world::decisions::GLARE_COLOR;
use headwater_world::figures::{Beam, Glare, Shine};

use crate::camera;
use crate::color;
use crate::gpu::Gpu;
use crate::memory::{Binding, SharedBuffer, Tables};

const KIND: vk::DescriptorType = vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC;

/// Parts of a picture that are seen from different places: the flat sky, the room of the 3D sky
/// and the map, then the same three as water mirrors them, then the hands of the player, the map as a
/// lamp sees it that casts shadows, and last the first three for a camera of the map.
pub const PARTS: usize = 11;

/// Number of the binding for the mirror, after the camera and the cube.
pub const MIRROR: u32 = 2;
/// The same for the picture that a beam throws, and for its shadows.
const SPOT: u32 = 3;
const SHADOW: u32 = 4;
/// The same for the colors behind the water, and their depth.
pub const BEHIND: [u32; 2] = [5, 6];
/// All bindings after that of the camera hold an image. So many are there, the cube among them.
const IMAGES: u32 = 6;

/// Must match the block `Part` in `draw.glsl`.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Part {
    view: [f32; 16],
    eyes: [f32; 4],
    fog: [f32; 4],
    fog_range: [f32; 4],
    mirror: [f32; 4],
    glare: [f32; 4],
    glare_color: [f32; 4],
    waves: [f32; 4],
    beam_view: [f32; 16],
    beam: [f32; 4],
    beam_color: [f32; 4],
    beam_fall: [f32; 4],
    shines: [[[f32; 4]; 3]; SHINES],
}

/// So many lamps that move light a picture. No map has more that shine at the same time.
const SHINES: usize = 4;

/// `fog` and `fog_range` of a [`Part`].
pub fn fog_of(fog: Haze) -> ([f32; 4], [f32; 4]) {
    let [r, g, b] = fog.color;
    // An end before the start makes a wall of fog.
    let way = (fog.end - fog.start).max(0.01);
    let is_radial = f32::from(u8::from(fog.is_radial));
    ([r, g, b, fog.most], [fog.start, 1.0 / way, is_radial, 0.0])
}
/// An image, how it is read, and what it is for.
pub struct Shown(pub vk::ImageView, pub vk::Sampler, pub vk::ImageLayout);

impl Part {
    /// `matrix` turns points into places in the picture, `eyes` are in the same space, and `scale`
    /// tells how many units of the map one unit there is.
    pub fn new(matrix: Mat4, eyes: Vec3, scale: f32, fog: Option<Haze>) -> Self {
        let mut part = Self {
            view: matrix.to_cols_array(),
            eyes: eyes.extend(scale).into(),
            fog: [0.0; 4],
            fog_range: [0.0; 4],
            mirror: [0.0; 4],
            glare: [0.0; 4],
            glare_color: [0.0; 4],
            waves: [0.0; 4],
            beam_view: [0.0; 16],
            beam: [0.0; 4],
            beam_color: [0.0; 4],
            beam_fall: [0.0; 4],
            shines: [[[0.0; 4]; 3]; SHINES],
        };
        if let Some(fog) = fog {
            (part.fog, part.fog_range) = fog_of(fog);
        }
        part
    }

    /// The same for a picture of this size where water at a height shows its mirror.
    pub fn with_mirror(self, [width, height]: [u32; 2], water: Option<f32>) -> Self {
        let size = [width, height].map(|side| 1.0 / side as f32);
        let water = water.map_or([0.0; 2], |water| [water, 1.0]);
        let mirror = [size[0], size[1], water[0], water[1]];
        Self { mirror, ..self }
    }

    /// The same so many seconds after the start. `has_behind`: what lies behind the water is there.
    pub fn with_waves(self, seconds: f32, has_behind: bool) -> Self {
        let waves = [seconds, camera::near(), f32::from(has_behind), 0.0];
        Self { waves, ..self }
    }

    /// The same in the light of a shot.
    pub fn with_glare(self, glare: Option<Glare>) -> Self {
        let Some(glare) = glare else {
            return self;
        };
        let strength = glare.strength;
        let [r, g, b] = color::factor(GLARE_COLOR);
        Self {
            glare: glare.place.extend(glare.radius).into(),
            glare_color: [r * strength, g * strength, b * strength, 0.0],
            ..self
        }
    }

    /// The same in the light of lamps that move.
    pub fn with_shines(mut self, shines: &[Shine]) -> Self {
        for (own, shine) in self.shines.iter_mut().zip(shines) {
            let [r, g, b] = color::factor(shine.color).map(|part| part * shine.strength);
            let [map, models] = shine.lights.map(u8::from);
            // Nothing is narrower than that for one that shines to all sides.
            let (toward, wide) = shine.cone.map_or((Vec3::ZERO, -2.0), |(toward, wide)| {
                (toward, wide.min(180.0).to_radians().cos())
            });
            *own = [
                shine.place.extend(shine.reach).into(),
                [r, g, b, f32::from(map + 2 * models)],
                toward.extend(wide).into(),
            ];
        }
        self
    }

    /// The same in the light of a beam. `side` is that of its shadows in pixels, 0 without them.
    pub fn with_beam(self, beam: Option<&Beam>, side: u32) -> Self {
        let Some(beam) = beam else {
            return self;
        };
        let [r, g, b] = beam.color;
        let pixel = if side > 0 { 1.0 / side as f32 } else { 0.0 };
        let wide = 2.0 * (beam.field.to_radians() / 2.0).tan();
        Self {
            beam_view: camera::beam(beam).to_cols_array(),
            beam: beam.from.position.extend(beam.reach).into(),
            beam_color: [r, g, b, pixel],
            beam_fall: [1.0 / beam.full, 1.0 / beam.ends, beam.grazes, wide * pixel],
            ..self
        }
    }
}

pub struct Around {
    gpu: Rc<Gpu>,
    /// First that of things which reflect nothing, then one for each cube.
    pub tables: Tables,
    /// All parts of all frames that are prepared or drawn.
    buffer: SharedBuffer,
    step: usize,
}

impl Around {
    /// `cubes` are images with six sides, the first of them for what reflects nothing. `nothing` is
    /// any other image, which stands for the mirror until there is one. `spot` is what a beam throws.
    pub fn new(
        gpu: &Rc<Gpu>,
        cubes: &[vk::ImageView],
        nothing: vk::ImageView,
        sampler: vk::Sampler,
        [spot, shadow]: [Shown; 2],
        frames: usize,
    ) -> Result<Self, String> {
        let step = size_of::<Part>().next_multiple_of(gpu.uniform_alignment);
        let size = (step * PARTS * frames) as u64;
        let image = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let colors = vk::ShaderStageFlags::FRAGMENT;
        // All after the first hold an image.
        let bindings: [Binding; IMAGES as usize + 1] = std::array::from_fn(|number| match number {
            0 => (0, KIND, 1, vk::ShaderStageFlags::VERTEX | colors),
            _ => (number as u32, image, 1, colors),
        });
        let result = Self {
            gpu: gpu.clone(),
            tables: Tables::new(gpu, &bindings, cubes.len(), "preparing the camera")?,
            buffer: SharedBuffer::new(gpu, size, vk::BufferUsageFlags::UNIFORM_BUFFER)?,
            step,
        };
        let device = &gpu.device;
        let parts = [vk::DescriptorBufferInfo::default()
            .buffer(result.buffer.buffer)
            .range(size_of::<Part>() as u64)];
        let [spot, shadow] = [spot, shadow].map(|Shown(view, sampler, layout)| {
            [vk::DescriptorImageInfo::default()
                .image_layout(layout)
                .image_view(view)
                .sampler(sampler)]
        });
        for (set, cube) in result.tables.sets.iter().zip(cubes) {
            let cube = [vk::DescriptorImageInfo::default()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(*cube)
                .sampler(sampler)];
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(*set)
                    .descriptor_type(KIND)
                    .buffer_info(&parts),
                vk::WriteDescriptorSet::default()
                    .dst_set(*set)
                    .dst_binding(1)
                    .descriptor_type(image)
                    .image_info(&cube),
                vk::WriteDescriptorSet::default()
                    .dst_set(*set)
                    .dst_binding(SPOT)
                    .descriptor_type(image)
                    .image_info(&spot),
                vk::WriteDescriptorSet::default()
                    .dst_set(*set)
                    .dst_binding(SHADOW)
                    .descriptor_type(image)
                    .image_info(&shadow),
            ];
            // SAFETY: the sets are new, and what they show lives as long as they do.
            unsafe { device.update_descriptor_sets(&writes, &[]) };
        }
        for binding in [MIRROR, BEHIND[0], BEHIND[1]] {
            result.show(binding, nothing, sampler);
        }
        Ok(result)
    }

    /// Shows another picture in this binding from now on. The card must not be drawing.
    pub fn show(&self, binding: u32, view: vk::ImageView, sampler: vk::Sampler) {
        let picture = [vk::DescriptorImageInfo::default()
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image_view(view)
            .sampler(sampler)];
        let write = |set: &vk::DescriptorSet| {
            vk::WriteDescriptorSet::default()
                .dst_set(*set)
                .dst_binding(binding)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&picture)
        };
        let writes: Vec<_> = self.tables.sets.iter().map(write).collect();
        // SAFETY: the card does not use the sets now.
        unsafe { self.gpu.device.update_descriptor_sets(&writes, &[]) };
    }

    /// Stores the first parts of a frame that the card must not be drawing now.
    pub fn store(&mut self, frame: usize, parts: &[Part]) -> Result<(), String> {
        let step = self.step;
        self.buffer.bytes(|bytes| {
            let places = bytes[frame * PARTS * step..].chunks_mut(step);
            for (place, part) in places.zip(parts) {
                let vectors = [
                    part.eyes,
                    part.fog,
                    part.fog_range,
                    part.mirror,
                    part.glare,
                    part.glare_color,
                    part.waves,
                ];
                let beam = [part.beam, part.beam_color, part.beam_fall];
                let numbers = part.view.iter().chain(vectors.as_flattened());
                let numbers = numbers.chain(&part.beam_view).chain(beam.as_flattened());
                let numbers = numbers.chain(part.shines.as_flattened().as_flattened());
                for (place, number) in place.as_chunks_mut::<4>().0.iter_mut().zip(numbers) {
                    *place = number.to_ne_bytes();
                }
            }
        })
    }

    /// What the shader has to see for one part of a frame, for things that reflect this cube.
    pub fn set(&self, frame: usize, part: usize, cube: Option<usize>) -> (vk::DescriptorSet, u32) {
        let place = (frame * PARTS + part) * self.step;
        (
            self.tables.sets[cube.map_or(0, |cube| cube + 1)],
            place as u32,
        )
    }
}
