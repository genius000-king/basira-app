//! The one part that is different on each system. `Desk` has the same functions everywhere.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{Desk, Node};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Desk, Node};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{Desk, Node};
