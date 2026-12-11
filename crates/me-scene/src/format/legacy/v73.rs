//! Frozen Sprite Shape 2D archives through MSCENE76.
use super::particle_v72::ParticleV72;
use super::sprite_renderer::{LegacySpriteRenderer, SpriteRendererV74};
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

macro_rules! archive_with_sprite_shape {
    ([$follow:ty] [$sprite:ty] [$particle:ty] $entity:ident, $scene:ident $(, $extra:ident: $ty:ty)*) => {
        archived_scene!(@with_camera [$follow] [$sprite] [Collider2D] [$particle]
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
            relative_joint_2d: Option<SerializedRelativeJoint2D> $(, $extra: $ty)*);
    };
}

archive_with_sprite_shape!([super::CameraFollowV72] [LegacySpriteRenderer] [ParticleV72] EntityV73, SceneV73);
archive_with_sprite_shape!([super::CameraFollowV72] [SpriteRendererV74] [ParticleV72] EntityV74, SceneV74);
archive_with_sprite_shape!([super::CameraFollowV72] [LegacySpriteRenderer] [SerializedParticleSystem2D] ParticleEntityV74, ParticleSceneV74);
archive_with_sprite_shape!([super::CameraFollowV72] [SpriteRendererV74] [ParticleV72] EntityV75, SceneV75, navmesh_link_3d: Option<crate::NavMeshLink3D>);
archive_with_sprite_shape!([super::CameraFollowV72] [SpriteRendererV74] [SerializedParticleSystem2D] ParticleEntityV75, ParticleSceneV75);
archive_with_sprite_shape!([SerializedCameraFollow2D] [SpriteRendererV74] [ParticleV72] EntityV76, SceneV76, navmesh_link_3d: Option<crate::NavMeshLink3D>);

