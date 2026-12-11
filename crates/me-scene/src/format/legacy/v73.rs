//! Frozen MSCENE73 through MSCENE77 layouts from parallel scene writers.
use super::particle_v72::ParticleV72;
use super::sprite_renderer::{LegacySpriteRenderer, SpriteRendererV74};
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;
use me_render::{CameraFollowBoundsShape, SceneEntityBinding};

#[derive(Archive, RkyvDeserialize)]
#[cfg_attr(test, derive(Default, rkyv::Serialize))]
struct CameraFollowV76 {
    enabled: bool,
    target: SceneEntityBinding,
    offset: [f32; 2],
    dead_zone: [f32; 2],
    damping: [f32; 2],
    snap_on_start: bool,
    on_target_changed: me_base::FollowTransitionMode,
    teleport_distance: f32,
    bounds_enabled: bool,
    bounds_min: [f32; 2],
    bounds_max: [f32; 2],
    bounds_shape: CameraFollowBoundsShape,
    bounds_vertices: Vec<[f32; 2]>,
}

impl From<CameraFollowV76> for SerializedCameraFollow2D {
    fn from(follow: CameraFollowV76) -> Self {
        Self {
            enabled: follow.enabled, target: follow.target, offset: follow.offset, dead_zone: follow.dead_zone,
            damping: follow.damping, snap_on_start: follow.snap_on_start, on_target_changed: follow.on_target_changed,
            teleport_distance: follow.teleport_distance, bounds_enabled: follow.bounds_enabled, bounds_min: follow.bounds_min,
            bounds_max: follow.bounds_max, bounds_shape: follow.bounds_shape, bounds_vertices: follow.bounds_vertices,
        }
    }
}

macro_rules! sprite_scene {
    ($sprite:ty, [$($shape:tt)*], $entity:ident, $scene:ident $(, $extra:ident: $ty:ty)*) => {
        sprite_scene!(@camera super::CameraFollowV72, $sprite, [$($shape)*], $entity, $scene $(, $extra: $ty)*);
    };
    (@camera $camera_follow:ty, $sprite:ty, [$($shape:tt)*], $entity:ident, $scene:ident $(, $extra:ident: $ty:ty)*) => {
        sprite_scene!(@layout $camera_follow, $sprite, ParticleV72, [$($shape)*], $entity, $scene $(, $extra: $ty)*);
    };
    (@layout $camera_follow:ty, $sprite:ty, $particle:ty, [$($shape:tt)*], $entity:ident, $scene:ident $(, $extra:ident: $ty:ty)*) => {
        archived_scene!(@with_camera [$camera_follow] [$sprite] [Collider2D] [$particle] [$($shape)*] $entity, $scene, SerializedUiImage, SerializedAudioListener,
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

sprite_scene!(LegacySpriteRenderer, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], EntityV73, SceneV73);
sprite_scene!(LegacySpriteRenderer, [], BuoyancyEntityV73, BuoyancySceneV73, buoyancy_effector_2d: Option<BuoyancyEffector2D>);
sprite_scene!(LegacySpriteRenderer, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], BuoyancyEntityV74, BuoyancySceneV74, buoyancy_effector_2d: Option<BuoyancyEffector2D>);
sprite_scene!(SpriteRendererV74, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], AdaptiveEntityV74, AdaptiveSceneV74);
sprite_scene!(SpriteRendererV74, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], BuoyancyEntityV75, BuoyancySceneV75, buoyancy_effector_2d: Option<BuoyancyEffector2D>);
sprite_scene!(SpriteRendererV74, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], NavLinkEntityV75, NavLinkSceneV75, navmesh_link_3d: Option<crate::NavMeshLink3D>);
sprite_scene!(SpriteRendererV74, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], BuoyancyEntityV76, BuoyancySceneV76,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>);
sprite_scene!(@camera CameraFollowV76, SpriteRendererV74, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], CameraEntityV76, CameraSceneV76,
    navmesh_link_3d: Option<crate::NavMeshLink3D>);
