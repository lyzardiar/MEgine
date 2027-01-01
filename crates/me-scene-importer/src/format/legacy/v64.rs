//! Frozen MSCENE64 layouts written by the navigation and edge collider parents.
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;
use super::UiImageBeforeGradient;

archived_scene!(NavEntityV64, NavSceneV64, UiImageBeforeGradient, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<super::v104::NavMeshSurface3DV104>,
    nav_agent_3d: Option<super::v104::NavAgent3DV104>);

archived_scene!(@collider [super::v108_types::Collider2DV108] EdgeEntityV64, EdgeSceneV64, UiImageBeforeGradient, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, None,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>);

pub(in crate::format) fn decode_bin_v64(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 64, ArchivedNavSceneV64, NavSceneV64, navmesh_surface_3d, nav_agent_3d);
    decode_scene_layout!(payload, 64, ArchivedEdgeSceneV64, EdgeSceneV64, sprite_ik_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE64 entity layout".into()))
}

#[test]
fn archive_migrates_both_mscene64_parent_layouts() {
    use me_physics::ColliderShape2D;
    let polygon = Collider2D { shape: ColliderShape2D::Polygon { vertices: vec![[0., 0.], [1., 0.], [0., 1.]] }, ..Default::default() };
    let edge = Collider2D { shape: ColliderShape2D::Edge { vertices: vec![[0., 0.], [1., 0.]] }, ..Default::default() };
    let line = LineRenderer2D { points: vec![[0., 0.], [2., 1.]], ..Default::default() };
    let surface = crate::NavMeshSurface3D { asset_path: "assets/NavMeshes/test.navmesh.bin".into(), ..Default::default() };
    let agent = crate::NavAgent3D { speed: 2.5, ..Default::default() };
    let ik = SerializedSpriteIk2D { weight: 0.75, ..Default::default() };
    let nav_scene = NavSceneV64 {
        schema_version: 64, name: "Nav".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![NavEntityV64 { stable_id: 1, collider_2d: Some(polygon.clone().into()), line_renderer_2d: Some(line.clone()),
            sprite_ik_2d: Some(ik.clone()), navmesh_surface_3d: Some(surface.clone().into()), nav_agent_3d: Some(agent.into()), ..Default::default() }],
    };
    let edge_scene = EdgeSceneV64 {
        schema_version: 64, name: "Edge".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![EdgeEntityV64 { stable_id: 1, collider_2d: Some(edge.clone().into()),
            line_renderer_2d: Some(line.clone()), sprite_ik_2d: Some(ik.clone()), ..Default::default() }],
    };
    let decode = |payload: &[u8]| {
        let mut bytes = b"MSCENE64".to_vec();
        bytes.extend_from_slice(payload);
        decode_scene_bin(&bytes).unwrap()
    };
    let mut nav = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&nav_scene).unwrap());
    let opened_edge = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&edge_scene).unwrap());
    assert_eq!(nav.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(opened_edge.schema_version, SCENE_SCHEMA_VERSION);
    for entity in [&nav.entities[0], &opened_edge.entities[0]] {
        assert_eq!(entity.line_renderer_2d.as_ref(), Some(&line));
        assert_eq!(entity.sprite_ik_2d.as_ref(), Some(&ik));
    }
    assert_eq!(nav.entities[0].collider_2d.as_ref(), Some(&polygon));
    assert_eq!(nav.entities[0].navmesh_surface_3d, Some(surface));
    assert_eq!(nav.entities[0].nav_agent_3d, Some(agent));
    assert_eq!(opened_edge.entities[0].collider_2d.as_ref(), Some(&edge));
    assert!(opened_edge.entities[0].navmesh_surface_3d.is_none() && opened_edge.entities[0].nav_agent_3d.is_none());

    nav.entities[0].collider_2d = Some(edge);
    let encoded = encode_scene_bin(&nav).unwrap();
    assert!(encoded.starts_with(binary::SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&encoded).unwrap(), nav);
}
