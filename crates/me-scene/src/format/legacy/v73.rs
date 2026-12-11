//! Frozen MSCENE73 and MSCENE74 layouts from the parallel Sprite Renderer and buoyancy writers.
use super::sprite_renderer::{AdaptiveSpriteRendererV74, LegacySpriteRenderer};
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use crate::format::*;

macro_rules! sprite_scene {
    ($sprite:ty, [$($shape:tt)*], $entity:ident, $scene:ident $(, $extra:ident: $ty:ty)*) => {
        archived_scene!(@layout [Collider2D] [SerializedParticleSystem2D] [$sprite] [$($shape)*] $entity, $scene, SerializedUiImage, SerializedAudioListener,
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
sprite_scene!(AdaptiveSpriteRendererV74, [sprite_shape_2d: Option<SerializedSpriteShape2D>,], AdaptiveEntityV74, AdaptiveSceneV74);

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
    Err(SceneFormatError::Binary("unrecognized MSCENE74 entity layout".into()))
}

#[test]
fn buoyancy_effector_archive_tests_sprite_adaptive_archive_migrates_v73_with_sprite_shape() {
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
    let old = BuoyancySceneV74 { schema_version: 74, entities: vec![BuoyancyEntityV74 {
        stable_id: 1, sprite_shape_2d: Some(shape.clone()), buoyancy_effector_2d: Some(buoyancy), ..Default::default()
    }], ..Default::default() };
    let adaptive = AdaptiveSceneV74 { schema_version: 74, entities: vec![AdaptiveEntityV74 {
        stable_id: 2, sprite_shape_2d: Some(shape.clone()), sprite: Some(sprite.clone().into()), ..Default::default()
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
}
