//! Frozen layouts for MSCENE69, both MSCENE70 writers, MSCENE71 and both MSCENE73 writers.
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

macro_rules! raw_image_scene {
    ($particle:ty, $(#[$entity_attr:meta])* $entity:ident, $(#[$scene_attr:meta])* $scene:ident $(; $shape:ty)? $(, $extra:ident: $ty:ty)*) => {
        archived_scene!(@particle [Collider2D] [$particle] $(#[$entity_attr])* $entity, $(#[$scene_attr])* $scene, SerializedUiImage, SerializedAudioListener $(; $shape)?, row, row.camera_target_texture, row.ui_virtual_list, row.ui_drag_source, row.ui_drop_zone, row.line_renderer_2d, row.sprite_ik_2d,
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
            ui_raw_image: Option<crate::UiRawImage> $(, $extra: $ty)*);
    };
}

raw_image_scene!(super::particle_v69::ParticleV69, EntityV69, SceneV69);
raw_image_scene!(super::particle_v71::ParticleV71, #[cfg_attr(not(test), derive(Default, rkyv::Serialize))] RingEntityV70,
    #[cfg_attr(not(test), derive(rkyv::Serialize))] RingSceneV70);
raw_image_scene!(super::particle_v69::ParticleV69, ForceEntityV70, ForceSceneV70, constant_force_2d: Option<ConstantForce2D>);

raw_image_scene!(super::particle_v71::ParticleV71, EntityV71, SceneV71, constant_force_2d: Option<ConstantForce2D>);
/// Write the pre-Prewarm ring-buffer layout for the shared replay only.
pub(crate) fn encode_ppw_v70(scene: SceneAsset) -> Result<Vec<u8>, SceneFormatError> {
    let entities = scene.entities.into_iter().map(|row| RingEntityV70 {
        stable_id: row.stable_id, name: row.name, active: row.active, translation: row.translation, rotation: row.rotation, scale: row.scale,
        camera: row.camera, particle_system_2d: row.particle_system_2d.map(Into::into), ..Default::default()
    }).collect();
    let legacy = RingSceneV70 { schema_version: 70, name: scene.name, physics_2d: scene.physics_2d, physics_3d: scene.physics_3d,
        audio_startup_snapshot: None, entities };
    let payload = rkyv::to_bytes::<rkyv::rancor::Error>(&legacy).map_err(|err| SceneFormatError::Binary(err.to_string()))?;
    let mut bytes = b"MSCENE70".to_vec();
    bytes.extend_from_slice(&payload);
    Ok(bytes)
}

// The two MSCENE73 writers used different entity layouts.
raw_image_scene!(SerializedParticleSystem2D, ShapeEntityV73, ShapeSceneV73; SerializedSpriteShape2D,
    constant_force_2d: Option<ConstantForce2D>, relative_joint_2d: Option<SerializedRelativeJoint2D>);
raw_image_scene!(SerializedParticleSystem2D, BuoyancyEntityV73, BuoyancySceneV73,
    constant_force_2d: Option<ConstantForce2D>, relative_joint_2d: Option<SerializedRelativeJoint2D>, buoyancy_effector_2d: Option<BuoyancyEffector2D>);

pub(in crate::format) fn decode_bin_v73(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 73, ArchivedShapeSceneV73, ShapeSceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    decode_scene_layout!(payload, 73, ArchivedBuoyancySceneV73, BuoyancySceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, buoyancy_effector_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE73 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v71(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 71, ArchivedSceneV71, SceneV71, navmesh_surface_3d, nav_agent_3d, ui_event_trigger, surface_effector_2d, ui_raw_image, constant_force_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE71 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v69(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 69, ArchivedSceneV69, SceneV69, navmesh_surface_3d, nav_agent_3d, ui_event_trigger, surface_effector_2d, ui_raw_image);
    Err(SceneFormatError::Binary("unrecognized MSCENE69 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v70(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 70, ArchivedForceSceneV70, ForceSceneV70, navmesh_surface_3d, nav_agent_3d, ui_event_trigger, surface_effector_2d, ui_raw_image, constant_force_2d);
    decode_scene_layout!(payload, 70, ArchivedRingSceneV70, RingSceneV70, navmesh_surface_3d, nav_agent_3d, ui_event_trigger, surface_effector_2d, ui_raw_image);
    Err(SceneFormatError::Binary("unrecognized MSCENE70 entity layout".into()))
}

#[test]
fn relative_joint_migrates_mscene71_with_ring_and_force() {
    let force = ConstantForce2D { world_force: [2.0, -3.0], ..Default::default() };
    let ring_buffer = me_vfx::ParticleRingBuffer2D::PauseUntilReplaced;
    let particle = SerializedParticleSystem2D { ring_buffer, ..Default::default() };
    let entity = EntityV71 { stable_id: 1, constant_force_2d: Some(force), particle_system_2d: Some(particle.into()), ..Default::default() };
    let scene = SceneV71 { schema_version: 71, name: String::new(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities: vec![entity] };
    let mut bytes = b"MSCENE71".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap());
    let upgraded = decode_scene_bin(&bytes).unwrap();
    assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(upgraded.entities[0].constant_force_2d, Some(force));
    assert_eq!(upgraded.entities[0].particle_system_2d.as_ref().unwrap().ring_buffer, ring_buffer);
    assert!(upgraded.entities[0].relative_joint_2d.is_none());
}

const _: () = assert!(
    std::mem::size_of::<ArchivedForceEntityV70>().abs_diff(std::mem::size_of::<ArchivedRingEntityV70>())
        >= std::mem::align_of::<ArchivedForceSceneV70>()
);

#[test]
fn prewarm_mscene70_migrates_both_parent_layouts() {
    fn decode(payload: &[u8]) -> SceneAsset {
        let mut bytes = b"MSCENE70".to_vec();
        bytes.extend_from_slice(payload);
        decode_scene_bin(&bytes).unwrap()
    }

    let force = ConstantForce2D { world_force: [2.0, -3.0], ..Default::default() };
    let force_scene = ForceSceneV70 { schema_version: 70, name: String::new(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![ForceEntityV70 { stable_id: 1, constant_force_2d: Some(force), ..Default::default() }] };
    let force_scene = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&force_scene).unwrap());
    assert_eq!(force_scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(force_scene.entities[0].constant_force_2d, Some(force));

    let ring_buffer = me_vfx::ParticleRingBuffer2D::PauseUntilReplaced;
    let particle = SerializedParticleSystem2D { ring_buffer, ..Default::default() };
    let ring_scene = RingSceneV70 { schema_version: 70, name: String::new(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![RingEntityV70 { stable_id: 2, particle_system_2d: Some(particle.clone().into()), ..Default::default() }] };
    let ring_scene = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&ring_scene).unwrap());
    assert_eq!(ring_scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(ring_scene.entities[0].particle_system_2d, Some(particle));
    assert!(ring_scene.entities[0].constant_force_2d.is_none());
}

#[test]
fn prewarm_mscene71_migrates_particle_and_constant_force() {
    let particle = SerializedParticleSystem2D { ring_buffer: me_vfx::ParticleRingBuffer2D::PauseUntilReplaced, trigger_only: true, ..Default::default() };
    let force = ConstantForce2D { world_force: [2.0, -3.0], ..Default::default() };
    let old = SceneV71 { schema_version: 71, name: String::new(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![EntityV71 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), constant_force_2d: Some(force), ..Default::default() }] };
    let mut bytes = b"MSCENE71".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].particle_system_2d, Some(particle));
    assert_eq!(scene.entities[0].constant_force_2d, Some(force));
}

#[test]
fn buoyancy_effector_archive_tests_preserve_both_mscene73_layouts() {
    let decode = |payload: &[u8]| {
        let mut bytes = b"MSCENE73".to_vec();
        bytes.extend_from_slice(payload);
        let scene = decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(scene.entities[0].stable_id, 1);
        scene.entities.into_iter().next().unwrap()
    };

    let shape = SerializedSpriteShape2D::default();
    let scene = ShapeSceneV73 { schema_version: 73, entities: vec![
        ShapeEntityV73 { stable_id: 1, sprite_shape_2d: Some(shape.clone()), ..Default::default() },
    ], ..Default::default() };
    let row = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap());
    assert_eq!(row.sprite_shape_2d, Some(shape));
    assert!(row.buoyancy_effector_2d.is_none());

    let buoyancy = BuoyancyEffector2D::default();
    let scene = BuoyancySceneV73 { schema_version: 73, entities: vec![
        BuoyancyEntityV73 { stable_id: 1, buoyancy_effector_2d: Some(buoyancy), ..Default::default() },
    ], ..Default::default() };
    let row = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap());
    assert_eq!(row.buoyancy_effector_2d, Some(buoyancy));
    assert!(row.sprite_shape_2d.is_none());
}
