//! Read bounded authoring data from checked current scene archives.

use super::{ArchivedSceneAsset, SCENE_BIN_MAGIC, SCENE_SCHEMA_VERSION, SceneFormatError};
use crate::format::{SerializedMeshRenderer, SerializedUiCanvas};
use crate::{MeshTextureRefs, RectTransform, UiImage};
use me_render::{Camera3D, SpriteRenderer};
use rkyv::{
    Archive, Deserialize,
    api::{access_with_context, high::HighDeserializer},
    option::ArchivedOption,
    rancor::Error,
    util::AlignedVec,
    validation::{Validator, archive::ArchiveValidator, shared::SharedValidator},
};
use std::{mem::align_of, num::NonZeroUsize};

const MAX_BYTES: usize = 512 * 1024;
const MAX_ARCHIVE_DEPTH: NonZeroUsize = NonZeroUsize::new(16).unwrap();

/// The components consumed by the same static renderer as RON asset previews.
pub struct BinaryPreviewNode {
    pub stable_id: u64,
    pub active: bool,
    pub parent_id: Option<u64>,
    pub sibling_index: u32,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub sprite: Option<SpriteRenderer>,
    pub camera: Option<Camera3D>,
    pub camera_target_texture: bool,
    pub virtual_camera_2d: bool,
    pub rect_transform: Option<RectTransform>,
    pub ui_canvas: Option<SerializedUiCanvas>,
    pub ui_image: Option<UiImage>,
    pub mesh: Option<SerializedMeshRenderer>,
    pub mesh_textures: Option<MeshTextureRefs>,
    pub unsupported_components: bool,
    pub unsupported_mesh_components: bool,
}

