//! Frozen MSCENE67 layout with Canvas Image gradients and EventTrigger bindings.
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

archived_scene!(@collider [super::v108_types::Collider2DV108] EntityV67, SceneV67, super::image_v82::ImageV82, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<super::v104::NavMeshSurface3DV104>,
    nav_agent_3d: Option<super::v104::NavAgent3DV104>,
    ui_event_trigger: Option<crate::SerializedUiEventTrigger>);

pub(in crate::format) fn decode_bin_v67(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 67, ArchivedSceneV67, SceneV67, navmesh_surface_3d, nav_agent_3d, ui_event_trigger);
    Err(SceneFormatError::Binary("unrecognized MSCENE67 entity layout".into()))
}
