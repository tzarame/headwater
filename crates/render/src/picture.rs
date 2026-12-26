//! Drawing into memory, without any window or display.

use std::rc::Rc;

use ash::vk;
use headwater_world::direct::Direct;
use headwater_world::figures::Frame;
use headwater_world::geometry::Geometry;
use headwater_world::materials::Materials;
use headwater_world::placement::View;

use crate::camera;
use crate::clock::Clock;
use crate::color::{self, UNPACKED};
use crate::gpu::Gpu;
use crate::memory::{Commands, ImageInfo, SharedBuffer, Storage};
use crate::rays::REACH;
use crate::rays::RayLevel;
use crate::scene::{Finish, Scene};
use crate::target::{Pass, Target};

/// Draws a map into pictures of one size.
pub struct PictureRenderer {
    scene: Scene,
    shot: Shot,
}

impl PictureRenderer {
    pub fn new(
        gpu: &Rc<Gpu>,
        geometry: &Geometry,
        materials: &Materials,
        size: [u32; 2],
    ) -> Result<Self, String> {
        let shot = Shot::new(gpu, UNPACKED, size)?;
        let scene = Scene::new(gpu, &shot.target.pass, geometry, materials, 1)?;
        Ok(Self { scene, shot })
    }

    pub fn warnings(&self) -> &[String] {
        &self.scene.warnings
    }

    pub fn set_finish(&mut self, finish: Finish) {
        self.scene.finish = finish;
    }

    /// Shows what shiny things reflect with rays. An error says why this device cannot do it.
    pub fn set_rays(&mut self, level: RayLevel) -> Result<(), String> {
        self.scene
            .set_rays(&self.shot.target.pass, level, &mut || {})?;
        camera::set_reach(if level != RayLevel::Off { REACH } else { 0.0 });
        Ok(())
    }

    /// While there are rays: see [`Direct`]. `size` is that of the picture with the baked light.
    pub fn set_direct(&mut self, direct: Option<(&Direct, [usize; 2])>) -> Result<(), String> {
        self.scene.set_direct(direct)
    }

    /// How much memory of the card the structures of the map for rays take, in bytes.
    pub fn size_of_rays(&self) -> Option<u64> {
        self.scene.size_of_rays()
    }

    /// How long the card drew the last picture, in milliseconds, without copying it. `None` if it
    /// cannot tell.
    pub fn time(&self) -> Option<f32> {
        self.shot.time
    }

    /// The picture as rows from the top, red, green and blue for each pixel: the numbers that a
    /// window shows.
    pub fn draw(&mut self, view: &View, content: Frame) -> Result<Vec<u8>, String> {
        self.shot.take(&mut self.scene, 0, view, content)
    }
}

/// An image that can be read back.
pub struct Shot {
    gpu: Rc<Gpu>,
    commands: Commands,
    target: Target,
    image: vk::Image,
    pixels: SharedBuffer,
    clock: Option<Clock>,
    /// How long the card drew the last picture, in milliseconds.
    time: Option<f32>,
    /// Holds the image, so it goes after the target.
    _storage: Storage,
}

impl Shot {
    /// `format` is one of those for windows.
    pub fn new(gpu: &Rc<Gpu>, format: vk::Format, size: [u32; 2]) -> Result<Self, String> {
        let [width, height] = size;
        if !(1..=gpu.max_side).contains(&width) || !(1..=gpu.max_side).contains(&height) {
            return Err(format!(
                "a picture of {width} x {height} is impossible, this graphics card draws at most \
                 {0} x {0}",
                gpu.max_side
            ));
        }
        let mut storage = Storage::new(gpu);
        let (image, _) = storage.image(&ImageInfo {
            format,
            size,
            levels: 1,
            sides: 1,
            kind: vk::ImageViewType::TYPE_2D,
            usage: vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
            aspect: vk::ImageAspectFlags::COLOR,
        })?;
        let layout = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
        let pass = Rc::new(Pass::new(gpu, format, layout)?);
        let bytes = u64::from(width) * u64::from(height) * 4;
        Ok(Self {
            clock: Clock::new(gpu),
            time: None,
            gpu: gpu.clone(),
            commands: Commands::new(gpu)?,
            target: Target::new(&pass, size, format, &[image])?,
            image,
            pixels: SharedBuffer::new(gpu, bytes, vk::BufferUsageFlags::TRANSFER_DST)?,
            _storage: storage,
        })
    }

