//! Frozen MSCENE63 layouts written by the navigation and Sprite IK parents.
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

archived_scene!(NavEntityV63, NavSceneV63, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    navmesh_surface_3d: Option<crate::SerializedNavMeshSurface3D>,
    nav_agent_3d: Option<crate::SerializedNavAgent3D>,
    line_renderer_2d: Option<LineRenderer2D>);

archived_scene!(IkEntityV63, IkSceneV63, SerializedUiImage, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>);

pub(in crate::format) fn decode_bin_v63(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 63, ArchivedNavSceneV63, NavSceneV63, navmesh_surface_3d, nav_agent_3d);
    decode_scene_layout!(payload, 63, ArchivedIkSceneV63, IkSceneV63, sprite_ik_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE63 entity layout".into()))
}

#[test]
fn archive_migrates_both_mscene63_parent_layouts() {
    let line = LineRenderer2D { points: vec![[0.0, 0.0], [2.0, 1.0]], ..Default::default() };
    let surface = crate::NavMeshSurface3D { asset_path: "assets/NavMeshes/test.navmesh.bin".into(), ..Default::default() };
    let agent = crate::NavAgent3D { speed: 2.5, ..Default::default() };
    let ik = SerializedSpriteIk2D { weight: 0.75, ..Default::default() };
    let nav_scene = NavSceneV63 {
        schema_version: 63, name: "Nav".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![NavEntityV63 { stable_id: 1, line_renderer_2d: Some(line.clone()),
            navmesh_surface_3d: Some(surface.clone()), nav_agent_3d: Some(agent), ..Default::default() }],
    };
    let ik_scene = IkSceneV63 {
        schema_version: 63, name: "IK".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![IkEntityV63 { stable_id: 1, line_renderer_2d: Some(line.clone()),
            sprite_ik_2d: Some(ik.clone()), ..Default::default() }],
    };
    let decode = |payload: &[u8]| {
        let mut bytes = b"MSCENE63".to_vec();
        bytes.extend_from_slice(payload);
        super::super::binary::decode_scene_bin(&bytes).unwrap()
    };
    let mut nav = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&nav_scene).unwrap());
    assert_eq!(nav.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(nav.entities[0].line_renderer_2d.as_ref(), Some(&line));
    assert_eq!(nav.entities[0].navmesh_surface_3d, Some(surface));
    assert_eq!(nav.entities[0].nav_agent_3d, Some(agent));
    assert!(nav.entities[0].sprite_ik_2d.is_none());

    let ik_scene = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&ik_scene).unwrap());
    assert_eq!(ik_scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(ik_scene.entities[0].line_renderer_2d, Some(line));
    assert_eq!(ik_scene.entities[0].sprite_ik_2d.as_ref(), Some(&ik));
    assert!(ik_scene.entities[0].navmesh_surface_3d.is_none() && ik_scene.entities[0].nav_agent_3d.is_none());

    nav.entities[0].sprite_ik_2d = Some(ik);
    let encoded = super::super::binary::encode_scene_bin(&nav).unwrap();
    assert!(encoded.starts_with(b"MSCENE64"));
    assert_eq!(super::super::binary::decode_scene_bin(&encoded).unwrap(), nav);
}
