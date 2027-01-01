//! Frozen MSCENE73 through MSCENE88 layouts from parallel scene writers.
use super::CameraFollowV72;
use super::particle_v72::{LimitParticle, ParticleV72, TrailLimitParticle, TrailParticle};
use super::sprite_renderer::{LegacySpriteRenderer, SpriteRendererV74};
use super::animator::SerializedAnimatorControllerV98;
use super::timeline::SerializedTimelinePlayerV103;
use super::v57::{archived_scene, entity_array_reaches_root};
use super::v62::decode_scene_layout;
use super::v91::{ImageV91, TextV91};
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

#[cfg(test)]
impl From<SerializedCameraFollow2D> for CameraFollowV76 {
    fn from(follow: SerializedCameraFollow2D) -> Self {
        Self {
            enabled: follow.enabled, target: follow.target, offset: follow.offset, dead_zone: follow.dead_zone,
            damping: follow.damping, snap_on_start: follow.snap_on_start, on_target_changed: follow.on_target_changed,
            teleport_distance: follow.teleport_distance, bounds_enabled: follow.bounds_enabled, bounds_min: follow.bounds_min,
            bounds_max: follow.bounds_max, bounds_shape: follow.bounds_shape, bounds_vertices: follow.bounds_vertices,
        }
    }
}

macro_rules! archive_scene {
    (@graphics $($layout:tt)*) => {
        archive_scene!(@controls [super::input_field_v84::InputFieldV84] $($layout)*);
    };
    (@controls $(@material [$material:ty])? $(@particle_3d [$particle_3d:ty $(, $dir_light:ty)?])? [$input:ty] [$image:ty] [$text:ty] $sprite:ty, $particle:ty, $camera:ty, [$($before_snapshot:tt)*], $([$($after_point:tt)*],)? $entity:ident, $scene:ident $(, $(#[$extra_attr:meta])* $extra:ident: $ty:ty)*) => {
        archived_scene!(@with_input [$input] [$text] [$camera] [$sprite] [super::v108_types::Collider2DV108 $(, $material)?] [$particle $(, $particle_3d $(, $dir_light)?)?]
            [$($before_snapshot)*] $([$($after_point)*])? $entity, $scene, $image, SerializedAudioListener,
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
            relative_joint_2d: Option<SerializedRelativeJoint2D> $(, $(#[$extra_attr])* $extra: $ty)*);
    };
    ($sprite:ty, $($layout:tt)*) => {
        archive_scene!(@graphics [super::image_v82::ImageV82] [super::v33::InlineTextV37] $sprite, $($layout)*);
    };
}

pub(super) use archive_scene;

archive_scene!(LegacySpriteRenderer, ParticleV72, CameraFollowV72, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], EntityV73, SceneV73);
archive_scene!(LegacySpriteRenderer, TrailParticle, CameraFollowV72, [], TrailEntityV73, TrailSceneV73);
archive_scene!(SpriteRendererV74, ParticleV72, CameraFollowV72, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], EntityV74, SceneV74);
archive_scene!(SpriteRendererV74, ParticleV72, CameraFollowV72, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], NavEntityV75, NavSceneV75,
    navmesh_link_3d: Option<crate::NavMeshLink3D>);
archive_scene!(SpriteRendererV74, TrailParticle, CameraFollowV72, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], TrailEntityV75, TrailSceneV75);
archive_scene!(SpriteRendererV74, ParticleV72, CameraFollowV76, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], CameraEntityV76, CameraSceneV76,
    navmesh_link_3d: Option<crate::NavMeshLink3D>);
archive_scene!(SpriteRendererV74, TrailParticle, CameraFollowV72, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], TrailEntityV76, TrailSceneV76,
    navmesh_link_3d: Option<crate::NavMeshLink3D>);

archive_scene!(LegacySpriteRenderer, LimitParticle, CameraFollowV72, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], LimitEntityV74, LimitSceneV74);
archive_scene!(SpriteRendererV74, LimitParticle, CameraFollowV72, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], LimitEntityV75, LimitSceneV75);
archive_scene!(SpriteRendererV74, TrailParticle, CameraFollowV76, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], TrailEntityV77, TrailSceneV77,
    navmesh_link_3d: Option<crate::NavMeshLink3D>);
archive_scene!(SpriteRendererV74, LimitParticle, CameraFollowV76, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], LimitEntityV77, LimitSceneV77,
    navmesh_link_3d: Option<crate::NavMeshLink3D>);