    /// Draws a scene that was made for this format. See [`PictureRenderer::draw`]. `frame` is one that
    /// the card is not drawing now.
    pub fn take(
        &mut self,
        scene: &mut Scene,
        frame: usize,
        view: &View,
        mut content: Frame,
    ) -> Result<Vec<u8>, String> {
        if let Some(switched) = content.switched.take() {
            scene.switch(switched)?;
        }
        scene.prepare(frame, content)?;
        let commands = self.commands.begin()?;
        let gpu = self.gpu.clone();
        let device = &gpu.device;
        if let Some(clock) = &self.clock {
            // SAFETY: the card has finished the last picture.
            unsafe { clock.start(commands) };
        }
        scene.draw(commands, &self.target, 0, view)?;
        if let Some(clock) = &self.clock {
            // SAFETY: it was started above.
            unsafe { clock.stop(commands) };
        }
        let [width, height] = self.target.size;
        let copy = vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            });
        let barrier = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ);
        // SAFETY: the buffer has room for the whole image, which the pass leaves ready to copy.
        unsafe {
            device.cmd_copy_image_to_buffer(
                commands,
                self.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                self.pixels.buffer,
                &[copy],
            );
            device.cmd_pipeline_barrier(
                commands,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
        }
        self.commands.submit(&[], &[])?;
        self.commands.wait()?;
        self.time = self.clock.as_ref().and_then(Clock::read);
        let format = self.target.pass.format;
        self.pixels.bytes(|bytes| {
            let (pixels, _) = bytes.as_chunks::<4>();
            let colors = pixels.iter().flat_map(|pixel| color::bytes(format, *pixel));
            colors.collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;

    unsafe extern "system" fn lose_device(
        _: vk::Queue,
        _: u32,
        _: *const vk::SubmitInfo<'_>,
        _: vk::Fence,
    ) -> vk::Result {
        vk::Result::ERROR_DEVICE_LOST
    }

    #[test]
    fn a_lost_card_is_reported_and_everything_is_freed() {
        let dir = headwater_test_game::temporary();
        let mut game = headwater_files::Game::open(dir.path(), headwater_test_game::GAME).unwrap();
        let map = game.open_map(headwater_test_game::MAP.as_ref()).unwrap();
        let models = headwater_world::models::Models::load(&game, &map);
        let materials = Materials::load(&game, &map, &models);
        let geometry = Geometry::new(&map, &models, &materials);
        let options = Options {
            validate: true,
            ..Options::default()
        };
        let mut gpu = Rc::new(Gpu::open(options, None).unwrap());
        let size = [32, 32];
        PictureRenderer::new(&gpu, &geometry, &materials, size).unwrap();

        // From now on the card refuses all work.
        let opened = Rc::get_mut(&mut gpu).expect("the renderer is gone");
        let device = &opened.device;
        let mut functions = device.fp_v1_0().clone();
        functions.queue_submit = lose_device;
        opened.device = ash::Device::from_parts_1_3(
            device.handle(),
            functions,
            device.fp_v1_1().clone(),
            device.fp_v1_2().clone(),
            device.fp_v1_3().clone(),
        );
        let error = PictureRenderer::new(&gpu, &geometry, &materials, size).err();
        let error = error.expect("nothing can be copied to the card");
        assert!(error.contains("graphics card stopped working"), "{error}");
        drop(gpu);
        assert_eq!(crate::validation_errors(), 0, "see the messages above");
    }
}
