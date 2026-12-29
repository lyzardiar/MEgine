use super::{
    SCENE_SCHEMA_VERSION, SceneAsset, SceneFormatError, SceneLoadDiagnostics,
    normalize_current_scene_with_diagnostics, scene_for_save,
};
use std::path::Path;

/// Format canonical current-version RON for a destination without preserving legacy bytes.
pub fn prepare_scene_ron_canonical(path: &Path, scene: &SceneAsset) -> Result<String, SceneFormatError> {
    let mut scene = scene_for_save(scene)?;
    crate::render_texture_binding::refresh_for_save(path, &mut scene);
    #[cfg(feature = "navigation")]
    crate::navigation::registry::refresh_scene_navmesh_for_save(path, &mut scene);
    Ok(ron::ser::to_string_pretty(scene.as_ref(), ron::ser::PrettyConfig::default())?)
}

/// Prepare canonical RON for a destination, or return `None` if the existing file already matches.
pub fn prepare_scene_ron_save(path: &Path, scene: &SceneAsset) -> Result<Option<String>, SceneFormatError> {
    let text = prepare_scene_ron_canonical(path, scene)?;
    let preserve_bytes = std::fs::read_to_string(path).is_ok_and(|existing| existing == text);
    Ok((!preserve_bytes).then_some(text))
}

pub fn resolve_and_backfill_scene_ron(path: &Path, mut scene: SceneAsset) -> SceneAsset {
    crate::physics_material_3d::resolve_scene(path, &mut scene);
    crate::render_texture_binding::backfill_for_load(path, scene)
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
    Ok((resolve_and_backfill_scene_ron(path, scene), diagnostics))
}

/// Decode in memory without loading external assets, repairing paths or writing files.
pub fn decode_scene_ron(text: &str) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_ron_with_diagnostics(text, &mut SceneLoadDiagnostics::default())
}

/// Test-only helper for non-legacy subsystem tests that load tracked `assets/*.mscene.ron` fixtures.
#[cfg(test)]
pub(crate) fn load_fixture_ron_as_current(path: &Path) -> Result<SceneAsset, SceneFormatError> {
    let text = std::fs::read_to_string(path)?;
    let mut scene: SceneAsset = ron::from_str(&text)?;
    scene.schema_version = SCENE_SCHEMA_VERSION;
    let scene = normalize_current_scene_with_diagnostics(scene, &mut SceneLoadDiagnostics::default())?;
    Ok(resolve_and_backfill_scene_ron(path, scene))
}

#[cfg(test)]
pub(crate) fn fixture_ron_bytes_as_current(bytes: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(bytes).expect("utf-8 fixture ron");
    let mut scene: SceneAsset = ron::from_str(text).expect("valid fixture ron");
    scene.schema_version = SCENE_SCHEMA_VERSION;
    ron::to_string(&scene).expect("serialize fixture ron").into_bytes()
}

fn decode_scene_ron_with_diagnostics(
    text: &str,
    diagnostics: &mut SceneLoadDiagnostics,
) -> Result<SceneAsset, SceneFormatError> {
    let scene: SceneAsset = ron::from_str(text)?;
    if scene.schema_version != SCENE_SCHEMA_VERSION {
        return Err(SceneFormatError::UnsupportedVersion(scene.schema_version));
    }
    normalize_current_scene_with_diagnostics(scene, diagnostics)
}

#[cfg(test)]
#[test]
fn ron_decoder_rejects_legacy_versions() {
    for ver in [2u32, 33, 69, 95] {
        let text = format!(r#"(schema_version: {ver}, name: "Old", entities: [])"#);
        assert!(matches!(
            decode_scene_ron(&text),
            Err(SceneFormatError::UnsupportedVersion(v)) if v == ver
        ));
    }
    let current = format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "Current", entities: [])"#);
    let (scene, diagnostics) = decode_scene_ron(&current).map(|s| (s, SceneLoadDiagnostics::default())).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(!diagnostics.upgraded_from_legacy());
}
