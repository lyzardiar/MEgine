use crate::{CanvasControlCommand, CanvasGroupState, CanvasGroupWrite, SortingGroupState, SortingGroupWrite, CanvasValueChange, ScriptImageFillPatch, ScriptImageFillState};
use crate::runtime_api::{ScriptBodyMassProperties2D, ScriptBodyMotion2D, ScriptFixedJoint2D, ScriptHingeJoint2D, ScriptRuntimeCommand};

use crate::{ScriptPhysicsEvent3D, ScriptPhysicsEventCursor3D, ScriptRayHit3D, ScriptRayQuery3D, ScriptFixedJoint3D, ScriptHingeJoint3D};
use me_ecs::{Entity, World, bevy_ecs::world::EntityRef};
use crate::{ScriptAudioCommand, ScriptAudioGroup};
use me_base::AssetGuid;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Array, Ctx, Error, Exception, Object, object::Property};
#[cfg(not(target_arch = "wasm32"))]
use std::{cell::Cell, rc::Rc};
#[cfg(not(target_arch = "wasm32"))]
mod dispatch;
mod common;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod js_util;
mod staging;
mod snapshot_access;
pub use snapshot_access::ScriptSnapshotAccess;
#[path = "host_physics2d.rs"]
mod physics2d;
pub use physics2d::ScriptOneWaySupport2D;
mod particle_emit;
mod actions;
mod mail;
mod time;
pub(crate) mod runtime_entities;
pub use runtime_entities::{PreparedScriptPrefab, ScriptEntityCreate, ScriptRuntimeComponent};
pub(crate) use staging::{CommitOutcome, HostBridge, Invocation, ScriptTime};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod reload;
#[cfg(not(target_arch = "wasm32"))]
use staging::Snapshot;
#[cfg(target_arch = "wasm32")]
pub(crate) use staging::Snapshot as NavigationSnapshot;
#[cfg(target_arch = "wasm32")]
use staging::Snapshot;
pub(crate) use staging::StagedOp;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use dispatch::{canvas_target, finite_vector, parse_target};

#[cfg(target_arch = "wasm32")]
pub(crate) mod web_dispatch;

pub(crate) const MAX_TEXT_BYTES: usize = 16 * 1024;
pub(crate) const LOGS_PER_FRAME: usize = 64;

fn point_velocity_space(op: &str) -> Option<bool> {
    match op {
        "getBodyPointVelocity2D" => Some(false),
        "getBodyRelativePointVelocity2D" => Some(true),
        _ => None,
    }
}

fn point_velocity(scope: &crate::physics_3d::RaycastScope, entity: Entity, point: [f32; 2], local: bool) -> Option<[f32; 2]> {
    scope.read(|world, adapter| adapter.get_body_point_velocity_2d(world, entity, point, local)).flatten()
}

#[cfg(not(target_arch = "wasm32"))]
mod bridge;
mod audio_mixer;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use bridge::context_object;

/// Validated size and pivot for a point-anchored Canvas RectTransform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptFixedRect([f32; 4]);

impl ScriptFixedRect {
    pub fn new(values: [f64; 4]) -> Option<Self> {
        let [width, height, pivot_x, pivot_y] = values;
        let dimension = 0.0..=1_000_000.0;
        let pivot = 0.0..=1.0;
        (dimension.contains(&width) && dimension.contains(&height)
            && pivot.contains(&pivot_x) && pivot.contains(&pivot_y))
            .then(|| Self(values.map(|value| value as f32)))
    }

    pub fn components(self) -> [f32; 4] { self.0 }
}

