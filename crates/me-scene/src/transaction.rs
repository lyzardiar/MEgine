//! Single source-of-truth transactional `TransactionLog` shared by `me-agent` and `me-editor` (`Ctrl+Z`).
//!
//! Every `TransactionBatch` is validated via `dry_run`, applied atomically, records exact
//! inverse operations for 1-click Undo/Redo, and rolls back with zero dirty state on error.

#[path = "canvas_transaction.rs"]
mod canvas_transaction;
mod history;
mod dry_run;
mod transient;
pub(crate) use transient::reject_transient;
mod reverse;
use reverse::{rebind_entity, restored_stable_ids, reverse_ops};
#[path = "audio_transaction.rs"] mod audio_transaction;
#[path = "particle_2d_transaction.rs"] mod particle_2d_transaction;
pub use particle_2d_transaction::ParticleEdit;
mod particle_3d;
#[path = "trail_2d_transaction.rs"]
mod trail_2d_transaction;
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
pub use canvas_transaction::{CanvasComponentEdit, CanvasEntityTarget, CanvasSpawn, CanvasSpawnParent};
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
use tilemap_transaction::{PatchEffects, PatchPreview, entity_from_bits};
use bevy_ecs::prelude::*;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
use me_ecs::tilemap::{Grid2D, GridLayout2D, TileCellEdit, Tilemap, TilemapError};
use me_physics::{Collider3D, CompositeCollider2D, PhysicsSettings2D, PhysicsSettings3D, RigidBody3D, set_physics_settings_2d};
use me_render::{Camera3D, CameraFollow2D, CameraStack2D, Light2D, LightMode2D, MeshRenderer, PointLight, ShadowCaster2D, SpriteRenderer};
use me_script::model::ScriptComponents;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, thiserror::Error)]
pub enum TxError {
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
    #[error("2D gravity must contain only finite values")]
    InvalidPhysicsGravity,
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
    #[error("entity {0} has no SkinnedMesh3D")]
    MissingSkinnedMesh3D(u64),
    #[error("entity {0} has no Animator state '{1}'")]
    MissingAnimatorState(u64, String),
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
    SpawnParticle2D { local: LocalTransform, sibling_index: u32 },
    #[serde(skip)]
    EditParticle2D { entity_bits: u64, edit: ParticleEdit },
    SetParticle3D { entity_bits: u64, settings: Option<Box<me_vfx::ParticleSystem3D>> },
    #[serde(skip)]
    EditTrail2D { entity_bits: u64, edit: TrailEdit },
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
    SpawnGltfModel { name: String, mesh: MeshRenderer, skin: Option<Box<crate::SerializedSkinnedMesh3D>>, parent: Option<Entity>, triangle_count: usize },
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
    AddLight2D { entity_bits: u64, light: Light2D },
    UpdateLight2D { entity_bits: u64, light: Light2D },
    RemoveLight2D { entity_bits: u64 },
    AddShadowCaster2D { entity_bits: u64, caster: ShadowCaster2D },
    UpdateShadowCaster2D { entity_bits: u64, caster: ShadowCaster2D },
    RemoveShadowCaster2D { entity_bits: u64 },
    SetSpriteLightMode { entity_bits: u64, light_mode: LightMode2D },
    /// Author binding only. Renderer repairs can share the same batch via CanvasComponentEdit::Sprite.
    SetSharedSpriteSkeleton2D { entity_bits: u64, value: Option<me_render::sprite_skin::SharedSpriteSkeleton2D> },
    SetSpriteIk2D { entity_bits: u64, value: Option<crate::SerializedSpriteIk2D> },
    SetSpriteSkin2D { entity_bits: u64, value: Option<SerializedSpriteSkin2D> },
    SetAudioSource { entity_bits: u64, value: Option<crate::SerializedAudioSource> },
    SetAudioListener { entity_bits: u64, present: bool },
    SetAudioListenerState { entity_bits: u64, value: Option<crate::SerializedAudioListener> },
    SetPhysicsSettings2D(PhysicsSettings2D),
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
    RestoreCamera3D(Entity, Camera3D),
    RestorePrefabLinks(Vec<(Entity, Option<crate::PrefabInstanceNode>)>),
    RestorePrefabOverrides(Entity, std::collections::BTreeSet<String>),
    RestorePrefabNode(Box<prefab_transaction::PrefabNodeSnapshot>),
    RestorePrefabInstance(Box<prefab_transaction::PrefabInstanceBefore>),
    RestoreParticle(Entity, Option<Box<me_vfx::ParticleSystem2D>>),
    RestoreParticle3D(Entity, Option<Box<me_vfx::ParticleSystem3D>>),
    RestoreTrail(Entity, Option<Box<me_render::TrailRenderer2D>>),
    RestoreCanvasComponent(Entity, Box<CanvasComponentEdit>, canvas_transaction::AddedDependency),
    RestoreControlBinding(Entity, CanvasBindingSlot, RuntimeCanvasEntityBinding),
    RestoreScripts(Entity, ScriptComponents),
    RestoreLightingComponent(Entity, Box<LightingComponentBefore>),
    RestoreSpriteLightMode(Entity, LightMode2D),
    RestoreSpriteIk2D(Entity, Option<crate::SerializedSpriteIk2D>),
    RestoreSpriteSkin2D(Entity, Option<SerializedSpriteSkin2D>),
    RestoreSharedSpriteSkeleton2D(Entity, Option<me_render::sprite_skin::SharedSpriteSkeleton2D>),
    RestoreAudioSource(Entity, Option<crate::SerializedAudioSource>),
    RestoreAudioListener(Entity, Option<crate::SerializedAudioListener>),
    DespawnSpawned(Entity),
    RespawnRemoved(Box<RemovedEntity>),
    RestoreName(Entity, String),
    RestoreTransform(Entity, LocalTransform),
    RestoreParent(Entity, Option<Entity>),
    RestoreMesh(Entity, Option<MeshRenderer>),
    RestoreSkinBinding(Entity, Box<me_render::SkinnedMesh3D>),
    RestoreAnimatorMotion3D(Entity, String, String),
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
    pub fn apply(
        &mut self,
        world: &mut World,
        mut batch: TransactionBatch,
    ) -> Result<(u64, Vec<Entity>), TxError> {
        for op in &batch.ops { transient::validate(world, op)?; }
        prefab_transaction::preflight_topology(world, &batch.ops)?;
        preflight_mixed_patches(world, &batch.ops, false)?;
        camera_follow_transaction::preflight(world, &batch.ops)?;
        let mut inverse_ops = Vec::with_capacity(batch.ops.len());
        let mut spawned_entities = Vec::new();
        let mut effects = PatchEffects::new(batch.ops.len(), false);

        let mut prefab_replay = Vec::with_capacity(batch.ops.len());
        for op in &batch.ops {
            match prefab_transaction::apply_tracked(world, op, &mut spawned_entities, &mut effects, &mut inverse_ops) {
                Ok(replay) => prefab_replay.push(replay),
                Err(err) => {
                    // Atomic rollback of partially applied ops
                    let remapped = reverse_ops(world, inverse_ops, None);
                    effects.rollback(world, &remapped);
                    crate::hierarchy::refresh_group_order(world);
                    self.rebind_history(&remapped, &restored_stable_ids(world, &remapped));
                    return Err(err);
                }
            }
        }

        if inverse_ops.iter().all(|op| matches!(op, InverseOp::Noop)) {
            return Ok((NOOP_TRANSACTION_ID, spawned_entities));
        }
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
        crate::hierarchy::refresh_group_order(world);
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
        let tx = self.undo_stack.last().ok_or(TxError::NothingToUndo)?;
        if let Some(edit) = &tx.prefab_source_edit {
            if self.pending_prefab_source_edits.iter().any(|pending| pending.conflicts_with(edit)) { return Err(PrefabApplyError::PendingRefresh.into()); }
            edit.replay(world, false)?;
            crate::hierarchy::refresh_group_order(world);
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
        self.redo_stack.push(tx);
        effects.publish(world);
        crate::hierarchy::refresh_group_order(world);
        let mut restored: Vec<_> = remapped.into_iter().collect();
        restored.sort_unstable_by_key(|(old, _)| *old);
        Ok((label, restored.into_iter().map(|(_, entity)| entity).collect()))
    }

    pub fn redo(&mut self, world: &mut World) -> Result<String, TxError> {
        let tx = self.redo_stack.last().ok_or(TxError::NothingToRedo)?;
        if let Some(edit) = &tx.prefab_source_edit {
            if self.pending_prefab_source_edits.iter().any(|pending| pending.conflicts_with(edit)) { return Err(PrefabApplyError::PendingRefresh.into()); }
            edit.replay(world, true)?;
            crate::hierarchy::refresh_group_order(world);
            let label = tx.label.clone();
            self.undo_stack.push(self.redo_stack.pop().expect("checked transaction"));
            return Ok(label);
        }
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
        let mut effects = PatchEffects::new(batch.ops.len(), true);
        for (op, replay) in batch.ops.iter().zip(&tx.prefab_replay) {
            match prefab_transaction::replay(world, op, replay.as_ref(), &mut spawned, &mut effects, &mut inverse_ops) {
                Ok(()) => {}
                Err(err) => {
                    self.redo_stack.push(CommittedTransaction { label: batch.label, forward_ops: batch.ops, ..tx });
                    let remapped = reverse_ops(world, inverse_ops, None);
                    effects.rollback(world, &remapped);
                    crate::hierarchy::refresh_group_order(world);
                    self.rebind_history(&remapped, &restored_stable_ids(world, &remapped));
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
        }
        camera_stack_transaction::prepare_ids(world, &mut batch.ops, &mut inverse_ops, &spawned);
        lod_group_transaction::prepare_ids(world, &mut batch.ops, &mut inverse_ops);
        if camera_follow_transaction::needs_document_ids(&batch.ops, world, &spawned) { crate::record_keys::assign_document_ids(world); }
        joint_3d_transaction::assign_target_ids(world, &batch.ops);
        composite_2d_transaction::prepare_ids(world, &mut inverse_ops);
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
        crate::hierarchy::refresh_group_order(world);
        Ok(label)
    }
}

fn is_tile_patch(op: &SceneOp) -> bool { matches!(op, SceneOp::PatchTileCells { .. }) }

fn preflight_mixed_patches(world: &World, ops: &[SceneOp], replay: bool) -> Result<(), TxError> {
    if ops.len() > 1 && ops.iter().any(is_tile_patch) {
        let mut preview = PatchPreview::forward(world, ops, replay);
        for op in ops { preview.step(op)?; }
    }
    Ok(())
}

fn get_grid(world: &World, entity: Entity) -> Result<Grid2D, TxError> {
    let live = world.get_entity(entity).map_err(|_| TxError::UnknownEntity(entity.to_bits()))?;
    live.get::<Grid2D>().copied().ok_or_else(|| tilemap_transaction::invalid(entity, "missing Grid2D"))
}

fn get_tilemap(world: &World, entity: Entity) -> Result<&Tilemap, TxError> {
    let live = world.get_entity(entity).map_err(|_| TxError::UnknownEntity(entity.to_bits()))?;
    world.get::<Tilemap>(live.id()).ok_or_else(|| tilemap_transaction::invalid(entity, "missing Tilemap"))
}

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
        SceneOp::SetPrefabLinks(_) | SceneOp::SetPrefabField { .. } | SceneOp::RevertPrefabField { .. } | SceneOp::RevertPrefabComponent { .. }
        | SceneOp::RevertPrefabInstance { .. } | SceneOp::RevertPrefabInstanceWithOrigin { .. } | SceneOp::UnpackPrefabInstance { .. } =>
            prefab_transaction::apply_command(world, op, spawned),
        SceneOp::SpawnParticle2D { local, sibling_index } => Ok(particle_2d_transaction::spawn(world, *local, *sibling_index, spawned)),
        SceneOp::EditParticle2D { entity_bits, edit } => particle_2d_transaction::apply(world, *entity_bits, edit),
        SceneOp::SetParticle3D { entity_bits, settings } => particle_3d::apply(world, *entity_bits, settings.as_deref()),
        SceneOp::EditTrail2D { entity_bits, edit } => trail_2d_transaction::apply(world, *entity_bits, edit),
        SceneOp::SetCanvasComponent { entity_bits, component } => {
            if matches!(component.as_ref(), CanvasComponentEdit::Light2D(_) | CanvasComponentEdit::ShadowCaster2D(_) | CanvasComponentEdit::Sprite(_)) {
                let live = world.get_entity_mut(entity_from_bits(*entity_bits)?).map_err(|_| TxError::UnknownEntity(*entity_bits))?;
                return Ok(lighting_transaction::exchange_component(live, component));
            }
            apply_canvas_edit(world, *entity_bits, component)
        }
        SceneOp::BindCanvasControl { owner, slot, target } => apply_control_binding(world, *owner, *slot, *target, spawned),
        SceneOp::AddLight2D { .. } | SceneOp::UpdateLight2D { .. } | SceneOp::RemoveLight2D { .. }
        | SceneOp::AddShadowCaster2D { .. } | SceneOp::UpdateShadowCaster2D { .. } | SceneOp::RemoveShadowCaster2D { .. }
        | SceneOp::SetSpriteLightMode { .. } => LightingOp::from_scene_op(op).apply(world),
        SceneOp::SetSharedSpriteSkeleton2D { entity_bits, value } => sprite_skin_2d_transaction::apply_shared(world, *entity_bits, value.as_ref()),
        SceneOp::SetSpriteIk2D { entity_bits, value } => sprite_ik_transaction::apply(world, *entity_bits, value.as_ref()),
        SceneOp::SetSpriteSkin2D { entity_bits, value } => sprite_skin_2d_transaction::apply(world, *entity_bits, value.as_ref()),
        SceneOp::SetAudioSource { entity_bits, value } => audio_transaction::apply_source(world, *entity_bits, value.as_ref()),
        SceneOp::SetAudioListener { entity_bits, present } => audio_transaction::apply_listener(world, *entity_bits, *present),
        SceneOp::SetAudioListenerState { entity_bits, value } => audio_transaction::apply_listener_state(world, *entity_bits, *value),
        SceneOp::SetPhysicsSettings2D(settings) => canvas_transaction::apply_physics_settings_2d(world, *settings),
        SceneOp::SpawnPhysics3D { preset, local, sibling_index } => Ok(physics_3d_transaction::spawn(world, *preset, *local, *sibling_index, spawned)),
        SceneOp::EditJoint3D { entity_bits, edit } => joint_3d_transaction::apply(world, Entity::from_bits(*entity_bits), *edit),
        SceneOp::SetCompositeCollider2D { entity_bits, value } => composite_2d_transaction::set_group(world, *entity_bits, *value),
        SceneOp::SetCompositeMembers2D { group_bits, members } => composite_2d_transaction::set_members(world, *group_bits, members),
        SceneOp::SetPhysicsSettings3D(_) | SceneOp::SetRigidBody3D { .. } | SceneOp::SetCollider3D { .. }
        | SceneOp::SetSceneLayer { .. } | SceneOp::SetCollisionMasks3D { .. } => physics_3d_transaction::apply(world, op),
        SceneOp::SetScripts { entity_bits, before, after } => script_transaction::apply(world, *entity_bits, before, after),
        SceneOp::SpawnGltfModel { name, mesh, skin, parent, triangle_count } => {
            if let Some(parent) = parent && world.get_entity(*parent).is_err() { return Err(TxError::UnknownEntity(parent.to_bits())); }
            let info = crate::skinning_3d::ImportedGltfMesh { source_file: name.clone(), triangle_count: *triangle_count };
            let mut entity = world.spawn((SceneName(name.clone()), SceneTag("ImportedGLB".into()), *mesh, info, LocalTransform::IDENTITY, WorldTransform::IDENTITY));
            if let Some(skin) = skin { entity.insert(me_render::SkinnedMesh3D::from(skin.as_ref())); }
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
        SceneOp::SetAnimatorMotion3D { entity_bits, state, motion } => {
            let entity = entity_from_bits(*entity_bits)?;
            let before = replace_animator_motion(world, entity, state, motion.clone())
                .ok_or_else(|| TxError::MissingAnimatorState(*entity_bits, state.clone()))?;
            Ok(InverseOp::RestoreAnimatorMotion3D(entity, state.clone(), before))
        }
        SceneOp::Spawn {
            name,
            tag,
            translation,
            rotation,
            scale,
            mesh,
            point_light,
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
        SceneOp::Despawn { entity_bits } => prefab_transaction::despawn(world, entity_from_bits(*entity_bits)?),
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
        SceneOp::SetParent {
            entity_bits,
            parent_bits,
        } => {
            let e = Entity::from_bits(*entity_bits);
            if world.get_entity(e).is_err() {
                return Err(TxError::UnknownEntity(*entity_bits));
            }
            let new_parent = match *parent_bits {
                Some(p) if p == *entity_bits => return Err(TxError::InvalidParent(*entity_bits)),
                Some(p) => {
                    let pe = Entity::from_bits(p);
                    if world.get_entity(pe).is_err() {
                        return Err(TxError::UnknownEntity(p));
                    }
                    // Reject ancestor -> descendant parenting cycles
                    let mut walk = Some(pe);
                    while let Some(cur) = walk {
                        if cur == e {
                            return Err(TxError::InvalidParent(*entity_bits));
                        }
                        walk = world.get::<ParentEntity>(cur).map(|par| par.0);
                    }
                    Some(pe)
                }
                None => None,
            };
            let prev = world.get::<ParentEntity>(e).map(|p| p.0);
            if let Some(pe) = new_parent {
                world.entity_mut(e).insert(ParentEntity(pe));
            } else {
                world.entity_mut(e).remove::<ParentEntity>();
            }
            Ok(InverseOp::RestoreParent(e, prev))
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

fn replace_animator_motion(world: &mut World, entity: Entity, state: &str, motion: String) -> Option<String> {
    let mut controller = world.get_mut::<me_anim::AnimatorController>(entity)?;
    let node = controller.states.iter_mut().find(|node| node.name == state)?;
    let before = std::mem::replace(&mut node.motion, motion);
    crate::skinning_3d::invalidate_skinning_instance(world, entity);
    Some(before)
}

fn apply_inverse_op(world: &mut World, inv: InverseOp, rollback: bool) -> Option<(Entity, Entity)> {
    match inv {
        InverseOp::Noop | InverseOp::PatchTileCells(..) => {}
        InverseOp::RestorePrefabInstance(_) => unreachable!("instance inverses expand in reverse_ops"),
        InverseOp::RestorePrefabNode(snapshot) => snapshot.restore(world),
        InverseOp::RestorePrefabOverrides(entity, previous) => {
            if let Some(mut node) = world.get_mut::<crate::PrefabInstanceNode>(entity) { node.overridden_fields = previous; }
        }
        InverseOp::RestorePrefabLinks(links) => prefab_transaction::restore_links(world, links),
        InverseOp::RestoreGrid2D(entity, grid) => {
            if let Some(mut live) = world.get_mut::<Grid2D>(entity) { *live = grid; }
        }
        InverseOp::RestoreTilemapStyle(entity, style) => {
            if let Some(mut live) = world.get_mut::<Tilemap>(entity) { style.apply_to(&mut live); }
        }
        InverseOp::DespawnCanvas(entities) => {
            let sync = joint_bindings::mark_targets_removed(world, &entities);
            for entity in entities.into_iter().rev() {
                crate::format::composite_2d::DetachedMembers::detach(world, entity);
                world.despawn(entity);
            }
            if sync { joint_bindings::sync_runtime_3d(world); }
        }
        InverseOp::RestoreCameraFollow(entity, previous) => previous.restore(world, entity),
        InverseOp::RestoreVirtualCamera(entity, camera, rig) => crate::virtual_camera_2d::restore_author(world, entity, camera, rig),
        InverseOp::RestoreCameraStack(entity, previous) => camera_stack_transaction::restore(world, entity, previous),
        InverseOp::RestoreLodGroup(entity, previous) => lod_group_transaction::restore(world, entity, previous),
        InverseOp::RestoreCamera3D(entity, previous) => if let Ok(mut owner) = world.get_entity_mut(entity) { owner.insert(previous); },
        InverseOp::RestoreParticle(entity, previous) => particle_2d_transaction::restore(world, entity, previous),
        InverseOp::RestoreParticle3D(entity, previous) => particle_3d::restore(world, entity, previous.map(|value| *value)),
        InverseOp::RestoreTrail(entity, previous) => trail_2d_transaction::restore(world, entity, previous.map(|value| *value)),
        InverseOp::RestoreCanvasComponent(entity, component, added) => canvas_transaction::restore_canvas_edit(world, entity, &component, added),
        InverseOp::RestoreLightingComponent(entity, before) => before.restore(world, entity),
        InverseOp::RestoreSpriteLightMode(entity, light_mode) => {
            if let Some(mut sprite) = world.get_mut::<SpriteRenderer>(entity) { sprite.light_mode = light_mode; }
        }
        InverseOp::RestoreAudioSource(entity, value) => audio_transaction::restore_source(world, entity, value.as_ref()),
        InverseOp::RestoreAudioListener(entity, value) => audio_transaction::restore_listener(world, entity, value),
        InverseOp::RestoreSharedSpriteSkeleton2D(entity, value) => sprite_skin_2d_transaction::restore_shared(world, entity, value.as_ref()),
        InverseOp::RestoreSpriteIk2D(entity, value) => sprite_ik_transaction::restore(world, entity, value.as_ref()),
        InverseOp::RestoreSpriteSkin2D(entity, value) => sprite_skin_2d_transaction::restore(world, entity, value.as_ref()),
        InverseOp::RestorePhysicsSettings2D(settings) => set_physics_settings_2d(world, settings),
        InverseOp::RestorePhysics3D(before) => before.restore(world),
        InverseOp::RestoreJoint3D(before) => before.restore(world),
        InverseOp::RestoreComposite2D(before) => before.restore(world),
        InverseOp::RestoreControlBinding(entity, slot, binding) => slot.set(world, entity, binding),
        InverseOp::RestoreScripts(entity, scripts) => script_transaction::restore(world, entity, scripts, rollback),
        InverseOp::RestoreSkinBinding(entity, binding) => {
            if let Ok(mut entity) = world.get_entity_mut(entity) { entity.insert(*binding); }
        }
        InverseOp::RestoreAnimatorMotion3D(entity, state, motion) => { replace_animator_motion(world, entity, &state, motion); }
        InverseOp::DespawnSpawned(e) => {
            let sync = joint_bindings::mark_targets_removed(world, &[e]);
            crate::format::composite_2d::DetachedMembers::detach(world, e);
            let _ = world.despawn(e);
            if sync { joint_bindings::sync_runtime_3d(world); }
        }
        InverseOp::RespawnRemoved(removed) => return Some(removed.restore(world)),
        InverseOp::RestoreName(e, prev) => {
            if let Ok(mut em) = world.get_entity_mut(e) {
                em.insert(SceneName(prev));
            }
        }
        InverseOp::RestoreTransform(e, prev) => {
            if let Ok(mut em) = world.get_entity_mut(e) {
                em.insert(prev);
            }
        }
        InverseOp::RestoreParent(e, prev) => {
            if let Ok(mut em) = world.get_entity_mut(e) {
                if let Some(p) = prev {
                    em.insert(ParentEntity(p));
                } else {
                    em.remove::<ParentEntity>();
                }
            }
        }
        InverseOp::RestoreMesh(e, prev) => {
            if let Ok(mut em) = world.get_entity_mut(e) {
                if let Some(mesh) = prev { em.insert(mesh); } else { em.remove::<MeshRenderer>(); }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
