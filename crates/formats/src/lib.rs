//! Decodes the data formats used by Source games.
//!
//! Must not depend on rendering or windowing, so its tests run without a GPU.

pub mod bsp;
pub mod captions;
mod crc32;
mod dxt;
mod game_path;
pub mod graph;
pub mod keyvalues;
mod lzma;
pub mod model;
pub mod pakfile;
pub mod particles;
mod record;
pub mod scenes;
pub mod sound;
mod substance;
pub mod talker;
pub mod vmt;
pub mod vpk;
pub mod vtf;
mod warnings;
pub mod weapon;

pub use crc32::crc32;
pub use game_path::{GamePath, printable};
pub use substance::Substance;
pub use warnings::Warnings;
