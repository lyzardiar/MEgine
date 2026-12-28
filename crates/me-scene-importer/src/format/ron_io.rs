//! Legacy-aware RON scene reader and byte-preserving save helper.

use super::{SceneAsset, SceneFormatError, SceneLoadDiagnostics, upgrade, upgrade_scene_with_diagnostics};
use std::path::Path;

/// Prepare canonical RON for a destination, or return `None` to keep an unchanged text scene's bytes.
pub fn prepare_scene_ron_save(path: &Path, scene: &SceneAsset) -> Result<Option<String>, SceneFormatError> {
    let text = me_scene::format::prepare_scene_ron_canonical(path, scene)?;
    let preserve_bytes = upgrade::matches_existing_scene_ron(
        path,
        &text,
        scene.entities.iter().all(|record| record.sprite_shape_2d.is_none()),
        scene.entities.iter().any(|record| record.ui_text.is_some()),
    );
    Ok((!preserve_bytes).then_some(text))
}

pub fn save_scene_ron(path: &Path, scene: &SceneAsset) -> Result<(), SceneFormatError> {
    let Some(text) = prepare_scene_ron_save(path, scene)? else { return Ok(()) };
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

pub fn load_scene_ron(path: &Path) -> Result<SceneAsset, SceneFormatError> {
    load_scene_ron_with_diagnostics(path).map(|(scene, _)| scene)
}

pub fn load_scene_ron_with_diagnostics(
    path: &Path,
) -> Result<(SceneAsset, SceneLoadDiagnostics), SceneFormatError> {
    load_scene_ron_bytes_with_diagnostics(path, &std::fs::read(path)?)
}

pub fn load_scene_ron_bytes_with_diagnostics(
    path: &Path,
    bytes: &[u8],
) -> Result<(SceneAsset, SceneLoadDiagnostics), SceneFormatError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let mut diagnostics = SceneLoadDiagnostics::default();
    let scene = decode_scene_ron_with_diagnostics(text, &mut diagnostics)?;
    Ok((me_scene::format::resolve_and_backfill_scene_ron(path, scene), diagnostics))
}

/// Decode in memory without loading external assets, repairing paths or writing files.
pub fn decode_scene_ron(text: &str) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_ron_with_diagnostics(text, &mut SceneLoadDiagnostics::default())
}

pub fn decode_scene_ron_with_diagnostics(
    text: &str,
    diagnostics: &mut SceneLoadDiagnostics,
) -> Result<SceneAsset, SceneFormatError> {
    let mut scene: SceneAsset = ron::from_str(text)?;
    upgrade::restore_legacy_input_focus(&mut scene, text)?;
    upgrade_scene_with_diagnostics(scene, diagnostics)
}
