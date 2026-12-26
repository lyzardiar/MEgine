//! Convert older scene versions and prepare canonical archive values.

use super::{SCENE_SCHEMA_VERSION, SceneAsset, SceneFormatError, SerializedDirLight, canvas_bindings, canvas_group, font, joints_3d, lighting_2d, particle_record_errors, tilemap};
use super::tilemap::SerializedTilemap;
use crate::{AnimationTarget2D, RectTransform, UiImage, UiTextOverflow};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::Path;

const TEXT_LINKS_SCHEMA_VERSION: u32 = 34;
const CONSTANT_FORCE_SCHEMA_VERSION: u32 = 70;

/// Preserve the exact bytes of an unchanged legacy document when saving back to it.
pub(super) fn matches_existing_scene_ron(path: &Path, canonical: &str, without_sprite_shape: bool, with_ui_text: bool) -> bool {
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
    // Earlier versions still get their usual save-time migration unless they contain literal markup.
    if header.schema_version < TEXT_LINKS_SCHEMA_VERSION - 1
        && !scene.entities.iter().filter_map(|record| record.ui_text.as_ref()).any(|text| text.text.contains('<') && text.text.contains('>'))
    { return false; }
    let Ok(scene) = scene_for_save(&scene) else { return false };
    ron::ser::to_string_pretty(scene.as_ref(), ron::ser::PrettyConfig::default()).is_ok_and(|text| text == canonical)
}

/// Early RON documents could omit the input focus color. Binary archives
/// carry the actual value and must never be recolored during migration.
pub(super) fn restore_legacy_input_focus(scene: &mut SceneAsset, text: &str) -> Result<(), SceneFormatError> {
    // InputField arrived in v10. The default changed during v80, whose
    // writer, like later writers, explicitly includes the authored color.
    if !(10..=80).contains(&scene.schema_version) { return Ok(()); }
    let current = super::SerializedUiInputField::default().focused_color;
    if !scene.entities.iter().filter_map(|row| row.ui_input_field.as_ref()).any(|input| input.focused_color == current) {
        return Ok(());
    }

    // Only the original RON can distinguish an omitted field from an
    // explicit choice of the current default, even within the same scene.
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
    // Inspect raw values before SpriteRenderer normalizes them during deserialization.
    ron::from_str::<SceneThresholds>(text).is_ok_and(|scene| scene.entities.into_iter().filter_map(|row| row.sprite)
        .any(|sprite| sprite.adaptive_threshold.to_bits() != me_base::sprite_geometry::effective_adaptive_threshold(sprite.adaptive_threshold).to_bits()))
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

pub(super) fn next_legacy_index(siblings: &mut HashMap<Option<u64>, u32>, parent_id: Option<u64>) -> u32 {
    let next = siblings.entry(parent_id).or_default();
    let index = *next;
    *next = index.saturating_add(1);
    index
}

pub(super) fn upgrade_scene_with_diagnostics(mut scene: SceneAsset, diagnostics: &mut super::SceneLoadDiagnostics) -> Result<SceneAsset, SceneFormatError> {
    let schema = scene.schema_version;
    let legacy_text = scene.schema_version < TEXT_LINKS_SCHEMA_VERSION;
    let shared_inline_fixture_version = scene.schema_version == TEXT_LINKS_SCHEMA_VERSION - 1;
    let legacy_focus = scene.schema_version < 13;
    let legacy_constant_force = scene.schema_version < CONSTANT_FORCE_SCHEMA_VERSION;
    match scene.schema_version {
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
            canvas_bindings::upgrade_legacy_button(button);
        }
    }
    if scene.entities.iter().any(|record| record.animation_player_2d.is_some()) {
        let ids: HashSet<_> = scene.entities.iter().map(|record| record.stable_id).collect();
        for record in &mut scene.entities {
            if let Some(player) = &mut record.animation_player_2d {
                let mut slots = HashSet::new();
                player.bindings.retain(|binding| binding.slot != 0 && slots.insert(binding.slot));
                player.speed = crate::animation_2d::valid_speed(player.speed);
                for binding in &mut player.bindings {
                    if let AnimationTarget2D::Entity(id) = binding.target && !ids.contains(&id) {
                        binding.target = AnimationTarget2D::Missing(id);
                    }
                }
            }
        }
    }
    super::validate_line_renderers(&scene.entities)?;
    for record in &mut scene.entities {
        if let Some(link) = &mut record.prefab_link { crate::prefab_diff::legacy::mark(link, schema); }
        if let (Some(mesh), Some(refs)) = (&mut record.mesh, &record.mesh_textures) { refs.clear_serialized_layers(mesh); }
        record.dir_light = record.dir_light.map(SerializedDirLight::normalized_shadows);
        record.ui_image = record.ui_image.take().map(UiImage::normalized);
        if let Some(camera) = &mut record.camera_target_texture { camera.set_target(camera.target()); }
        // Transitional inline sprite RON used v33 with explicit rich-text and link fields.
        let transitional_inline_text = shared_inline_fixture_version && record.ui_text.as_ref().is_some_and(crate::UiText::has_inline_sprite_data);
        if legacy_text && !transitional_inline_text {
            if let Some(text) = &mut record.ui_text { text.rich_text = false; }
            record.ui_text_links = None;
        }
        record.ui_text = record.ui_text.take().map(font::normalize_ui_text_fonts);
        record.ui_text_overflow = UiTextOverflow::canonical(record.ui_text_overflow);
        record.ui_shadow = record.ui_shadow.map(crate::UiShadow::normalized);
        record.ui_outline = record.ui_outline.map(crate::UiOutline::normalized);
        super::drag_drop::normalize(record);
        record.area_directional_force_2d = record.area_directional_force_2d.map(me_physics::AreaDirectionalForce2D::normalized);
        record.surface_effector_2d = record.surface_effector_2d.map(me_physics::SurfaceEffector2D::normalized);
        record.buoyancy_effector_2d = record.buoyancy_effector_2d.map(me_physics::BuoyancyEffector2D::normalized);
        super::physics_material::normalize(record);
        super::one_way::normalize_record(record);
        record.constant_force_2d = if legacy_constant_force { None } else { record.constant_force_2d.map(me_physics::ConstantForce2D::normalized) };
    }
    tilemap::validate_records(&scene.entities)?;
    canvas_group::normalize_records(&mut scene.entities);
    scene.normalize_script_records();
    canvas_bindings::normalize_standard_controls(&mut scene.entities);
    super::virtual_list::normalize_records(&mut scene.entities);
    joints_3d::normalize_bindings(&mut scene.entities);
    diagnostics.relative_joint_normalization = super::relative_joint_2d::normalize_records(&mut scene.entities);
    scene.entities.iter_mut().for_each(lighting_2d::normalize_layer_masks);
    Ok(scene)
}

