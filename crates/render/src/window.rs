//! Drawing into a window.

use std::rc::Rc;

use ash::{khr, vk};
use headwater_world::direct::Direct;
use headwater_world::figures::Frame as Content;
use headwater_world::geometry::Geometry;
use headwater_world::materials::Materials;
use headwater_world::placement::View;

use crate::camera;
use crate::clock::Clock;
use crate::color::WINDOW;
use crate::gpu::{Gpu, explain};
use crate::memory::Commands;
use crate::picture::Shot;
use crate::rays::REACH;
use crate::rays::RayLevel;
use crate::scene::{Finish, Scene};
use crate::target::{Pass, Target};

/// Frames that are being prepared while the card still draws the one before.
const FRAMES: usize = 2;

/// A hidden window may never hand out an image. After this long, in nanoseconds, the program goes
/// on without it, so that it still reacts to the user.
const PATIENCE: u64 = 100_000_000;

/// Draws a map into the window that the [`Gpu`] was opened with.
pub struct WindowRenderer {
    gpu: Rc<Gpu>,
    /// `None` between two maps.
    scene: Option<Scene>,
    pass: Rc<Pass>,
    functions: khr::swapchain::Device,
    format: vk::SurfaceFormatKHR,
    frames: [Frame; FRAMES],
    next_frame: usize,
    /// `None` until the first frame, and while the window has no size.
    swapchain: Option<Swapchain>,
    /// The size of the window when the swapchain was made. It may have got another one.
    asked_size: [u32; 2],
    finish: Finish,
    rays: RayLevel,
    /// See [`Self::time`].
    time: Option<f32>,
    /// For [`Self::picture`], with its size. Making it takes longer than drawing.
    shot: Option<([u32; 2], Shot)>,
}

struct Frame {
    commands: Commands,
    clock: Option<Clock>,
    has_image: Semaphore,
}

/// The images of the window. New ones are needed whenever its size changes.
struct Swapchain {
    gpu: Rc<Gpu>,
    functions: khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
    /// `None` only while the swapchain is being made or destroyed.
    target: Option<Target>,
    /// One for each image: the window may still wait for it when the next frame begins.
    is_drawn: Vec<Semaphore>,
}

struct Semaphore {
    gpu: Rc<Gpu>,
    semaphore: vk::Semaphore,
}

impl Semaphore {
    fn new(gpu: &Rc<Gpu>) -> Result<Self, String> {
        let info = vk::SemaphoreCreateInfo::default();
        // SAFETY: the device is alive.
        let semaphore = unsafe { gpu.device.create_semaphore(&info, None) }
            .map_err(explain("preparing frames"))?;
        Ok(Self {
            gpu: gpu.clone(),
            semaphore,
        })
    }
}

impl Drop for Semaphore {
    fn drop(&mut self) {
        self.gpu.wait();
        // SAFETY: the card is idle.
        unsafe { self.gpu.device.destroy_semaphore(self.semaphore, None) };
    }
}

impl WindowRenderer {
    pub fn new(gpu: &Rc<Gpu>, geometry: &Geometry, materials: &Materials) -> Result<Self, String> {
        // SAFETY: the surface belongs to this device.
        let formats = unsafe {
            let surfaces = &gpu.host.surfaces;
            surfaces.get_physical_device_surface_formats(gpu.physical, gpu.host.surface)
        }
        .map_err(explain("asking for the colors of the window"))?;
        let format = choose_format(&formats)?;
        let layout = vk::ImageLayout::PRESENT_SRC_KHR;
        let pass = Rc::new(Pass::new(gpu, format.format, layout)?);
        let frame = || {
            Ok::<_, String>(Frame {
                commands: Commands::new(gpu)?,
                clock: Clock::new(gpu),
                has_image: Semaphore::new(gpu)?,
            })
        };
        Ok(Self {
            gpu: gpu.clone(),
            scene: Some(Scene::new(gpu, &pass, geometry, materials, FRAMES)?),
            pass,
            functions: khr::swapchain::Device::new(&gpu.host.instance, &gpu.device),
            format,
            frames: [frame()?, frame()?],
            next_frame: 0,
            swapchain: None,
            asked_size: [0; 2],
            finish: Finish::default(),
            rays: RayLevel::Off,
            time: None,
            shot: None,
        })
    }