sprite_scene!(@layout super::CameraFollowV72, LegacySpriteRenderer, SerializedParticleSystem2D, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], ParticleEntityV74, ParticleSceneV74);
sprite_scene!(@layout super::CameraFollowV72, SpriteRendererV74, SerializedParticleSystem2D, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], ParticleEntityV75, ParticleSceneV75);
sprite_scene!(@camera CameraFollowV76, SpriteRendererV74, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], BuoyancyEntityV77, BuoyancySceneV77,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>);
sprite_scene!(@layout CameraFollowV76, SpriteRendererV74, SerializedParticleSystem2D, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], ParticleEntityV77, ParticleSceneV77,
    navmesh_link_3d: Option<crate::NavMeshLink3D>);

pub(in crate::format) fn decode_bin_v73(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 73, ArchivedSceneV73, SceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    decode_scene_layout!(payload, 73, ArchivedBuoyancySceneV73, BuoyancySceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, buoyancy_effector_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE73 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v74(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 74, ArchivedBuoyancySceneV74, BuoyancySceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d);
    decode_scene_layout!(payload, 74, ArchivedAdaptiveSceneV74, AdaptiveSceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    decode_scene_layout!(payload, 74, ArchivedParticleSceneV74, ParticleSceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE74 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v75(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 75, ArchivedBuoyancySceneV75, BuoyancySceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d);
    decode_scene_layout!(payload, 75, ArchivedNavLinkSceneV75, NavLinkSceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 75, ArchivedParticleSceneV75, ParticleSceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE75 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v76(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 76, ArchivedBuoyancySceneV76, BuoyancySceneV76, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 76, ArchivedCameraSceneV76, CameraSceneV76, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE76 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v77(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 77, ArchivedBuoyancySceneV77, BuoyancySceneV77, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 77, ArchivedParticleSceneV77, ParticleSceneV77, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE77 entity layout".into()))
}

#[test]
fn buoyancy_effector_archive_tests_sprite_adaptive_archive_migrates_v73_with_sprite_shape() {
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), sprite_slice_id: 9,
        draw_mode: me_base::SpriteDrawMode::Tiled, size: Some([31.0, 21.0]), flip_y: true, normal_scale: 1.25, ..Default::default() };
    let shape = SerializedSpriteShape2D { edge_sprite_path: "Sprites/Edge.png".into(), edge_sprite_slice_id: 15, ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let old = SceneV73 { schema_version: 73, name: "Tiling".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: vec![EntityV73 { stable_id: 1, name: "Sprite".into(), active: true,
            sprite: Some(sprite.clone().into()), sprite_shape_2d: Some(shape.clone()), particle_system_2d: Some(particle.clone().into()), ..Default::default() },
            EntityV73 { stable_id: 2, parent_id: Some(1), ..Default::default() }] };
    let mut archive = b"MSCENE73".to_vec();
    archive.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&archive).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].sprite.as_ref(), Some(&sprite));
    assert_eq!(scene.entities[0].sprite_shape_2d.as_ref(), Some(&shape));
    assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&particle));
    assert_eq!(scene.entities[1].parent_id, Some(1));
    assert!(scene.entities[0].buoyancy_effector_2d.is_none());
}

