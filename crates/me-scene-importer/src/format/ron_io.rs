//! Current-schema RON scene loader and save helper delegated to `me_scene::format`.

use super::{SCENE_SCHEMA_VERSION, SceneAsset, SceneFormatError, SceneLoadDiagnostics};
pub use me_scene::format::{
    decode_scene_ron, load_scene_ron, load_scene_ron_bytes_with_diagnostics,
    load_scene_ron_with_diagnostics, prepare_scene_ron_save, save_scene_ron,
};

pub fn decode_scene_ron_with_diagnostics(
    text: &str,
    diagnostics: &mut SceneLoadDiagnostics,
) -> Result<SceneAsset, SceneFormatError> {
    let scene: SceneAsset = ron::from_str(text)?;
    if scene.schema_version != SCENE_SCHEMA_VERSION {
        return Err(SceneFormatError::UnsupportedVersion(scene.schema_version));
    }
    me_scene::format::normalize_current_scene_with_diagnostics(scene, diagnostics)
}
