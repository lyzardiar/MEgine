//! Frozen MSCENE62 layout for LineRenderer2D and navigation.
use super::v57::{archived_scene, entity_array_reaches_root};
use crate::format::*;
use super::UiImageBeforeGradient;

archived_scene!(EntityV62, SceneV62, UiImageBeforeGradient, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, None, None,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>);

archived_scene!(NavEntityV62, NavSceneV62, UiImageBeforeGradient, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, None, None,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    navmesh_surface_3d: Option<super::v104::NavMeshSurface3DV104>,
    nav_agent_3d: Option<super::v104::NavAgent3DV104>);

macro_rules! take_legacy_entity_field {
    ($entity:ident, timeline_player) => { $entity.timeline_player.take().map(Into::into) };
    ($entity:ident, animator_controller) => { $entity.animator_controller.take().map(Into::into) };
    ($entity:ident, navmesh_obstacle_3d) => { $entity.navmesh_obstacle_3d.take().map(Into::into) };
    ($entity:ident, navmesh_surface_3d) => { $entity.navmesh_surface_3d.take().map(Into::into) };
    ($entity:ident, nav_agent_3d) => { $entity.nav_agent_3d.take().map(Into::into) };
    ($entity:ident, rig_3d) => { $entity.rig_3d.take().map(Into::into) };
    ($entity:ident, decal_projector) => { $entity.decal_projector.take().map(Into::into) };
    ($entity:ident, sprite_shape_2d) => { $entity.sprite_shape_2d.take().map(Into::into) };
    ($entity:ident, collider_geometry_3d) => { $entity.collider_geometry_3d.take().map(Into::into) };
    ($entity:ident, $field:ident) => { std::mem::take(&mut $entity.$field) };
}
pub(super) use take_legacy_entity_field;

macro_rules! decode_scene_layout {
    ($payload:expr, $version:literal, $archived:ty, $scene:ty $(, $field:ident)+) => {
        if let Ok(root) = rkyv::access::<$archived, rkyv::rancor::Error>($payload) {
            if u32::from(root.schema_version) == $version && entity_array_reaches_root(root.entities.as_slice(), root) {
                let row: $scene = rkyv::deserialize::<_, rkyv::rancor::Error>(root).map_err($crate::format::legacy::common::binary_error)?;
                return Ok(SceneAsset {
                    schema_version: row.schema_version, name: row.name, physics_2d: row.physics_2d, physics_3d: row.physics_3d,
                    audio_startup_snapshot: row.audio_startup_snapshot,
                    entities: row.entities.into_iter().map(|mut entity| {
                        $(let $field = $crate::format::legacy::v62::take_legacy_entity_field!(entity, $field);)+
                        EntityRecord { $($field,)+ ..entity.into() }
                    }).collect(),
                });
            }
        }
    };
}
pub(super) use decode_scene_layout;

pub(in crate::format) fn decode_bin_v62(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 62, ArchivedSceneV62, SceneV62, line_renderer_2d);
    decode_scene_layout!(payload, 62, ArchivedNavSceneV62, NavSceneV62, navmesh_surface_3d, nav_agent_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE62 entity layout".into()))
}

#[test]
fn sprite_ik_2d_reads_frozen_mscene62_with_line_renderer() {
    let line = LineRenderer2D { points: vec![[0.0, 0.0], [2.0, 3.0]], ..Default::default() };
    let old = SceneV62 {
        schema_version: 62, name: "Line before Sprite IK".into(), physics_2d: PhysicsSettings2D::default(),
        physics_3d: PhysicsSettings3D::default(), audio_startup_snapshot: None,
        entities: vec![EntityV62 { stable_id: 71, line_renderer_2d: Some(line.clone()), ..Default::default() }],
    };
    let mut bytes = rkyv::util::AlignedVec::<16>::new();
    bytes.extend_from_slice(b"MSCENE62");
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = super::super::binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].line_renderer_2d.as_ref(), Some(&line));
    assert!(scene.entities[0].sprite_ik_2d.is_none());
}

#[test]
fn archive_migrates_both_mscene62_parent_layouts() {
    let line = LineRenderer2D { points: vec![[0.0, 0.0], [2.0, 1.0]], ..Default::default() };
    let nav = crate::NavAgent3D { speed: 2.5, ..Default::default() };
    let line_scene = SceneV62 {
        schema_version: 62, name: "Line".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![EntityV62 { stable_id: 1, line_renderer_2d: Some(line.clone()), ..Default::default() }],
    };
    let nav_scene = NavSceneV62 {
        schema_version: 62, name: "Nav".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![NavEntityV62 { stable_id: 1, nav_agent_3d: Some(nav.into()), ..Default::default() }],
    };
    let decode = |payload: &[u8]| {
        let mut bytes = b"MSCENE62".to_vec();
        bytes.extend_from_slice(payload);
        crate::format::binary::decode_scene_bin(&bytes).unwrap().entities.remove(0)
    };
    let line_row = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&line_scene).unwrap());
    assert_eq!(line_row.line_renderer_2d, Some(line));
    assert!(line_row.nav_agent_3d.is_none());
    let nav_row = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&nav_scene).unwrap());
    assert_eq!(nav_row.nav_agent_3d, Some(nav));
    assert!(nav_row.line_renderer_2d.is_none());
}