#[test]
fn buoyancy_effector_archive_tests_migrate_v73_buoyancy_fields() {
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let old = BuoyancySceneV73 { schema_version: 73, entities: vec![BuoyancyEntityV73 {
        stable_id: 1, buoyancy_effector_2d: Some(buoyancy), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE73".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.entities[0].stable_id, 1);
    assert_eq!(scene.entities[0].buoyancy_effector_2d, Some(buoyancy));
    assert!(scene.entities[0].sprite_shape_2d.is_none());
}

#[test]
fn buoyancy_effector_archive_tests_migrate_both_v74_layouts() {
    let shape = SerializedSpriteShape2D { edge_sprite_path: "Sprites/Edge.png".into(), ..Default::default() };
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), draw_mode: me_base::SpriteDrawMode::Tiled,
        tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.25, ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let old = BuoyancySceneV74 { schema_version: 74, entities: vec![BuoyancyEntityV74 {
        stable_id: 1, sprite_shape_2d: Some(shape.clone()), buoyancy_effector_2d: Some(buoyancy), ..Default::default()
    }], ..Default::default() };
    let adaptive = AdaptiveSceneV74 { schema_version: 74, entities: vec![AdaptiveEntityV74 {
        stable_id: 2, sprite_shape_2d: Some(shape.clone()), sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default()
    }], ..Default::default() };
    let decode = |payload: &[u8]| {
        let mut bytes = b"MSCENE74".to_vec();
        bytes.extend_from_slice(payload);
        let scene = decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        scene.entities.into_iter().next().unwrap()
    };
    let row = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    assert_eq!(row.stable_id, 1);
    assert_eq!(row.sprite_shape_2d.as_ref(), Some(&shape));
    assert_eq!(row.buoyancy_effector_2d, Some(buoyancy));
    let row = decode(&rkyv::to_bytes::<rkyv::rancor::Error>(&adaptive).unwrap());
    assert_eq!(row.stable_id, 2);
    assert_eq!(row.sprite_shape_2d, Some(shape));
    assert_eq!(row.sprite, Some(sprite));
    assert!(row.buoyancy_effector_2d.is_none());
    assert_eq!(row.particle_system_2d, Some(particle));
}

#[test]
fn buoyancy_effector_archive_tests_migrate_both_v75_layouts() {
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let link = crate::NavMeshLink3D { cost_multiplier: 2.0, ..Default::default() };
    let float = BuoyancySceneV75 { schema_version: 75, entities: vec![BuoyancyEntityV75 {
        stable_id: 1, buoyancy_effector_2d: Some(buoyancy), ..Default::default()
    }], ..Default::default() };
    let navigation = NavLinkSceneV75 { schema_version: 75, entities: vec![NavLinkEntityV75 {
        stable_id: 2, navmesh_link_3d: Some(link), ..Default::default()
    }], ..Default::default() };
    for (payload, stable_id, buoyancy, link) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&float).unwrap(), 1, Some(buoyancy), None),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&navigation).unwrap(), 2, None, Some(link)),
    ] {
        let mut bytes = b"MSCENE75".to_vec();
        bytes.extend_from_slice(&payload);
        let scene = decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(scene.entities[0].stable_id, stable_id);
        assert_eq!(scene.entities[0].buoyancy_effector_2d, buoyancy);
        assert_eq!(scene.entities[0].navmesh_link_3d, link);
    }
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
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), sprite_slice_id: 9,
        draw_mode: me_base::SpriteDrawMode::Tiled, tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.75, ..Default::default() };
    let link = crate::NavMeshLink3D { cost_multiplier: 2.0, ..Default::default() };
    let old = NavLinkSceneV75 { schema_version: 75, entities: vec![NavLinkEntityV75 {
        stable_id: 1, sprite: Some(sprite.clone().into()), navmesh_link_3d: Some(link), camera_follow_2d: Some(super::CameraFollowV72 {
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
fn buoyancy_effector_archive_tests_migrate_both_v76_layouts() {
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let link = crate::NavMeshLink3D { cost_multiplier: 2.0, ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let vertices = vec![[0.0, 0.0], [0.0, 4.0], [4.0, 0.0]];
    let old = BuoyancySceneV76 { schema_version: 76, entities: vec![BuoyancyEntityV76 {
        stable_id: 1, buoyancy_effector_2d: Some(buoyancy), navmesh_link_3d: Some(link),
        camera_follow_2d: Some(super::CameraFollowV72 { bounds_enabled: true, bounds_min: [-8.0, -1.0], bounds_max: [12.0, 3.0], ..Default::default() }),
        ..Default::default()
    }], ..Default::default() };
    let camera = CameraSceneV76 { schema_version: 76, entities: vec![CameraEntityV76 {
        stable_id: 2, navmesh_link_3d: Some(link), camera_follow_2d: Some(CameraFollowV76 { bounds_enabled: true,
            bounds_shape: CameraFollowBoundsShape::ConvexPolygon, bounds_vertices: vertices.clone(), ..Default::default() }),
        particle_system_2d: Some(particle.clone().into()),
        ..Default::default()
    }], ..Default::default() };
    for (payload, stable_id, buoyancy, shape, vertices) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap(), 1, Some(buoyancy), CameraFollowBoundsShape::Rectangle, Vec::new()),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&camera).unwrap(), 2, None, CameraFollowBoundsShape::ConvexPolygon, vertices),
    ] {
        let mut bytes = b"MSCENE76".to_vec();
        bytes.extend_from_slice(&payload);
        let scene = decode_scene_bin(&bytes).unwrap();
        let row = &scene.entities[0];
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(row.stable_id, stable_id);
        assert_eq!(row.buoyancy_effector_2d, buoyancy);
        assert_eq!(row.navmesh_link_3d, Some(link));
        assert_eq!(row.particle_system_2d.as_ref(), (stable_id == 2).then_some(&particle));
        let follow = row.camera_follow_2d.as_ref().unwrap();
        assert!(follow.bounds_enabled);
        assert_eq!(follow.bounds_shape, shape);
        assert_eq!(follow.bounds_vertices, vertices);
    }
}

#[test]
fn buoyancy_effector_archive_tests_read_particle_speed_limit_layouts() {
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
    let v77 = ParticleSceneV77 { schema_version: 77, entities: vec![ParticleEntityV77 {
        stable_id: 1, sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone()), ..Default::default()
    }], ..Default::default() };
    for (magic, payload, tile_mode) in [
        (b"MSCENE74", rkyv::to_bytes::<rkyv::rancor::Error>(&v74).unwrap(), me_base::SpriteTileMode::Continuous),
        (b"MSCENE75", rkyv::to_bytes::<rkyv::rancor::Error>(&v75).unwrap(), me_base::SpriteTileMode::Adaptive),
        (b"MSCENE77", rkyv::to_bytes::<rkyv::rancor::Error>(&v77).unwrap(), me_base::SpriteTileMode::Adaptive),
    ] {
        let mut bytes = magic.to_vec();
        bytes.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.entities[0].sprite.as_ref().unwrap().tile_mode, tile_mode);
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&particle));
        assert!(scene.entities[0].buoyancy_effector_2d.is_none());
        scene.entities[0].sprite = Some(sprite.clone());
        let reopened = decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap();
        assert_eq!(reopened.entities[0].sprite.as_ref(), Some(&sprite));
        assert_eq!(reopened.entities[0].particle_system_2d.as_ref(), Some(&particle));
    }
}

