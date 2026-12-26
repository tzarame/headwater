//! The graphics card: finding it, opening it, and what went wrong with it.

use std::ffi::{CStr, CString, c_void};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use ash::{Device, Entry, Instance, khr, vk};

const VALIDATION: &CStr = c"VK_LAYER_KHRONOS_validation";

static VALIDATION_ERRORS: AtomicU32 = AtomicU32::new(0);

/// Vulkan loader 1.4.309 crashes if one thread opens a device while another one closes its own.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static LOADER: Mutex<()> = Mutex::new(());
    LOADER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How many mistakes in the use of Vulkan were found so far by all graphics cards opened with
/// [`Options::validate`]. Things that were not freed count when the card is closed.
pub fn validation_errors() -> u32 {
    VALIDATION_ERRORS.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Options {
    /// Use only what every supported device has, even if this one can do more.
    pub baseline: bool,
    /// Show no reflections on walls, floors and models. Water keeps them.
    pub is_dull: bool,
    /// Check every call with the Khronos validation layer, which has to be installed.
    pub validate: bool,
}

/// What a window has to offer so that something can be shown in it.
pub struct WindowSource<'a> {
    /// Instance extensions it needs.
    pub extensions: Vec<String>,
    pub create_surface: &'a dyn Fn(vk::Instance) -> Result<vk::SurfaceKHR, String>,
}

/// Says what failed in words.
pub fn explain(what: &str) -> impl Fn(vk::Result) -> String {
    move |result| match result {
        vk::Result::ERROR_DEVICE_LOST => {
            format!("the graphics card stopped working while the engine used it ({what})")
        }
        vk::Result::ERROR_OUT_OF_DEVICE_MEMORY => {
            format!("the graphics card has not enough memory ({what})")
        }
        vk::Result::ERROR_OUT_OF_HOST_MEMORY => format!("there is not enough memory ({what})"),
        vk::Result::ERROR_SURFACE_LOST_KHR => format!("the window can no longer be used ({what})"),
        other => format!("{what} failed: {other}"),
    }
}

/// An open graphics card. Everything made with it must be destroyed before it.
pub struct Gpu {
    /// Name of the card and its driver, for the user.
    pub name: String,
    pub(crate) device: Device,
    pub(crate) queue: vk::Queue,
    pub(crate) family: u32,
    pub(crate) physical: vk::PhysicalDevice,
    pub(crate) memory: vk::PhysicalDeviceMemoryProperties,
    pub(crate) max_side: u32,
    /// How far a buffer and an image must be apart in memory.
    pub(crate) page: u64,
    /// Blocks of data for shaders start at multiples of this.
    pub(crate) uniform_alignment: usize,
    /// Otherwise they are unpacked, which takes more memory.
    pub uses_compressed_textures: bool,
    pub(crate) is_dull: bool,
    /// Whether the flashlight casts shadows.
    pub(crate) has_shadows: bool,
    /// Not a card of its own, or it has to act like the weakest one.
    pub(crate) is_weak: bool,
    /// Whether waves can bend what is seen through water: its colors and depth are copied for that.
    pub(crate) bends_water: bool,
    /// `None` if the device cannot do it.
    pub(crate) max_anisotropy: Option<f32>,
    pub(crate) depth_format: vk::Format,
    /// What rays need, or why there are none on this device.
    pub(crate) rays: Result<Tracing, String>,
    /// How many nanoseconds one step of its clock takes, and in how many bits it counts them. `None` if it
    /// has none.
    pub(crate) clock: Option<(f32, u32)>,
    /// Goes last, after the device.
    pub(crate) host: ManuallyDrop<Host>,
}

/// The part of Vulkan that finds out what a ray meets.
pub(crate) struct Tracing {
    pub trees: khr::acceleration_structure::Device,
    /// Memory for the work of the card starts at multiples of this.
    pub scratch_alignment: u64,
}

/// All that a device needs beyond Vulkan 1.2 to send out rays from the usual shaders.
const TRACING: [&CStr; 3] = [
    khr::acceleration_structure::NAME,
    khr::ray_query::NAME,
    khr::deferred_host_operations::NAME,
];

/// Vulkan itself, before a device is chosen.
pub(crate) struct Host {
    pub(crate) instance: Instance,
    pub(crate) surfaces: khr::surface::Instance,
    /// Null without a window.
    pub(crate) surface: vk::SurfaceKHR,
    /// Of Vulkan that was asked for.
    version: u32,
    messenger: Option<(ash::ext::debug_utils::Instance, vk::DebugUtilsMessengerEXT)>,
    /// The library must stay loaded.
    entry: Entry,
}