/// Implemented by the scene/render integration. Reads must be side-effect free.
/// Setters are infallible and ignore a missing component.
/// Callers validate all operations before setters run.
pub trait ScriptHostAdapter {
    fn prepare_runtime_prefabs(&self, _world: &mut World, _project: &std::path::Path) {}
    fn teardown_runtime_prefabs(&self, _world: &mut World) {}
    #[cfg(not(target_arch = "wasm32"))]
    fn prepare_quality(&self, _world: &mut World, _project: &std::path::Path) {}
    #[cfg(not(target_arch = "wasm32"))]
    fn apply_quality_level(&self, _world: &mut World, _settings: &me_project::quality_settings::ProjectQualitySettings) {}
    fn prepare_prefab_spawn(&self, _world: &World, _path: &str, _parent: Option<Entity>, _offset: [f32; 3], _caller: Option<Entity>) -> Result<PreparedScriptPrefab, String> {
        Err("UnsupportedHost".into())
    }
    fn is_runtime_scene_entity(&self, world: &World, entity: Entity) -> bool { world.get::<me_ecs::LocalTransform>(entity).is_some() }
    fn supports_runtime_entity_edits(&self) -> bool { false }
    fn runtime_scene_owner(&self, _world: &World, _entity: Option<Entity>) -> Option<u64> { None }
    fn runtime_entity_tag<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> { None }
    fn create_runtime_entity(&self, _world: &mut World, _owner: Option<u64>, _parent: Option<Entity>, _options: ScriptEntityCreate) -> Result<Entity, String> { Err("UnsupportedHost".into()) }
    fn clone_runtime_entity(&self, _world: &mut World, _owner: Option<u64>, _source: Entity, _parent: Option<Entity>, _name: Option<String>) -> Result<Entity, String> { Err("UnsupportedHost".into()) }
    fn validate_runtime_reparent(&self, _world: &World, _target: Entity, _parent: Option<Entity>) -> Result<(), &'static str> { Ok(()) }
    fn reparent_runtime_entity(&self, _world: &mut World, _target: Entity, _parent: Option<Entity>) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn supports_runtime_component(&self, _component: ScriptRuntimeComponent) -> bool { true }
    fn has_runtime_component(&self, _world: &World, _target: Entity, _component: ScriptRuntimeComponent) -> bool { false }
    fn edit_runtime_component(&self, _world: &mut World, _target: Entity, _component: ScriptRuntimeComponent, _add: bool) -> Result<(), String> { Err("UnsupportedHost".into()) }
    fn remove_runtime_entities(&self, world: &mut World, entities: &std::collections::HashSet<Entity>) {
        for &entity in entities { world.despawn(entity); }
    }
    fn runtime_structure_changed(&self, _world: &mut World) {}
    /// Opt out of provably empty component lookups for this capture only.
    fn snapshot_access(&self, _world: &World, _archetype: &me_ecs::bevy_ecs::archetype::Archetype) -> ScriptSnapshotAccess {
        ScriptSnapshotAccess::ALL
    }
    /// Read the name for a live entity in the snapshot query.
    fn snapshot_entity_name<'w>(&self, world: &'w World, row: EntityRef<'w>) -> Option<&'w str> {
        self.entity_name(world, row.id())
    }
    /// Read the stable ID for a live entity in the snapshot query.
    fn snapshot_entity_stable_id(&self, world: &World, row: EntityRef<'_>) -> Option<u64> {
        self.entity_stable_id(world, row.id())
    }
    fn check_particle_emit_2d(&self, _world: &World, _target: Entity, _staged: usize) -> Result<me_vfx::ParticleScriptEmitTarget2D, me_vfx::ParticleScriptEmitResult2D> {
        Err(me_vfx::ParticleScriptEmitResult2D::Unavailable)
    }
    fn commit_particle_emit_2d(&self, _world: &mut World, _entity: Entity, _target: me_vfx::ParticleScriptEmitTarget2D, _count: u32) {}
    fn entity_deactivated(&self, _world: &mut World, _entity: Entity) {}

