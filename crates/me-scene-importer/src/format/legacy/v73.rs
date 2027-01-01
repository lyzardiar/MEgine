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

pub(in crate::format) fn decode_bin_v80(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 80, ArchivedSpotSceneV80, SpotSceneV80, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d, spot_light);
    decode_scene_layout!(payload, 80, ArchivedSceneV80, SceneV80, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d,
        one_way_platform_2d);
    Err(SceneFormatError::Binary("unrecognized MSCENE80 entity layout".into()))
}

pub(in crate::format) fn decode_bin_v79(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_layout!(payload, 79, ArchivedSceneV79, SceneV79, navmesh_surface_3d, nav_agent_3d, ui_event_trigger,
        surface_effector_2d, ui_raw_image, constant_force_2d, relative_joint_2d, sprite_shape_2d, buoyancy_effector_2d, navmesh_link_3d);
    Err(SceneFormatError::Binary("unrecognized MSCENE79 entity layout".into()))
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

#[cfg(test)]
#[path = "v73_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "v73_tests_buoyancy.rs"]
mod buoyancy_tests;