    /// How long the card drew a picture, in milliseconds: the one that it finished before it got the last one.
    /// `None` if there is none that was not told yet, or if the card cannot tell.
    pub fn time(&self) -> Option<f32> {
        self.time
    }

    pub fn warnings(&self) -> &[String] {
        self.scene.as_ref().map_or(&[], |scene| &scene.warnings)
    }

    /// Frees the memory of the map. The window keeps the last picture until there is another map.
    pub fn close_map(&mut self) {
        self.scene = None;
    }

    pub fn open_map(&mut self, geometry: &Geometry, materials: &Materials) -> Result<(), String> {
        let mut scene = Scene::new(&self.gpu, &self.pass, geometry, materials, FRAMES)?;
        scene.finish = self.finish;
        if let Err(reason) = scene.set_rays(&self.pass, self.rays, &mut || {}) {
            // The map is worth more than its reflections.
            scene.warnings.push(format!("no rays: {reason}"));
        }
        self.scene = Some(scene);
        Ok(())
    }

    /// How to finish the pictures of all maps from now on.
    pub fn set_finish(&mut self, finish: Finish) {
        self.finish = finish;
        if let Some(scene) = &mut self.scene {
            scene.finish = finish;
        }
    }

    /// Shows what shiny things reflect in all maps with rays from now on, or without. An error says why
    /// this device cannot do it. The first time ever the driver needs seconds for the shaders, and `sign` is
    /// called again and again meanwhile. It keeps them on the disk.
    pub fn set_rays(&mut self, level: RayLevel, sign: &mut dyn FnMut()) -> Result<(), String> {
        if let Some(scene) = &mut self.scene {
            scene.set_rays(&self.pass, level, sign)?;
        }
        self.rays = level;
        camera::set_reach(if level != RayLevel::Off { REACH } else { 0.0 });
        Ok(())
    }

    /// Whether the map that is open has got what [`Self::set_direct`] takes.
    pub fn has_direct(&self) -> bool {
        self.scene.as_ref().is_some_and(Scene::has_direct)
    }

    /// While there are rays: lets them find the shadows of lamps on the walls of the map that is open. `size`
    /// is that of the picture with the baked light.
    pub fn set_direct(&mut self, direct: Option<(&Direct, [usize; 2])>) -> Result<(), String> {
        let scene = self.scene.as_mut();
        scene.map_or(Ok(()), |scene| scene.set_direct(direct))
    }

    pub fn rays(&self) -> RayLevel {
        self.rays
    }

    /// Shows the map in the window, which has this size in pixels. Returns `false` if nothing could
    /// be shown now, for example because the window is minimized.
    pub fn draw(
        &mut self,
        size: [u32; 2],
        view: &View,
        mut content: Content,
    ) -> Result<bool, String> {
        // Before anything can keep this frame from being drawn: no other one will tell it again.
        if let Some(switched) = content.switched.take()
            && let Some(scene) = &mut self.scene
        {
            scene.switch(switched)?;
        }
        if self.swapchain.is_none() || self.asked_size != size {
            // The card must not use the old images any more.
            self.gpu.wait();
            let old = self.swapchain.take();
            self.swapchain = self.make_swapchain(size, old)?;
            self.asked_size = size;
        }
        let (Some(swapchain), Some(scene)) = (&self.swapchain, &mut self.scene) else {
            return Ok(false);
        };
        let target = swapchain
            .target
            .as_ref()
            .expect("it is there between calls");
        let Frame {
            commands,
            clock,
            has_image,
        } = &self.frames[self.next_frame];
        commands.wait()?;
        self.time = clock.as_ref().and_then(Clock::read);
        // SAFETY: the semaphore is not in use: the frame that waited for it is finished.
        let image = unsafe {
            let fence = vk::Fence::null();
            let functions = &self.functions;
            functions.acquire_next_image(swapchain.swapchain, PATIENCE, has_image.semaphore, fence)
        };
        let (image, mut is_outdated) = match image {
            Ok(image) => image,
            Err(vk::Result::TIMEOUT | vk::Result::NOT_READY) => return Ok(false),
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.asked_size = [0; 2];
                return Ok(false);
            }
            Err(error) => return Err(explain("asking the window for an image")(error)),
        };
        scene.prepare(self.next_frame, content)?;
        let buffer = commands.begin()?;
        if let Some(clock) = clock {
            // SAFETY: the card has finished the last picture with it.
            unsafe { clock.start(buffer) };
        }
        scene.draw(buffer, target, image as usize, view)?;
        if let Some(clock) = clock {
            // SAFETY: it was started above.
            unsafe { clock.stop(buffer) };
        }
        let is_drawn = [swapchain.is_drawn[image as usize].semaphore];
        commands.submit(&[has_image.semaphore], &is_drawn)?;