archive_scene!(LegacySpriteRenderer, ParticleV72, CameraFollowV72, [], BuoyancyEntityV73, BuoyancySceneV73,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>);
archive_scene!(LegacySpriteRenderer, ParticleV72, CameraFollowV72, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], BuoyancyEntityV74, BuoyancySceneV74,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>);
archive_scene!(SpriteRendererV74, ParticleV72, CameraFollowV72, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], BuoyancyEntityV75, BuoyancySceneV75,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>);
archive_scene!(SpriteRendererV74, ParticleV72, CameraFollowV72, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], BuoyancyEntityV76, BuoyancySceneV76,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>);
archive_scene!(SpriteRendererV74, ParticleV72, CameraFollowV76, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], BuoyancyEntityV77, BuoyancySceneV77,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>);

archive_scene!(SpriteRendererV74, LimitParticle, CameraFollowV76, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], BuoyancyEntityV78, BuoyancySceneV78,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>);
archive_scene!(SpriteRendererV74, TrailLimitParticle, CameraFollowV76, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], TrailLimitEntityV78, TrailLimitSceneV78,
    navmesh_link_3d: Option<crate::NavMeshLink3D>);

archive_scene!(SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], EntityV79, SceneV79,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>);

// The spot-light merge inserted an inline field without changing the v80 magic.
// Keep both layouts and validate the entity array boundary before accepting either.
archive_scene!(SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,], EntityV80, SceneV80,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>, one_way_platform_2d: Option<OneWayPlatform2D>);
archive_scene!(SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], SpotEntityV80, SpotSceneV80,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>, one_way_platform_2d: Option<OneWayPlatform2D>);

// V81 retained the spot layout and appended these three fields after the skipped repair copy.
archive_scene!(SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV81, SceneV81,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>, one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>, animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>);

pub(in crate::format) fn decode_bin_v81(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 81, ArchivedSceneV81, SceneV81, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light, timeline_player, animator_controller, collider_material_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE81 entity layout".into()))
}

archive_scene!(SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV82, SceneV82,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>, one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>, animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>, static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>);

pub(in crate::format) fn decode_bin_v82(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 82, ArchivedSceneV82, SceneV82, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light, timeline_player, animator_controller, collider_material_3d, static_mesh_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE82 entity layout".into()))
}

archive_scene!(@graphics [ImageV91] [super::v33::TextV83] SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV83, SceneV83,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>, one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>, animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>, static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>);

pub(in crate::format) fn decode_bin_v83(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 83, ArchivedSceneV83, SceneV83, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light, timeline_player, animator_controller, collider_material_3d, static_mesh_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE83 entity layout".into()))
}

archive_scene!(@graphics [ImageV91] [super::v33::TextV85] SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV84, SceneV84,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>, one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>, animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>, static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>);

pub(in crate::format) fn decode_bin_v84(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 84, ArchivedSceneV84, SceneV84, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light, timeline_player, animator_controller, collider_material_3d, static_mesh_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE84 entity layout".into()))
}

archive_scene!(@controls [super::input_field_v84::InputFieldV86] [ImageV91] [super::v33::TextV85] SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV85, SceneV85,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>, one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>, animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>, static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>);

pub(in crate::format) fn decode_bin_v85(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 85, ArchivedSceneV85, SceneV85, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light, timeline_player, animator_controller, collider_material_3d, static_mesh_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE85 entity layout".into()))
}

archive_scene!(@controls [super::input_field_v84::InputFieldV86] [ImageV91] [TextV91] SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV86, SceneV86,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>, one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>, animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>, static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>);

pub(in crate::format) fn decode_bin_v86(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 86, ArchivedSceneV86, SceneV86, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light, timeline_player, animator_controller, collider_material_3d, static_mesh_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE86 entity layout".into()))
}

archive_scene!(@controls [super::input_field_v84::InputFieldV92] [ImageV91] [TextV91] SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV87, SceneV87,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>, one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>, animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>, static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>);

pub(in crate::format) fn decode_bin_v87(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 87, ArchivedSceneV87, SceneV87, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light, timeline_player, animator_controller, collider_material_3d, static_mesh_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE87 entity layout".into()))
}

archive_scene!(@controls [super::input_field_v84::InputFieldV92] [ImageV91] [TextV91] SerializedSpriteRenderer, super::v108_types::ParticleSystem2DV108, SerializedCameraFollow2D, [sprite_shape_2d: Option<super::v108_types::SpriteShape2DV108>,],
    [spot_light: Option<me_render::SpotLight>,], EntityV88, SceneV88,
    buoyancy_effector_2d: Option<BuoyancyEffector2D>, navmesh_link_3d: Option<crate::NavMeshLink3D>, one_way_platform_2d: Option<OneWayPlatform2D>,
    timeline_player: Option<SerializedTimelinePlayerV103>, animator_controller: Option<SerializedAnimatorControllerV98>,
    collider_material_3d: Option<me_physics::ColliderMaterial3D>, static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>, prefab_audio_tracked: bool);

