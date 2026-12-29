//! Basira's hands: they see what is on the screen by its names, and click, type and drag.
//!
//! Everything that differs between Linux, Windows and macOS stands in `desk/`. All the rest is one and the same.

pub mod desk;
mod draw;
pub mod find;
pub mod gate;
pub mod keys;
#[cfg(target_os = "linux")]
mod letters;
mod palette;
pub mod screen;
pub mod spots;
pub mod steps;

pub use desk::Desk;
pub use gate::{Kind, Rule, Rules};
pub use screen::{Element, Rect, Role, Window};
pub use steps::{Ask, Hands, Quick};