        let swapchains = [swapchain.swapchain];
        let images = [image];
        let present = vk::PresentInfoKHR::default()
            .wait_semaphores(&is_drawn)
            .swapchains(&swapchains)
            .image_indices(&images);
        // SAFETY: the image was handed out above and is drawn when the semaphore is signaled.
        match unsafe { self.functions.queue_present(self.gpu.queue, &present) } {
            Ok(is_suboptimal) => is_outdated |= is_suboptimal,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => is_outdated = true,
            Err(error) => return Err(explain("showing a frame")(error)),
        }
        if is_outdated {
            self.asked_size = [0; 2];
        }
        self.next_frame = (self.next_frame + 1) % FRAMES;
        Ok(true)
    }

    /// Gets ready for [`Self::picture`], which is much faster then.
    pub fn expect_picture(&mut self, size: [u32; 2]) -> Result<(), String> {
        if self.shot.as_ref().is_none_or(|(own, _)| *own != size) {
            self.shot = Some((size, Shot::new(&self.gpu, self.format.format, size)?));
        }
        Ok(())
    }

    /// Draws the map into a picture of another size and not into the window. Red, green and blue for
    /// each pixel, in rows from the top. The window waits for it.
    pub fn picture(
        &mut self,
        size: [u32; 2],
        view: &View,
        content: Content,
    ) -> Result<Vec<u8>, String> {
        self.expect_picture(size)?;
        let (Some(scene), Some((_, shot))) = (&mut self.scene, &mut self.shot) else {
            return Err("there is no map to draw".to_owned());
        };
        self.gpu.wait();
        scene.aside(|scene| shot.take(scene, self.next_frame, view, content))
    }

    /// `None` if the window has no size now.
    fn make_swapchain(
        &self,
        size: [u32; 2],
        old: Option<Swapchain>,
    ) -> Result<Option<Swapchain>, String> {
        let gpu = &self.gpu;
        // SAFETY: the surface belongs to this device.
        let abilities = unsafe {
            let surfaces = &gpu.host.surfaces;
            surfaces.get_physical_device_surface_capabilities(gpu.physical, gpu.host.surface)
        }
        .map_err(explain("asking for the size of the window"))?;
        let [width, height] = choose_size(&abilities, size);
        if width == 0 || height == 0 {
            return Ok(None);
        }
        // One more than needed, so that there is always one to draw into.
        let mut count = abilities.min_image_count + 1;
        if abilities.max_image_count != 0 {
            count = count.min(abilities.max_image_count);
        }
        type Alpha = vk::CompositeAlphaFlagsKHR;
        let alpha = [Alpha::OPAQUE, Alpha::INHERIT, Alpha::PRE_MULTIPLIED]
            .into_iter()
            .find(|alpha| abilities.supported_composite_alpha.contains(*alpha))
            .unwrap_or(Alpha::POST_MULTIPLIED);
        let info = vk::SwapchainCreateInfoKHR::default()
            .surface(gpu.host.surface)
            .min_image_count(count)
            .image_format(self.format.format)
            .image_color_space(self.format.color_space)
            .image_extent(vk::Extent2D { width, height })
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
            .pre_transform(abilities.current_transform)
            .composite_alpha(alpha)
            // The only one that every device has. It waits for the display.
            .present_mode(vk::PresentModeKHR::FIFO)
            .clipped(true)
            .old_swapchain(
                old.as_ref()
                    .map_or(vk::SwapchainKHR::null(), |old| old.swapchain),
            );
        // SAFETY: everything asked for is supported by the surface.
        let handle = unsafe { self.functions.create_swapchain(&info, None) }
            .map_err(explain("preparing the window"))?;
        drop(old);
        let mut swapchain = Swapchain {
            gpu: gpu.clone(),
            functions: self.functions.clone(),
            swapchain: handle,
            target: None,
            is_drawn: Vec::new(),
        };
        // SAFETY: the swapchain is alive.
        let images = unsafe { self.functions.get_swapchain_images(handle) }
            .map_err(explain("preparing the window"))?;
        for _ in &images {
            swapchain.is_drawn.push(Semaphore::new(gpu)?);
        }
        let format = self.format.format;
        let target = Target::new(&self.pass, [width, height], format, &images)?;
        swapchain.target = Some(target);
        Ok(Some(swapchain))
    }
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        self.gpu.wait();
        // The views go before the images they show.
        self.target = None;
        // SAFETY: the card is idle.
        unsafe { self.functions.destroy_swapchain(self.swapchain, None) };
    }
}

