//! Frozen MSCENE69 layout with RawImage and pre-ring-buffer particles.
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
#[cfg(test)]
pub(in crate::format) fn encode_v69_particle_for_test(particle: SerializedParticleSystem2D) -> Vec<u8> {
    let emitter = EntityV69 { stable_id: 19, name: "Emitter".into(), active: true,
        particle_system_2d: Some(particle.into()), ..Default::default() };
    let scene = SceneV69 { schema_version: 69, name: "Particle V69".into(), physics_2d: Default::default(),
        physics_3d: Default::default(), audio_startup_snapshot: None, entities: vec![emitter] };
    let mut archive = b"MSCENE69".to_vec();
    archive.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap());
    archive
}
