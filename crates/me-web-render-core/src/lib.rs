//! Lightweight WebGPU pure rendering core exposing direct PBR scene control.

pub mod core;

#[cfg(target_arch = "wasm32")]
mod web;

pub use core::{CoreScene, TextureRole, decode_cooked_mesh};
#[cfg(target_arch = "wasm32")]
pub use web::WebRenderCore;
