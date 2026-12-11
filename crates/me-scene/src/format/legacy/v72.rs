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
        sprite: row.sprite.map(Into::into),
        relative_joint_2d: row.relative_joint_2d, constant_force_2d: row.constant_force_2d, ..Default::default()
    }).collect();
    let old = SceneV72 { schema_version: 72, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d,
        audio_startup_snapshot: scene.audio_startup_snapshot, entities };
    let mut bytes = b"MSCENE72".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    bytes
}

// Both parents wrote MSCENE74. Each layout changes a different component.
macro_rules! scene_v74 {
    ($sprite:ty, $particle:ty, $entity:ident, $scene:ident) => {
        archived_scene!(@sprite_layout [Collider2D] [$particle] [$sprite]
            [sprite_shape_2d: Option<SerializedSpriteShape2D>,] $entity, $scene, SerializedUiImage, SerializedAudioListener,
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
    };
}

scene_v74!(SpriteRenderer, ParticleV72, AdaptiveEntityV74, AdaptiveSceneV74);
scene_v74!(super::sprite_renderer::LegacySpriteRenderer, SerializedParticleSystem2D, ParticleEntityV74, ParticleSceneV74);

pub(in crate::format) fn decode_bin_v74(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 74, ArchivedAdaptiveSceneV74, AdaptiveSceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    decode_scene_layout!(payload, 74, ArchivedParticleSceneV74, ParticleSceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE74 entity layout".into()))
}

#[test]
fn scene_v74_reads_both_parent_layouts() {
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), draw_mode: me_base::SpriteDrawMode::Tiled,
        tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.75, ..Default::default() };
    let mut particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    particle.limit_velocity.enabled = true;
    particle.limit_velocity.speed_limit = 4.0;

    let adaptive = AdaptiveSceneV74 { schema_version: 74, entities: vec![AdaptiveEntityV74 {
        stable_id: 1, sprite: Some(sprite.clone()), particle_system_2d: Some(particle.clone().into()), ..Default::default()
    }], ..Default::default() };
    let mut adaptive_bytes = b"MSCENE74".to_vec();
    adaptive_bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&adaptive).unwrap());
    let adaptive_scene = decode_scene_bin(&adaptive_bytes).unwrap();
    let adaptive_row = &adaptive_scene.entities[0];
    assert_eq!(adaptive_row.sprite.as_ref(), Some(&sprite));
    let adaptive_particle = adaptive_row.particle_system_2d.as_ref().unwrap();
    assert!(adaptive_particle.prewarm);
    assert_eq!(adaptive_particle.limit_velocity, Default::default());

    let limited = ParticleSceneV74 { schema_version: 74, entities: vec![ParticleEntityV74 {
        stable_id: 1, sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone()), ..Default::default()
    }], ..Default::default() };
    let mut limited_bytes = b"MSCENE74".to_vec();
    limited_bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&limited).unwrap());
    let mut limited_scene = decode_scene_bin(&limited_bytes).unwrap();
    assert_eq!(limited_scene.entities[0].particle_system_2d.as_ref().unwrap().limit_velocity, particle.limit_velocity);
    assert_eq!(limited_scene.entities[0].sprite.as_ref().unwrap().tile_mode, me_base::SpriteTileMode::Continuous);

    limited_scene.entities[0].sprite = Some(sprite.clone());
    let merged = encode_scene_bin(&limited_scene).unwrap();
    assert!(merged.starts_with(b"MSCENE75"));
    let reopened = decode_scene_bin(&merged).unwrap();
    assert_eq!(reopened.entities[0].sprite.as_ref(), Some(&sprite));
    assert_eq!(reopened.entities[0].particle_system_2d.as_ref().unwrap().limit_velocity, particle.limit_velocity);
}
