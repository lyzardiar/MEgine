//! Frozen MSCENE69 layout with Raw Image and without Constant Force 2D.
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

archived_scene!(@collider [Collider2D] EntityV69, SceneV69, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<crate::SerializedNavMeshSurface3D>,
    nav_agent_3d: Option<crate::SerializedNavAgent3D>,
    ui_event_trigger: Option<crate::SerializedUiEventTrigger>,
    surface_effector_2d: Option<me_physics::SurfaceEffector2D>,
    ui_raw_image: Option<crate::UiRawImage>);

pub(in crate::format) fn decode_bin_v69(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 69, ArchivedSceneV69, SceneV69, navmesh_surface_3d, nav_agent_3d, ui_event_trigger, surface_effector_2d, ui_raw_image);
    Err(SceneFormatError::Binary("unrecognized MSCENE69 entity layout".into()))
}
