//! Multi-window descriptors and platform events (supporting floating dock windows in M2.5).

use crate::input::{KeyCode, MouseButton};
use me_base::{UVec2, Vec2};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct WindowId(pub u64);

#[derive(Clone, Debug)]
pub struct WindowConfig {
    pub title: String,
    pub logical_size: UVec2,
    pub resizable: bool,
    pub decorated: bool,
    pub vsync: bool,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "MEngine v2".to_owned(),
            logical_size: UVec2::new(1600, 900),
            resizable: true,
            decorated: true,
            vsync: true,
        }
    }
}

#[derive(Clone, Debug)]
pub enum PlatformEvent {
    Resized { window: WindowId, physical_size: UVec2 },
    ScaleFactorChanged { window: WindowId, scale_factor: f64 },
    CloseRequested { window: WindowId },
    Focused { window: WindowId, focused: bool },
    RedrawRequested { window: WindowId },
    Keyboard { window: WindowId, key: KeyCode, pressed: bool },
    MouseButton { window: WindowId, button: MouseButton, pressed: bool },
    CursorMoved { window: WindowId, position: Vec2 },
    MouseWheel { window: WindowId, delta: Vec2 },
    ImePreedit { window: WindowId, text: String, cursor: Option<(usize, usize)> },
    ImeCommit { window: WindowId, text: String },
    DroppedFile { window: WindowId, path: PathBuf },
    Suspended,
    Resumed,
}
