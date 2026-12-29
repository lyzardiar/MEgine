//! Convert older scene versions (v2–v97) to the current `SCENE_SCHEMA_VERSION`.

use super::{SCENE_SCHEMA_VERSION, SceneAsset, SceneFormatError, SceneLoadDiagnostics, scene_for_save};
use std::collections::HashMap;
use std::path::Path;

const TEXT_LINKS_SCHEMA_VERSION: u32 = 34;
const CONSTANT_FORCE_SCHEMA_VERSION: u32 = 70;

/// Preserve the exact bytes of an unchanged legacy document when saving back to it.
pub(super) fn matches_existing_scene_ron(
    path: &Path,
    canonical: &str,
    without_sprite_shape: bool,
    with_ui_text: bool,
) -> bool {
    #[derive(serde::Deserialize)]
    struct Header { schema_version: u32 }
    let Ok(existing) = std::fs::read_to_string(path) else { return false };
    if existing == canonical { return true; }
    if existing.contains("adaptive_threshold") && has_noncanonical_sprite_threshold(&existing) { return false; }
    let Ok(header) = ron::from_str::<Header>(&existing) else { return false };
    if header.schema_version == 72 && without_sprite_shape {
        let Ok(scene) = super::decode_scene_ron(&existing) else { return false; };
        if scene.entities.iter().any(|record| record.particle_system_2d.is_some()) { return false; }
        let Ok(scene) = scene_for_save(&scene) else { return false; };
        return ron::ser::to_string_pretty(scene.as_ref(), ron::ser::PrettyConfig::default()).is_ok_and(|text| text == canonical);
    }
    if !with_ui_text { return false; }
    if header.schema_version == 48 {
        let Ok(scene) = super::decode_scene_ron(&existing) else { return false; };
        return ron::ser::to_string_pretty(&scene, ron::ser::PrettyConfig::default()).is_ok_and(|text| text == canonical);
    }
    if !(2..TEXT_LINKS_SCHEMA_VERSION).contains(&header.schema_version) { return false; }
    let Ok(scene) = super::decode_scene_ron(&existing) else { return false };
    if header.schema_version < TEXT_LINKS_SCHEMA_VERSION - 1
        && !scene.entities.iter().filter_map(|record| record.ui_text.as_ref()).any(|text| text.text.contains('<') && text.text.contains('>'))
    { return false; }
    let Ok(scene) = scene_for_save(&scene) else { return false };
    ron::ser::to_string_pretty(scene.as_ref(), ron::ser::PrettyConfig::default()).is_ok_and(|text| text == canonical)
}

/// Early RON documents could omit the input focus color. Binary archives
/// carry the actual value and must never be recolored during migration.
pub(super) fn restore_legacy_input_focus(scene: &mut SceneAsset, text: &str) -> Result<(), SceneFormatError> {
    if !(10..=80).contains(&scene.schema_version) { return Ok(()); }
    let current = super::SerializedUiInputField::default().focused_color;
    if !scene.entities.iter().filter_map(|row| row.ui_input_field.as_ref()).any(|input| input.focused_color == current) {
        return Ok(());
    }

    #[derive(serde::Deserialize)]
    #[serde(rename = "SceneAsset")]
    struct Colors { entities: Vec<Row> }
    #[derive(serde::Deserialize)]
    #[serde(rename = "EntityRecord")]
    struct Row { ui_input_field: Option<Input> }
    #[derive(serde::Deserialize)]
    #[serde(rename = "UiInputFieldData")]
    struct Input {
        #[serde(default = "legacy_color")]
        focused_color: [f32; 4],
    }
    fn legacy_color() -> [f32; 4] { [0.12, 0.16, 0.24, 1.0] }

    let colors: Colors = ron::from_str(text)?;
    for (record, row) in scene.entities.iter_mut().zip(colors.entities) {
        if let (Some(input), Some(authored)) = (&mut record.ui_input_field, row.ui_input_field) {
            input.focused_color = authored.focused_color;
        }
    }
    Ok(())
}

