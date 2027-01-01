//! Single source-of-truth transactional `TransactionLog` shared by `me-agent` and `me-editor` (`Ctrl+Z`).
//!
//! Every `TransactionBatch` is validated via `dry_run`, applied atomically, records exact
//! inverse operations for 1-click Undo/Redo, and rolls back with zero dirty state on error.
//!
//! Extension points for new transaction operations:
//! - Add `transaction/<op_group>.rs` with validate/apply helpers (following `light3d.rs`, `nav_3d.rs`, `particle_3d.rs`).
//! - Add variants to `SceneOp` and `InverseOp` below, dispatch apply in `transaction/apply.rs`,
//!   reverse in `transaction/reverse.rs`, validate in `transaction/dry_run.rs`, and rebind in `canvas_transaction/rebind.rs`.

mod apply;
pub use apply::validate_mesh_material;
use apply::{
    RigWrite, apply_single_op, material_target, replace_animator_motion, restore_legacy_component,
    restore_line_renderer_2d, set_rig_3d, validate_line_renderer_2d,
};
mod commit;
#[path = "canvas_transaction.rs"]
mod canvas_transaction;
mod error;
mod editor_history;
use editor_history::EditorHistory;
mod history;
pub use error::TxError;
mod dry_run;
mod transient;
mod physics_material_2d;
pub(crate) use transient::reject_transient;
mod reverse;
mod light3d;
pub use light3d::{DirectionalShadowField, Light3DEdit};
use reverse::{apply_inverse_op, rebind_entity, restored_stable_ids, reverse_ops};
pub use reverse::HistoryChange;
#[path = "audio_transaction.rs"] mod audio_transaction;
#[path = "particle_2d_transaction.rs"] pub(crate) mod particle_2d_transaction;
pub use particle_2d_transaction::ParticleEdit;
mod component_op;
mod particle_3d;
mod nav_3d;
mod ragdoll_3d;
mod decals;
mod reflection_probes;
mod post_process_volume;
mod wave8_transaction;
mod wave9_transaction;
mod wave10_transaction;
mod wave11_transaction;
mod wave12_transaction;
mod wave13_transaction;
#[path = "trail_2d_transaction.rs"]
mod trail_2d_transaction;
#[path = "sprite_shape_transaction.rs"]
mod sprite_shape_transaction;
pub use trail_2d_transaction::TrailEdit;
#[path = "physics_3d_transaction.rs"]
mod physics_3d_transaction;
pub(crate) use physics_3d_transaction::{character_controller_3d_availability, validate_prefab_physics};
pub use physics_3d_transaction::{Physics3DPreset, reciprocate_collision_mask_3d};
use physics_3d_transaction::Physics3DBefore;
#[path = "composite_2d_transaction.rs"]
mod composite_2d_transaction;
use composite_2d_transaction::CompositeBefore;
#[path = "joint_3d_transaction.rs"]
mod joint_3d_transaction;
pub use joint_3d_transaction::Joint3DEdit;
use joint_3d_transaction::Joint3DBefore;
#[path = "lighting_transaction.rs"]
mod lighting_transaction;
#[cfg(test)]
#[path = "lighting_transaction_tests.rs"]
mod lighting_2d_transaction_tests;
#[path = "prefab_transaction.rs"]
pub(crate) mod prefab_transaction;
pub use prefab_transaction::{preview_live_prefab_field, read_live_prefab_field, reconcile_live_prefabs, reconcile_live_prefabs_after_apply};
pub use prefab_transaction::apply::{PrefabApplyCommit, PrefabApplyError, PrefabApplyImpact, PrefabApplyItem, PrefabApplyPreview, PrefabApplyScope, commit_prefab_apply, commit_prefab_apply_with_refresh, preview_prefab_apply, preview_prefab_variant_revert, recover_prefab_source_edit};
#[path = "removed_entity.rs"]
mod removed_entity;
#[path = "sorting_group_transaction.rs"]
mod sorting_group_transaction;
#[cfg(test)]
#[path = "sorting_group_transaction_tests.rs"]
mod sorting_group_transaction_tests;
#[path = "scene_copy.rs"]
mod scene_copy;
#[path = "tilemap_transaction.rs"]
mod tilemap_transaction;
#[cfg(test)]
#[path = "tilemap_transaction_tests.rs"]
mod tilemap_transaction_tests;
#[path = "script_transaction.rs"]
mod script_transaction;
#[path = "sprite_skin_2d_transaction.rs"]
mod sprite_skin_2d_transaction;
#[path = "sprite_ik_transaction.rs"]
pub(crate) mod sprite_ik_transaction;
pub use sprite_ik_transaction::bind_sprite_ik_target;
#[cfg(test)]
#[path = "canvas_binding_tests.rs"]
mod canvas_binding_tests;
#[path = "camera_follow_transaction.rs"]
mod camera_follow_transaction;
#[path = "camera_stack_transaction.rs"]
mod camera_stack_transaction;
#[path = "lod_group_transaction.rs"]
mod lod_group_transaction;
pub use lod_group_transaction::{lod_member_binding, lod_member_issue, recalculate_lod_bounds, valid_lod_thresholds};
#[cfg(test)]
#[path = "camera_follow_transaction_tests.rs"]
mod camera_follow_transaction_tests;
pub use camera_follow_transaction::is_camera_follow_target_allowed;
pub use camera_stack_transaction::camera_stack_overlay_binding;
pub use canvas_transaction::{CanvasComponentEdit, CanvasEntityTarget, CanvasSpawn, CanvasSpawnParent, MeshMaterialField};
pub use sorting_group_transaction::{reparent_local_preserving_world, validate_reparent};
pub use scene_copy::{SceneSubtree, capture_scene_subtree};
pub(crate) use scene_copy::prefab_subtree_order;
pub use tilemap_transaction::{TileCellsChanged, TilemapStyle, tilemap_target_geometry, validate_tilemap_grid};
use camera_follow_transaction::CameraFollowBefore;
use crate::format::camera_follow;
use crate::format::camera_stack;
use canvas_transaction::{apply_canvas_edit, apply_control_binding, validate_canvas_spawn};
use lighting_transaction::{LightingComponentBefore, LightingOp};
use removed_entity::RemovedEntity;
use crate::joint_bindings;
use crate::record_keys::{SceneRecordId, record_id};
use crate::{CanvasBindingSlot, RuntimeCanvasEntityBinding, SceneName, SceneTag, SerializedSpriteSkin2D};
use tilemap_transaction::{PatchEffects, PatchPreview, entity_from_bits, get_grid, get_tilemap};
use dry_run::preflight_mixed_patches;
use bevy_ecs::prelude::*;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, WorldTransform};
use me_ecs::tilemap::{Grid2D, GridLayout2D, TileCellEdit, Tilemap};
use me_physics::{CharacterController3D, Collider3D, ColliderGeometry3D, CompositeCollider2D, PhysicsSettings2D, PhysicsSettings3D, RigidBody3D};
use me_render::{Camera3D, CameraFollow2D, CameraStack2D, Light2D, LightMode2D, MeshRenderer, PointLight, ShadowCaster2D, SortingGroup};
use me_script::model::ScriptComponents;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SceneOp {
    #[serde(skip)]
    SpawnTimelineDirector { name: String, translation: [f32; 3], parent: Option<Entity> },
    SetTimelinePlayer { entity_bits: u64, player: Option<Box<crate::format::SerializedTimelinePlayer>> },
    SetAnimatorController { entity_bits: u64, controller: Option<Box<crate::format::SerializedAnimatorController>> },
    SpawnSpotLight { name: String, translation: [f32; 3] },
    SetSpotLight { entity_bits: u64, light: me_render::SpotLight },
    SetLight3D { entity_bits: u64, value: Light3DEdit },
    #[serde(skip)]
    SpawnParticle2D { local: LocalTransform, sibling_index: u32 },
    #[serde(skip)]
    EditParticle2D { entity_bits: u64, edit: ParticleEdit },
    SetParticle3D { entity_bits: u64, settings: Option<Box<me_vfx::ParticleSystem3D>> },
    SetParticleModules3D { entity_bits: u64, settings: Option<Box<me_vfx::SerializedParticleModules3D>> },
    SetNavMeshSurface3D { entity_bits: u64, surface: Option<crate::NavMeshSurface3D> },
    SetNavMeshLink3D { entity_bits: u64, link: Option<crate::NavMeshLink3D> },
    SetNavMeshObstacle3D { entity_bits: u64, obstacle: Option<crate::NavMeshObstacle3D> },
    SetNavAgent3D { entity_bits: u64, agent: Option<crate::NavAgent3D> },
    SetRagdoll3D { entity_bits: u64, ragdoll: Option<Box<crate::Ragdoll3D>> },
    SetDecalProjector { entity_bits: u64, decal: Option<Box<me_render::DecalProjector>> },
    SetReflectionProbe { entity_bits: u64, probe: Option<Box<me_render::ReflectionProbe3D>> },
    SetWaterSurface3D { entity_bits: u64, water: Option<Box<me_render::WaterSurface3D>> },
    SetFoliageSway3D { entity_bits: u64, sway: Option<Box<me_render::FoliageSway3D>> },
    SetInstancedFoliage3D { entity_bits: u64, foliage: Option<Box<me_render::InstancedFoliage3D>> },
    SetAdvancedPbr3D { entity_bits: u64, pbr: Option<Box<me_render::AdvancedPbr3D>> },
    SetMorphTargets3D { entity_bits: u64, morph: Option<Box<me_anim::MorphTargets3D>> },
    SetHumanoidAvatar3D { entity_bits: u64, avatar: Option<Box<crate::HumanoidAvatar3D>> },
    SetTimelineDirector { entity_bits: u64, director: Option<Box<crate::SerializedTimelineDirector>> },
    #[serde(skip)]
    SetTerrain3D { entity_bits: u64, value: Option<Box<me_render::Terrain3D>> },
    SetBakedLightmap3D { entity_bits: u64, value: Option<me_render::BakedLightmap3D> },
    SetBehaviorTreeAgent3D { entity_bits: u64, value: Option<Box<crate::BehaviorTreeAgent3D>> },
    SetAiPerception3D { entity_bits: u64, value: Option<Box<crate::AiPerception3D>> },
    SetAiStimulusSource3D { entity_bits: u64, value: Option<Box<crate::AiStimulusSource3D>> },
    SetVehicle3D { entity_bits: u64, value: Option<Box<me_physics::Vehicle3D>> },
    SetCloth3D { entity_bits: u64, value: Option<Box<me_physics::Cloth3D>> },
    SetSoftBody3D { entity_bits: u64, value: Option<Box<me_physics::SoftBody3D>> },
    SetNetworkObject3D { entity_bits: u64, value: Option<Box<crate::NetworkObject3D>> },
    SetNetworkTransform3D { entity_bits: u64, value: Option<Box<crate::NetworkTransform3D>> },
    SetPostProcessVolume3D { entity_bits: u64, volume: Option<Box<me_render::PostProcessVolume3D>> },
    #[serde(skip)]
    EditTrail2D { entity_bits: u64, edit: TrailEdit },
    #[serde(skip)]
    SpawnSpriteShape2D { local: LocalTransform, sibling_index: u32 },
    AddSpriteShape2D { entity_bits: u64 },
    UpdateSpriteShape2D { entity_bits: u64, shape: Box<me_render::SpriteShape2D> },
    RemoveSpriteShape2D { entity_bits: u64 },
    #[serde(skip)]
    SetLineRenderer2D { entity_bits: u64, value: Option<Box<me_render::LineRenderer2D>> },
    #[serde(skip)]
    SpawnCanvas(Vec<CanvasSpawn>),
    #[serde(skip)]
    SetCanvasComponent { entity_bits: u64, component: Box<CanvasComponentEdit> },
    #[serde(skip)]
    BindCanvasControl { owner: CanvasEntityTarget, slot: CanvasBindingSlot, target: Option<CanvasEntityTarget> },
    #[serde(skip)]
    SetScripts { entity_bits: u64, before: ScriptComponents, after: ScriptComponents },
    #[serde(skip)]
    PasteSubtree { subtree: Box<SceneSubtree>, parent: Option<Entity>, root_offset: [f32; 3] },
    #[serde(skip)]
    InstantiatePrefab { prefab: Box<crate::format::PrefabAsset>, source: crate::PrefabSourceRef, root_offset: [f32; 3], canvas_parent: Option<Entity> },
    #[serde(skip)]
    SetPrefabLinks(Vec<(Entity, crate::PrefabInstanceNode)>),
    #[serde(skip)]
    SetPrefabField { entity_bits: u64, field_key: String, value: Option<crate::prefab_diff::PrefabFieldValue> },
    RevertPrefabField { entity_bits: u64, field_key: String },
    RevertPrefabComponent { entity_bits: u64, component_key: String },
    RevertPrefabInstance { instance_root_bits: u64 },
    RevertPrefabInstanceWithOrigin { instance_root_bits: u64 },
    UnpackPrefabInstance { instance_root_bits: u64 },
    #[serde(skip)]
    SpawnGltfModel { name: String, mesh: MeshRenderer, skin: Option<Box<crate::SerializedSkinnedMesh3D>>, parent: Option<Entity>, triangle_count: usize, #[serde(default)] translation: [f32; 3] },
    #[serde(skip)]
    SpawnStaticGltfModel { name: String, mesh: MeshRenderer, binding: crate::skinning_3d::StaticMesh3D, parent: Option<Entity>, triangle_count: usize, #[serde(default)] translation: [f32; 3] },
    SetSkinnedMesh3D { entity_bits: u64, binding: Box<crate::SerializedSkinnedMesh3D> },
    SetRig3D { entity_bits: u64, value: Option<Box<crate::SerializedRig3D>> },
    #[serde(skip)]
    SetAnimatorMotion3D { entity_bits: u64, state: String, motion: String },
    Spawn {
        name: String,
        tag: String,
        translation: [f32; 3],
        rotation: [f32; 4],
        scale: [f32; 3],
        mesh: Option<(u32, [f32; 4], f32, f32, u32)>, // (mesh_id, base_color, metallic, roughness, shading_model)
        point_light: Option<([f32; 3], f32, f32)>,    // (color, intensity, range)
    },
    Despawn {
        entity_bits: u64,
    },
    SetName {
        entity_bits: u64,
        name: String,
    },
    SetTransform {
        entity_bits: u64,
        translation: [f32; 3],
        rotation: [f32; 4],
        scale: [f32; 3],
    },
    SetParent {
        entity_bits: u64,
        parent_bits: Option<u64>,
    },
    // Layer IDs belong to the live renderer. Do not persist them as asset references.
    #[serde(skip)]
    SetMeshMaterial {
        entity_bits: u64,
        material: Box<MeshRenderer>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        textures: Option<crate::MeshTextureRefs>,
    },
    SetMeshColor {
        entity_bits: u64,
        base_color: [f32; 4],
        metallic: Option<f32>,
        roughness: Option<f32>,
    },
    #[serde(skip)]
    AddCameraFollow2D { entity_bits: u64, follow: CameraFollow2D },
    #[serde(skip)]
    UpdateCameraFollow2D { entity_bits: u64, follow: CameraFollow2D },
    RemoveCameraFollow2D { entity_bits: u64 },
    SwitchCameraFollow2DToOrthographic { entity_bits: u64 },
    #[serde(skip)]
    SpawnCameraFollow2D { parent: Option<Entity>, position: [f32; 2], sibling_index: u32 },
    RemoveCamera3D { entity_bits: u64 },
    #[serde(skip)]
    SetVirtualCamera2D { entity_bits: u64, camera: Option<me_render::VirtualCamera2D>, rig: Option<me_render::VirtualCameraRig2D> },
    #[serde(skip)]
    SetCameraStack2D { entity_bits: u64, stack: Option<CameraStack2D> },
    #[serde(skip)]
    SetLodGroup { entity_bits: u64, group: me_render::LodGroup },
    #[serde(skip)]
    RemoveLodGroup { entity_bits: u64 },
    AddLight2D { entity_bits: u64, light: Light2D },
    UpdateLight2D { entity_bits: u64, light: Light2D },
    RemoveLight2D { entity_bits: u64 },
    AddShadowCaster2D { entity_bits: u64, caster: ShadowCaster2D },
    UpdateShadowCaster2D { entity_bits: u64, caster: ShadowCaster2D },
    RemoveShadowCaster2D { entity_bits: u64 },
    SetSpriteLightMode { entity_bits: u64, light_mode: LightMode2D },
    AddSortingGroup { entity_bits: u64, group: SortingGroup },
    UpdateSortingGroup { entity_bits: u64, group: SortingGroup },
    RemoveSortingGroup { entity_bits: u64 },
    #[serde(skip)]
    ReparentEntity { entity_bits: u64, new_parent_bits: Option<u64>, new_sibling_index: u32, new_local: LocalTransform },
    /// A wrapper spawned earlier in the batch replaces the child at its original sibling position.
    #[serde(skip)]
    WrapWithSpawnedParent { entity_bits: u64, parent_index: usize, new_local: LocalTransform },
    /// Resolve a parent created earlier in the same batch on each replay.
    #[serde(skip)]
    ReparentToSpawned { entity_bits: u64, parent_index: usize, new_sibling_index: u32, new_local: LocalTransform },
    #[serde(skip)]
    ReorderSpawned { index: usize, new_sibling_index: u32 },
    ReorderSibling { entity_bits: u64, new_sibling_index: u32 },
    /// Author binding only. Renderer repairs can share the same batch via CanvasComponentEdit::Sprite.
    SetSharedSpriteSkeleton2D { entity_bits: u64, value: Option<me_render::sprite_skin::SharedSpriteSkeleton2D> },
    SetSpriteIk2D { entity_bits: u64, value: Option<crate::SerializedSpriteIk2D> },
    #[serde(skip)]
    CreateSpriteIkTarget2D { host_bits: u64, solver_id: u32, name: String, local: LocalTransform },
    SetSpriteSkin2D { entity_bits: u64, value: Option<SerializedSpriteSkin2D> },
    SetAudioSource { entity_bits: u64, value: Option<crate::SerializedAudioSource> },
    SetAudioListener { entity_bits: u64, present: bool },
    SetAudioListenerState { entity_bits: u64, value: Option<crate::SerializedAudioListener> },
    SetPhysicsSettings2D(PhysicsSettings2D),
    /// Bind or clear one collider's shared material and its path hint together.
    SetPhysicsMaterial2D { entity_bits: u64, tilemap: bool, material: Option<me_base::AssetGuid>, path: String },
    SetPhysicsSettings3D(PhysicsSettings3D),
    /// Replace a fixed or hinge joint. Attaching supplies a missing host rigid body in the same edit.
    #[serde(skip)]
    EditJoint3D { entity_bits: u64, edit: Joint3DEdit },
    SetCompositeCollider2D { entity_bits: u64, value: Option<CompositeCollider2D> },
    /// Set a group for every listed source. A missing group clears those sources.
    SetCompositeMembers2D { group_bits: Option<u64>, members: Vec<u64> },
    /// Replace or remove the entity's authored 3D rigid body.
    SetRigidBody3D { entity_bits: u64, body: Option<RigidBody3D> },
    /// Replace or remove the entity's authored 3D collider.
    SetCollider3D { entity_bits: u64, collider: Option<Collider3D> },
    /// Replace or remove the optional geometry of the entity's 3D collider.
    SetColliderGeometry3D { entity_bits: u64, geometry: Option<Box<ColliderGeometry3D>> },
    /// Replace or remove the entity's authored 3D character controller.
    SetCharacterController3D { entity_bits: u64, controller: Option<CharacterController3D> },
    /// Keep resolved values in transaction payloads for deterministic replay without file I/O.
    SetColliderMaterial3D { entity_bits: u64, material: Option<(String, me_physics::PhysicsMaterial3D)> },
    SetPhysicsCombine3D { entity_bits: u64, combine: Option<me_physics::PhysicsCombine3D> },
    SetSceneLayer { entity_bits: u64, layer: u8 },
    /// Set complete masks on distinct colliders as a single atomic edit.
    SetCollisionMasks3D { updates: Vec<(u64, u32)> },
    #[serde(skip)]
    SpawnPhysics3D { preset: Physics3DPreset, local: LocalTransform, sibling_index: u32 },
    /// With no target Grid, create a default Grid and its first layer in one undo step.
    #[serde(skip)]
    SpawnTilemap { grid: Option<Entity>, layout: GridLayout2D },
    SetGridLayout { entity_bits: u64, layout: GridLayout2D },
    #[serde(skip)]
    SetGridCellSize { entity_bits: u64, cell_size: [f32; 2] },
    #[serde(skip)]
    SetTilemapStyle { entity_bits: u64, style: TilemapStyle },
    /// Packed Bevy entity identity (including generation) and one ordered brush stroke.
    #[serde(skip)]
    PatchTileCells { entity_bits: u64, edits: Vec<TileCellEdit> },
    SetCameraActive { entity_bits: u64, active: bool },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransactionBatch {
    pub label: String,
    pub ops: Vec<SceneOp>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DryRunReport {
    pub valid: bool,
    pub op_count: usize,
    pub spawns: usize,
    pub mutations: usize,
    pub despawns: usize,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug)]
enum InverseOp {
    Noop,
    DespawnCanvas(Vec<Entity>),
    RestoreCameraFollow(Entity, CameraFollowBefore),
    RestoreVirtualCamera(Entity, Option<me_render::VirtualCamera2D>, Option<me_render::VirtualCameraRig2D>),
    RestoreCameraStack(Entity, Option<CameraStack2D>),
    RestoreLodGroup(Entity, Option<me_render::LodGroup>),
    RestoreSpotLight(Entity, me_render::SpotLight),
    RestoreLight3D(Entity, Light3DEdit),
    RestoreCamera3D(Entity, Camera3D),
    RestorePrefabLinks(Vec<(Entity, Option<crate::PrefabInstanceNode>)>),
    RestorePrefabOverrides(Entity, std::collections::BTreeSet<String>),
    RestorePrefabNode(Box<prefab_transaction::PrefabNodeSnapshot>),
    RestorePrefabInstance(Box<prefab_transaction::PrefabInstanceBefore>),
    RestoreParticle(Entity, Option<Box<me_vfx::ParticleSystem2D>>),
    RestoreParticle3D(Entity, Option<Box<me_vfx::ParticleSystem3D>>, Option<Box<me_vfx::SerializedParticleModules3D>>),
    RestoreParticleModules3D(Entity, Option<Box<me_vfx::SerializedParticleModules3D>>),
    RestoreNavMeshSurface3D(Entity, Option<crate::NavMeshSurface3D>),
    RestoreNavMeshLink3D(Entity, Option<crate::NavMeshLink3D>),
    RestoreNavMeshObstacle3D(Entity, Option<crate::NavMeshObstacle3D>),
    RestoreNavAgent3D(Entity, Option<crate::NavAgent3D>),
    RestoreRagdoll3D(Entity, Option<crate::Ragdoll3D>),
    RestoreDecalProjector(Entity, Option<Box<me_render::DecalProjector>>),
    RestoreReflectionProbe(Entity, Option<Box<me_render::ReflectionProbe3D>>),
    RestoreWaterSurface3D(Entity, Option<Box<me_render::WaterSurface3D>>),
    RestoreFoliageSway3D(Entity, Option<Box<me_render::FoliageSway3D>>),
    RestoreInstancedFoliage3D(Entity, Option<Box<me_render::InstancedFoliage3D>>),
    RestoreAdvancedPbr3D(Entity, Option<Box<me_render::AdvancedPbr3D>>),
    RestoreMorphTargets3D(Entity, Option<Box<me_anim::MorphTargets3D>>),
    RestoreHumanoidAvatar3D(Entity, Option<Box<crate::HumanoidAvatar3D>>),
    RestoreTimelineDirector(Entity, Option<Box<crate::SerializedTimelineDirector>>),
    RestoreTerrain3D(Entity, Option<Box<me_render::Terrain3D>>),
    RestoreBakedLightmap3D(Entity, Option<me_render::BakedLightmap3D>),
    RestoreBehaviorTreeAgent3D(Entity, Option<Box<crate::BehaviorTreeAgent3D>>),
    RestoreAiPerception3D(Entity, Option<Box<crate::AiPerception3D>>),
    RestoreAiStimulusSource3D(Entity, Option<Box<crate::AiStimulusSource3D>>),
    RestoreVehicle3D(Entity, Option<Box<me_physics::Vehicle3D>>),
    RestoreCloth3D(Entity, Option<Box<me_physics::Cloth3D>>),
    RestoreSoftBody3D(Entity, Option<Box<me_physics::SoftBody3D>>),
    RestoreNetworkObject3D(Entity, Option<Box<crate::NetworkObject3D>>),
    RestoreNetworkTransform3D(Entity, Option<Box<crate::NetworkTransform3D>>),
    RestorePostProcessVolume3D(Entity, Option<Box<me_render::PostProcessVolume3D>>),
    RestoreTrail(Entity, Option<Box<me_render::TrailRenderer2D>>),
    RestoreSpriteShape2D(Entity, Option<Box<me_render::SpriteShape2D>>),
    RestoreLineRenderer2D(Entity, Option<Box<me_render::LineRenderer2D>>),
    RestoreCanvasComponent(Entity, Box<CanvasComponentEdit>, canvas_transaction::AddedDependency),
    RestorePhysicsMaterial2D(Entity, bool, Option<me_base::AssetGuid>, String),
    RestoreControlBinding(Entity, CanvasBindingSlot, RuntimeCanvasEntityBinding),
    RestoreScripts(Entity, ScriptComponents),
    RestoreLightingComponent(Entity, Box<LightingComponentBefore>),
    RestoreSpriteLightMode(Entity, LightMode2D),
    RestoreSpriteIk2D(Entity, Option<crate::SerializedSpriteIk2D>),
    RestoreRig3D(Entity, Option<Box<crate::SerializedRig3D>>),
    RemoveCreatedSpriteIkTarget(sprite_ik_transaction::CreatedTarget),
    RestoreSpriteSkin2D(Entity, Option<SerializedSpriteSkin2D>),
    RestoreSharedSpriteSkeleton2D(Entity, Option<me_render::sprite_skin::SharedSpriteSkeleton2D>),
    RestoreAudioSource(Entity, Option<crate::SerializedAudioSource>),
    RestoreAudioListener(Entity, Option<crate::SerializedAudioListener>),
    DespawnSpawned(Entity),
    RespawnRemoved(Box<RemovedEntity>),
    RestoreName(Entity, String),
    RestoreTransform(Entity, LocalTransform),
    RestoreParent(Entity, Option<Entity>),
    RestoreSortingGroup(Entity, Option<SortingGroup>),
    RemoveSortingGroupWithTransforms(Entity, bool, Option<WorldTransform>),
    RestoreHierarchyPlacement {
        entity: Entity, old_parent: Option<Entity>, old_local: Option<LocalTransform>, peer_siblings: Vec<(Entity, Option<SiblingIndex>)>,
        parent_changed: bool, local_changed: bool,
    },
    RestoreMesh(Entity, Option<MeshRenderer>),
    RestoreMeshMaterial(Entity, Box<MeshRenderer>, Option<crate::MeshTextureRefs>),
    RestoreSkinBinding(Entity, Box<me_render::SkinnedMesh3D>),
    RestoreAnimatorMotion3D(Entity, String, String),
    RestoreTimelinePlayer(Entity, Option<Box<me_anim::TimelinePlayer>>),
    RestoreAnimatorController(Entity, Option<Box<me_anim::AnimatorController>>),
    RestorePhysicsSettings2D(PhysicsSettings2D),
    RestorePhysics3D(Physics3DBefore),
    RestoreJoint3D(Joint3DBefore),
    RestoreComposite2D(CompositeBefore),
    RestoreGrid2D(Entity, Grid2D),
    RestoreTilemapStyle(Entity, TilemapStyle),
    PatchTileCells(Entity, Vec<TileCellEdit>),
}

#[derive(Clone, Debug)]
pub struct CommittedTransaction {
    pub id: u64,
    pub label: String,
    pub spawned_entities: Vec<Entity>,
    spawned_record_ids: Vec<Option<SceneRecordId>>,
    forward_ops: Vec<SceneOp>,
    prefab_replay: Vec<Option<prefab_transaction::PrefabReplay>>,
    inverse_ops: Vec<InverseOp>,
    prefab_source_edit: Option<Box<prefab_transaction::apply::PrefabSourceEdit>>,
    editor_history: Option<EditorHistory>,
}

#[derive(Resource, Default)]
pub struct TransactionLog {
    next_id: u64,
    undo_stack: Vec<CommittedTransaction>,
    redo_stack: Vec<CommittedTransaction>,
    max_history: usize,
    retired_scene_id: Option<u64>,
    pending_prefab_source_edits: Vec<prefab_transaction::apply::PendingPrefabSourceEdit>,
}

/// Successful no-op; callers can leave the scene dirty flag and redo stack untouched.
pub const NOOP_TRANSACTION_ID: u64 = 0;

mod mesh_textures;
#[cfg(test)]
mod mesh_texture_tests;
mod spot_light;

#[cfg(test)]
mod tests;
