//! Binary scene loader strictly accepting the current `MSCEN114` schema.

pub use super::SCENE_BIN_MAGIC;
pub use crate::preview::{self, read_binary_scene_preview};
pub use me_scene::format::{encode_scene_bin, save_scene_bin};
pub use me_scene::format::binary::{
    decode_scene_bin, decode_scene_bin_with_diagnostics, load_scene_bin,
    load_scene_bin_bytes_with_diagnostics, load_scene_bin_with_diagnostics,
};