pub(crate) fn scene_for_save(scene: &SceneAsset) -> Result<Cow<'_, SceneAsset>, SceneFormatError> {
    if let Some(err) = scene.entities.iter().flat_map(particle_record_errors).next() { return Err(err); }
    super::validate_line_renderers(&scene.entities)?;
    tilemap::validate_grid_sizes_for_save(&scene.entities)?;
    let normalize = scene.entities.iter().any(|record| record.rect_transform.is_some_and(RectTransform::rotation_needs_normalization)
        || record.sprite.as_ref().is_some_and(|sprite| sprite.adaptive_threshold.to_bits() != sprite.effective_adaptive_threshold().to_bits())
        || record.area_directional_force_2d.is_some_and(|value| !value.is_normalized())
        || record.dir_light.is_some_and(|light| light != light.normalized_shadows())
        || record.surface_effector_2d.is_some_and(|value| value != value.normalized())
        || record.constant_force_2d.is_some_and(|value| !value.is_normalized())
        || record.buoyancy_effector_2d.is_some_and(|value| !value.is_normalized())
        || super::physics_material::needs_normalization(record)
        || super::one_way::needs_normalization(record)
        || record.mesh.as_ref().zip(record.mesh_textures.as_ref()).is_some_and(|(mesh, refs)| refs.has_serialized_transient_layers(mesh))
        || record.ui_shadow.is_some_and(|value| value != value.normalized())
        || record.ui_outline.is_some_and(|value| value != value.normalized())
        || record.ui_text.as_ref().is_some_and(font::needs_normalization)
        || super::drag_drop::has_components(record)
        || record.ui_text_overflow == Some(UiTextOverflow::Legacy)
        || record.camera_target_texture.as_ref().is_some_and(|camera| {
            camera.target_guid.is_some_and(|guid| guid.is_zero()) || camera.target_path != camera.target_path.trim()
        })
        || record.ui_image.as_ref().is_some_and(|image| {
            let fill = image.fill.normalized();
            fill.origin != image.fill.origin || fill.amount.to_bits() != image.fill.amount.to_bits()
                || image.render_texture_guid.is_some_and(|guid| guid.is_zero()) || image.render_texture_path != image.render_texture_path.trim()
        })) || super::virtual_list::needs_normalization(&scene.entities);
    if scene.schema_version == SCENE_SCHEMA_VERSION && !normalize && !super::relative_joint_2d::needs_record_normalization(&scene.entities)
        && scene.entities.iter().all(|record| record.animation_player_2d.is_none() && !record.has_scripts() && !lighting_2d::needs_mask_normalization(record)
            && !canvas_bindings::has_standard_control_bindings(record) && !canvas_group::needs_normalization(record) && !joints_3d::has_joint(record))
    {
        tilemap::validate_records(&scene.entities)?;
        if scene.entities.iter().all(|record| record.tilemap.as_ref().is_none_or(SerializedTilemap::is_canonical)) {
            return Ok(Cow::Borrowed(scene));
        }
    }
    let mut scene = upgrade_scene_with_diagnostics(scene.clone(), &mut super::SceneLoadDiagnostics::default())?;
    for record in &mut scene.entities {
        record.rect_transform = record.rect_transform.map(RectTransform::normalized);
        if let Some(sprite) = &mut record.sprite { sprite.adaptive_threshold = sprite.effective_adaptive_threshold(); }
        if let Some(tilemap) = &mut record.tilemap { tilemap.canonicalize(); }
    }
    Ok(Cow::Owned(scene))
}