crate::format::binary::preview::preview_reader!(preview_v88, ArchivedSceneV88, 88, ImageV91, row =>
    None);

pub(in crate::format) fn decode_bin_v88(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 88, ArchivedSceneV88, SceneV88, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light, timeline_player, animator_controller, collider_material_3d, static_mesh_3d, prefab_audio_tracked);
    Err(SceneFormatError::Binary("unrecognized MSCENE88 entity layout".into()))
}

#[test]
fn mesh_textures_upgrade_v88_without_guessing_sources() {
    let mesh = SerializedMeshRenderer::from(&MeshRenderer {
        albedo_tex: me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, normal_tex: 42, ..Default::default()
    });
    let old = SceneV88 {
        schema_version: 88,
        entities: vec![
            EntityV88 { stable_id: 1, mesh: Some(mesh.clone()), prefab_audio_tracked: true, ..Default::default() },
            EntityV88 { stable_id: 2, mesh: Some(SerializedMeshRenderer { albedo_tex: 18, ..mesh.clone() }), ..Default::default() },
        ],
        ..Default::default()
    };
    let mut bytes = b"MSCENE88".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let preview = binary::read_binary_scene_preview(&bytes, 2, || false).unwrap();
    assert_eq!(preview[0].mesh.as_ref(), Some(&mesh));
    assert!(preview.iter().all(|node| node.mesh_textures.is_none()));
    let upgraded = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(upgraded.schema_version, SCENE_SCHEMA_VERSION);
    assert!(upgraded.entities[0].prefab_audio_tracked);
    assert!(!upgraded.entities[1].prefab_audio_tracked);
    assert_eq!(upgraded.entities[0].mesh.as_ref(), Some(&mesh));
    assert_eq!(upgraded.entities[1].mesh.as_ref().unwrap().albedo_tex, 18);
    assert!(upgraded.entities.iter().all(|row| row.mesh_textures.is_none()));
    let mut old_text = upgraded.clone();
    old_text.schema_version = 88;
    let ron = ron::to_string(&old_text).unwrap();
    assert!(!ron.contains("mesh_textures"));
    assert_eq!(decode_scene_ron(&ron).unwrap(), upgraded);
    assert_eq!(binary::decode_scene_bin(&encode_scene_bin(&upgraded).unwrap()).unwrap(), upgraded);
}

#[test]
fn prefab_audio_mscene87_untracked_legacy_survives_version_88_round_trip() {
    let source = SerializedAudioSource { volume: 0.375, pitch: 1.25, ..Default::default() };
    let listener = SerializedAudioListener { enabled: false };
    let old = SceneV87 { schema_version: 87, entities: vec![EntityV87 {
        stable_id: 1, name: "Legacy audio".into(),
        audio_source: Some(source.clone()), audio_listener: Some(listener),
        prefab_link: Some(crate::SerializedPrefabLink {
            source: crate::PrefabSourceRef { guid: None, path: "assets/Audio.prefab.ron".into() },
            instance_root_id: 1, source_entity_id: 10, overridden_fields: Default::default(),
        }),
        ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE87".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    assert!(!scene.entities[0].prefab_audio_tracked);
    assert_eq!(scene.entities[0].audio_source.as_ref(), Some(&source));
    assert_eq!(scene.entities[0].audio_listener, Some(listener));
    let keys = &scene.entities[0].prefab_link.as_ref().unwrap().overridden_fields;
    assert_eq!(keys.len(), 1);
    assert!(keys.iter().all(|key| crate::prefab_diff::is_override_metadata(key)));
    let mut legacy = scene.clone();
    legacy.schema_version = 87;
    let ron = ron::to_string(&legacy).unwrap();
    assert!(!ron.contains("prefab_audio_tracked"));
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);
    for tracked in [false, true] {
        scene.entities[0].prefab_audio_tracked = tracked;
        let bytes = encode_scene_bin(&scene).unwrap();
        assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
        assert_eq!(binary::decode_scene_bin(&bytes).unwrap(), scene);
        assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
    }
}

#[test]
fn end_edit_mscene86_defaults_preserve_submit_and_round_trip() {
    use crate::InputTextBinding;
    let input = SerializedUiInputField {
        text: "draft".into(),
        on_submit: InputTextBinding::ScriptCallback { fn_name: "submit".into() },
        on_value_changed: InputTextBinding::SyncText { target_name: "Echo".into(), prefix: String::new() },
        ..Default::default()
    };
    let text = UiText { underline: true, strikethrough: true, ..Default::default() };
    let old = SceneV86 { schema_version: 86, entities: vec![EntityV86 {
        stable_id: 1, ui_input_field: Some(input.clone().into()), ..Default::default()
    }, EntityV86 { stable_id: 2, ui_text: Some(text.clone().into()), ..Default::default() }], ..Default::default() };
    let mut bytes = b"MSCENE86".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.entities[0].ui_input_field.as_ref(), Some(&input));
    assert_eq!(scene.entities[1].ui_text.as_ref(), Some(&text));
    let mut legacy = scene.clone();
    legacy.schema_version = 86;
    let ron = ron::to_string(&legacy).unwrap();
    assert!(!ron.contains("on_end_edit"));
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);
    scene.entities[0].ui_input_field.as_mut().unwrap().on_end_edit = InputTextBinding::ScriptCallback { fn_name: "endEdit".into() };
    let bytes = encode_scene_bin(&scene).unwrap();
    assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&bytes).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
}

