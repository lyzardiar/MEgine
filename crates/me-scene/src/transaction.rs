//! Single source-of-truth transactional `TransactionLog` shared by `me-agent` and `me-editor` (`Ctrl+Z`).
//!
//! Every `TransactionBatch` is validated via `dry_run`, applied atomically, records exact
//! inverse operations for 1-click Undo/Redo, and rolls back with zero dirty state on error.

#[path = "canvas_transaction.rs"]
mod canvas_transaction;
mod history;
mod dry_run;
mod transient;
mod physics_material_2d;
pub(crate) use transient::reject_transient;
mod reverse;
mod light3d;
pub use light3d::Light3DEdit;
use reverse::{apply_inverse_op, rebind_entity, restored_stable_ids, reverse_ops};
#[path = "audio_transaction.rs"] mod audio_transaction;
#[path = "particle_2d_transaction.rs"] pub(crate) mod particle_2d_transaction;
pub use particle_2d_transaction::ParticleEdit;
mod particle_3d;
mod nav_3d;
#[path = "trail_2d_transaction.rs"]
mod trail_2d_transaction;
#[path = "sprite_shape_transaction.rs"]
mod sprite_shape_transaction;
pub use trail_2d_transaction::TrailEdit;
#[path = "physics_3d_transaction.rs"]
mod physics_3d_transaction;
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
use crate::record_keys::{SceneRecordId, record_id, restore_spawned_document_ids};
use crate::{CanvasBindingError, CanvasBindingSlot, RuntimeCanvasEntityBinding, SceneName, SceneTag, SerializedSpriteSkin2D};
use tilemap_transaction::{PatchEffects, PatchPreview, entity_from_bits, get_grid, get_tilemap};
use dry_run::preflight_mixed_patches;
use bevy_ecs::prelude::*;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, WorldTransform};
use me_ecs::tilemap::{Grid2D, GridLayout2D, TileCellEdit, Tilemap, TilemapError};
use me_physics::{Collider3D, CompositeCollider2D, PhysicsSettings2D, PhysicsSettings3D, RigidBody3D};
use me_render::{Camera3D, CameraFollow2D, CameraStack2D, Light2D, LightMode2D, MeshRenderer, PointLight, ShadowCaster2D, SortingGroup};
use me_script::model::ScriptComponents;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, thiserror::Error)]
pub enum TxError {
    #[error("invalid Sprite Shape 2D: {0}")]
    InvalidSpriteShape2D(#[source] me_base::spline_shape_2d::SplineShapeError),
    #[error("entity {0} already has a Sprite Shape 2D")]
    SpriteShapeAlreadyAttached(u64),
    #[error("entity {0} has no Sprite Shape 2D")]
    MissingSpriteShape2D(u64),
    #[error("entity {0} has a UI RectTransform and uses Canvas")]
    SpriteShapeOnRectTransform(u64),
    #[error("Invalid Raw Image: {0}")]
    InvalidRawImage(&'static str),
    #[error("entity {0} does not exist or was despawned")]
    UnknownEntity(u64),
    #[error("cannot edit transient scene entity {0}")]
    TransientEntityUnsupported(u64),
    #[error(transparent)]
    RenderTexture(#[from] me_asset::RenderTextureError),
    #[error("entity {0} does not have a UiImage")]
    MissingRenderTextureImage(u64),
    #[error("invalid Prefab instance root for entity {0}")]
    InvalidPrefabRoot(u64),
    #[error("cannot delete Prefab child member {0}")]
    CannotDeletePrefabChildMember(u64),
    #[error("Prefab topology is locked for child member {0}")]
    PrefabTopologyLocked(u64),
    #[error("Prefab source is unavailable for entity {0}")]
    PrefabSourceUnavailable(u64),
    #[error(transparent)]
    PrefabSourceHistory(#[from] PrefabApplyError),
    #[error("invalid Prefab component {0}")]
    InvalidPrefabComponent(String),
    #[error(transparent)]
    PrefabField(#[from] crate::prefab_diff::PrefabDiffError),
    #[error("parent cycle or self-parenting detected on entity {0}")]
    InvalidParent(u64),
    #[error("2D creation parent must refer to an earlier entry")]
    InvalidSpawnParent,
    #[error("invalid Sprite IK target for host {host}: {reason}")]
    InvalidSpriteIkTarget { host: u64, reason: &'static str },
    #[error("2D gravity must contain only finite values")]
    InvalidPhysicsGravity,
    #[error("entity {entity} has no {component}")]
    MissingPhysicsMaterial2DCollider { entity: u64, component: &'static str },
    #[error("Physics Material 2D path must be a project-relative assets/ path ending in .pmat2d.ron")]
    InvalidPhysicsMaterial2DPath,
    #[error("Constant Force 2D values must be finite")]
    InvalidConstantForce2D,
    #[error("invalid 3D physics field: {0}")]
    InvalidPhysics3DField(&'static str),
    #[error("a 3D joint cannot connect to its own entity")]
    InvalidJointSelfConnection,
    #[error("invalid Composite Collider 2D edit for entity {entity}: {reason}")]
    InvalidCompositeCollider2D { entity: u64, reason: &'static str },
    #[error("scene layer {0} is outside 0..=31")]
    InvalidSceneLayer(u8),
    #[error("entity {0} has no Collider 3D")]
    MissingCollider3D(u64),
    #[error("entity {0} appears more than once in a 3D collision mask edit")]
    DuplicateCollisionMaskTarget(u64),
    #[error("no entity spawned at transaction index {0}")]
    UnknownSpawnIndex(usize),
    #[error("invalid Canvas binding {0:?}: {1:?}")]
    InvalidCanvasBinding(CanvasBindingSlot, CanvasBindingError),
    #[error("invalid Canvas {0} settings")]
    InvalidCanvasGraphicEffect(&'static str),
    #[error("Canvas aspect ratio must be finite and greater than zero")]
    InvalidAspectRatio,
    #[error(transparent)]
    InvalidInlineSpriteBinding(#[from] crate::InlineSpriteBindingError),
    #[error("script slots must have unique nonzero IDs")]
    InvalidScriptSlotIds,
    #[error("entity {0} already has Particle System 2D")]
    ParticleAlreadyAttached(u64),
    #[error("entity {0} has no Particle System 2D")]
    MissingParticleComponent(u64),
    #[error("entity {0} already has Trail Renderer 2D")]
    TrailAlreadyAttached(u64),
    #[error("entity {0} has no Trail Renderer 2D")]
    MissingTrailComponent(u64),
    #[error("entity {entity}: invalid Trail Renderer 2D field {field}")]
    InvalidTrailSettings { entity: u64, field: &'static str },
    #[error("invalid Line Renderer 2D settings on entity {entity}: {field}")]
    InvalidLineRenderer2D { entity: u64, field: String },
    #[error("entity {0} has no MeshRenderer")]
    MissingMeshRenderer(u64),
    #[error("invalid material parameters: {0}")]
    InvalidMeshMaterial(&'static str),
    #[error("entity {0} has no SkinnedMesh3D")]
    MissingSkinnedMesh3D(u64),
    #[error("entity {0} has no Animator state '{1}'")]
    MissingAnimatorState(u64, String),
    #[error("Mesh Filter source conflicts with the renderer or skin")]
    InvalidMeshFilter,
    #[error("entity {entity}: {source}")]
    InvalidParticleSettings { entity: u64, source: me_vfx::ParticleValidationError },
    #[error("entity {entity}: invalid Particle System 3D {source}")]
    InvalidParticle3DSettings { entity: u64, source: me_vfx::ParticleValidationError },
    #[error("entity {entity}: {key}: {reason}")]
    InvalidSubEmitterReference { entity: u64, key: &'static str, reason: &'static str },
    #[error("entity {entity_bits} has no {component}")]
    MissingLightingComponent { entity_bits: u64, component: &'static str },
    #[error("entity {entity_bits} already has {component}")]
    DuplicateLightingComponent { entity_bits: u64, component: &'static str },
    #[error("invalid directional or point light property")]
    InvalidLight3DEdit,
    #[error("entity {entity_bits} already has Sorting Group")]
    DuplicateSortingGroup { entity_bits: u64 },
    #[error("entity {entity_bits} has no Sorting Group")]
    MissingSortingGroup { entity_bits: u64 },
    #[error("entity {entity_bits} Sorting Group layer must have 1 to 64 UTF-8 bytes and contain non-whitespace")]
    InvalidSortingGroupLayer { entity_bits: u64 },
    #[error("entity {0} requires a Camera component")]
    CameraFollowRequiresCamera(u64),
    #[error("entity {0} already has Camera Follow 2D")]
    DuplicateCameraFollow(u64),
    #[error("entity {0} has no Camera Follow 2D")]
    MissingCameraFollow(u64),
    #[error("entity {0}: Self / Child of Camera")]
    InvalidCameraFollowTarget(u64),
    #[error("Camera Follow 2D requires finite values and nonnegative dead zone, damping and teleport distance")]
    InvalidCameraFollowValues,
    #[error("Invalid camera follow polygon: {0}")]
    InvalidCameraFollowPolygon(me_base::camera_polygon_2d::PolygonError),
    #[error("Follow Camera 2D requires a finite spawn position")]
    InvalidCameraFollowPosition,
    #[error("Cannot remove Camera while Camera Follow 2D depends on it")]
    CameraFollowBlocksCameraRemoval,
    #[error("Invalid virtual camera authoring: {0}")]
    InvalidVirtualCamera(&'static str),
    #[error("Camera Stack 2D requires an orthographic base camera on entity {0}")]
    CameraStackRequiresOrthographic(u64),
    #[error("{0}")]
    InvalidLodGroup(&'static str),
    #[error("Camera Stack 2D on entity {owner} has an ineligible overlay at index {index}")]
    InvalidCameraStackOverlay { owner: u64, index: usize },
    #[error("transaction stack is empty")]
    NothingToUndo,
    #[error("redo stack is empty")]
    NothingToRedo,
    #[error("entity {entity}: {reason}")]
    InvalidTileLayer { entity: u64, reason: String },
    #[error(transparent)]
    TilePatch(#[from] TilemapError),
    #[error(transparent)]
    SceneFormat(#[from] crate::format::SceneFormatError),
}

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
    SetNavMeshSurface3D { entity_bits: u64, surface: Option<crate::NavMeshSurface3D> },
    SetNavMeshLink3D { entity_bits: u64, link: Option<crate::NavMeshLink3D> },
    SetNavAgent3D { entity_bits: u64, agent: Option<crate::NavAgent3D> },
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
    /// Keep resolved values in transaction payloads for deterministic replay without file I/O.
    SetColliderMaterial3D { entity_bits: u64, material: Option<(String, me_physics::PhysicsMaterial3D)> },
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
    RestoreParticle3D(Entity, Option<Box<me_vfx::ParticleSystem3D>>),
    RestoreNavMeshSurface3D(Entity, Option<crate::NavMeshSurface3D>),
    RestoreNavMeshLink3D(Entity, Option<crate::NavMeshLink3D>),
    RestoreNavAgent3D(Entity, Option<crate::NavAgent3D>),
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
}

#[derive(Resource, Default)]
pub struct TransactionLog {
    next_id: u64,
    undo_stack: Vec<CommittedTransaction>,
    redo_stack: Vec<CommittedTransaction>,
    max_history: usize,
    pending_prefab_source_edits: Vec<prefab_transaction::apply::PendingPrefabSourceEdit>,
}

/// Successful no-op; callers can leave the scene dirty flag and redo stack untouched.
pub const NOOP_TRANSACTION_ID: u64 = 0;

impl TransactionLog {
    pub fn new(max_history: usize) -> Self {
        Self {
            next_id: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_history: max_history.max(16),
            pending_prefab_source_edits: Vec::new(),
        }
    }

    pub fn undo_len(&self) -> usize { self.undo_stack.len() }

    pub fn redo_len(&self) -> usize { self.redo_stack.len() }

    /// Compare checkpoints without cloning labels, even when the undo buffer is full.
    pub fn last_undo_id(&self) -> Option<u64> { self.undo_stack.last().map(|tx| tx.id) }

    pub fn last_undo_label(&self) -> Option<&str> {
        self.undo_stack.last().map(|t| t.label.as_str())
    }

    pub fn last_redo_label(&self) -> Option<&str> {
        self.redo_stack.last().map(|t| t.label.as_str())
    }

    pub fn undo_labels(&self) -> Vec<(u64, String)> {
        self.undo_stack.iter().map(|t| (t.id, t.label.clone())).collect()
    }

    pub fn redo_labels(&self) -> Vec<(u64, String)> {
        self.redo_stack.iter().map(|t| (t.id, t.label.clone())).collect()
    }

    /// Atomically apply `batch` onto `world`. Rolls back all prior ops in the batch on any error.
    pub fn apply(&mut self, world: &mut World, batch: TransactionBatch) -> Result<(u64, Vec<Entity>), TxError> {
        self.apply_with_follow_up(world, batch, |_| Vec::new())
    }

    /// Include edits derived from the applied world in the same history entry.
    /// The callback returns operations and may refresh derived transforms.
    pub fn apply_with_follow_up(&mut self, world: &mut World, mut batch: TransactionBatch, follow_up: impl FnOnce(&mut World) -> Vec<SceneOp>) -> Result<(u64, Vec<Entity>), TxError> {
        sprite_shape_transaction::preflight(&batch.ops)?;
        for op in &batch.ops { transient::validate(world, op)?; }
        prefab_transaction::preflight_topology(world, &batch.ops)?;
        preflight_mixed_patches(world, &batch.ops, false)?;
        camera_follow_transaction::preflight(world, &batch.ops)?;
        let mut inverse_ops = Vec::with_capacity(batch.ops.len());
        let mut spawned_entities = Vec::new();
        let hierarchy_changed = sorting_group_transaction::changes_hierarchy(&batch.ops);
        let mut effects = PatchEffects::new(batch.ops.len(), false);

        let mut prefab_replay = Vec::with_capacity(batch.ops.len());
        let result = (|| {
            for op in &batch.ops {
                prefab_replay.push(prefab_transaction::apply_tracked(world, op, &mut spawned_entities, &mut effects, &mut inverse_ops)?);
            }
            let derived = follow_up(world);
            sprite_shape_transaction::preflight(&derived)?;
            for op in &derived { transient::validate(world, op)?; }
            prefab_transaction::preflight_topology(world, &derived)?;
            preflight_mixed_patches(world, &derived, false)?;
            camera_follow_transaction::preflight(world, &derived)?;
            for op in &derived {
                prefab_replay.push(prefab_transaction::apply_tracked(world, op, &mut spawned_entities, &mut effects, &mut inverse_ops)?);
            }
            batch.ops.extend(derived);
            Ok(())
        })();
        if let Err(err) = result {
            let remapped = reverse_ops(world, inverse_ops, None);
            effects.rollback(world, &remapped);
            crate::hierarchy::refresh_group_order(world, hierarchy_changed);
            self.rebind_history(&remapped, &restored_stable_ids(world, &remapped));
            return Err(err);
        }
        if inverse_ops.iter().all(|op| matches!(op, InverseOp::Noop)) { return Ok((NOOP_TRANSACTION_ID, spawned_entities)); }
        for op in &mut batch.ops {
            if let SceneOp::PatchTileCells { edits, .. } = op { edits.retain(|edit| edit.before != edit.after); }
        }
        camera_stack_transaction::prepare_ids(world, &mut batch.ops, &mut inverse_ops, &spawned_entities);
        lod_group_transaction::prepare_ids(world, &mut batch.ops, &mut inverse_ops);
        if camera_follow_transaction::needs_document_ids(&batch.ops, world, &spawned_entities)
            || batch.ops.iter().any(|op| matches!(op, SceneOp::SetVirtualCamera2D { camera: Some(_), .. } | SceneOp::SetVirtualCamera2D { rig: Some(_), .. }))
        { crate::record_keys::assign_document_ids(world); }
        joint_3d_transaction::assign_target_ids(world, &batch.ops);
        composite_2d_transaction::prepare_ids(world, &mut inverse_ops);
        joint_bindings::assign_joint_target_ids(world, &spawned_entities);
        nav_3d::assign_link_ids(world, &inverse_ops);
        let (forward_ops, prefab_replay) = batch.ops.into_iter().zip(prefab_replay).filter(|(op, replay)| {
            !matches!(replay, Some(prefab_transaction::PrefabReplay::Skip)) && !matches!(op, SceneOp::PatchTileCells { edits, .. } if edits.is_empty())
        }).unzip();
        let id = self.record(CommittedTransaction {
            id: 0,
            label: batch.label,
            spawned_entities: spawned_entities.clone(),
            spawned_record_ids: Vec::new(),
            forward_ops,
            prefab_replay,
            inverse_ops,
            prefab_source_edit: None,
        });
        effects.publish(world);
        crate::hierarchy::refresh_group_order(world, hierarchy_changed);
        Ok((id, spawned_entities))
    }

    fn record_prefab_source_edit(&mut self, label: String, edit: prefab_transaction::apply::PrefabSourceEdit) -> u64 {
        self.record(CommittedTransaction {
            id: 0,
            label,
            spawned_entities: Vec::new(),
            spawned_record_ids: Vec::new(),
            forward_ops: Vec::new(),
            prefab_replay: Vec::new(),
            inverse_ops: Vec::new(),
            prefab_source_edit: Some(Box::new(edit)),
        })
    }

    fn record(&mut self, mut transaction: CommittedTransaction) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        transaction.id = id;
        let max_hist = if self.max_history == 0 { 128 } else { self.max_history };
        if self.undo_stack.len() >= max_hist { self.undo_stack.remove(0); }
        self.undo_stack.push(transaction);
        self.redo_stack.clear();
        id
    }

    pub fn undo(&mut self, world: &mut World) -> Result<String, TxError> {
        self.undo_with_restored(world).map(|(label, _)| label)
    }

    /// Returns the freshly allocated handles for entities restored by Undo.
    pub fn undo_with_restored(&mut self, world: &mut World) -> Result<(String, Vec<Entity>), TxError> {
        self.undo_with_clipboard(world, None)
    }

    /// Keep an external clipboard aligned with history using exact old handles.
    /// Names and document IDs alone do not identify targets across documents.
    pub fn undo_with_clipboard(
        &mut self,
        world: &mut World,
        clipboard: Option<&mut SceneSubtree>,
    ) -> Result<(String, Vec<Entity>), TxError> {
        let tx = self.undo_stack.last().ok_or(TxError::NothingToUndo)?;
        if let Some(edit) = &tx.prefab_source_edit {
            if self.pending_prefab_source_edits.iter().any(|pending| pending.conflicts_with(edit)) { return Err(PrefabApplyError::PendingRefresh.into()); }
            edit.replay(world, false)?;
            crate::hierarchy::refresh_group_order(world, false);
            let label = tx.label.clone();
            self.redo_stack.push(self.undo_stack.pop().expect("checked transaction"));
            return Ok((label, Vec::new()));
        }
        if tx.inverse_ops.iter().any(|op| matches!(op, InverseOp::PatchTileCells(..))) {
            PatchPreview::reverse(world, &tx.inverse_ops)?;
        }
        let mut tx = self.undo_stack.pop().ok_or(TxError::NothingToUndo)?;
        let label = tx.label.clone();
        joint_bindings::assign_joint_target_ids(world, &tx.spawned_entities);
        tx.spawned_record_ids = tx.spawned_entities.iter().map(|&entity| world.get::<SceneRecordId>(entity).copied()).collect();
        let mut effects = PatchEffects::default();
        let remapped = reverse_ops(world, tx.inverse_ops.iter().cloned(), Some(&mut effects));
        let stable_ids = restored_stable_ids(world, &remapped);
        self.rebind_history(&remapped, &stable_ids);
        tx.rebind(&remapped, &stable_ids);
        if let Some(clipboard) = clipboard { clipboard.rebind_scene_entities(&remapped); }
        let hierarchy_changed = sorting_group_transaction::changes_hierarchy(&tx.forward_ops);
        self.redo_stack.push(tx);
        effects.publish(world);
        crate::hierarchy::refresh_group_order(world, hierarchy_changed);
        let mut restored: Vec<_> = remapped.into_iter().collect();
        restored.sort_unstable_by_key(|(old, _)| *old);
        Ok((label, restored.into_iter().map(|(_, entity)| entity).collect()))
    }

    pub fn redo(&mut self, world: &mut World) -> Result<String, TxError> {
        self.redo_with_clipboard(world, None)
    }

    /// Rebind the same clipboard on replayed spawns or a rollback that restored entities.
    pub fn redo_with_clipboard(
        &mut self,
        world: &mut World,
        clipboard: Option<&mut SceneSubtree>,
    ) -> Result<String, TxError> {
        let tx = self.redo_stack.last().ok_or(TxError::NothingToRedo)?;
        if let Some(edit) = &tx.prefab_source_edit {
            if self.pending_prefab_source_edits.iter().any(|pending| pending.conflicts_with(edit)) { return Err(PrefabApplyError::PendingRefresh.into()); }
            edit.replay(world, true)?;
            crate::hierarchy::refresh_group_order(world, false);
            let label = tx.label.clone();
            self.undo_stack.push(self.redo_stack.pop().expect("checked transaction"));
            return Ok(label);
        }
        sprite_shape_transaction::preflight(&tx.forward_ops)?;
        for op in &tx.forward_ops { transient::validate(world, op)?; }
        prefab_transaction::preflight_topology(world, &tx.forward_ops)?;
        preflight_mixed_patches(world, &tx.forward_ops, true)?;
        camera_follow_transaction::preflight(world, &tx.forward_ops)?;
        let tx = self.redo_stack.pop().ok_or(TxError::NothingToRedo)?;
        let label = tx.label.clone();
        let mut batch = TransactionBatch {
            label: tx.label,
            ops: tx.forward_ops,
        };
        let mut spawned = Vec::new();
        let mut inverse_ops = Vec::with_capacity(batch.ops.len());
        let hierarchy_changed = sorting_group_transaction::changes_hierarchy(&batch.ops);
        let mut effects = PatchEffects::new(batch.ops.len(), true);
        for (op, replay) in batch.ops.iter().zip(&tx.prefab_replay) {
            match prefab_transaction::replay(world, op, replay.as_ref(), &mut spawned, &mut effects, &mut inverse_ops, &tx.spawned_record_ids) {
                Ok(()) => {}
                Err(err) => {
                    self.redo_stack.push(CommittedTransaction { label: batch.label, forward_ops: batch.ops, ..tx });
                    let remapped = reverse_ops(world, inverse_ops, None);
                    effects.rollback(world, &remapped);
                    crate::hierarchy::refresh_group_order(world, hierarchy_changed);
                    self.rebind_history(&remapped, &restored_stable_ids(world, &remapped));
                    if let Some(clipboard) = clipboard { clipboard.rebind_scene_entities(&remapped); }
                    return Err(err);
                }
            }
        }
        if !spawned.is_empty() {
            restore_spawned_document_ids(world, &spawned, &tx.spawned_record_ids);
            let remapped = tx.spawned_entities.iter().zip(&spawned).map(|(old, &new)| (old.to_bits(), new)).collect();
            let stable_ids = restored_stable_ids(world, &remapped);
            joint_bindings::rebind_world(world, &remapped, &stable_ids);
            camera_follow::rebind_world(world, &remapped);
            sprite_ik_transaction::rebind_world(world, &remapped, &stable_ids);
            camera_stack::rebind_world(world, &remapped);
            crate::format::virtual_camera::rebind_world(world, &remapped);
            crate::format::lod_group::rebind_world(world, &remapped);
            crate::format::composite_2d::rebind_world(world, &remapped);
            self.rebind_history(&remapped, &stable_ids);
            if let Some(clipboard) = clipboard { clipboard.rebind_scene_entities(&remapped); }
        }
        camera_stack_transaction::prepare_ids(world, &mut batch.ops, &mut inverse_ops, &spawned);
        lod_group_transaction::prepare_ids(world, &mut batch.ops, &mut inverse_ops);
        if camera_follow_transaction::needs_document_ids(&batch.ops, world, &spawned) { crate::record_keys::assign_document_ids(world); }
        joint_3d_transaction::assign_target_ids(world, &batch.ops);
        composite_2d_transaction::prepare_ids(world, &mut inverse_ops);
        nav_3d::assign_link_ids(world, &inverse_ops);
        self.undo_stack.push(CommittedTransaction {
            id: tx.id,
            label: batch.label,
            spawned_entities: spawned,
            spawned_record_ids: Vec::new(),
            forward_ops: batch.ops,
            prefab_replay: tx.prefab_replay,
            inverse_ops,
            prefab_source_edit: None,
        });
        effects.publish(world);
        crate::hierarchy::refresh_group_order(world, hierarchy_changed);
        Ok(label)
    }
}

pub fn validate_mesh_material(m: &MeshRenderer) -> Result<(), TxError> {
    if !m.base_color.iter().chain(&m.emissive).chain(&m.uv_tiling).chain(&m.uv_offset).all(|v| v.is_finite()) {
        return Err(TxError::InvalidMeshMaterial("color, emission and UV values must be finite"));
    }
    if ![m.metallic, m.roughness, m.alpha_cutoff, m.base_color[3]].into_iter().all(|v| (0.0..=1.0).contains(&v)) {
        return Err(TxError::InvalidMeshMaterial("metallic, roughness, alpha and cutoff must be in 0..=1"));
    }
    if !m.normal_scale.is_finite() || m.normal_scale < 0.0 || m.shading_model > 3 {
        return Err(TxError::InvalidMeshMaterial("invalid normal scale or shading model"));
    }
    Ok(())
}

fn material_target(world: &World, bits: u64, material: &MeshRenderer) -> Result<(Entity, MeshRenderer), TxError> {
    validate_mesh_material(material)?;
    let entity = entity_from_bits(bits)?;
    let previous = world.get::<MeshRenderer>(entity).copied().ok_or(TxError::MissingMeshRenderer(bits))?;
    Ok((entity, previous))
}

mod mesh_textures;
#[cfg(test)]
mod mesh_texture_tests;
mod spot_light;
fn apply_single_op(
    world: &mut World,
    op: &SceneOp,
    spawned: &mut Vec<Entity>,
    effects: &mut PatchEffects,
) -> Result<InverseOp, TxError> {
    match op {
        SceneOp::PatchTileCells { entity_bits, edits } => effects.apply(world, entity_from_bits(*entity_bits)?, edits),
        SceneOp::SpawnTilemap { grid, layout } => {
            let created = tilemap_transaction::spawn(world, *grid, *layout)?;
            spawned.extend(&created);
            Ok(InverseOp::DespawnCanvas(created))
        }
        SceneOp::SetGridCellSize { entity_bits, .. } | SceneOp::SetGridLayout { entity_bits, .. } => {
            let entity = entity_from_bits(*entity_bits)?;
            let previous = get_grid(world, entity)?;
            let next = tilemap_transaction::edit_grid(previous, entity, op)?;
            if next == previous { return Ok(InverseOp::Noop); }
            *world.get_mut::<Grid2D>(entity).expect("validated Grid2D") = next;
            Ok(InverseOp::RestoreGrid2D(entity, previous))
        }
        SceneOp::SetTilemapStyle { entity_bits, style } => {
            let entity = entity_from_bits(*entity_bits)?;
            let previous = TilemapStyle::from(get_tilemap(world, entity)?);
            tilemap_transaction::validate_style(entity, style)?;
            if style == &previous { return Ok(InverseOp::Noop); }
            style.apply_to(&mut world.get_mut::<Tilemap>(entity).expect("validated Tilemap"));
            Ok(InverseOp::RestoreTilemapStyle(entity, previous))
        }
        SceneOp::SpawnCanvas(records) => {
            validate_canvas_spawn(world, records)?;
            let created: Vec<_> = records.iter().map(|record| record.allocate(world)).collect();
            for (record, &entity) in records.iter().zip(&created) {
                record.populate(world, entity, &created);
            }
            spawned.extend(&created);
            Ok(InverseOp::DespawnCanvas(created))
        }
        SceneOp::InstantiatePrefab { prefab, source, root_offset, canvas_parent } => {
            if let Some(parent) = canvas_parent { CanvasEntityTarget::Existing(*parent).validate(world, spawned.len())?; }
            let created = crate::instantiate_linked_prefab(world, prefab, source.clone(), me_base::Vec3::from_array(*root_offset))?;
            if let Some(parent) = canvas_parent {
                world.entity_mut(created[0]).insert((ParentEntity(*parent), crate::SceneActive(false)));
            }
            spawned.extend(&created);
            Ok(InverseOp::DespawnCanvas(created))
        }
        SceneOp::PasteSubtree { subtree, parent, root_offset } => {
            let created = subtree.spawn(world, *parent, *root_offset)?;
            spawned.extend(&created);
            Ok(InverseOp::DespawnCanvas(created))
        }
        SceneOp::AddCameraFollow2D { .. } | SceneOp::UpdateCameraFollow2D { .. } | SceneOp::RemoveCameraFollow2D { .. }
        | SceneOp::SwitchCameraFollow2DToOrthographic { .. } | SceneOp::SpawnCameraFollow2D { .. } | SceneOp::RemoveCamera3D { .. } =>
            camera_follow_transaction::apply(world, op, spawned),
        SceneOp::SetCameraActive { entity_bits, active } => camera_follow_transaction::set_active(world, *entity_bits, *active),
        SceneOp::SetVirtualCamera2D { entity_bits, camera, rig } => {
            let (entity, before) = crate::virtual_camera_2d::validate_author(world, *entity_bits, *camera, *rig)?;
            if before == (*camera, *rig) { return Ok(InverseOp::Noop); }
            crate::virtual_camera_2d::restore_author(world, entity, *camera, *rig);
            Ok(InverseOp::RestoreVirtualCamera(entity, before.0, before.1))
        }
        SceneOp::SetCameraStack2D { entity_bits, stack } => camera_stack_transaction::apply(world, *entity_bits, stack.as_ref()),
        SceneOp::SetLodGroup { entity_bits, group } => lod_group_transaction::apply(world, *entity_bits, group),
        SceneOp::RemoveLodGroup { entity_bits } => lod_group_transaction::remove(world, *entity_bits),
        SceneOp::SetPrefabLinks(_) | SceneOp::SetPrefabField { .. } | SceneOp::RevertPrefabField { .. } | SceneOp::RevertPrefabComponent { .. }
        | SceneOp::RevertPrefabInstance { .. } | SceneOp::RevertPrefabInstanceWithOrigin { .. } | SceneOp::UnpackPrefabInstance { .. } =>
            prefab_transaction::apply_command(world, op, spawned),
        SceneOp::SpawnSpotLight { name, translation } => Ok(spot_light::spawn(world, name, *translation, spawned)),
        SceneOp::SetSpotLight { entity_bits, light } => spot_light::set(world, *entity_bits, *light),
        SceneOp::SetLight3D { entity_bits, value } => light3d::set(world, *entity_bits, *value),
        SceneOp::SpawnParticle2D { local, sibling_index } => Ok(particle_2d_transaction::spawn(world, *local, *sibling_index, spawned)),
        SceneOp::EditParticle2D { entity_bits, edit } => {
            let inverse = particle_2d_transaction::apply(world, *entity_bits, edit)?;
            if let InverseOp::RestoreParticle(entity, Some(_)) = &inverse {
                effects.track_particle_edit(world, *entity);
            }
            Ok(inverse)
        }
        SceneOp::SetParticle3D { entity_bits, settings } => particle_3d::apply(world, *entity_bits, settings.as_deref()),
        SceneOp::SetNavMeshSurface3D { entity_bits, surface } => nav_3d::apply_surface(world, *entity_bits, surface),
        SceneOp::SetNavMeshLink3D { entity_bits, link } => nav_3d::apply_link(world, *entity_bits, *link),
        SceneOp::SetNavAgent3D { entity_bits, agent } => nav_3d::apply_agent(world, *entity_bits, *agent),
        SceneOp::EditTrail2D { entity_bits, edit } => trail_2d_transaction::apply(world, *entity_bits, edit),
        SceneOp::SpawnSpriteShape2D { local, sibling_index } => Ok(sprite_shape_transaction::spawn(world, *local, *sibling_index, spawned)),
        SceneOp::AddSpriteShape2D { entity_bits } => sprite_shape_transaction::Edit::Add.apply(world, *entity_bits),
        SceneOp::UpdateSpriteShape2D { entity_bits, shape } => sprite_shape_transaction::Edit::Update(shape).apply(world, *entity_bits),
        SceneOp::RemoveSpriteShape2D { entity_bits } => sprite_shape_transaction::Edit::Remove.apply(world, *entity_bits),
        SceneOp::SetLineRenderer2D { entity_bits, value } => {
            let entity = validate_line_renderer_2d(world, *entity_bits, value.as_deref())?;
            let previous = world.get::<me_render::LineRenderer2D>(entity);
            if previous == value.as_deref() { return Ok(InverseOp::Noop); }
            let inverse = InverseOp::RestoreLineRenderer2D(entity, previous.cloned().map(Box::new));
            restore_line_renderer_2d(world, entity, value.as_deref().cloned());
            Ok(inverse)
        }
        SceneOp::SetCanvasComponent { entity_bits, component } => {
            if matches!(component.as_ref(), CanvasComponentEdit::Light2D(_) | CanvasComponentEdit::ShadowCaster2D(_) | CanvasComponentEdit::Sprite(_)) {
                let live = world.get_entity_mut(entity_from_bits(*entity_bits)?).map_err(|_| TxError::UnknownEntity(*entity_bits))?;
                return Ok(lighting_transaction::exchange_component(live, component));
            }
            let inverse = apply_canvas_edit(world, *entity_bits, component)?;
            if matches!(component.as_ref(), CanvasComponentEdit::Active(Some(crate::SceneActive(false))))
                && !matches!(inverse, InverseOp::Noop) {
                effects.track_particle_hierarchy(world, entity_from_bits(*entity_bits)?);
            }
            Ok(inverse)
        }
        SceneOp::BindCanvasControl { owner, slot, target } => apply_control_binding(world, *owner, *slot, *target, spawned),
        SceneOp::AddLight2D { .. } | SceneOp::UpdateLight2D { .. } | SceneOp::RemoveLight2D { .. }
        | SceneOp::AddShadowCaster2D { .. } | SceneOp::UpdateShadowCaster2D { .. } | SceneOp::RemoveShadowCaster2D { .. }
        | SceneOp::SetSpriteLightMode { .. } => LightingOp::from_scene_op(op).apply(world),
        SceneOp::SetSharedSpriteSkeleton2D { entity_bits, value } => sprite_skin_2d_transaction::apply_shared(world, *entity_bits, value.as_ref()),
        SceneOp::SetSpriteIk2D { entity_bits, value } => sprite_ik_transaction::apply(world, *entity_bits, value.as_ref()),
        SceneOp::CreateSpriteIkTarget2D { host_bits, solver_id, name, local } => sprite_ik_transaction::create_target(world, *host_bits, *solver_id, name, *local, None, spawned),
        SceneOp::SetSpriteSkin2D { entity_bits, value } => sprite_skin_2d_transaction::apply(world, *entity_bits, value.as_ref()),
        SceneOp::SetAudioSource { entity_bits, value } => audio_transaction::apply_source(world, *entity_bits, value.as_ref()),
        SceneOp::SetAudioListener { entity_bits, present } => audio_transaction::apply_listener(world, *entity_bits, *present),
        SceneOp::SetAudioListenerState { entity_bits, value } => audio_transaction::apply_listener_state(world, *entity_bits, *value),
        SceneOp::SetPhysicsSettings2D(settings) => canvas_transaction::apply_physics_settings_2d(world, *settings),
        SceneOp::SetPhysicsMaterial2D { entity_bits, tilemap, material, path } => physics_material_2d::apply(world, *entity_bits, *tilemap, *material, path),
        SceneOp::SpawnPhysics3D { preset, local, sibling_index } => Ok(physics_3d_transaction::spawn(world, *preset, *local, *sibling_index, spawned)),
        SceneOp::EditJoint3D { entity_bits, edit } => joint_3d_transaction::apply(world, Entity::from_bits(*entity_bits), *edit),
        SceneOp::SetCompositeCollider2D { entity_bits, value } => composite_2d_transaction::set_group(world, *entity_bits, *value),
        SceneOp::SetCompositeMembers2D { group_bits, members } => composite_2d_transaction::set_members(world, *group_bits, members),
        SceneOp::SetPhysicsSettings3D(_) | SceneOp::SetRigidBody3D { .. } | SceneOp::SetCollider3D { .. } | SceneOp::SetColliderMaterial3D { .. }
        | SceneOp::SetSceneLayer { .. } | SceneOp::SetCollisionMasks3D { .. } => physics_3d_transaction::apply(world, op),
        SceneOp::SetScripts { entity_bits, before, after } => script_transaction::apply(world, *entity_bits, before, after),
        SceneOp::SpawnGltfModel { name, mesh, parent, triangle_count, translation, .. }
        | SceneOp::SpawnStaticGltfModel { name, mesh, parent, triangle_count, translation, .. } => {
            if let Some(parent) = parent && world.get_entity(*parent).is_err() { return Err(TxError::UnknownEntity(parent.to_bits())); }
            let info = crate::skinning_3d::ImportedGltfMesh { source_file: name.clone(), triangle_count: *triangle_count };
            let mut mesh = *mesh;
            if !matches!(op, SceneOp::SpawnGltfModel { skin: None, .. }) { mesh.mesh_id = crate::skinning_3d::UNRESOLVED_MESH; }
            let mut entity = world.spawn((SceneName(name.clone()), SceneTag("ImportedGLB".into()), mesh, info,
                LocalTransform::from_translation(Vec3::from_array(*translation)), WorldTransform::IDENTITY));
            if let SceneOp::SpawnGltfModel { skin: Some(skin), .. } = op { entity.insert(me_render::SkinnedMesh3D::from(skin.as_ref())); }
            if let SceneOp::SpawnStaticGltfModel { binding, .. } = op { entity.insert(binding.clone()); }
            if let Some(parent) = parent { entity.insert(ParentEntity(*parent)); }
            let entity = entity.id();
            spawned.push(entity);
            Ok(InverseOp::DespawnSpawned(entity))
        }
        SceneOp::SetSkinnedMesh3D { entity_bits, binding } => {
            let entity = entity_from_bits(*entity_bits)?;
            let mut skin = world.get_mut::<me_render::SkinnedMesh3D>(entity).ok_or(TxError::MissingSkinnedMesh3D(*entity_bits))?;
            let next = me_render::SkinnedMesh3D::from(binding.as_ref());
            if *skin == next { return Ok(InverseOp::Noop); }
            Ok(InverseOp::RestoreSkinBinding(entity, Box::new(std::mem::replace(&mut *skin, next))))
        }
        SceneOp::SpawnTimelineDirector { name, translation, parent } => {
            if let Some(parent) = parent && world.get_entity(*parent).is_err() {
                return Err(TxError::UnknownEntity(parent.to_bits()));
            }
            let mut director = world.spawn((
                SceneName(name.clone()),
                SceneTag("EditorCreated".into()),
                LocalTransform { translation: *translation, ..LocalTransform::IDENTITY },
                WorldTransform::IDENTITY,
                me_anim::TimelinePlayer { duration: 5.0, looping: true, ..Default::default() },
            ));
            if let Some(parent) = parent { director.insert(ParentEntity(*parent)); }
            let entity = director.id();
            spawned.push(entity);
            Ok(InverseOp::DespawnSpawned(entity))
        }
        SceneOp::SetTimelinePlayer { entity_bits, player } => {
            use crate::format::SerializedTimelinePlayer;
            let entity = entity_from_bits(*entity_bits)?;
            if world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(*entity_bits)); }
            let previous = world.get::<me_anim::TimelinePlayer>(entity);
            if previous.map(SerializedTimelinePlayer::from).as_ref() == player.as_deref() {
                return Ok(InverseOp::Noop);
            }
            let mut next = player.as_deref().map(SerializedTimelinePlayer::resolve);
            if let Some(next) = &mut next && let Some(previous) = previous {
                next.time = previous.time.clamp(0.0, next.duration.max(0.5));
            }
            let inverse = InverseOp::RestoreTimelinePlayer(entity, previous.cloned().map(Box::new));
            restore_legacy_component(world, entity, next);
            Ok(inverse)
        }
        SceneOp::SetAnimatorController { entity_bits, controller } => {
            use crate::format::SerializedAnimatorController;
            let entity = entity_from_bits(*entity_bits)?;
            if world.get_entity(entity).is_err() { return Err(TxError::UnknownEntity(*entity_bits)); }
            let previous = world.get::<me_anim::AnimatorController>(entity);
            if previous.map(SerializedAnimatorController::from).as_ref() == controller.as_deref() {
                return Ok(InverseOp::Noop);
            }
            let inverse = InverseOp::RestoreAnimatorController(entity, previous.cloned().map(Box::new));
            restore_legacy_component(world, entity, controller.as_deref().map(SerializedAnimatorController::resolve));
            crate::skinning_3d::invalidate_skinning_instance(world, entity);
            Ok(inverse)
        }
        SceneOp::SetAnimatorMotion3D { entity_bits, state, motion } => {
            let entity = entity_from_bits(*entity_bits)?;
            let before = replace_animator_motion(world, entity, state, motion.clone())
                .ok_or_else(|| TxError::MissingAnimatorState(*entity_bits, state.clone()))?;
            Ok(InverseOp::RestoreAnimatorMotion3D(entity, state.clone(), before))
        }
        SceneOp::Spawn {
            name, tag, translation, rotation, scale, mesh, point_light,
        } => {
            let mut ec = world.spawn((
                SceneName(name.clone()),
                SceneTag(tag.clone()),
                LocalTransform::from_trs(
                    Vec3::from_array(*translation),
                    Quat::from_array(*rotation),
                    Vec3::from_array(*scale),
                ),
                WorldTransform::IDENTITY,
            ));
            if let Some((mesh_id, base_color, metallic, roughness, shading_model)) = *mesh {
                ec.insert(MeshRenderer {
                    mesh_id,
                    base_color,
                    metallic,
                    roughness,
                    emissive: [0.0; 3],
                    shading_model,
                    ..Default::default()
                });
            }
            if let Some((color, intensity, range)) = *point_light {
                ec.insert(PointLight {
                    color,
                    intensity,
                    range,
                });
            }
            let e = ec.id();
            spawned.push(e);
            Ok(InverseOp::DespawnSpawned(e))
        }
        SceneOp::Despawn { entity_bits } => {
            let entity = entity_from_bits(*entity_bits)?;
            let affected = particle_2d_transaction::emitters_under(world, entity);
            let inverse = prefab_transaction::despawn(world, entity)?;
            effects.removed_particle_emitters(world, affected);
            Ok(inverse)
        }
        SceneOp::SetName { entity_bits, name } => {
            let e = Entity::from_bits(*entity_bits);
            let Ok(mut em) = world.get_entity_mut(e) else {
                return Err(TxError::UnknownEntity(*entity_bits));
            };
            let prev = em.get::<SceneName>().map(|s| s.0.clone()).unwrap_or_default();
            em.insert(SceneName(name.clone()));
            Ok(InverseOp::RestoreName(e, prev))
        }
        SceneOp::SetTransform {
            entity_bits,
            translation,
            rotation,
            scale,
        } => {
            let e = Entity::from_bits(*entity_bits);
            let local = LocalTransform { translation: *translation, rotation: *rotation, scale: *scale, ..LocalTransform::IDENTITY };
            tilemap_transaction::validate_transform_edit(world, e, local)?;
            let Ok(mut em) = world.get_entity_mut(e) else {
                return Err(TxError::UnknownEntity(*entity_bits));
            };
            let prev = em.get::<LocalTransform>().copied().unwrap_or_default();
            em.insert(local);
            Ok(InverseOp::RestoreTransform(e, prev))
        }
        SceneOp::WrapWithSpawnedParent { entity_bits, parent_index, new_local } => {
            let parent = CanvasEntityTarget::Spawned(*parent_index).resolve(world, spawned)?;
            sorting_group_transaction::wrap(world, *entity_bits, parent, *new_local, effects)
        }
        SceneOp::AddSortingGroup { .. } | SceneOp::UpdateSortingGroup { .. } | SceneOp::RemoveSortingGroup { .. }
        | SceneOp::ReparentEntity { .. } | SceneOp::ReorderSibling { .. } | SceneOp::SetParent { .. } => sorting_group_transaction::apply(world, op, effects),
        SceneOp::SetMeshMaterial { entity_bits, material, textures } => {
            let (entity, previous) = material_target(world, *entity_bits, material)?;
            let mut live = world.entity_mut(entity);
            let before = mesh_textures::nonempty(live.get::<crate::MeshTextureRefs>());
            let textures = mesh_textures::nonempty(textures.as_ref());
            let mut next = mesh_textures::material_on(previous, **material);
            mesh_textures::keep_unchanged_bindings(&mut next, &previous, textures, before);
            if next == previous && textures == before { return Ok(InverseOp::Noop); }
            let before = before.cloned();
            if next != previous { live.insert(next); }
            mesh_textures::write(&mut live, textures);
            Ok(InverseOp::RestoreMeshMaterial(entity, Box::new(previous), before))
        }
        SceneOp::SetMeshColor {
            entity_bits,
            base_color,
            metallic,
            roughness,
        } => {
            let e = Entity::from_bits(*entity_bits);
            let Ok(mut em) = world.get_entity_mut(e) else {
                return Err(TxError::UnknownEntity(*entity_bits));
            };
            let prev = em.get::<MeshRenderer>().copied();
            let mut next = prev.unwrap_or_default();
            next.base_color = *base_color;
            if let Some(m) = *metallic {
                next.metallic = m;
            }
            if let Some(r) = *roughness {
                next.roughness = r;
            }
            em.insert(next);
            Ok(InverseOp::RestoreMesh(e, prev))
        }
    }
}

fn restore_legacy_component<T: bevy_ecs::component::Component>(world: &mut World, entity: Entity, value: Option<T>) {
    let Ok(mut owner) = world.get_entity_mut(entity) else { return };
    if let Some(value) = value { owner.insert(value); } else { owner.remove::<T>(); }
}

fn replace_animator_motion(world: &mut World, entity: Entity, state: &str, motion: String) -> Option<String> {
    let mut controller = world.get_mut::<me_anim::AnimatorController>(entity)?;
    let node = controller.states.iter_mut().find(|node| node.name == state)?;
    let before = std::mem::replace(&mut node.motion, motion);
    crate::skinning_3d::invalidate_skinning_instance(world, entity);
    Some(before)
}

fn validate_line_renderer_2d(world: &World, bits: u64, value: Option<&me_render::LineRenderer2D>) -> Result<Entity, TxError> {
    let entity = entity_from_bits(bits)?;
    if world.get::<LocalTransform>(entity).is_none() { return Err(TxError::UnknownEntity(bits)); }
    if let Some(value) = value {
        value.validate().map_err(|field| TxError::InvalidLineRenderer2D { entity: bits, field: field.to_string() })?;
    }
    Ok(entity)
}

fn restore_line_renderer_2d(world: &mut World, entity: Entity, value: Option<me_render::LineRenderer2D>) {
    if let Ok(mut target) = world.get_entity_mut(entity) {
        if let Some(value) = value { target.insert(value); } else { target.remove::<me_render::LineRenderer2D>(); }
    }
}

#[cfg(test)]
mod tests;
