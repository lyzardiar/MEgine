//! Read bounded authoring data from checked scene archives.

use super::{legacy, ArchivedSceneAsset, SCENE_BIN_MAGIC, SCENE_SCHEMA_VERSION, SceneFormatError};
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

/// Decode only the fields needed by the static renderer. The binary layout is
/// selected by magic before validation. No migration, import, or World creation.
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
    let read: Reader = match magic {
        m if m == SCENE_BIN_MAGIC => read_current,
        m if m == super::SCENE_BIN_MAGIC_V95 => legacy::preview_v95,
        m if m == super::SCENE_BIN_MAGIC_V94 => legacy::preview_v94,
        m if m == super::SCENE_BIN_MAGIC_V93 => legacy::preview_v93,
        m if m == super::SCENE_BIN_MAGIC_V92 => legacy::preview_v92,
        m if m == super::SCENE_BIN_MAGIC_V91 => legacy::preview_v91,
        m if m == super::SCENE_BIN_MAGIC_V90 => legacy::preview_v90,
        m if m == super::SCENE_BIN_MAGIC_V89 => legacy::preview_v89,
        m if m == super::SCENE_BIN_MAGIC_V88 => legacy::preview_v88,
        _ => return Err(unsupported()),
    };
    read(payload, max_entities, &cancelled)
}

fn unsupported() -> SceneFormatError {
    SceneFormatError::Binary("unsupported binary scene preview format".into())
}

type Reader = fn(&[u8], usize, &dyn Fn() -> bool) -> Result<Vec<BinaryPreviewNode>, SceneFormatError>;

pub(in crate::format) fn read_layout<S, E>(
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
    if !legacy::entity_array_reaches_root(entities, scene) {
        return Err(SceneFormatError::Binary("unexpected preview entity layout".into()));
    }
    entities.iter().map(|entity| {
        if cancelled() {
            return Err(SceneFormatError::Binary("static preview cancelled".into()));
        }
        read(entity)
    }).collect()
}

pub(in crate::format) fn read_option<T: Archive>(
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

// Expand at each layout's definition so archived fields remain private.
// MSCENE88 lacks texture references. Passing that expression explicitly keeps
// the other field choices and unsupported-feature checks identical.
macro_rules! preview_reader {
    ($name:ident, $archive:ty, $version:expr, $image:ty, $entity:ident => $textures:expr) => {
        pub(in crate::format) fn $name(
            payload: &[u8], limit: usize, cancelled: &dyn Fn() -> bool,
        ) -> Result<Vec<$crate::format::BinaryPreviewNode>, $crate::format::SceneFormatError> {
            use $crate::format::binary::preview::{read_layout, BinaryPreviewNode};
            read_layout::<$archive, _>(
                payload, $version, limit, cancelled,
                |root| (u32::from(root.schema_version), root.entities.as_slice()),
                |$entity| {
                    use $crate::format::binary::preview::read_option;
                    use $crate::format::SerializedMeshRenderer;
                    let mesh: Option<SerializedMeshRenderer> = read_option(&$entity.mesh)?;
                    let visible_mesh = mesh.as_ref().is_some_and(|mesh| {
                        mesh.enabled && mesh.cast_shadows != me_render::ShadowCastingMode::ShadowsOnly as u8
                    });
                    let unsupported_components = $entity.sprite_skin_2d.is_some()
                        || $entity.sprite_mask_2d.is_some()
                        || $entity.sorting_group.is_some()
                        || $entity.tilemap.is_some()
                        || $entity.sprite_shape_2d.is_some()
                        || $entity.prefab_link.is_some()
                        || $entity.camera_stack_2d.is_some()
                        || $entity.virtual_camera_rig_2d.is_some()
                        || $entity.ui_raw_image.is_some()
                        || $entity.ui_text.is_some()
                        || $entity.ui_mask.is_some()
                        || $entity.ui_rect_mask_2d.is_some()
                        || $entity.ui_scroll_rect.is_some()
                        || $entity.layout_group.is_some()
                        || $entity.content_size_fitter.is_some()
                        || $entity.aspect_ratio_fitter.is_some()
                        || $entity.ui_canvas_group.is_some();
                    let unsupported_mesh_components = $entity.ui_button.is_some()
                        || (($entity.static_mesh_3d.is_some() || $entity.skinned_mesh_3d.is_some())
                            && (mesh.is_none() || visible_mesh))
                        || $entity.lod_group.is_some()
                        || $entity.animation_player_2d.is_some()
                        || $entity.animator_controller.is_some()
                        || $entity.timeline_player.is_some()
                        || $entity.particle_system_2d.is_some()
                        || $entity.particle_system_3d.is_some()
                        || $entity.trail_renderer_2d.is_some()
                        || $entity.line_renderer_2d.is_some()
                        || $entity.sprite_ik_2d.is_some()
                        || $entity.shared_sprite_skeleton_2d.is_some()
                        || !$entity.scripts.is_empty();
                    Ok(BinaryPreviewNode {
                        stable_id: $entity.stable_id.to_native(),
                        active: $entity.active,
                        parent_id: $entity.parent_id.as_ref().map(|id| id.to_native()),
                        sibling_index: $entity.sibling_index.to_native(),
                        translation: $entity.translation.map(|value| value.to_native()),
                        rotation: $entity.rotation.map(|value| value.to_native()),
                        scale: $entity.scale.map(|value| value.to_native()),
                        sprite: read_option(&$entity.sprite)?,
                        camera: read_option(&$entity.camera)?,
                        camera_target_texture: $entity.camera_target_texture.is_some(),
                        virtual_camera_2d: $entity.virtual_camera_2d.is_some(),
                        rect_transform: read_option(&$entity.rect_transform)?,
                        ui_canvas: read_option(&$entity.ui_canvas)?,
                        ui_image: read_option::<$image>(&$entity.ui_image)?.map(Into::into),
                        mesh,
                        mesh_textures: $textures,
                        unsupported_components,
                        unsupported_mesh_components,
                    })
                },
            )
        }
    };
}

pub(in crate::format) use preview_reader;

preview_reader!(read_current, ArchivedSceneAsset, SCENE_SCHEMA_VERSION, UiImage, row =>
    crate::format::binary::preview::read_option(&row.mesh_textures)?);

#[cfg(test)]
mod tests;
