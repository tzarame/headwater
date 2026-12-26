//! Window, input and everything else specific to the operating system.

mod buttons;
mod desktop;
mod folders;
mod pads;
mod sound;
mod window;

pub use buttons::{Button, Pad};
pub use desktop::{ask, documents_folder, show_file, system, tell};
pub use folders::{is_inside, language, log_folder, saves_folder, settings_folder, steam_folders};
pub use pads::{Labels, PadKind};
pub use sdl3::keyboard::Scancode;
pub use sound::SoundOutput;
pub use window::{Event, Input, Window, local_time};
