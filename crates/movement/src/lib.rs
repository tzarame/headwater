//! Moves the player through the map.
//!
//! Must not depend on rendering or windowing, so its tests run without a GPU.

mod carry;
mod collision;
mod ladder;
mod numbers;
mod player;
mod water;

pub use carry::{Moves, between, put};
pub use collision::{Body, Collision, Hit, Pieces, Touch, Who};
pub use numbers::{Numbers, PLACEHOLDERS};
pub use player::{Controls, GAP, Landing, Player, TICK};
pub use water::Water;
