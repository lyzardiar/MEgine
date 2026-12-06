//! Frozen MSCENE61 layout with the spatial audio listener, before LineRenderer2D.
use super::v57::{archived_scene, entity_array_reaches_root};
use crate::format::*;

archived_scene!(EntityV61, SceneV61, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>);

pub(in crate::format) fn decode_bin_v61(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    use rkyv::rancor::Error;
    let root = rkyv::access::<ArchivedSceneV61, Error>(payload).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    let version = u32::from(root.schema_version);
    if version != 61 { return Err(SceneFormatError::UnsupportedVersion(version)); }
    if !entity_array_reaches_root(root.entities.as_slice(), root) {
        return Err(SceneFormatError::Binary("payload is not the MSCENE61 entity layout".into()));
    }
    let row: SceneV61 = rkyv::deserialize::<_, Error>(root).map_err(|error| SceneFormatError::Binary(error.to_string()))?;
    Ok(SceneAsset {
        schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
        audio_startup_snapshot: row.audio_startup_snapshot, entities: row.entities.into_iter().map(Into::into).collect(),
    })
}
