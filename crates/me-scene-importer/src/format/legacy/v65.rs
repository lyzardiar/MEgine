//! Frozen MSCENE65 layout and the two MSCENE66 layouts from parallel branches.
use super::{UiImageBeforeGradient, v57::{archived_scene, entity_array_reaches_root}, v62::decode_scene_layout};
use crate::format::*;

archived_scene!(@collider [super::v108_types::Collider2DV108] EntityV65, SceneV65, UiImageBeforeGradient, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<super::v104::NavMeshSurface3DV104>,
    nav_agent_3d: Option<super::v104::NavAgent3DV104>);

archived_scene!(@collider [super::v108_types::Collider2DV108] GradientEntityV66, GradientSceneV66, super::image_v82::ImageV82, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<super::v104::NavMeshSurface3DV104>,
    nav_agent_3d: Option<super::v104::NavAgent3DV104>);

archived_scene!(@collider [super::v108_types::Collider2DV108] EventEntityV66, EventSceneV66, UiImageBeforeGradient, SerializedAudioListener, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<super::v104::NavMeshSurface3DV104>,
    nav_agent_3d: Option<super::v104::NavAgent3DV104>,
    ui_event_trigger: Option<crate::SerializedUiEventTrigger>);

pub(in crate::format) fn decode_bin_v65(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 65, ArchivedSceneV65, SceneV65, navmesh_surface_3d, nav_agent_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE65 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v66(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 66, ArchivedEventSceneV66, EventSceneV66, navmesh_surface_3d, nav_agent_3d, ui_event_trigger);
    decode_scene_layout!(payload, 66, ArchivedGradientSceneV66, GradientSceneV66, navmesh_surface_3d, nav_agent_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE66 entity layout".into()))
}

#[test]
fn reads_both_mscene66_branch_layouts() {
    let mut image = SerializedUiImage::default();
    image.linear_gradient = Some(crate::UiImageLinearGradient::default());
    let gradient_scene = GradientSceneV66 {
        schema_version: 66, name: "Canvas Image gradient".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![GradientEntityV66 { stable_id: 1, ui_image: Some(image.clone().into()), ..Default::default() }],
    };
    let trigger = crate::SerializedUiEventTrigger { click_to_focus: true, ..Default::default() };
    let event_scene = EventSceneV66 {
        schema_version: 66, name: "Canvas EventTrigger".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![EventEntityV66 { stable_id: 2, ui_event_trigger: Some(trigger.clone()), ..Default::default() }],
    };
    for (payload, id, expected_image, expected_trigger) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&gradient_scene).unwrap(), 1, Some(image), None),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&event_scene).unwrap(), 2, None, Some(trigger)),
    ] {
        let mut bytes = b"MSCENE66".to_vec();
        bytes.extend_from_slice(&payload);
        let scene = decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        let row = &scene.entities[0];
        assert_eq!(row.stable_id, id);
        assert_eq!(row.ui_image, expected_image);
        assert_eq!(row.ui_event_trigger, expected_trigger);
    }
}

#[test]
fn canvas_event_trigger_reads_frozen_mscene65_layout() {
    let edge = Collider2D { shape: me_physics::ColliderShape2D::Edge { vertices: vec![[0., 0.], [1., 0.]] }, ..Default::default() };
    let agent = crate::NavAgent3D { speed: 4.5, ..Default::default() };
    let old = SceneV65 {
        schema_version: 65, name: "Before EventTrigger".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![EntityV65 { stable_id: 23, collider_2d: Some(edge.clone().into()), ..Default::default() },
            EntityV65 { stable_id: 27, nav_agent_3d: Some(agent.clone().into()), ..Default::default() }],
    };
    let mut bytes = b"MSCENE65".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].collider_2d.as_ref(), Some(&edge));
    assert_eq!(scene.entities[1].nav_agent_3d.as_ref(), Some(&agent));
    assert!(scene.entities.iter().all(|record| record.ui_event_trigger.is_none()));
}