/// Decode current static-renderer fields. Legacy archives go through `me-scene-importer`.
pub fn read_binary_scene_preview(
    bytes: &[u8],
    max_entities: usize,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<BinaryPreviewNode>, SceneFormatError> {
    if bytes.len() > MAX_BYTES || cancelled() {
        return Err(SceneFormatError::Binary(
            "preview archive budget exceeded or cancelled".into(),
        ));
    }
    let (magic, payload) = bytes.split_at_checked(8).ok_or_else(unsupported)?;
    if magic != SCENE_BIN_MAGIC {
        return Err(unsupported());
    }
    read_current(payload, max_entities, &cancelled)
}

fn unsupported() -> SceneFormatError {
    SceneFormatError::Binary("unsupported binary scene preview format".into())
}

pub fn entity_array_reaches_root<E, S>(entities: &[E], root: &S) -> bool {
    if entities.is_empty() { return true; }
    // The writer serializes the entity array last, immediately before root alignment.
    // Bytecheck alone can accept a smaller array layout that leaves trailing fields unread.
    let end = entities.as_ptr_range().end.addr();
    end.next_multiple_of(std::mem::align_of::<S>()) == std::ptr::from_ref(root).addr()
}

pub fn read_layout<S, E>(
    payload: &[u8],
    version: u32,
    max_entities: usize,
    cancelled: &dyn Fn() -> bool,
    rows: impl FnOnce(&S) -> (u32, &[E]),
    read: impl Fn(&E) -> Result<BinaryPreviewNode, SceneFormatError>,
) -> Result<Vec<BinaryPreviewNode>, SceneFormatError>
where
    S: rkyv::Portable + for<'a> rkyv::bytecheck::CheckBytes<rkyv::api::high::HighValidator<'a, Error>>,
{
    // Align the payload rather than the file header. Callers can supply an arbitrary slice.
    let mut aligned = AlignedVec::<16>::new();
    let payload = if payload.as_ptr().align_offset(align_of::<S>()) == 0 {
        payload
    } else {
        aligned.extend_from_slice(payload);
        aligned.as_slice()
    };
    let mut validator = Validator::new(
        ArchiveValidator::with_max_depth(payload, Some(MAX_ARCHIVE_DEPTH)),
        SharedValidator::new(),
    );
    let scene = access_with_context::<S, _, Error>(payload, &mut validator)
        .map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    let (actual, entities) = rows(scene);
    if actual != version {
        return Err(SceneFormatError::UnsupportedVersion(actual));
    }
    if entities.is_empty() || entities.len() > max_entities {
        return Err(SceneFormatError::Binary("preview entity count exceeds its budget".into()));
    }
    if !entity_array_reaches_root(entities, scene) {
        return Err(SceneFormatError::Binary("unexpected preview entity layout".into()));
    }
    entities.iter().map(|entity| {
        if cancelled() {
            return Err(SceneFormatError::Binary("static preview cancelled".into()));
        }
        read(entity)
    }).collect()
}

pub fn read_option<T: Archive>(
    value: &ArchivedOption<T::Archived>,
) -> Result<Option<T>, SceneFormatError>
where
    T::Archived: Deserialize<T, HighDeserializer<Error>>,
{
    value
        .as_ref()
        .map(rkyv::deserialize::<T, Error>)
        .transpose()
        .map_err(|error| SceneFormatError::Binary(error.to_string()))
}

fn read_current(
    payload: &[u8],
    limit: usize,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<BinaryPreviewNode>, SceneFormatError> {
    read_layout::<ArchivedSceneAsset, _>(
        payload,
        SCENE_SCHEMA_VERSION,
        limit,
        cancelled,
        |root| (u32::from(root.schema_version), root.entities.as_slice()),
        |row| {
            let mesh: Option<SerializedMeshRenderer> = read_option(&row.mesh)?;
            let visible_mesh = mesh.as_ref().is_some_and(|mesh| {
                mesh.enabled && mesh.cast_shadows != me_render::ShadowCastingMode::ShadowsOnly as u8
            });
            let unsupported_components = row.sprite_skin_2d.is_some()
                || row.sprite_mask_2d.is_some()
                || row.sorting_group.is_some()
                || row.tilemap.is_some()
                || row.sprite_shape_2d.is_some()
                || row.prefab_link.is_some()
                || row.camera_stack_2d.is_some()
                || row.virtual_camera_rig_2d.is_some()
                || row.ui_raw_image.is_some()
                || row.ui_text.is_some()
                || row.ui_mask.is_some()
                || row.ui_rect_mask_2d.is_some()
                || row.ui_scroll_rect.is_some()
                || row.ui_progress_bar.is_some()
                || row.layout_group.is_some()
                || row.content_size_fitter.is_some()
                || row.aspect_ratio_fitter.is_some()
                || row.ui_canvas_group.is_some();
            let unsupported_mesh_components = row.ui_button.is_some()
                || ((row.static_mesh_3d.is_some() || row.skinned_mesh_3d.is_some())
                    && (mesh.is_none() || visible_mesh))
                || row.lod_group.is_some()
                || row.animation_player_2d.is_some()
                || row.animator_controller.is_some()
                || row.rig_3d.is_some()
                || row.timeline_player.is_some()
                || row.particle_system_2d.is_some()
                || row.particle_system_3d.is_some()
                || row.particle_modules_3d.is_some()
                || row.render_target_layers_3d.is_some()
                || row.decal_projector.is_some()
                || row.reflection_probe.is_some()
                || row.water_surface_3d.is_some()
                || row.foliage_sway_3d.is_some()
                || row.instanced_foliage_3d.is_some()
                || row.advanced_pbr_3d.is_some()
                || row.morph_targets_3d.is_some()
                || row.humanoid_avatar_3d.is_some()
                || row.timeline_director.is_some()
                || row.terrain_3d.is_some()
                || row.baked_lightmap_3d.is_some()
                || row.behavior_tree_3d.is_some()
                || row.ai_perception_3d.is_some()
                || row.ai_stimulus_3d.is_some()
                || row.vehicle_3d.is_some()
                || row.cloth_3d.is_some()
                || row.soft_body_3d.is_some()
                || row.network_object_3d.is_some()
                || row.network_transform_3d.is_some()
                || (visible_mesh && row.mesh_surface_shader.is_some())
                || row.trail_renderer_2d.is_some()
                || row.line_renderer_2d.is_some()
                || row.sprite_ik_2d.is_some()
                || row.shared_sprite_skeleton_2d.is_some()
                || !row.scripts.is_empty();
            Ok(BinaryPreviewNode {
                stable_id: row.stable_id.to_native(),
                active: row.active,
                parent_id: row.parent_id.as_ref().map(|id| id.to_native()),
                sibling_index: row.sibling_index.to_native(),
                translation: row.translation.map(|value| value.to_native()),
                rotation: row.rotation.map(|value| value.to_native()),
                scale: row.scale.map(|value| value.to_native()),
                sprite: read_option(&row.sprite)?,
                camera: read_option(&row.camera)?,
                camera_target_texture: row.camera_target_texture.is_some(),
                virtual_camera_2d: row.virtual_camera_2d.is_some(),
                rect_transform: read_option(&row.rect_transform)?,
                ui_canvas: read_option(&row.ui_canvas)?,
                ui_image: read_option::<UiImage>(&row.ui_image)?,
                mesh,
                mesh_textures: read_option(&row.mesh_textures)?,
                unsupported_components,
                unsupported_mesh_components,
            })
        },
    )
}

#[cfg(test)]
mod tests;
