//! Normalize and validate current-version (`SCENE_SCHEMA_VERSION`) scene records.

use super::{
    SCENE_SCHEMA_VERSION, SceneAsset, SceneFormatError, SceneLoadDiagnostics, SerializedDirLight,
    canvas_bindings, canvas_group, font, joints_2d, joints_3d, lighting_2d, particle_record_errors, tilemap,
};
use super::tilemap::SerializedTilemap;
use crate::{AnimationTarget2D, RectTransform, UiImage, UiTextOverflow};
use std::borrow::Cow;
use std::collections::HashSet;

pub fn normalize_current_scene_with_diagnostics(
    mut scene: SceneAsset,
    diagnostics: &mut SceneLoadDiagnostics,
) -> Result<SceneAsset, SceneFormatError> {
    if scene.schema_version != SCENE_SCHEMA_VERSION {
        return Err(SceneFormatError::UnsupportedVersion(scene.schema_version));
    }
    super::validate_line_renderers(&scene.entities)?;
    super::legacy_animation::validate_motions(&scene.entities)?;
    super::legacy_animation::validate_timeline_curves(&scene.entities)?;
    normalize_scene_body(&mut scene, diagnostics)?;
    Ok(scene)
}

fn normalize_scene_body(
    scene: &mut SceneAsset,
    diagnostics: &mut SceneLoadDiagnostics,
) -> Result<(), SceneFormatError> {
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
    for record in &mut scene.entities {
        if let (Some(mesh), Some(refs)) = (&mut record.mesh, &record.mesh_textures) {
            refs.clear_serialized_layers(mesh);
        }
        if let Some(decal) = &mut record.decal_projector {
            *decal = super::decals::normalized(decal);
        }
        record.reflection_probe = record.reflection_probe.map(|probe| probe.normalized());
        record.dir_light = record.dir_light.map(SerializedDirLight::normalized_shadows);
        record.ui_image = record.ui_image.take().map(UiImage::normalized);
        if let Some(camera) = &mut record.camera_target_texture {
            camera.set_target(camera.target());
        }
        record.ui_text = record.ui_text.take().map(|text| font::normalize_ui_text_fonts(text).normalized_sdf());
        record.ui_text_overflow = UiTextOverflow::canonical(record.ui_text_overflow);
        record.ui_shadow = record.ui_shadow.map(crate::UiShadow::normalized);
        record.ui_outline = record.ui_outline.map(crate::UiOutline::normalized);
        super::drag_drop::normalize(record);
        if let Some(tooltip) = &mut record.ui_tooltip { tooltip.normalize(); }
        record.area_directional_force_2d = record.area_directional_force_2d.map(me_physics::AreaDirectionalForce2D::normalized);
        record.surface_effector_2d = record.surface_effector_2d.map(me_physics::SurfaceEffector2D::normalized);
        record.buoyancy_effector_2d = record.buoyancy_effector_2d.map(me_physics::BuoyancyEffector2D::normalized);
        super::physics_material::normalize(record);
        super::one_way::normalize_record(record);
        record.constant_force_2d = record.constant_force_2d.map(me_physics::ConstantForce2D::normalized);
    }
    tilemap::validate_records(&scene.entities)?;
    canvas_group::normalize_records(&mut scene.entities);
    scene.normalize_script_records();
    canvas_bindings::normalize_standard_controls(&mut scene.entities);
    super::virtual_list::normalize_records(&mut scene.entities);
    joints_2d::normalize_bindings(&mut scene.entities);
    joints_3d::normalize_bindings(&mut scene.entities);
    diagnostics.relative_joint_normalization = super::relative_joint_2d::normalize_records(&mut scene.entities);
    scene.entities.iter_mut().for_each(lighting_2d::normalize_layer_masks);
    Ok(())
}

fn validate_save_records(scene: &SceneAsset) -> Result<(), SceneFormatError> {
    if let Some(err) = scene.entities.iter().flat_map(particle_record_errors).next() {
        return Err(err);
    }
    super::validate_line_renderers(&scene.entities)?;
    super::legacy_animation::validate_motions(&scene.entities)?;
    super::legacy_animation::validate_timeline_curves(&scene.entities)?;
    tilemap::validate_grid_sizes_for_save(&scene.entities)?;
    Ok(())
}

fn normalize_save_fields(scene: &mut SceneAsset) {
    for record in &mut scene.entities {
        record.rect_transform = record.rect_transform.map(RectTransform::normalized);
        if let Some(sprite) = &mut record.sprite {
            sprite.adaptive_threshold = sprite.effective_adaptive_threshold();
        }
        if let Some(tilemap) = &mut record.tilemap {
            tilemap.canonicalize();
        }
    }
}

pub(crate) fn normalize_scene_for_save_in_place(scene: &mut SceneAsset) -> Result<(), SceneFormatError> {
    validate_save_records(scene)?;
    scene.schema_version = SCENE_SCHEMA_VERSION;
    normalize_scene_body(scene, &mut SceneLoadDiagnostics::default())?;
    normalize_save_fields(scene);
    Ok(())
}

pub fn scene_for_save(scene: &SceneAsset) -> Result<Cow<'_, SceneAsset>, SceneFormatError> {
    validate_save_records(scene)?;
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
        || record.decal_projector.as_ref().is_some_and(|decal| decal.albedo_tex != 0 || decal.normal_tex != 0 || decal.orm_tex != 0 || *decal != decal.normalized())
        || record.reflection_probe.is_some_and(|probe| probe != probe.normalized())
        || record.ui_shadow.is_some_and(|value| value != value.normalized())
        || record.ui_outline.is_some_and(|value| value != value.normalized())
        || record.ui_text.as_ref().is_some_and(|text| font::needs_normalization(text) || text.sdf_needs_normalization())
        || super::drag_drop::has_components(record)
        || record.ui_tooltip.is_some()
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
            && !canvas_bindings::has_standard_control_bindings(record) && !canvas_group::needs_normalization(record) && !joints_2d::has_joint(record) && !joints_3d::has_joint(record))
    {
        tilemap::validate_records(&scene.entities)?;
        if scene.entities.iter().all(|record| record.tilemap.as_ref().is_none_or(SerializedTilemap::is_canonical)) {
            return Ok(Cow::Borrowed(scene));
        }
    }
    let mut scene = scene.clone();
    scene.schema_version = SCENE_SCHEMA_VERSION;
    normalize_scene_body(&mut scene, &mut SceneLoadDiagnostics::default())?;
    normalize_save_fields(&mut scene);
    Ok(Cow::Owned(scene))
}