    fn resolve_audio_group(&self, _world: &World, _key: &str) -> Option<ScriptAudioGroup> { None }
    fn audio_group_state(&self, _world: &World, _id: AssetGuid) -> Option<(f32, bool)> { None }
    #[cfg(not(target_arch = "wasm32"))]
    fn audio_group_effect(&self, _world: &World, _id: AssetGuid, _effect: me_project::audio_mixer::MixerInsert) -> Option<crate::ScriptMixerEffect> { None }
    fn resolve_audio_snapshot(&self, _world: &World, _key: &str) -> Option<AssetGuid> { None }
    fn active_audio_snapshot(&self, _world: &World) -> Option<(String, AssetGuid, bool)> { None }
    /// `None` means no AudioSource; `Some(None)` means its explicit route is clear.
    fn audio_source_group(&self, _world: &World, _entity: Entity) -> Option<Option<AssetGuid>> { None }
    fn apply_audio_command(&self, _world: &mut World, _command: ScriptAudioCommand) {}
    #[cfg(not(target_arch = "wasm32"))]
    fn audio_voice_state(&self, _world: &World, _voice: &crate::ScriptVoice) -> crate::ScriptVoiceState {
        crate::ScriptVoiceState::Stopped
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn audio_voice_position_seconds(&self, _world: &World, _voice: &crate::ScriptVoice) -> Option<f64> { None }
    /// Validate the active 2D source before staging an independent voice.
    #[cfg(not(target_arch = "wasm32"))]
    fn audio_clip_duration_2d(&self, _world: &World, _entity: Entity) -> Option<f64> { None }
    #[cfg(not(target_arch = "wasm32"))]
    fn can_play_audio_voice_3d(&self, _world: &World, _entity: Entity) -> bool { false }
    #[cfg(target_arch = "wasm32")]
    fn can_stage_web_one_shot_2d(&self, _world: &World, _entity: Entity, _staged: usize) -> bool { false }
    #[cfg(target_arch = "wasm32")]
    fn apply_web_one_shot_2d(&self, _world: &mut World, _entity: Entity, _volume_scale: f32) {}

    fn entity_name<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> { None }
    fn get_anchored_position(&self, _world: &World, _entity: Entity) -> Option<[f32; 2]> { None }
    /// Update an existing RectTransform and return whether its anchored position changed.
    fn set_anchored_position(&self, _world: &mut World, _entity: Entity, _position: [f32; 2]) -> bool { false }
    fn get_fixed_rect(&self, _world: &World, _entity: Entity) -> Option<ScriptFixedRect> { None }
    fn set_fixed_rect(&self, _world: &mut World, _entity: Entity, _value: ScriptFixedRect) -> bool { false }
    fn get_rect_rotation(&self, _world: &World, _entity: Entity) -> Option<f32> { None }
    fn set_rect_rotation(&self, _world: &mut World, _entity: Entity, _degrees: f32) -> bool { false }
    fn entity_stable_id(&self, _world: &World, _entity: Entity) -> Option<u64> { None }
    fn is_canvas(&self, _world: &World, _entity: Entity) -> bool { false }
    fn get_text<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> { None }
    fn get_sprite_order(&self, _world: &World, _entity: Entity) -> Option<i32> { None }
    fn get_sprite_color(&self, _world: &World, _entity: Entity) -> Option<[f32; 4]> { None }
    fn get_slider_value(&self, _world: &World, _entity: Entity) -> Option<f32> { None }
    fn get_toggle_on(&self, _world: &World, _entity: Entity) -> Option<bool> { None }
    fn get_dropdown_value(&self, _world: &World, _entity: Entity) -> Option<i32> { None }
    fn get_drag_source(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptDragSourceState> { None }
    fn get_drop_zone(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptDropZoneState> { None }
    /// Applies a staged write after the event is accepted. Returns whether component state changed.
    fn apply_canvas_drag(&self, _world: &mut World, _entity: Entity, _write: crate::ScriptCanvasDragWrite) -> bool { false }
    fn get_sorting_group(&self, _world: &World, _entity: Entity) -> Option<SortingGroupState> { None }

    /// Edit an attached group. None means the target has no group at commit time.
    fn apply_sorting_group(&self, _world: &mut World, _entity: Entity, _write: SortingGroupWrite) -> Option<bool> { None }

    fn get_canvas_group(&self, _world: &World, _entity: Entity) -> Option<CanvasGroupState> { None }
    fn get_image_fill(&self, _world: &World, _entity: Entity) -> Option<ScriptImageFillState> { None }
    /// Local UiButton flag before inherited CanvasGroup interactability.
    fn get_button_interactable(&self, _world: &World, _entity: Entity) -> Option<bool> { None }
    fn get_mesh_renderer_enabled(&self, _world: &World, _entity: Entity) -> Option<bool> { None }
    /// Local MeshRenderer base color tint in normalized RGBA, or None if unavailable.
    fn get_material_base_color(&self, _world: &World, _entity: Entity) -> Option<[f32; 4]> { None }
    /// Local UiText tint before inherited opacity or rich-text styles, in normalized RGBA.
    fn get_text_color(&self, _world: &World, _entity: Entity) -> Option<[f32; 4]> { None }
    fn get_ui_snapshot(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptUiSnapshot> { None }
    /// Local UiImage tint in normalized RGBA, before any inherited CanvasGroup opacity.
    fn get_image_color(&self, _world: &World, _entity: Entity) -> Option<[f32; 4]> { None }
    fn get_animation_run(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptAnimationRun> { None }

    /// Edit attached Image fill state, returning whether it changed. None means no Image exists.
    fn apply_image_fill(&self, _world: &mut World, _entity: Entity, _patch: ScriptImageFillPatch) -> Option<bool> { None }

    /// Edit an attached group, returning whether it changed. None means no group exists.
    fn apply_canvas_group(&self, _world: &mut World, _entity: Entity, _write: CanvasGroupWrite) -> Option<bool> { None }

    fn supports_localization(&self, _world: &World, _entity: Entity) -> bool { false }
    fn localization_enabled(&self, _world: &World, _entity: Entity) -> bool { false }
    fn apply_localized_text(&self, _world: &mut World, _entity: Entity, _write: crate::localization_api::BindingWrite) -> bool { false }
    fn set_text(&self, _world: &mut World, _entity: Entity, _text: String) {}
    fn set_sprite_order(&self, _world: &mut World, _entity: Entity, _order: i32) {}
    fn set_sprite_color(&self, _world: &mut World, _entity: Entity, _rgba: [f32; 4]) {}

    fn get_gravity_2d(&self, _world: &World) -> Option<[f32; 2]> { None }
    fn get_gravity_3d(&self, _world: &World) -> Option<[f32; 3]> { None }
    fn get_body_velocity_3d(&self, _world: &World, _entity: Entity) -> Option<[f32; 3]> { None }
    fn get_body_motion_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptBodyMotion2D> { None }
    fn one_way_support_2d(&self, _world: &World, _entity: Entity) -> ScriptOneWaySupport2D { ScriptOneWaySupport2D::Unsupported }
    /// Return false only if every mass properties read would return None in this capture.
    fn snapshot_may_have_body_mass_properties_2d(&self, _world: &World) -> bool { true }
    fn get_body_mass_properties_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptBodyMassProperties2D> { None }
    fn get_body_point_velocity_2d(&self, _world: &World, _entity: Entity, _point: [f32; 2], _local: bool) -> Option<[f32; 2]> { None }
    fn raycast_2d(&self, _world: &World, _query: crate::ScriptRayQuery2D) -> Option<crate::ScriptRayHit2D> { None }
    fn box_cast_2d(&self, _world: &World, _query: crate::ScriptBoxCastQuery2D) -> Option<crate::ScriptBoxCastHit2D> { None }
    fn overlap_capsule_2d(&self, _world: &World, _query: crate::ScriptCapsuleOverlapQuery2D) -> Vec<crate::ScriptCapsuleOverlapHit2D> { Vec::new() }
    fn get_contacts_2d(&self, _world: &World, _entity: Entity, _query: crate::ScriptContactQuery2D) -> Vec<crate::ScriptContactPoint2D> { Vec::new() }
    fn capsule_cast_2d(&self, _world: &World, _query: crate::ScriptCapsuleCastQuery2D) -> Option<crate::ScriptCapsuleCastHit2D> { None }
    fn find_path_2d(&self, _world: &World, _query: crate::ScriptNavPathQuery2D) -> crate::ScriptNavPathResult2D { Default::default() }
    fn collider_distance_ref_2d(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptColliderDistanceRef2D> { None }
    fn collider_distance_2d(&self, _world: &World, _a: &crate::ScriptColliderDistanceRef2D, _b: &crate::ScriptColliderDistanceRef2D) -> crate::ScriptColliderDistance2D { Default::default() }
    fn overlap_point_2d(&self, _world: &World, _query: crate::ScriptOverlapPointQuery2D) -> Vec<Entity> { Vec::new() }
    fn get_collider_ref_2d(&self, _world: &World, _entity: Entity) -> Option<String> { None }
    fn ignore_collision_2d(&self, _world: &World, _a: &str, _b: &str, _ignore: bool) -> bool { false }
    fn get_fixed_joint_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptFixedJoint2D> { None }
    fn get_hinge_joint_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptHingeJoint2D> { None }
    fn get_distance_joint_2d(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptDistanceJoint2D> { None }
    fn get_spring_joint_2d(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptSpringJoint2D> { None }
    fn get_prismatic_joint_2d(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptPrismaticJoint2D> { None }
    fn get_fixed_joint_3d(&self, _world: &World, _entity: Entity) -> Option<ScriptFixedJoint3D> { None }
    fn get_hinge_joint_3d(&self, _world: &World, _entity: Entity) -> Option<ScriptHingeJoint3D> { None }
    fn get_distance_joint_3d(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptDistanceJoint3D> { None }
    fn get_spring_joint_3d(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptSpringJoint3D> { None }
    fn get_prismatic_joint_3d(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptPrismaticJoint3D> { None }
    fn get_configurable_joint_3d(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptConfigurableJoint3D> { None }
    fn get_animator_state_3d(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptAnimatorState3D> { None }
    #[cfg(feature = "navigation")]
    fn navigation_mesh(&self, _world: &World) -> Option<std::sync::Arc<me_nav::NavMesh3D>> { None }
    #[cfg(feature = "navigation")]
    fn navigation_links(&self, _world: &World) -> std::sync::Arc<[me_nav::NavLinkEdge3D]> { Default::default() }
    #[cfg(feature = "navigation")]
    fn navigation_meshes(&self, world: &World) -> std::collections::BTreeMap<u32, std::sync::Arc<me_nav::NavMesh3D>> {
        self.navigation_mesh(world)
            .into_iter()
            .map(|mesh| (me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID, mesh))
            .collect()
    }
    #[cfg(feature = "navigation")]
    fn navigation_links_by_type(&self, world: &World) -> std::collections::BTreeMap<u32, std::sync::Arc<[me_nav::NavLinkEdge3D]>> {
        let links = self.navigation_links(world);
        if links.is_empty() {
            Default::default()
        } else {
            std::iter::once((me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID, links)).collect()
        }
    }
    fn navigation_agent(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptAgentStatus3D> { None }
    #[cfg(all(feature = "navigation", not(target_arch = "wasm32")))]
    fn navigation_agent_area_filter(&self, _world: &World, _entity: Entity) -> Option<me_nav::NavAreaFilter3D> { None }
    fn prepare_navigation_3d(&self, _world: &mut World, _project: &std::path::Path, _editor: bool) {}
    fn teardown_navigation_3d(&self, _world: &mut World) {}
    fn apply_runtime_command(&self, _world: &mut World, _entity: Entity, _command: ScriptRuntimeCommand) {}
    /// Refresh registrations for F0 queries before initial script callbacks.
    fn prepare_physics_3d(&self, _world: &mut World) {}
    fn raycast_3d(&self, _world: &World, _query: ScriptRayQuery3D) -> Option<ScriptRayHit3D> { None }
    fn shape_cast_3d(&self, _world: &World, _query: crate::ScriptShapeQuery3D, _direction: [f32; 3], _max_distance: f32) -> Option<crate::ScriptShapeCastHit3D> { None }
    fn overlap_shape_3d(&self, _world: &World, _query: crate::ScriptShapeQuery3D) -> Vec<crate::ScriptOverlapHit3D> { Vec::new() }
    fn has_character_controller_3d(&self, _world: &World, _entity: Entity) -> bool { false }
    /// Tests attachment independently of the entity's or component's enabled state.
    fn has_native_component(&self, world: &World, entity: Entity, component: crate::ScriptComponentType) -> bool {
        component == crate::ScriptComponentType::CharacterController3D && world.get_entity(entity).is_ok() && self.has_character_controller_3d(world, entity)
    }
    fn get_character_movement_3d(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptCharacterMovement3D> { None }
    fn get_collision_mask_3d(&self, _world: &World, _entity: Entity) -> Option<u32> { None }
    fn sample_terrain_height(&self, _world: &World, _entity: Entity, _world_x: f32, _world_z: f32) -> Option<f32> { None }
    fn sample_terrain_normal(&self, _world: &World, _entity: Entity, _world_x: f32, _world_z: f32) -> Option<[f32; 3]> { None }
    fn set_blackboard_value(&self, _world: &mut World, _entity: Entity, _key: &str, _value: Option<crate::ScriptBlackboardValue>) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn get_blackboard_value(&self, _world: &World, _entity: Entity, _key: &str) -> Option<crate::ScriptBlackboardValue> { None }
    fn get_perceived_target(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptPerceivedTarget> { None }
    fn emit_ai_noise(&self, _world: &mut World, _source: Option<Entity>, _position: [f32; 3], _radius: f32, _loudness: f32, _team_id: u32) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn peek_behavior_actions(&self, _world: &World, _entity: Entity) -> Vec<crate::ScriptBehaviorAction> { Vec::new() }
    fn clear_behavior_actions(&self, _world: &mut World, _entity: Entity) -> Result<(), String> { Err("UnsupportedHost".into()) }
    fn set_vehicle_input(&self, _world: &mut World, _entity: Entity, _input: crate::ScriptVehicleInput) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn get_vehicle_telemetry(&self, _world: &World, _entity: Entity) -> Option<crate::ScriptVehicleTelemetry> { None }
    fn set_cloth_wind(&self, _world: &mut World, _entity: Entity, _wind: [f32; 3], _turbulence: Option<f32>) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn add_soft_body_impulse(&self, _world: &mut World, _entity: Entity, _impulse: [f32; 3]) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn net_host(&self, _world: &mut World, _port: u16) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn net_connect(&self, _world: &mut World, _addr: &str) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn net_disconnect(&self, _world: &mut World) -> Result<(), String> { Err("UnsupportedHost".into()) }
    fn net_get_status(&self, _world: &World) -> crate::ScriptNetStatus {
        crate::ScriptNetStatus { role: "offline".into(), ..Default::default() }
    }
    fn net_entity_id(&self, _world: &World, _entity: Entity) -> Option<u64> { None }
    fn net_send_rpc(&self, _world: &mut World, _entity: Entity, _method: &str, _payload: &str, _target: &str) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn peek_net_rpcs(&self, _world: &World, _entity: Option<Entity>) -> Vec<crate::ScriptNetRpc> { Vec::new() }
    fn clear_net_rpcs(&self, _world: &mut World, _entity: Option<Entity>) -> Result<(), String> { Err("UnsupportedHost".into()) }
    fn net_set_prop(&self, _world: &mut World, _entity: Entity, _key: &str, _value: Option<crate::ScriptNetPropValue>) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn net_get_prop(&self, _world: &World, _entity: Entity, _key: &str) -> Option<crate::ScriptNetPropValue> { None }
    fn net_submit_input(&self, _world: &mut World, _move_axis: [f32; 3], _look_yaw: f32, _buttons: u32) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn dlc_list_mounted(&self, _world: &World) -> Vec<crate::ScriptDlcMountInfo> { Vec::new() }
    fn dlc_mount_pak(&self, _world: &mut World, _id: &str, _rel_path: &str, _expected_blake3: Option<&str>, _priority: i32) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn dlc_unmount(&self, _world: &mut World, _id: &str) -> Result<bool, String> { Err("UnsupportedHost".into()) }
    fn dlc_read_text(&self, _world: &World, _virtual_path: &str) -> Option<String> { None }
    /// Advance the frame-local cursor and return newly appended events in dispatch order.
    fn physics_events_3d(&self, _world: &World, _cursor: &mut ScriptPhysicsEventCursor3D) -> Vec<ScriptPhysicsEvent3D> { Vec::new() }
    fn physics_events_2d(&self, world: &World, cursor: &mut crate::ScriptPhysicsEventCursor2D) -> Vec<crate::ScriptPhysicsEvent2D> {
        self.trigger_enters_2d(world, &mut cursor.triggers).into_iter()
            .map(|(sensor, other)| crate::ScriptPhysicsEvent2D::Trigger { entered: true, sensor, other }).collect()
    }
    fn trigger_enters_2d(&self, _world: &World, _cursor: &mut usize) -> Vec<(Entity, Entity)> { Vec::new() }

    /// Normalize and commit the control value and any group peers atomically. Return only
    /// effective value changes (old toggle members first), with their committed payloads.
    /// Replacing options also refreshes the selection and caption silently and returns no changes.
    /// The script host queues notifications after commit; this method must never dispatch callbacks.
    fn apply_canvas_control(&self, _world: &mut World, _entity: Entity, _command: CanvasControlCommand) -> Vec<CanvasValueChange> { Vec::new() }

    fn virtual_list_count(&self, _world: &World, _list: Entity) -> Option<usize> { None }
    fn virtual_list_keys(&self, _world: &World, _list: Entity) -> Option<std::collections::HashSet<String>> { None }
    fn virtual_row_identity(&self, _world: &World, _target: Entity) -> Option<crate::virtual_list_api::ScriptVirtualRowIdentity> { None }
    fn find_virtual_row_child(&self, _world: &World, _row: Entity, _name: &str) -> Option<Entity> { None }
    fn apply_virtual_list(&self, _world: &mut World, _list: Entity, _command: crate::virtual_list_api::VirtualListCommand) -> bool { false }
    fn virtual_row_password_mask(&self, _world: &World, _control: Entity, _text: &str) -> Option<String> { None }
}

#[derive(Default)]
pub struct NoScriptHostAdapter;
impl ScriptHostAdapter for NoScriptHostAdapter {}

#[cfg(not(target_arch = "wasm32"))]
impl HostBridge {
    pub(crate) fn read_only_flag(&self) -> Rc<Cell<bool>> { self.read_only.clone() }
}

#[cfg(not(target_arch = "wasm32"))]
fn format_usize_stack(mut value: usize, buf: &mut [u8; 20]) -> &str {
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 { break; }
    }
    // SAFETY: every written byte is an ASCII decimal digit.
    unsafe { std::str::from_utf8_unchecked(&buf[i..]) }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn entity_object<'js>(ctx: &Ctx<'js>, entity: Entity) -> rquickjs::Result<Object<'js>> {
    let bits = entity.to_bits();
    let object = Object::new(ctx.clone())?;
    object.prop("lo", Property::from(f64::from(bits as u32)).enumerable())?;
    object.prop("hi", Property::from(f64::from((bits >> 32) as u32)).enumerable())?;
    if let Some(world) = crate::physics_3d::SCRIPT_ENTITY_WORLD.get() {
        let mut buf = [0u8; 20];
        object.prop("__meWorld", Property::from(format_usize_stack(world, &mut buf)))?;
    }
    Ok(object)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn array<'js, const N: usize>(ctx: &Ctx<'js>, values: [f32; N]) -> rquickjs::Result<Array<'js>> {
    let array = Array::new(ctx.clone())?;
    for (index, value) in values.into_iter().enumerate() { array.set(index, value)?; }
    Ok(array)
}

pub(crate) fn truncate_utf8(mut text: String, limit: usize) -> String {
    if text.len() > limit { text.truncate(text.floor_char_boundary(limit)); }
    text
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn exception(ctx: &Ctx<'_>, message: &str) -> Error { Exception::throw_type(ctx, message) }
