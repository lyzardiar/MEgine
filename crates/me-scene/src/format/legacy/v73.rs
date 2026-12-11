//! Frozen MSCENE73 layouts and MSCENE74 before the particle trail merge.
use super::particle_v72::ParticleV72;
use super::sprite_renderer::LegacySpriteRenderer;
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

macro_rules! sprite_scene {
    ($sprite:ty, $particle:ty, [$($shape:tt)*], $entity:ident, $scene:ident) => {
        archived_scene!(@sprite [$sprite] [Collider2D] [$particle] [$($shape)*] $entity, $scene, SerializedUiImage, SerializedAudioListener,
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

sprite_scene!(LegacySpriteRenderer, ParticleV72, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], EntityV73, SceneV73);
sprite_scene!(LegacySpriteRenderer, SerializedParticleSystem2D, [], TrailEntityV73, TrailSceneV73);
sprite_scene!(SerializedSpriteRenderer, ParticleV72, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], EntityV74, SceneV74);

pub(in crate::format) fn decode_bin_v73(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 73, ArchivedSceneV73, SceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    decode_scene_layout!(payload, 73, ArchivedTrailSceneV73, TrailSceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE73 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v74(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 74, ArchivedSceneV74, SceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE74 entity layout".into()))
}

#[test]
fn sprite_adaptive_archive_migrates_v73_with_sprite_shape() {
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), sprite_slice_id: 9,
        draw_mode: me_base::SpriteDrawMode::Tiled, size: Some([31.0, 21.0]), flip_y: true, normal_scale: 1.25, ..Default::default() };
    let shape = SerializedSpriteShape2D { edge_sprite_path: "Sprites/Edge.png".into(), edge_sprite_slice_id: 15, ..Default::default() };
    let old = SceneV73 { schema_version: 73, name: "Tiling".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![EntityV73 { stable_id: 1, name: "Sprite".into(), active: true,
            sprite: Some(sprite.clone().into()), sprite_shape_2d: Some(shape.clone()), ..Default::default() }] };
    let mut archive = b"MSCENE73".to_vec();
    archive.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&archive).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].sprite.as_ref(), Some(&sprite));
    assert_eq!(scene.entities[0].sprite_shape_2d.as_ref(), Some(&shape));
}

#[test]
fn merged_archive_migrates_trails_v73_and_adaptive_tiling_v74() {
    let particle = SerializedParticleSystem2D { trails: Some(me_vfx::ParticleTrails2D::default()), ..Default::default() };
    let old = TrailSceneV73 { schema_version: 73, name: "Trails".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![TrailEntityV73 { stable_id: 1, particle_system_2d: Some(particle.clone()), ..Default::default() }] };
    let mut archive = b"MSCENE73".to_vec();
    archive.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&archive).unwrap();
    assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&particle));

    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), draw_mode: me_base::SpriteDrawMode::Tiled,
        tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.75, ..Default::default() };
    let legacy_particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let old = SceneV74 { schema_version: 74, name: "Adaptive".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![EntityV74 { stable_id: 1, sprite: Some(sprite.clone()),
            particle_system_2d: Some(legacy_particle.clone().into()), ..Default::default() }] };
    let mut archive = b"MSCENE74".to_vec();
    archive.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = decode_scene_bin(&archive).unwrap();
    assert_eq!(scene.entities[0].sprite.as_ref(), Some(&sprite));
    assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&legacy_particle));

    scene.entities[0].particle_system_2d = Some(particle);
    assert_eq!(decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap(), scene);
}