pub(in crate::format) fn decode_bin_v73(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 73, ArchivedSceneV73, SceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE73 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v74(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 74, ArchivedSceneV74, SceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    decode_scene_layout!(payload, 74, ArchivedParticleSceneV74, ParticleSceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE74 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v75(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 75, ArchivedSceneV75, SceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 75, ArchivedParticleSceneV75, ParticleSceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE75 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v76(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 76, ArchivedSceneV76, SceneV76, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE76 entity layout".into()))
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

#[test]
fn camera_follow_v75_preserves_rectangle_and_navigation_link() {
    use me_render::CameraFollowBoundsShape;

    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), sprite_slice_id: 9,
        draw_mode: me_base::SpriteDrawMode::Tiled, tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.75, ..Default::default() };
    let link = crate::NavMeshLink3D { start: [1.0, 2.0, 3.0], end: [4.0, 2.0, 3.0], bidirectional: false, cost_multiplier: 2.0, ..Default::default() };
    let old = SceneV75 { schema_version: 75, entities: vec![EntityV75 {
        stable_id: 1, active: true, sprite: Some(sprite.clone().into()), navmesh_link_3d: Some(link),
        camera_follow_2d: Some(super::CameraFollowV72 {
            enabled: true, bounds_enabled: true, bounds_min: [-8.0, -1.0], bounds_max: [12.0, 3.0], ..Default::default()
        }), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE75".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    let row = &scene.entities[0];
    assert_eq!(row.sprite.as_ref(), Some(&sprite));
    assert_eq!(row.navmesh_link_3d, Some(link));
    let follow = row.camera_follow_2d.as_ref().unwrap();
    assert!(follow.bounds_enabled && follow.bounds_vertices.is_empty());
    assert_eq!(follow.bounds_shape, CameraFollowBoundsShape::Rectangle);
    assert_eq!((follow.bounds_min, follow.bounds_max), ([-8.0, -1.0], [12.0, 3.0]));
    let resaved = encode_scene_bin(&scene).unwrap();
    assert!(resaved.starts_with(super::super::binary::SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&resaved).unwrap(), scene);
}

#[test]
fn sprite_adaptive_archive_migrates_v73_and_v74_with_sprite_shape() {
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), sprite_slice_id: 9,
        draw_mode: me_base::SpriteDrawMode::Tiled, size: Some([31.0, 21.0]), flip_y: true, normal_scale: 1.25, ..Default::default() };
    let adaptive = SpriteRenderer { tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.25, ..sprite.clone() };
    let shape = SerializedSpriteShape2D { edge_sprite_path: "Sprites/Edge.png".into(), edge_sprite_slice_id: 15, ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let old = SceneV73 { schema_version: 73, entities: vec![
        EntityV73 { stable_id: 1, sprite: Some(sprite.clone().into()), sprite_shape_2d: Some(shape.clone()), particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        EntityV73 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let current = SceneV74 { schema_version: 74, entities: vec![
        EntityV74 { stable_id: 1, sprite: Some(adaptive.clone().into()), sprite_shape_2d: Some(shape.clone()), particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        EntityV74 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    for (magic, payload, expected) in [
        (b"MSCENE73", rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap(), sprite),
        (b"MSCENE74", rkyv::to_bytes::<rkyv::rancor::Error>(&current).unwrap(), adaptive),
    ] {
        let mut archive = rkyv::util::AlignedVec::<16>::new();
        archive.extend_from_slice(magic);
        archive.extend_from_slice(&payload);
        let scene = decode_scene_bin(&archive).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(scene.entities[0].sprite.as_ref(), Some(&expected));
        assert_eq!(scene.entities[0].sprite_shape_2d.as_ref(), Some(&shape));
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&particle));
        assert_eq!(scene.entities[1].parent_id, Some(1));
        assert!(scene.entities.iter().all(|entity| entity.navmesh_link_3d.is_none()));
    }
}

#[test]
fn scene_v74_reads_both_parent_layouts() {
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), draw_mode: me_base::SpriteDrawMode::Tiled,
        tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.75, ..Default::default() };
    let mut particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    particle.limit_velocity.enabled = true;
    particle.limit_velocity.speed_limit = 4.0;

    let v74 = ParticleSceneV74 { schema_version: 74, entities: vec![ParticleEntityV74 {
        stable_id: 1, sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone()), ..Default::default()
    }], ..Default::default() };
    let v75 = ParticleSceneV75 { schema_version: 75, entities: vec![ParticleEntityV75 {
        stable_id: 1, sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone()), ..Default::default()
    }], ..Default::default() };
    for (magic, payload, tile_mode) in [
        (b"MSCENE74", rkyv::to_bytes::<rkyv::rancor::Error>(&v74).unwrap(), me_base::SpriteTileMode::Continuous),
        (b"MSCENE75", rkyv::to_bytes::<rkyv::rancor::Error>(&v75).unwrap(), me_base::SpriteTileMode::Adaptive),
    ] {
        let mut bytes = magic.to_vec();
        bytes.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.entities[0].sprite.as_ref().unwrap().tile_mode, tile_mode);
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&particle));
        scene.entities[0].sprite = Some(sprite.clone());
        let reopened = decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap();
        assert_eq!(reopened.entities[0].sprite.as_ref(), Some(&sprite));
        assert_eq!(reopened.entities[0].particle_system_2d.as_ref(), Some(&particle));
    }
}

#[test]
fn scene_v76_preserves_polygon_camera_and_defaults_particle_limit() {
    let follow = SerializedCameraFollow2D {
        bounds_enabled: true, bounds_shape: me_render::CameraFollowBoundsShape::ConvexPolygon,
        bounds_vertices: vec![[-2.0, -2.0], [2.0, -2.0], [0.0, 2.0]], ..Default::default()
    };
    let link = crate::NavMeshLink3D { start: [1.0, 2.0, 3.0], end: [4.0, 2.0, 3.0], ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let old = SceneV76 { schema_version: 76, entities: vec![EntityV76 {
        stable_id: 1, active: true, camera_follow_2d: Some(follow.clone()), navmesh_link_3d: Some(link),
        particle_system_2d: Some(particle.clone().into()), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE76".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    let row = &scene.entities[0];
    assert_eq!(row.camera_follow_2d.as_ref(), Some(&follow));
    assert_eq!(row.navmesh_link_3d, Some(link));
    assert_eq!(row.particle_system_2d.as_ref(), Some(&particle));
}