fn has_noncanonical_sprite_threshold(text: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct SceneThresholds { entities: Vec<EntityThreshold> }
    #[derive(serde::Deserialize)]
    struct EntityThreshold { sprite: Option<SpriteThreshold> }
    #[derive(serde::Deserialize)]
    struct SpriteThreshold {
        #[serde(default)]
        adaptive_threshold: f32,
    }
    ron::from_str::<SceneThresholds>(text).is_ok_and(|scene| {
        scene.entities.into_iter().filter_map(|row| row.sprite).any(|sprite| {
            sprite.adaptive_threshold.to_bits()
                != me_base::sprite_geometry::effective_adaptive_threshold(sprite.adaptive_threshold).to_bits()
        })
    })
}

pub(super) fn next_legacy_index(siblings: &mut HashMap<Option<u64>, u32>, parent_id: Option<u64>) -> u32 {
    let next = siblings.entry(parent_id).or_default();
    let index = *next;
    *next = index.saturating_add(1);
    index
}

pub(super) fn upgrade_scene_with_diagnostics(
    mut scene: SceneAsset,
    diagnostics: &mut SceneLoadDiagnostics,
) -> Result<SceneAsset, SceneFormatError> {
    let schema = scene.schema_version;
    let legacy_text = schema < TEXT_LINKS_SCHEMA_VERSION;
    let shared_inline_fixture_version = schema == TEXT_LINKS_SCHEMA_VERSION - 1;
    let legacy_focus = schema < 13;
    let legacy_constant_force = schema < CONSTANT_FORCE_SCHEMA_VERSION;
    match schema {
        SCENE_SCHEMA_VERSION => {}
        3..SCENE_SCHEMA_VERSION => scene.schema_version = SCENE_SCHEMA_VERSION,
        2 => {
            let mut siblings = HashMap::new();
            for record in &mut scene.entities {
                record.sibling_index = next_legacy_index(&mut siblings, record.parent_id);
            }
            scene.schema_version = SCENE_SCHEMA_VERSION;
        }
        version => return Err(SceneFormatError::UnsupportedVersion(version)),
    }
    if legacy_focus {
        for button in scene.entities.iter_mut().filter_map(|record| record.ui_button.as_mut()) {
            me_scene::format::upgrade_legacy_button(button);
        }
    }
    for record in &mut scene.entities {
        if let Some(link) = &mut record.prefab_link {
            me_scene::format::mark_legacy_prefab_schema(link, schema);
        }
        // Transitional inline sprite RON used v33 with explicit rich-text and link fields.
        let transitional_inline_text = shared_inline_fixture_version
            && record.ui_text.as_ref().is_some_and(crate::UiText::has_inline_sprite_data);
        if legacy_text && !transitional_inline_text {
            if let Some(text) = &mut record.ui_text { text.rich_text = false; }
            record.ui_text_links = None;
        }
        if legacy_constant_force {
            record.constant_force_2d = None;
        }
    }
    let scene = me_scene::format::normalize_current_scene_with_diagnostics(scene, diagnostics)?;
    diagnostics.source_schema_version = schema;
    Ok(scene)
}

#[test]
fn sprite_adaptive_archive_checks_raw_threshold_before_preserving_legacy_text() {
    let legacy_scene = |sprite: &str| format!(r#"(schema_version: 72, entities: [(name: "adaptive_threshold"), {sprite}])"#);
    assert!(!has_noncanonical_sprite_threshold(&legacy_scene("(sprite: Some((draw_mode: Tiled)))")));
    assert!(!has_noncanonical_sprite_threshold(&legacy_scene("(sprite: Some((adaptive_threshold: 0.75)))")));
    assert!(has_noncanonical_sprite_threshold(&legacy_scene("(sprite: Some((adaptive_threshold: -1.0)))")));
    assert!(has_noncanonical_sprite_threshold(&legacy_scene("(sprite: Some((adaptive_threshold: -0.0)))")));
    assert!(has_noncanonical_sprite_threshold(&legacy_scene("(sprite: Some((adaptive_threshold: NaN)))")));
}
