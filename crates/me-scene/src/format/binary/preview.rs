//! Read bounded authoring data from the current checked scene archive.

use super::{ArchivedSceneAsset, SCENE_BIN_MAGIC, SCENE_SCHEMA_VERSION, SceneFormatError};
use crate::format::{ArchivedEntityRecord, SerializedMeshRenderer, SerializedUiCanvas};
use crate::{RectTransform, UiImage};
use me_render::{Camera3D, ShadowCastingMode, SpriteRenderer};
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
    pub unsupported_components: bool,
    pub unsupported_mesh_components: bool,
}

/// Extract data for a passive preview. This checks the current archive layout,
/// with no upgrade, project lookup or scene/world activation.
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
    let payload = bytes.strip_prefix(SCENE_BIN_MAGIC).ok_or_else(|| {
        SceneFormatError::Binary("static preview requires the current MSCENE archive".into())
    })?;
    // Align the payload rather than the file header. Callers can supply an arbitrary slice.
    let mut aligned = AlignedVec::<16>::new();
    let payload = if payload
        .as_ptr()
        .align_offset(align_of::<ArchivedSceneAsset>())
        == 0
    {
        payload
    } else {
        aligned.extend_from_slice(payload);
        aligned.as_slice()
    };
    let mut validator = Validator::new(
        ArchiveValidator::with_max_depth(payload, Some(MAX_ARCHIVE_DEPTH)),
        SharedValidator::new(),
    );
    let scene = access_with_context::<ArchivedSceneAsset, _, Error>(payload, &mut validator)
        .map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    let version = scene.schema_version.to_native();
    if version != SCENE_SCHEMA_VERSION {
        return Err(SceneFormatError::UnsupportedVersion(version));
    }
    if scene.entities.is_empty() || scene.entities.len() > max_entities {
        return Err(SceneFormatError::Binary(
            "preview entity count exceeds its budget".into(),
        ));
    }
    scene
        .entities
        .iter()
        .map(|entity| {
            if cancelled() {
                return Err(SceneFormatError::Binary("static preview cancelled".into()));
            }
            BinaryPreviewNode::from_archive(entity)
        })
        .collect()
}

fn read_option<T: Archive>(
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

impl BinaryPreviewNode {
    fn from_archive(entity: &ArchivedEntityRecord) -> Result<Self, SceneFormatError> {
        let mesh: Option<SerializedMeshRenderer> = read_option(&entity.mesh)?;
        let visible_mesh = mesh.as_ref().is_some_and(|mesh| {
            mesh.enabled && mesh.cast_shadows != ShadowCastingMode::ShadowsOnly as u8
        });
        let unsupported_components = entity.sprite_skin_2d.is_some()
            || entity.sprite_mask_2d.is_some()
            || entity.sorting_group.is_some()
            || entity.tilemap.is_some()
            || entity.sprite_shape_2d.is_some()
            || entity.prefab_link.is_some()
            || entity.camera_stack_2d.is_some()
            || entity.virtual_camera_rig_2d.is_some()
            || entity.ui_raw_image.is_some()
            || entity.ui_text.is_some()
            || entity.ui_mask.is_some()
            || entity.ui_rect_mask_2d.is_some()
            || entity.ui_scroll_rect.is_some()
            || entity.layout_group.is_some()
            || entity.content_size_fitter.is_some()
            || entity.aspect_ratio_fitter.is_some()
            || entity.ui_canvas_group.is_some();
        let textured_mesh = visible_mesh && entity.mesh_textures.as_ref().is_some_and(|refs| refs.base.is_some() || refs.normal.is_some());
        let unsupported_mesh_components = textured_mesh || entity.ui_button.is_some()
            || ((entity.static_mesh_3d.is_some() || entity.skinned_mesh_3d.is_some())
                && (mesh.is_none() || visible_mesh))
            || entity.lod_group.is_some()
            || entity.animation_player_2d.is_some()
            || entity.animator_controller.is_some()
            || entity.timeline_player.is_some()
            || entity.particle_system_2d.is_some()
            || entity.particle_system_3d.is_some()
            || entity.trail_renderer_2d.is_some()
            || entity.line_renderer_2d.is_some()
            || entity.sprite_ik_2d.is_some()
            || entity.shared_sprite_skeleton_2d.is_some()
            || !entity.scripts.is_empty();
        Ok(Self {
            stable_id: entity.stable_id.to_native(),
            active: entity.active,
            parent_id: entity.parent_id.as_ref().map(|id| id.to_native()),
            sibling_index: entity.sibling_index.to_native(),
            translation: entity.translation.map(|value| value.to_native()),
            rotation: entity.rotation.map(|value| value.to_native()),
            scale: entity.scale.map(|value| value.to_native()),
            sprite: read_option(&entity.sprite)?,
            camera: read_option(&entity.camera)?,
            camera_target_texture: entity.camera_target_texture.is_some(),
            virtual_camera_2d: entity.virtual_camera_2d.is_some(),
            rect_transform: read_option(&entity.rect_transform)?,
            ui_canvas: read_option(&entity.ui_canvas)?,
            ui_image: read_option(&entity.ui_image)?,
            mesh,
            unsupported_components,
            unsupported_mesh_components,
        })
    }
}