struct Candidate {
    physical: vk::PhysicalDevice,
    properties: vk::PhysicalDeviceProperties,
    family: u32,
    depth_format: vk::Format,
}

impl Gpu {
    pub fn open(options: Options, window: Option<&WindowSource>) -> Result<Self, String> {
        let _guard = one_at_a_time();
        // SAFETY: the library is the Vulkan loader of the system.
        let entry = unsafe { Entry::load() }.map_err(no_loader)?;
        let mut host = Host::new(entry, options, window)?;
        if let Some(window) = window {
            host.surface = (window.create_surface)(host.instance.handle())?;
        }
        host.open(options)
    }

    /// Why this device cannot send out rays, `None` if it can.
    pub fn why_no_rays(&self) -> Option<&str> {
        self.rays.as_ref().err().map(String::as_str)
    }

    /// Where a buffer lies, for shaders that read it without a binding. Only if there are rays.
    pub(crate) fn address(&self, buffer: vk::Buffer) -> u64 {
        let info = vk::BufferDeviceAddressInfo::default().buffer(buffer);
        // SAFETY: with rays every buffer is made for it.
        unsafe { self.device.get_buffer_device_address(&info) }
    }

    /// Waits until the card has nothing to do. If it is lost, there is nothing to wait for.
    pub(crate) fn wait(&self) {
        // SAFETY: the queue is used by one thread only.
        let _ = unsafe { self.device.device_wait_idle() };
    }
}

fn no_loader(error: ash::LoadingError) -> String {
    format!(
        "Vulkan is not installed: its library could not be loaded ({error}). Install the driver \
         of your graphics card and the Vulkan loader"
    )
}

const NO_DRIVER: &str = "no driver for Vulkan was found. Install the driver of your graphics card";
const NO_DEVICE: &str = "no graphics card that can be used with Vulkan was found. Install the \
                         driver of your graphics card";

impl Host {
    fn new(entry: Entry, options: Options, window: Option<&WindowSource>) -> Result<Self, String> {
        let mut extensions: Vec<CString> = Vec::new();
        for name in window.iter().flat_map(|window| &window.extensions) {
            let name = CString::new(name.as_str());
            extensions.push(name.map_err(|_| "a window extension has an unusable name")?);
        }
        let mut layers = Vec::new();
        if options.validate {
            extensions.push(ash::ext::debug_utils::NAME.to_owned());
            layers.push(VALIDATION.as_ptr());
        }
        let extension_names: Vec<_> = extensions.iter().map(|name| name.as_ptr()).collect();

        // SAFETY: the library is loaded.
        let known = unsafe { entry.try_enumerate_instance_version() };
        // Only rays need more than the first version.
        let version = match known {
            Ok(Some(known)) if known >= vk::API_VERSION_1_2 => vk::API_VERSION_1_2,
            _ => vk::API_VERSION_1_0,
        };
        let application = vk::ApplicationInfo::default()
            .application_name(c"Headwater")
            .engine_name(c"Headwater")
            .api_version(version);
        let mut messages = messenger_info();
        let mut info = vk::InstanceCreateInfo::default()
            .application_info(&application)
            .enabled_extension_names(&extension_names)
            .enabled_layer_names(&layers);
        if options.validate {
            // Also reports on creating and destroying the instance itself.
            info = info.push_next(&mut messages);
        }
        // SAFETY: everything the info points to is alive.
        let instance = unsafe { entry.create_instance(&info, None) };
        let instance = instance.map_err(|result| match result {
            vk::Result::ERROR_INCOMPATIBLE_DRIVER => NO_DRIVER.to_owned(),
            vk::Result::ERROR_LAYER_NOT_PRESENT => {
                "the validation layer of Vulkan is not installed, see docs/build.md".to_owned()
            }
            vk::Result::ERROR_EXTENSION_NOT_PRESENT => format!(
                "the driver for Vulkan cannot show pictures in this kind of window: it lacks one \
                 of {extensions:?}"
            ),
            other => explain("starting Vulkan")(other),
        })?;
        let surfaces = khr::surface::Instance::new(&entry, &instance);
        let mut host = Self {
            entry,
            instance,
            version,
            messenger: None,
            surfaces,
            surface: vk::SurfaceKHR::null(),
        };
        if options.validate {
            let debug = ash::ext::debug_utils::Instance::new(&host.entry, &host.instance);
            // SAFETY: the callback has the right type and needs no data.
            let messenger = unsafe { debug.create_debug_utils_messenger(&messenger_info(), None) }
                .map_err(explain("starting the validation of Vulkan"))?;
            host.messenger = Some((debug, messenger));
        }
        Ok(host)
    }

