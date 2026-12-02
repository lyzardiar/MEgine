//! Browser entry point for the exported Player.

pub mod bundle;

#[cfg(target_arch = "wasm32")]
mod runner;

#[cfg(target_arch = "wasm32")]
pub use runner::{boot_web_player, verify_and_mount_deferred_file};
