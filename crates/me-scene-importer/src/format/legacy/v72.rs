//! Frozen MSCENE72 layout before SpriteShape 2D.
use super::particle_v72::ParticleV72;
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

archived_scene!(@particle [super::v108_types::Collider2DV108] [ParticleV72] EntityV72, SceneV72, super::image_v82::ImageV82, SerializedAudioListener,
    row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<super::v104::NavMeshSurface3DV104>,
    nav_agent_3d: Option<super::v104::NavAgent3DV104>,
    ui_event_trigger: Option<crate::SerializedUiEventTrigger>,
    surface_effector_2d: Option<SurfaceEffector2D>,
    ui_raw_image: Option<crate::UiRawImage>,
    constant_force_2d: Option<ConstantForce2D>,
    relative_joint_2d: Option<SerializedRelativeJoint2D>);

pub(in crate::format) fn decode_bin_v72(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 72, ArchivedSceneV72, SceneV72, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE72 entity layout".into()))
}

#[test]
fn camera_follow_v72_frozen_rectangle() {
    use me_render::{CameraFollowBoundsShape, SceneEntityBinding};

    let old = SceneV72 {
        schema_version: 72, name: "Rectangle bounds".into(),
        entities: vec![EntityV72 { stable_id: 1, camera_follow_2d: Some(super::CameraFollowV72 {
            enabled: true, target: SceneEntityBinding::Missing(5), bounds_enabled: true,
            bounds_min: [-8.0, -1.0], bounds_max: [12.0, 3.0], ..Default::default()
        }), ..Default::default() }], ..Default::default()
    };
    let mut bytes = b"MSCENE72".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let decoded = decode_scene_bin(&bytes).unwrap();
    let follow = decoded.entities[0].camera_follow_2d.as_ref().unwrap();
    assert_eq!(decoded.schema_version, SCENE_SCHEMA_VERSION);
    assert!(follow.bounds_enabled && follow.bounds_vertices.is_empty());
    assert_eq!(follow.target, SceneEntityBinding::Missing(5));
    assert_eq!(follow.bounds_shape, CameraFollowBoundsShape::Rectangle);
    assert_eq!((follow.bounds_min, follow.bounds_max), ([-8.0, -1.0], [12.0, 3.0]));
    let resaved = encode_scene_bin(&decoded).unwrap();
    assert_eq!(decode_scene_bin(&resaved).unwrap(), decoded);
}

#[cfg(test)]
pub(in crate::format) fn encode_sprite_shape_legacy_fixture(scene: SceneAsset) -> Vec<u8> {
    let entities = scene.entities.into_iter().map(|row| EntityV72 {
        stable_id: row.stable_id, name: row.name, tag: row.tag, active: row.active, parent_id: row.parent_id, sibling_index: row.sibling_index,
        translation: row.translation, rotation: row.rotation, scale: row.scale, particle_system_2d: row.particle_system_2d.map(Into::into),
        sprite: row.sprite.map(Into::into),
        relative_joint_2d: row.relative_joint_2d, constant_force_2d: row.constant_force_2d, ..Default::default()
    }).collect();
    let old = SceneV72 { schema_version: 72, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d,
        audio_startup_snapshot: scene.audio_startup_snapshot, entities };
    let mut bytes = b"MSCENE72".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    bytes
}