#[test]
fn text_lines_mscene85_preserves_auto_size_and_input_style_before_round_trip() {
    let text = UiText { text: "<link=a>Text</link>".into(), rich_text: true,
        auto_size: crate::UiTextAutoSize { enabled: true, min: 8.0, max: 40.0 }, ..Default::default() };
    let mut input = SerializedUiInputField::default();
    input.set_edit_style(crate::InputFieldEditStyle { caret_blink_interval_ms: 123, ..Default::default() });
    let old = SceneV85 { schema_version: 85, entities: vec![EntityV85 {
        stable_id: 1, ui_text: Some(text.clone().into()), ..Default::default()
    }, EntityV85 { stable_id: 2, ui_input_field: Some(input.clone().into()), ..Default::default() }], ..Default::default() };
    let mut bytes = b"MSCENE85".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.entities[0].ui_text.as_ref(), Some(&text));
    assert_eq!(scene.entities[1].ui_input_field.as_ref(), Some(&input));
    let mut legacy = scene.clone();
    legacy.schema_version = 85;
    let ron = ron::to_string(&legacy).unwrap();
    assert!(!ron.contains("underline") && !ron.contains("strikethrough"));
    assert_eq!(decode_scene_ron(&ron).unwrap(), scene);
    let styled = scene.entities[0].ui_text.as_mut().unwrap();
    styled.underline = true;
    styled.strikethrough = true;
    let bytes = encode_scene_bin(&scene).unwrap();
    assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&bytes).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
}