    fn open(self, options: Options) -> Result<Gpu, String> {
        let instance = &self.instance;
        // SAFETY: the instance is alive, and so is every handle that came from it.
        let devices = match unsafe { instance.enumerate_physical_devices() } {
            Ok(devices) => devices,
            // What drivers say that have no card to work with.
            Err(vk::Result::ERROR_INITIALIZATION_FAILED) => Vec::new(),
            Err(error) => return Err(explain("looking for graphics cards")(error)),
        };
        if devices.is_empty() {
            return Err(NO_DEVICE.to_owned());
        }
        let mut candidates = Vec::new();
        let mut refusals = String::new();
        for physical in devices {
            match self.examine(physical) {
                Ok(candidate) => candidates.push(candidate),
                Err(reason) => refusals.push_str(&format!("\n  {reason}")),
            }
        }
        candidates.sort_by_key(|candidate| preference(candidate.properties.device_type));
        let Some(Candidate {
            physical,
            properties,
            family,
            depth_format,
        }) = candidates.into_iter().next()
        else {
            return Err(format!("no suitable graphics card was found:{refusals}"));
        };

        // SAFETY: as above.
        let available = unsafe { instance.get_physical_device_features(physical) };
        let uses_compressed_textures =
            available.texture_compression_bc == vk::TRUE && !options.baseline;
        let has_anisotropy = available.sampler_anisotropy == vk::TRUE && !options.baseline;
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let mut extensions = Vec::new();
        if self.surface != vk::SurfaceKHR::null() {
            extensions.push(khr::swapchain::NAME.as_ptr());
        }
        let tracing = if options.baseline {
            Err("only what every device has is used".to_owned())
        } else {
            self.examine_rays(physical, &properties)
        };
        let features = vk::PhysicalDeviceFeatures::default()
            .texture_compression_bc(uses_compressed_textures)
            .sampler_anisotropy(has_anisotropy)
            // Stickers change the colors of a picture, but not the others that come with it.
            .independent_blend(tracing.is_ok());
        let mut trees = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default()
            .acceleration_structure(true);
        let mut queries = vk::PhysicalDeviceRayQueryFeaturesKHR::default().ray_query(true);
        let mut newer = vk::PhysicalDeviceVulkan12Features::default()
            .buffer_device_address(true)
            .runtime_descriptor_array(true)
            .shader_storage_buffer_array_non_uniform_indexing(true)
            .shader_sampled_image_array_non_uniform_indexing(true);
        if tracing.is_ok() {
            extensions.extend(TRACING.map(CStr::as_ptr));
        }
        let mut info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions)
            .enabled_features(&features);
        if tracing.is_ok() {
            info = info
                .push_next(&mut trees)
                .push_next(&mut queries)
                .push_next(&mut newer);
        }
        let name = name(&properties);
        // SAFETY: as above.
        let device = unsafe { instance.create_device(physical, &info, None) }
            .map_err(explain(&format!("opening {name}")))?;

        let rays = tracing.map(|scratch_alignment| Tracing {
            trees: khr::acceleration_structure::Device::new(instance, &device),
            scratch_alignment,
        });

