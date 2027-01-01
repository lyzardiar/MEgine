use super::PrefabApplyError;
use crate::{CanvasBindingError, CanvasBindingSlot};
use me_ecs::tilemap::TilemapError;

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
    #[error("Image Pixels Per Unit Multiplier must be finite and within 0.01..=100.0")]
    InvalidImagePixelsPerUnitMultiplier,
    #[error("Text Linear Gradient requires a known direction and finite RGBA channels within 0..=1")]
    InvalidTextLinearGradient,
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
    Rig3D(#[from] crate::RigEditError3D),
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
    #[error("invalid navigation agent field: {0}")]
    InvalidNavAgentField(&'static str),
    #[error("navigation obstacle center must be finite and size must be finite and positive")]
    InvalidNavObstacle3D,
    #[error("invalid decal projector settings")]
    InvalidDecalProjector,
    #[error("invalid reflection probe settings")]
    InvalidReflectionProbe,
    #[error("invalid advanced PBR settings")]
    InvalidAdvancedPbr3D,
    #[error("invalid morph targets settings")]
    InvalidMorphTargets3D,
    #[error("invalid humanoid avatar settings")]
    InvalidHumanoidAvatar3D,
    #[error("invalid timeline director settings")]
    InvalidTimelineDirector,
    #[error("invalid terrain 3D settings")]
    InvalidTerrain3D,
    #[error("invalid baked lightmap 3D settings")]
    InvalidBakedLightmap3D,
    #[error("invalid behavior tree agent 3D settings")]
    InvalidBehaviorTreeAgent3D,
    #[error("invalid AI perception 3D settings")]
    InvalidAiPerception3D,
    #[error("invalid AI stimulus source 3D settings")]
    InvalidAiStimulusSource3D,
    #[error("invalid vehicle 3D settings")]
    InvalidVehicle3D,
    #[error("invalid cloth 3D settings")]
    InvalidCloth3D,
    #[error("invalid soft body 3D settings")]
    InvalidSoftBody3D,
    #[error("invalid network object 3D settings")]
    InvalidNetworkObject3D,
    #[error("invalid network transform 3D settings")]
    InvalidNetworkTransform3D,
    #[error("invalid post-process volume settings")]
    InvalidPostProcessVolume3D,
    #[error("a joint cannot connect to its own entity")]
    InvalidJointSelfConnection,
    #[error("invalid 2D hinge limits or motor")]
    InvalidHingeJoint2D,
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
    #[error("entity {0} has no Particle System 3D")]
    MissingParticle3DComponent(u64),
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
    #[error("entity {0}: invalid 3D animator motion: {1}")]
    InvalidAnimatorMotion(u64, String),
    #[error("entity {0}: invalid Timeline key curves: {1}")]
    InvalidTimelineCurves(u64, String),
    #[error("invalid Canvas Animator motion: {0}")]
    InvalidCanvasAnimatorMotion(String),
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
    #[error("This history entry requires the editor to replay it")]
    EditorHistory,
    #[error("entity {entity}: {reason}")]
    InvalidTileLayer { entity: u64, reason: String },
    #[error(transparent)]
    TilePatch(#[from] TilemapError),
    #[error(transparent)]
    SceneFormat(#[from] crate::format::SceneFormatError),
}