#[test]
fn buoyancy_effector_archive_tests_preserve_polygon_camera_and_default_particle_limit() {
    let archived_follow = CameraFollowV76 {
        bounds_enabled: true, bounds_shape: me_render::CameraFollowBoundsShape::ConvexPolygon,
        bounds_vertices: vec![[-2.0, -2.0], [2.0, -2.0], [0.0, 2.0]], ..Default::default()
    };
    let expected_vertices = archived_follow.bounds_vertices.clone();
    let link = crate::NavMeshLink3D { start: [1.0, 2.0, 3.0], end: [4.0, 2.0, 3.0], ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let old = BuoyancySceneV77 { schema_version: 77, entities: vec![BuoyancyEntityV77 {
        stable_id: 1, active: true, camera_follow_2d: Some(archived_follow), navmesh_link_3d: Some(link),
        particle_system_2d: Some(particle.clone().into()), buoyancy_effector_2d: Some(buoyancy), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE77".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = decode_scene_bin(&bytes).unwrap();
    let row = &scene.entities[0];
    let follow = row.camera_follow_2d.as_ref().unwrap();
    assert_eq!(follow.bounds_shape, CameraFollowBoundsShape::ConvexPolygon);
    assert_eq!(follow.bounds_vertices, expected_vertices);
    assert_eq!(row.navmesh_link_3d, Some(link));
    assert_eq!(row.particle_system_2d.as_ref(), Some(&particle));
    assert_eq!(row.buoyancy_effector_2d, Some(buoyancy));
}