fn choose_format(formats: &[vk::SurfaceFormatKHR]) -> Result<vk::SurfaceFormatKHR, String> {
    let usable = WINDOW.map(|format| vk::SurfaceFormatKHR {
        format,
        color_space: vk::ColorSpaceKHR::SRGB_NONLINEAR,
    });
    let found = usable.into_iter().find(|own| formats.contains(own));
    found.ok_or_else(|| format!("the window has no usable colors, it offers only {formats:?}"))
}

fn choose_size(abilities: &vk::SurfaceCapabilitiesKHR, window: [u32; 2]) -> [u32; 2] {
    let current = abilities.current_extent;
    // This value means that the images decide about the size of the window. So it is on Wayland.
    if current.width != u32::MAX {
        return [current.width, current.height];
    }
    if window.contains(&0) {
        return [0; 2];
    }
    let (min, max) = (abilities.min_image_extent, abilities.max_image_extent);
    [
        window[0].clamp(min.width, max.width),
        window[1].clamp(min.height, max.height),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extent(width: u32, height: u32) -> vk::Extent2D {
        vk::Extent2D { width, height }
    }

    #[test]
    fn the_size_comes_from_whoever_decides_about_it() {
        let mut abilities = vk::SurfaceCapabilitiesKHR::default()
            .current_extent(extent(640, 480))
            .min_image_extent(extent(1, 1))
            .max_image_extent(extent(4096, 4096));
        assert_eq!(choose_size(&abilities, [800, 600]), [640, 480]);
        // Minimized on Windows.
        abilities.current_extent = extent(0, 0);
        assert_eq!(choose_size(&abilities, [800, 600]), [0, 0]);
        // Wayland.
        abilities.current_extent = extent(u32::MAX, u32::MAX);
        assert_eq!(choose_size(&abilities, [800, 600]), [800, 600]);
        assert_eq!(choose_size(&abilities, [8000, 600]), [4096, 600]);
        assert_eq!(choose_size(&abilities, [0, 0]), [0, 0]);
    }

    #[test]
    fn a_window_without_known_colors_is_refused() {
        let format = |format| vk::SurfaceFormatKHR {
            format,
            color_space: vk::ColorSpaceKHR::SRGB_NONLINEAR,
        };
        let strange = format(vk::Format::R5G6B5_UNORM_PACK16);
        let good = format(WINDOW[1]);
        assert_eq!(choose_format(&[strange, good]), Ok(good));
        // Ten bits only where there is nothing else.
        assert_eq!(choose_format(&[format(WINDOW[3]), good]), Ok(good));
        assert!(choose_format(&[strange]).is_err());
    }
}
