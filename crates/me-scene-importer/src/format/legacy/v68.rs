//! Frozen MSCENE68 layout with SurfaceEffector2D.
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

archived_scene!(@collider [super::v108_types::Collider2DV108] EntityV68, SceneV68, super::image_v82::ImageV82, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<super::v104::NavMeshSurface3DV104>,
    nav_agent_3d: Option<super::v104::NavAgent3DV104>,
    ui_event_trigger: Option<crate::SerializedUiEventTrigger>,
    surface_effector_2d: Option<me_physics::SurfaceEffector2D>);

pub(in crate::format) fn decode_bin_v68(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 68, ArchivedSceneV68, SceneV68, navmesh_surface_3d, nav_agent_3d, ui_event_trigger, surface_effector_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE68 entity layout".into()))
}

#[cfg(test)]
#[test]
fn raw_image_migrates_mscene68() {
    let entity = EntityV68 { stable_id: 42, name: "Legacy Surface".into(), active: true,
        surface_effector_2d: Some(Default::default()), ..Default::default() };
    let scene = SceneV68 { schema_version: 68, name: "Legacy".into(), physics_2d: Default::default(),
        physics_3d: Default::default(), audio_startup_snapshot: None, entities: vec![entity] };
    let encoded = rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap();
    let mut archive = b"MSCENE68".to_vec();
    archive.extend_from_slice(&encoded);
    let decoded = crate::format::decode_scene_bin(&archive).unwrap();
    assert_eq!(decoded.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(decoded.entities[0].stable_id, 42);
    assert!(decoded.entities[0].surface_effector_2d.is_some());
    assert!(decoded.entities[0].ui_raw_image.is_none());
}
