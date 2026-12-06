//! Frozen MSCENE65 layout from before Canvas EventTrigger.
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

archived_scene!(@collider [Collider2D] EntityV65, SceneV65, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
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

#[test]
fn canvas_event_trigger_reads_frozen_mscene65_layout() {
    let edge = Collider2D { shape: me_physics::ColliderShape2D::Edge { vertices: vec![[0., 0.], [1., 0.]] }, ..Default::default() };
    let agent = crate::NavAgent3D { speed: 4.5, ..Default::default() };
    let old = SceneV65 {
        schema_version: 65, name: "Before EventTrigger".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![EntityV65 { stable_id: 23, collider_2d: Some(edge.clone()), ..Default::default() },
            EntityV65 { stable_id: 27, nav_agent_3d: Some(agent.clone()), ..Default::default() }],
    };
    let mut bytes = b"MSCENE65".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].collider_2d.as_ref(), Some(&edge));
    assert_eq!(scene.entities[1].nav_agent_3d.as_ref(), Some(&agent));
    assert!(scene.entities.iter().all(|record| record.ui_event_trigger.is_none()));
}
