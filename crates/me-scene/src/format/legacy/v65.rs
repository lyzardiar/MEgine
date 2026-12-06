//! Frozen MSCENE65 layout from the Canvas Image gradient integration base.
use super::{UiImageBeforeGradient, v57::{archived_scene, entity_array_reaches_root}, v62::decode_scene_layout};
use crate::format::*;

archived_scene!(@collider [Collider2D] EntityV65, SceneV65, UiImageBeforeGradient, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<crate::SerializedNavMeshSurface3D>,
    nav_agent_3d: Option<crate::SerializedNavAgent3D>);

pub(in crate::format) fn decode_bin_v65(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 65, ArchivedSceneV65, SceneV65, navmesh_surface_3d, nav_agent_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE65 entity layout".into()))
}