        // SAFETY: the queue was asked for above.
        let queue = unsafe { device.get_device_queue(family, 0) };
        // SAFETY: as above.
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
        // SAFETY: as above.
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let bits = families[family as usize].timestamp_valid_bits;
        Ok(Gpu {
            name,
            device,
            queue,
            family,
            physical,
            memory,
            max_side: properties.limits.max_image_dimension2_d,
            page: properties.limits.buffer_image_granularity,
            uniform_alignment: properties.limits.min_uniform_buffer_offset_alignment as usize,
            uses_compressed_textures,
            is_dull: options.is_dull,
            // OUR CHOICE: drawing the map once more is too much for small devices, and all of them lack
            // the compressed textures of the PC.
            has_shadows: uses_compressed_textures,
            // Every device can copy and read this format of the depth.
            bends_water: !options.baseline && depth_format == vk::Format::D32_SFLOAT,
            is_weak: options.baseline
                || properties.device_type != vk::PhysicalDeviceType::DISCRETE_GPU,
            max_anisotropy: has_anisotropy.then_some(properties.limits.max_sampler_anisotropy),
            depth_format,
            rays,
            clock: (bits > 0).then_some((properties.limits.timestamp_period, bits)),
            host: ManuallyDrop::new(self),
        })
    }

    /// The alignment for [`Tracing`]. An error says why the device cannot send out rays.
    fn examine_rays(
        &self,
        physical: vk::PhysicalDevice,
        properties: &vk::PhysicalDeviceProperties,
    ) -> Result<u64, String> {
        if self.version.min(properties.api_version) < vk::API_VERSION_1_2 {
            return Err("the driver is too old, rays need Vulkan 1.2".to_owned());
        }
        let cannot = || "this graphics card or its driver cannot trace rays".to_owned();
        let instance = &self.instance;
        // SAFETY: the handles are alive.
        let extensions = unsafe { instance.enumerate_device_extension_properties(physical) }
            .map_err(explain("asking for device extensions"))?;
        let has = |name: &&CStr| {
            let mut names = extensions.iter().map(|own| own.extension_name_as_c_str());
            names.any(|own| own == Ok(*name))
        };
        if !TRACING.iter().all(has) {
            return Err(cannot());
        }
        let mut trees = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default();
        let mut queries = vk::PhysicalDeviceRayQueryFeaturesKHR::default();
        let mut newer = vk::PhysicalDeviceVulkan12Features::default();
        let mut features = vk::PhysicalDeviceFeatures2::default()
            .push_next(&mut trees)
            .push_next(&mut queries)
            .push_next(&mut newer);
        let mut limits = vk::PhysicalDeviceAccelerationStructurePropertiesKHR::default();
        let mut all = vk::PhysicalDeviceProperties2::default().push_next(&mut limits);
        // SAFETY: the version and the extensions were looked up above.
        unsafe {
            instance.get_physical_device_features2(physical, &mut features);
            instance.get_physical_device_properties2(physical, &mut all);
        }
        let is_able = [
            features.features.independent_blend,
            trees.acceleration_structure,
            queries.ray_query,
            newer.buffer_device_address,
            newer.runtime_descriptor_array,
            newer.shader_storage_buffer_array_non_uniform_indexing,
            newer.shader_sampled_image_array_non_uniform_indexing,
        ];
        if is_able.contains(&vk::FALSE) {
            return Err(cannot());
        }
        Ok(u64::from(
            limits.min_acceleration_structure_scratch_offset_alignment,
        ))
    }

    /// An error says why the device cannot be used.
    fn examine(&self, physical: vk::PhysicalDevice) -> Result<Candidate, String> {
        let instance = &self.instance;
        // SAFETY: the handles are alive.
        let properties = unsafe { instance.get_physical_device_properties(physical) };
        let refuse = |reason: &str| Err(format!("{}: {reason}", name(&properties)));

        let has_window = self.surface != vk::SurfaceKHR::null();
        if has_window {
            // SAFETY: as above.
            let extensions = unsafe { instance.enumerate_device_extension_properties(physical) }
                .map_err(explain("asking for device extensions"))?;
            let is_swapchain = |extension: &vk::ExtensionProperties| {
                extension.extension_name_as_c_str() == Ok(khr::swapchain::NAME)
            };
            if !extensions.iter().any(is_swapchain) {
                return refuse("it cannot show pictures in windows");
            }
        }
        // SAFETY: as above.
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let family = (0..).zip(&families).find_map(|(number, family)| {
            // SAFETY: as above; the surface belongs to the same instance.
            let is_shown = !has_window
                || unsafe {
                    let surfaces = &self.surfaces;
                    surfaces.get_physical_device_surface_support(physical, number, self.surface)
                }
                .unwrap_or(false);
            (family.queue_flags.contains(vk::QueueFlags::GRAPHICS) && is_shown).then_some(number)
        });
        // Only this question makes NVIDIA's driver say that it cannot use a virtual screen.
        let is_shown = !has_window
            // SAFETY: as above.
            || unsafe {
                let surfaces = &self.surfaces;
                surfaces.get_physical_device_surface_present_modes(physical, self.surface)
            }
            .is_ok_and(|modes| modes.contains(&vk::PresentModeKHR::FIFO));
        let Some(family) = family.filter(|_| is_shown) else {
            return refuse("it cannot draw into this window");
        };
        // Every device has at least one of these.
        let depth_format = [
            vk::Format::D32_SFLOAT,
            vk::Format::X8_D24_UNORM_PACK32,
            vk::Format::D16_UNORM,
        ]
        .into_iter()
        .find(|format| {
            // SAFETY: as above.
            let support =
                unsafe { instance.get_physical_device_format_properties(physical, *format) };
            let needed = vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT;
            support.optimal_tiling_features.contains(needed)
        });
        let Some(depth_format) = depth_format else {
            return refuse("it has no usable depth format");
        };
        Ok(Candidate {
            physical,
            properties,
            family,
            depth_format,
        })
    }
}

