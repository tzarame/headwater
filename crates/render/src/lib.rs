//! Draws the map with Vulkan.
//!
//! Needs Vulkan 1.0 and nothing else; whatever a device can do beyond that is optional, also the rays
//! for reflections.

mod around;
mod behind;
mod camera;
mod clock;
mod color;
mod compute;
mod gpu;
mod look;
mod memory;
mod mirror;
mod moving;
mod overlay;
mod picture;
mod rays;
mod scene;
mod screens;
mod shades;
mod shadow;
mod soft;
mod target;
mod walls;
mod window;

pub use camera::{USUAL_FIELD, films, pixel, second, sees, set_field, set_near, set_zoom};
pub use gpu::{Gpu, Options, WindowSource, validation_errors};
pub use picture::PictureRenderer;
pub use rays::RayLevel;
pub use scene::Finish;
pub use window::WindowRenderer;
