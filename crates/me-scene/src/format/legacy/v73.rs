//! Frozen MSCENE73 to MSCENE75 layouts from the navigation and particle trail branches.
use super::particle_v72::ParticleV72;
use super::sprite_renderer::{LegacySpriteRenderer, SpriteRendererV74};
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

macro_rules! archive_scene {
    ($sprite:ty, $particle:ty, [$($before_snapshot:tt)*], $entity:ident, $scene:ident $(, $extra:ident: $ty:ty)*) => {
        archived_scene!(@with_sprite [$sprite] [Collider2D] [$particle]
            [$($before_snapshot)*] $entity, $scene, SerializedUiImage, SerializedAudioListener,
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

archive_scene!(LegacySpriteRenderer, ParticleV72, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], EntityV73, SceneV73);
archive_scene!(LegacySpriteRenderer, SerializedParticleSystem2D, [], TrailEntityV73, TrailSceneV73);
archive_scene!(SpriteRendererV74, ParticleV72, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], EntityV74, SceneV74);
archive_scene!(SpriteRendererV74, ParticleV72, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], NavEntityV75, NavSceneV75,
    navmesh_link_3d: Option<crate::NavMeshLink3D>);
archive_scene!(SpriteRendererV74, SerializedParticleSystem2D, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], TrailEntityV75, TrailSceneV75);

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

pub(in crate::format) fn decode_bin_v75(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 75, ArchivedNavSceneV75, NavSceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 75, ArchivedTrailSceneV75, TrailSceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE75 entity layout".into()))
}

#[test]
fn merged_archive_migrates_particle_trails_and_navigation_links() {
    let particle = SerializedParticleSystem2D { prewarm: true, trails: Some(me_vfx::ParticleTrails2D::default()), ..Default::default() };
    let legacy_particle = SerializedParticleSystem2D { trails: None, ..particle.clone() };
    let link = crate::NavMeshLink3D { cost_multiplier: 0.75, ..Default::default() };
    let old_trails = TrailSceneV73 { schema_version: 73, entities: vec![
        TrailEntityV73 { stable_id: 1, particle_system_2d: Some(particle.clone()), ..Default::default() },
        TrailEntityV73 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let trails = TrailSceneV75 { schema_version: 75, entities: vec![
        TrailEntityV75 { stable_id: 1, particle_system_2d: Some(particle.clone()), ..Default::default() },
        TrailEntityV75 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let navigation = NavSceneV75 { schema_version: 75, entities: vec![
        NavEntityV75 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        NavEntityV75 { stable_id: 2, parent_id: Some(1), navmesh_link_3d: Some(link), ..Default::default() },
    ], ..Default::default() };
    for (magic, payload, nav_link) in [
        (b"MSCENE73", rkyv::to_bytes::<rkyv::rancor::Error>(&old_trails).unwrap(), None),
        (b"MSCENE75", rkyv::to_bytes::<rkyv::rancor::Error>(&trails).unwrap(), None),
        (b"MSCENE75", rkyv::to_bytes::<rkyv::rancor::Error>(&navigation).unwrap(), Some(link)),
    ] {
        let mut archive = rkyv::util::AlignedVec::<16>::new();
        archive.extend_from_slice(magic);
        archive.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&archive).unwrap();
        let expected = if nav_link.is_some() { &legacy_particle } else { &particle };
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(expected));
        assert_eq!(scene.entities[1].parent_id, Some(1));
        assert_eq!(scene.entities[1].navmesh_link_3d, nav_link);

        scene.entities[0].particle_system_2d = Some(particle.clone());
        scene.entities[1].navmesh_link_3d = Some(link);
        let saved = encode_scene_bin(&scene).unwrap();
        assert!(saved.starts_with(b"MSCENE76"));
        assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    }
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
