//! Authored screen-camera stacking data shared with scene and presentation code.

use crate::RuntimeEntityBinding;
use me_ecs::Component;

#[derive(Component, Clone, Debug, Eq, PartialEq)]
pub struct CameraStack2D {
    pub enabled: bool,
    pub base_layer_mask: u32,
    pub overlays: Vec<CameraStackOverlay2D>,
}

impl Default for CameraStack2D {
    fn default() -> Self { Self { enabled: true, base_layer_mask: u32::MAX, overlays: Vec::new() } }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CameraStackOverlay2D {
    pub camera: RuntimeEntityBinding,
    pub layer_mask: u32,
}

impl Default for CameraStackOverlay2D {
    fn default() -> Self { Self { camera: RuntimeEntityBinding::Unassigned, layer_mask: u32::MAX } }
}