#[test]
fn v83_text_auto_size_is_opt_in_and_round_trips_both_formats() {
    let text = UiText { text: "<b>Label</b>".into(), rich_text: true, raycast_padding: [1.0, -2.0, 0.0, 3.0], ..Default::default() };
    let image = UiImage { raycast_padding: [1.0; 4], ..Default::default() };
    let old = SceneV83 { schema_version: 83, entities: vec![EntityV83 {
        stable_id: 1, ui_image: Some(image.clone().into()), ui_text: Some(text.clone().into()), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE83".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(scene.entities[0].ui_image.as_ref(), Some(&image));
    assert_eq!(scene.entities[0].ui_text.as_ref(), Some(&text));
    assert!(!ron::to_string(&scene).unwrap().contains("auto_size"));
    scene.entities[0].ui_text.as_mut().unwrap().auto_size = crate::UiTextAutoSize { enabled: true, min: 8.5, max: 31.0 };
    let output = encode_scene_bin(&scene).unwrap();
    assert_eq!(&output[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&output).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
}

#[test]
fn v82_frozen_graphics_migrate_with_zero_raycast_padding_and_keep_static_source() {
    let image = UiImage { sprite_path: "assets/Icon.png".into(), raycast_target: false, alpha_hit_threshold: Some(0.25), ..Default::default() };
    let text = UiText { text: "Click".into(), raycast_target: true, rich_text: true, ..Default::default() };
    let binding = crate::skinning_3d::StaticMesh3D { model_guid: None, model_path: "assets/Example.glb".into() };
    let old = SceneV82 { schema_version: 82, entities: vec![EntityV82 {
        stable_id: 82, ui_image: Some(image.clone().into()), ui_text: Some(text.clone().into()), static_mesh_3d: Some(binding.clone()),
        mesh: Some(SerializedMeshRenderer::from(&MeshRenderer { mesh_id: 0, ..Default::default() })),
        ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE82".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    let mut old_ron = scene.clone();
    old_ron.schema_version = 82;
    let old_ron = ron::to_string(&old_ron).unwrap();
    assert!(!old_ron.contains("raycast_padding"));
    assert_eq!(decode_scene_ron(&old_ron).unwrap(), scene);
    let row = &mut scene.entities[0];
    assert_eq!(row.ui_image.as_ref(), Some(&image));
    assert_eq!(row.ui_text.as_ref(), Some(&text));
    assert_eq!(row.static_mesh_3d.as_ref(), Some(&binding));
    row.ui_image.as_mut().unwrap().raycast_padding = [1.0, 2.0, 3.0, 4.0];
    row.ui_text.as_mut().unwrap().raycast_padding = [-5.0, 0.0, -7.0, 8.0];
    let output = encode_scene_bin(&scene).unwrap();
    assert_eq!(&output[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&output).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
}

#[test]
fn v81_retains_spot_and_collider_material_without_guessing_a_static_source() {
    let old = SceneV81 { schema_version: 81, entities: vec![EntityV81 {
        stable_id: 112, spot_light: Some(Default::default()), collider_material_3d: Some(Default::default()),
        animator_controller: Some(SerializedAnimatorController::from(&me_anim::AnimatorController::default()).try_into().unwrap()),
        timeline_player: Some(SerializedTimelinePlayerV103 { duration: 2.0, looping: true, curve_mode: Default::default(),
            translation_keys: vec![(0.25, [1.0; 3])], rotation_keys: vec![], scale_keys: vec![] }),
        mesh: Some(SerializedMeshRenderer::from(&MeshRenderer { mesh_id: 11, ..Default::default() })), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE81".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let scene = crate::format::binary::decode_scene_bin(&bytes).unwrap();
    let row = &scene.entities[0];
    assert_eq!(row.stable_id, 112);
    assert!(row.spot_light.is_some() && row.collider_material_3d.is_some());
    assert!(row.static_mesh_3d.is_none());
    assert!(row.animator_controller.is_some());
    assert_eq!(row.timeline_player.as_ref().unwrap().translation_keys, [(0.25, [1.0; 3])]);
    assert_eq!(row.mesh.as_ref().unwrap().mesh_id, 11);
    let output = encode_scene_bin(&scene).unwrap();
    assert_eq!(&output[..8], binary::SCENE_BIN_MAGIC);
    assert_eq!(crate::format::binary::decode_scene_bin(&output).unwrap(), scene);
}

pub(in crate::format) fn decode_bin_v80(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 80, ArchivedSpotSceneV80, SpotSceneV80, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light);
    decode_scene_layout!(payload, 80, ArchivedSceneV80, SceneV80, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE80 entity layout".into()))
}

#[test]
fn both_v80_layouts_retain_components_and_default_new_fields() {
    let old = SceneV80 { schema_version: 80, entities: vec![EntityV80 {
        stable_id: 31, one_way_platform_2d: Some(Default::default()), ..Default::default()
    }], ..Default::default() };
    let spot = SpotSceneV80 { schema_version: 80, entities: vec![SpotEntityV80 {
        stable_id: 31, one_way_platform_2d: Some(Default::default()), spot_light: Some(Default::default()), ..Default::default()
    }], ..Default::default() };
    for (has_spot, payload) in [(false, rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap()),
                                (true, rkyv::to_bytes::<rkyv::rancor::Error>(&spot).unwrap())] {
        let mut bytes = b"MSCENE80".to_vec();
        bytes.extend_from_slice(&payload);
        let scene = crate::format::binary::decode_scene_bin(&bytes).unwrap();
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        let record = &scene.entities[0];
        assert_eq!(record.stable_id, 31);
        assert_eq!(record.spot_light.is_some(), has_spot);
        assert!(record.one_way_platform_2d.is_some());
        assert!(record.timeline_player.is_none() && record.animator_controller.is_none() && record.collider_material_3d.is_none());
        let mut upgraded = scene;
        upgraded.entities[0].collider_material_3d = Some(Default::default());
        let output = encode_scene_bin(&upgraded).unwrap();
        assert_eq!(crate::format::binary::decode_scene_bin(&output).unwrap(), upgraded);
    }
}

pub(in crate::format) fn decode_bin_v79(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 79, ArchivedSceneV79, SceneV79, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE79 entity layout".into()))
}

#[test]
fn v79_defaults_to_two_way_without_losing_existing_components() {
    let scene = SceneV79 { schema_version: 79, entities: vec![EntityV79 { stable_id: 1, buoyancy_effector_2d: Some(Default::default()), ..Default::default() }], ..Default::default() };
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap();
    let migrated = decode_bin_v79(&bytes).unwrap();
    assert!(migrated.entities[0].one_way_platform_2d.is_none());
    assert!(migrated.entities[0].spot_light.is_none());
    assert!(migrated.entities[0].buoyancy_effector_2d.is_some());
}

pub(in crate::format) fn decode_bin_v73(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 73, ArchivedSceneV73, SceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    decode_scene_layout!(payload, 73, ArchivedBuoyancySceneV73, BuoyancySceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, buoyancy_effector_2d);
    decode_scene_layout!(payload, 73, ArchivedTrailSceneV73, TrailSceneV73, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE73 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v74(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 74, ArchivedBuoyancySceneV74, BuoyancySceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d);
    decode_scene_layout!(payload, 74, ArchivedSceneV74, SceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    decode_scene_layout!(payload, 74, ArchivedLimitSceneV74, LimitSceneV74, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE74 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v75(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 75, ArchivedBuoyancySceneV75, BuoyancySceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d);
    decode_scene_layout!(payload, 75, ArchivedNavSceneV75, NavSceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 75, ArchivedTrailSceneV75, TrailSceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    decode_scene_layout!(payload, 75, ArchivedLimitSceneV75, LimitSceneV75, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE75 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v76(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 76, ArchivedBuoyancySceneV76, BuoyancySceneV76, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 76, ArchivedCameraSceneV76, CameraSceneV76, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 76, ArchivedTrailSceneV76, TrailSceneV76, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE76 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v77(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 77, ArchivedBuoyancySceneV77, BuoyancySceneV77, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 77, ArchivedLimitSceneV77, LimitSceneV77, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 77, ArchivedTrailSceneV77, TrailSceneV77, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE77 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v78(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 78, ArchivedBuoyancySceneV78, BuoyancySceneV78, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d);
    decode_scene_layout!(payload, 78, ArchivedTrailLimitSceneV78, TrailLimitSceneV78, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, navmesh_link_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE78 entity layout".into()))
}

#[test]
fn merged_archive_migrates_both_v78_layouts_and_saves_combined_data() {
    let limit = me_vfx::ParticleLimitVelocity2D { enabled: true, speed_limit: 2.0, dampen: 0.5 };
    let trails = me_vfx::ParticleTrails2D::default();
    let particle = SerializedParticleSystem2D { limit_velocity: limit, trails: Some(trails.clone()), ..Default::default() };
    let buoyancy = BuoyancyEffector2D { density: 2.0, ..Default::default() };
    let link = crate::NavMeshLink3D { cost_multiplier: 2.0, ..Default::default() };
    let with_trails = TrailLimitSceneV78 { schema_version: 78, entities: vec![
        TrailLimitEntityV78 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), navmesh_link_3d: Some(link), ..Default::default() },
        TrailLimitEntityV78 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let with_buoyancy = BuoyancySceneV78 { schema_version: 78, entities: vec![
        BuoyancyEntityV78 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), buoyancy_effector_2d: Some(buoyancy),
            navmesh_link_3d: Some(link), ..Default::default() },
        BuoyancyEntityV78 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    for (payload, expected_trails, expected_buoyancy) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&with_trails).unwrap(), Some(trails), None),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&with_buoyancy).unwrap(), None, Some(buoyancy)),
    ] {
        let mut bytes = b"MSCENE78".to_vec();
        bytes.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&bytes).unwrap();
        let row = &scene.entities[0];
        assert_eq!(row.particle_system_2d, Some(SerializedParticleSystem2D { trails: expected_trails, ..particle.clone() }));
        assert_eq!(row.buoyancy_effector_2d, expected_buoyancy);
        assert_eq!(row.navmesh_link_3d, Some(link));
        assert_eq!(scene.entities[1].parent_id, Some(1));

        scene.entities[0].particle_system_2d = Some(particle.clone());
        scene.entities[0].buoyancy_effector_2d = Some(buoyancy);
        let bytes = encode_scene_bin(&scene).unwrap();
        assert!(bytes.starts_with(binary::SCENE_BIN_MAGIC));
        let saved = decode_scene_bin(&bytes).unwrap();
        assert_eq!(saved.entities[0].particle_system_2d.as_ref(), Some(&particle));
        assert_eq!(saved.entities[0].buoyancy_effector_2d, Some(buoyancy));
        assert_eq!(saved.entities[0].navmesh_link_3d, Some(link));
    }
}

#[cfg(test)]
pub(in crate::format) fn encode_particle_limit_legacy_fixture(scene: SceneAsset) -> Vec<u8> {
    let entities = scene.entities.into_iter().map(|row| EntityV73 {
        stable_id: row.stable_id, name: row.name, tag: row.tag, active: row.active, parent_id: row.parent_id, sibling_index: row.sibling_index,
        translation: row.translation, rotation: row.rotation, scale: row.scale, particle_system_2d: row.particle_system_2d.map(Into::into),
        sprite_shape_2d: row.sprite_shape_2d.map(Into::into), relative_joint_2d: row.relative_joint_2d, constant_force_2d: row.constant_force_2d, ..Default::default()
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
    let old = NavSceneV75 { schema_version: 75, entities: vec![NavEntityV75 {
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
    assert!(resaved.starts_with(binary::SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&resaved).unwrap(), scene);
}

#[test]
fn merged_archive_migrates_particle_trails_and_navigation_links() {
    let particle = SerializedParticleSystem2D { prewarm: true, trails: Some(me_vfx::ParticleTrails2D::default()), ..Default::default() };
    let legacy_particle = SerializedParticleSystem2D { trails: None, ..particle.clone() };
    let link = crate::NavMeshLink3D { cost_multiplier: 0.75, ..Default::default() };
    let old_trails = TrailSceneV73 { schema_version: 73, entities: vec![
        TrailEntityV73 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        TrailEntityV73 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let trails = TrailSceneV75 { schema_version: 75, entities: vec![
        TrailEntityV75 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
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
        assert!(saved.starts_with(binary::SCENE_BIN_MAGIC));
        assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    }
}

#[test]
fn merged_archive_migrates_both_v76_layouts_and_saves_combined_data() {
    let particle = SerializedParticleSystem2D { trails: Some(me_vfx::ParticleTrails2D::default()), ..Default::default() };
    let camera = SerializedCameraFollow2D { bounds_enabled: true, bounds_shape: me_render::CameraFollowBoundsShape::ConvexPolygon,
        bounds_vertices: vec![[0.0, 0.0], [4.0, 0.0], [0.0, 4.0]], ..Default::default() };
    let link = crate::NavMeshLink3D::default();
    let camera_archive = CameraSceneV76 { schema_version: 76, entities: vec![
        CameraEntityV76 { stable_id: 1, camera_follow_2d: Some(camera.clone().into()), ..Default::default() },
        CameraEntityV76 { stable_id: 2, parent_id: Some(1), navmesh_link_3d: Some(link), ..Default::default() },
    ], ..Default::default() };
    let trail_archive = TrailSceneV76 { schema_version: 76, entities: vec![
        TrailEntityV76 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        TrailEntityV76 { stable_id: 2, parent_id: Some(1), navmesh_link_3d: Some(link), ..Default::default() },
    ], ..Default::default() };
    for (payload, expected_camera, expected_particle) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&camera_archive).unwrap(), Some(&camera), None),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&trail_archive).unwrap(), None, Some(&particle)),
    ] {
        let mut archive = rkyv::util::AlignedVec::<16>::new();
        archive.extend_from_slice(b"MSCENE76");
        archive.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&archive).unwrap();
        assert_eq!(scene.entities[0].camera_follow_2d.as_ref(), expected_camera);
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), expected_particle);
        assert_eq!(scene.entities[1].parent_id, Some(1));
        assert_eq!(scene.entities[1].navmesh_link_3d, Some(link));
        scene.entities[0].camera_follow_2d = Some(camera.clone());
        scene.entities[0].particle_system_2d = Some(particle.clone());
        let saved = encode_scene_bin(&scene).unwrap();
        assert!(saved.starts_with(binary::SCENE_BIN_MAGIC));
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
        EntityV73 { stable_id: 1, sprite: Some(sprite.clone().into()), sprite_shape_2d: Some(shape.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        EntityV73 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let current = SceneV74 { schema_version: 74, entities: vec![
        EntityV74 { stable_id: 1, sprite: Some(adaptive.clone().into()), sprite_shape_2d: Some(shape.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        EntityV74 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let old_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
    let current_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&current).unwrap();
    for (magic, payload, expected) in [
        (b"MSCENE73", old_bytes.as_slice(), sprite),
        (b"MSCENE74", current_bytes.as_slice(), adaptive),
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
fn scene_v76_preserves_polygon_camera_and_defaults_particle_limit() {
    let follow = SerializedCameraFollow2D {
        bounds_enabled: true, bounds_shape: me_render::CameraFollowBoundsShape::ConvexPolygon,
        bounds_vertices: vec![[-2.0, -2.0], [2.0, -2.0], [0.0, 2.0]], ..Default::default()
    };
    let link = crate::NavMeshLink3D { start: [1.0, 2.0, 3.0], end: [4.0, 2.0, 3.0], ..Default::default() };
    let particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    let old = CameraSceneV76 { schema_version: 76, entities: vec![CameraEntityV76 {
        stable_id: 1, active: true, camera_follow_2d: Some(follow.clone().into()), navmesh_link_3d: Some(link),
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

#[test]
fn scene_v74_reads_both_parent_layouts() {
    let sprite = SpriteRenderer { sprite_path: "Sprites/Panel.png".into(), draw_mode: me_base::SpriteDrawMode::Tiled,
        tile_mode: me_base::SpriteTileMode::Adaptive, adaptive_threshold: 0.75, ..Default::default() };
    let mut particle = SerializedParticleSystem2D { prewarm: true, ..Default::default() };
    particle.limit_velocity.enabled = true;
    particle.limit_velocity.speed_limit = 4.0;

    let v74 = LimitSceneV74 { schema_version: 74, entities: vec![LimitEntityV74 {
        stable_id: 1, sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default()
    }], ..Default::default() };
    let v75 = LimitSceneV75 { schema_version: 75, entities: vec![LimitEntityV75 {
        stable_id: 1, sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default()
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
fn merged_archive_migrates_both_v77_layouts() {
    let particle = SerializedParticleSystem2D {
        prewarm: true,
        trails: Some(me_vfx::ParticleTrails2D::default()),
        limit_velocity: me_vfx::ParticleLimitVelocity2D { enabled: true, speed_limit: 4.0, dampen: 0.5 },
        ..Default::default()
    };
    let trails = TrailSceneV77 { schema_version: 77, entities: vec![
        TrailEntityV77 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        TrailEntityV77 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    let limit = LimitSceneV77 { schema_version: 77, entities: vec![
        LimitEntityV77 { stable_id: 1, particle_system_2d: Some(particle.clone().into()), ..Default::default() },
        LimitEntityV77 { stable_id: 2, parent_id: Some(1), ..Default::default() },
    ], ..Default::default() };
    for (payload, expected) in [
        (rkyv::to_bytes::<rkyv::rancor::Error>(&trails).unwrap(), SerializedParticleSystem2D {
            limit_velocity: Default::default(), ..particle.clone()
        }),
        (rkyv::to_bytes::<rkyv::rancor::Error>(&limit).unwrap(), SerializedParticleSystem2D {
            trails: None, ..particle.clone()
        }),
    ] {
        let mut archive = rkyv::util::AlignedVec::<16>::new();
        archive.extend_from_slice(b"MSCENE77");
        archive.extend_from_slice(&payload);
        let mut scene = decode_scene_bin(&archive).unwrap();
        assert_eq!(scene.entities[0].particle_system_2d.as_ref(), Some(&expected));
        assert_eq!(scene.entities[1].parent_id, Some(1));
        scene.entities[0].particle_system_2d = Some(particle.clone());
        let saved = encode_scene_bin(&scene).unwrap();
        assert!(saved.starts_with(binary::SCENE_BIN_MAGIC));
        assert_eq!(decode_scene_bin(&saved).unwrap(), scene);
    }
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
        stable_id: 1, sprite_shape_2d: Some(shape.clone().into()), buoyancy_effector_2d: Some(buoyancy), ..Default::default()
    }], ..Default::default() };
    let adaptive = SceneV74 { schema_version: 74, entities: vec![EntityV74 {
        stable_id: 2, sprite_shape_2d: Some(shape.clone().into()), sprite: Some(sprite.clone().into()), particle_system_2d: Some(particle.clone().into()), ..Default::default()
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
    let navigation = NavSceneV75 { schema_version: 75, entities: vec![NavEntityV75 {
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

#[test]
fn input_field_edit_style_reads_mscene84_and_round_trips_both_formats() {
    let original = SerializedUiInputField {
        text: "草稿".into(),
        text_entity: crate::CanvasEntityBinding::Missing(2),
        read_only: true,
        ..Default::default()
    };
    let old = SceneV84 { schema_version: 84, entities: vec![EntityV84 {
        stable_id: 1, ui_input_field: Some(original.clone().into()), ..Default::default()
    }], ..Default::default() };
    let mut bytes = b"MSCENE84".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    let mut scene = binary::decode_scene_bin(&bytes).unwrap();
    let loaded = scene.entities[0].ui_input_field.as_ref().unwrap();
    assert_eq!(loaded, &original);
    assert_eq!(loaded.effective_edit_style(), crate::InputFieldEditStyle::default());
    assert!(!ron::to_string(&scene).unwrap().contains("edit_style"));
    let style = crate::InputFieldEditStyle {
        caret_color: [0.8, 0.1, 0.2, 1.0],
        selection_color: [0.1, 0.8, 0.2, 0.35],
        caret_blink_interval_ms: 0,
        caret_width: 4,
    };
    scene.entities[0].ui_input_field.as_mut().unwrap().set_edit_style(style);
    let bytes = encode_scene_bin(&scene).unwrap();
    assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&bytes).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);
}
