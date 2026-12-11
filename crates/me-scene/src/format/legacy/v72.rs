//! Frozen MSCENE72 layout with particle Prewarm and Relative Joint 2D.
use super::particle_v72::ParticleV72;
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

archived_scene!(@particle [Collider2D] [ParticleV72] EntityV72, SceneV72, SerializedUiImage, SerializedAudioListener,
    row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<crate::SerializedNavMeshSurface3D>,
    nav_agent_3d: Option<crate::SerializedNavAgent3D>,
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

#[cfg(test)]
pub(in crate::format) fn encode_sprite_shape_legacy_fixture(scene: SceneAsset) -> Vec<u8> {
    let entities = scene.entities.into_iter().map(|row| EntityV72 {
        stable_id: row.stable_id, name: row.name, tag: row.tag, active: row.active, parent_id: row.parent_id, sibling_index: row.sibling_index,
        translation: row.translation, rotation: row.rotation, scale: row.scale, particle_system_2d: row.particle_system_2d.map(Into::into),
        relative_joint_2d: row.relative_joint_2d, constant_force_2d: row.constant_force_2d, ..Default::default()
    }).collect();
    let old = SceneV72 { schema_version: 72, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d,
        audio_startup_snapshot: scene.audio_startup_snapshot, entities };
    let mut bytes = b"MSCENE72".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    bytes
}

archived_scene!(@particle [Collider2D] [ParticleV72] [sprite_shape_2d: Option<SerializedSpriteShape2D>] EntityV73, SceneV73, SerializedUiImage, SerializedAudioListener,
    row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
    camera_target_texture: Option<crate::CameraTargetTexture>,
    ui_drag_source: Option<crate::SerializedUiDragSource>,
    ui_drop_zone: Option<crate::SerializedUiDropZone>,
    ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    line_renderer_2d: Option<LineRenderer2D>,
    sprite_ik_2d: Option<SerializedSpriteIk2D>,
    navmesh_surface_3d: Option<crate::SerializedNavMeshSurface3D>,
    nav_agent_3d: Option<crate::SerializedNavAgent3D>,
    ui_event_trigger: Option<crate::SerializedUiEventTrigger>,
    surface_effector_2d: Option<SurfaceEffector2D>,
    ui_raw_image: Option<crate::UiRawImage>,
    constant_force_2d: Option<ConstantForce2D>,
    relative_joint_2d: Option<SerializedRelativeJoint2D>);

pub(in crate::format) fn decode_bin_v73(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 73, ArchivedSceneV73, SceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE73 entity layout".into()))
}

#[cfg(test)]
pub(in crate::format) fn encode_particle_limit_legacy_fixture(scene: SceneAsset) -> Vec<u8> {
    let entities = scene.entities.into_iter().map(|row| EntityV73 {
        stable_id: row.stable_id, name: row.name, tag: row.tag, active: row.active, parent_id: row.parent_id, sibling_index: row.sibling_index,
        translation: row.translation, rotation: row.rotation, scale: row.scale, particle_system_2d: row.particle_system_2d.map(Into::into),
        sprite_shape_2d: row.sprite_shape_2d, relative_joint_2d: row.relative_joint_2d, constant_force_2d: row.constant_force_2d, ..Default::default()
    }).collect();
    let old = SceneV73 { schema_version: 73, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d,
        audio_startup_snapshot: scene.audio_startup_snapshot, entities };
    let mut bytes = b"MSCENE73".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    bytes
}
