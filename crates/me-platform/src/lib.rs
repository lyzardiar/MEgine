//! MEngine v2 Layer-2 Platform abstraction (physically zero ECS dependency).
//!
//! Provides unified input & IME state, multi-window surface descriptors (supporting
//! floating dock windows in M2.5), and a sandboxed overlay Virtual Filesystem (`Vfs`).

pub mod action_eval;
pub mod action_model;
pub mod action_rebind;
pub mod clipboard;
pub mod dialog;
pub mod gamepad;
pub mod input;
#[cfg(all(feature = "winit", not(target_arch = "wasm32")))]
pub mod redraw_pacer;
pub mod text_input;
pub mod vfs;
#[cfg(target_os = "android")]
pub mod vfs_android;
pub mod vfs_pak;
pub mod window;

pub use gamepad::{AxisDirection, DirectionRepeatState, GamepadAxis, GamepadButton, GamepadButtonSet, GamepadId, GamepadState, NativeGamepads, NavDirection, NavMove, NavMoveSet, StickCardinalState};
pub use input::{ImeState, InputState, KeyCode, Modifiers, MouseButton};
pub use vfs::{FileStamp, MemoryMount, Vfs, VfsError, VfsMount};
#[cfg(not(target_arch = "wasm32"))]
pub use vfs::OsDirectoryMount;
pub use vfs_pak::{MEPAK_MAGIC, PakArchiveMount, PakError, write_pak_bytes, write_pak_file};
pub use window::{PlatformEvent, WindowConfig, WindowId};
