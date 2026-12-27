//! Browser entry point for the exported Player.

pub mod bundle;

#[cfg(any(target_arch = "wasm32", test))]
mod material_budget;

#[cfg(any(target_arch = "wasm32", test))]
mod pointer_input;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "runner/frame/static_meshes.rs"]
mod static_meshes;

#[cfg(target_arch = "wasm32")]
mod runner;

#[cfg(target_arch = "wasm32")]
pub use runner::{boot_web_player, stop_web_player, verify_and_mount_deferred_file};
