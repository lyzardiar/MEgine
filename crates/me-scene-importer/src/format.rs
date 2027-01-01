//! Current-schema (`MSCEN114` / v114 RON) scene archive entry points delegated to `me_scene::format`.

pub use me_scene::format::{
    BinaryPreviewNode, CanvasRendererSettings, EntityRecord, PhysicsMaterial2DPaths, PrefabAsset,
    PrefabOverride, PreparedSceneRestore, SCENE_BIN_MAGIC, SCENE_SCHEMA_VERSION, SceneAsset,
    SceneFormatError, SceneLoadDiagnostics, SerializedAnimatorController, SerializedCamera3D,
    SerializedCameraFollow2D, SerializedCameraStack2D, SerializedCameraStackOverlay2D,
    SerializedColorGradingSettings, SerializedCompositeMember2D, SerializedDirLight,
    SerializedDistanceJoint2D, SerializedDistanceJoint3D, SerializedFixedJoint2D,
    SerializedFixedJoint3D, SerializedGrid2D, SerializedGridLayout2D, SerializedHingeJoint2D,
    SerializedHingeJoint3D, SerializedLight2D, SerializedLodFadeMode, SerializedLodGroup,
    SerializedLodLevel, SerializedLodMemberRef, SerializedMeshRenderer,
    SerializedParticleSystem2D, SerializedParticleSystem3D, SerializedPointLight,
    SerializedPostProcessVolume3D, SerializedPostProcessVolumeShape, SerializedPrismaticJoint2D,
    SerializedPrismaticJoint3D, SerializedRectMask2D, SerializedRectTransform,
    SerializedRelativeBodyBinding2D, SerializedRelativeJoint2D, SerializedScrollRect,
    SerializedShadowCaster2D, SerializedSkinnedMesh3D, SerializedSpringJoint2D,
    SerializedSpringJoint3D, SerializedSpriteIk2D, SerializedSpriteMask2D,
    SerializedSpriteRenderer, SerializedSpriteShape2D, SerializedSpriteSkin2D, SerializedTileCell,
    SerializedTileChunk, SerializedTileRef, SerializedTilemap, SerializedTimelinePlayer,
    SerializedTwoBoneIkChain2D, SerializedUiButton, SerializedUiCanvas, SerializedUiDropdown,
    SerializedUiImage, SerializedUiInputField, SerializedUiMask, SerializedUiNavigation,
    SerializedUiSlider, SerializedUiText, SerializedUiToggle, SerializedVignetteSettings,
    SerializedVirtualCameraRig2D, capture_scene_document, capture_scene_snapshot, encode_scene_bin,
    instantiate_prefab, instantiate_prefab_with_map, physics_material, prepare_scene_restore,
    prepare_scene_ron_canonical, restore_scene_snapshot, save_scene_bin, scene_for_save,
    try_restore_scene_snapshot, validate_scene_for_restore,
};
pub use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal};
pub use me_physics::{
    AreaDirectionalForce2D, BuoyancyEffector2D, Collider2D, Collider3D, CompositeCollider2D,
    CompositeMember2D, ConstantForce2D, OneWayPlatform2D, PhysicsSettings2D, PhysicsSettings3D,
    RigidBody2D, RigidBody3D, SerializedTilemapCollider2D, SurfaceEffector2D,
};
pub use me_render::sprite_skin::{SharedSpriteSkeleton2D, SpriteSkin2D};
pub use me_render::{LineRenderer2D, MeshRenderer, SpriteRenderer};
pub use me_scene::{
    AspectRatioFitter, CanvasScaler, ContentSizeFitter, RectTransform, SerializedAnimationPlayer2D,
    SerializedAudioListener, SerializedAudioSource, SerializedCanvasGroup, SerializedUiScrollbar,
    UiImage, UiLayoutElement, UiLayoutGroup, UiOutline, UiShadow, UiText, UiTextLinks,
    UiTextOverflow, UiToggleGroup,
};
pub use me_script::model::ScriptSlot;
pub use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};

pub mod binary;
mod ron_io;

pub use binary::{
    decode_scene_bin, decode_scene_bin_with_diagnostics, load_scene_bin,
    load_scene_bin_bytes_with_diagnostics, load_scene_bin_with_diagnostics,
};
pub use crate::preview::read_binary_scene_preview;
pub use ron_io::{
    decode_scene_ron, decode_scene_ron_with_diagnostics, load_scene_ron,
    load_scene_ron_bytes_with_diagnostics, load_scene_ron_with_diagnostics, prepare_scene_ron_save,
    save_scene_ron,
};

#[cfg(test)]
mod tests;