/// The device with the lowest number is used.
fn preference(kind: vk::PhysicalDeviceType) -> u32 {
    match kind {
        vk::PhysicalDeviceType::DISCRETE_GPU => 0,
        vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
        vk::PhysicalDeviceType::VIRTUAL_GPU => 2,
        vk::PhysicalDeviceType::CPU => 4,
        _ => 3,
    }
}

fn name(properties: &vk::PhysicalDeviceProperties) -> String {
    let name = properties.device_name_as_c_str().unwrap_or(c"unnamed");
    let version = properties.api_version;
    // The driver version is a plain number: each vendor packs it in its own way.
    format!(
        "{}, Vulkan {}.{}.{}, driver {:#x}",
        name.to_string_lossy(),
        vk::api_version_major(version),
        vk::api_version_minor(version),
        vk::api_version_patch(version),
        properties.driver_version
    )
}

fn messenger_info() -> vk::DebugUtilsMessengerCreateInfoEXT<'static> {
    type Severity = vk::DebugUtilsMessageSeverityFlagsEXT;
    type Kind = vk::DebugUtilsMessageTypeFlagsEXT;
    vk::DebugUtilsMessengerCreateInfoEXT::default()
        .message_severity(Severity::ERROR | Severity::WARNING)
        .message_type(Kind::VALIDATION)
        .pfn_user_callback(Some(on_message))
}

unsafe extern "system" fn on_message(
    severity: vk::DebugUtilsMessageSeverityFlagsEXT,
    _: vk::DebugUtilsMessageTypeFlagsEXT,
    data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
    _: *mut c_void,
) -> vk::Bool32 {
    // SAFETY: Vulkan passes valid data.
    let [name, text] = unsafe {
        [
            (*data).message_id_name_as_c_str(),
            (*data).message_as_c_str(),
        ]
    };
    // Vulkan drops what a shader writes for a picture that its pass does not have. With rays those of
    // see-through things do that.
    if name == Some(c"Undefined-Value-ShaderOutputNotConsumed") {
        return vk::FALSE;
    }
    let text = text.unwrap_or(c"");
    if severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::ERROR) {
        VALIDATION_ERRORS.fetch_add(1, Ordering::Relaxed);
    }
    eprintln!("Vulkan {severity:?}: {}", text.to_string_lossy());
    vk::FALSE
}

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: the device, the only thing made with the instance besides these, is gone.
        unsafe {
            // Without a window the extension is not loaded.
            if self.surface != vk::SurfaceKHR::null() {
                self.surfaces.destroy_surface(self.surface, None);
            }
            if let Some((debug, messenger)) = &self.messenger {
                debug.destroy_debug_utils_messenger(*messenger, None);
            }
            self.instance.destroy_instance(None);
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        let _guard = one_at_a_time();
        // SAFETY: everything made with the device holds a reference to `self`, so it is gone.
        unsafe {
            self.device.destroy_device(None);
            // Here and not after this function, while nobody else opens a device.
            ManuallyDrop::drop(&mut self.host);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_library_is_explained() {
        // SAFETY: there is nothing to load.
        let error = unsafe { Entry::load_from("/no/such/library") }.err();
        let message = no_loader(error.expect("the library does not exist"));
        assert!(message.starts_with("Vulkan is not installed"), "{message}");
    }

    #[test]
    fn cards_are_opened_and_closed_by_several_threads() {
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..40 {
                        drop(Gpu::open(Options::default(), None).unwrap());
                    }
                });
            }
        });
    }

    #[test]
    fn a_real_card_comes_before_a_program_that_plays_one() {
        let mut kinds = [
            vk::PhysicalDeviceType::CPU,
            vk::PhysicalDeviceType::INTEGRATED_GPU,
            vk::PhysicalDeviceType::DISCRETE_GPU,
        ];
        kinds.sort_by_key(|kind| preference(*kind));
        assert_eq!(kinds[0], vk::PhysicalDeviceType::DISCRETE_GPU);
        assert_eq!(kinds[2], vk::PhysicalDeviceType::CPU);
    }
}
