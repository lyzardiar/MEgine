//! Scene loader adapter and Orca JSON importer for editor and toolchain crates.
//!
//! Scene archives (`MSCEN114` binary and v114 RON) delegate directly to `me_scene::format`.
//! Legacy Orca JSON scene import helpers remain exported for editor/toolchain callers.

pub use me_scene::{
    AnimationDriver2D, AnimationTarget2D, AspectRatioFitter, BoolValueBinding, ButtonClickBinding,
    CameraTargetTexture, CanvasCameraBinding, CanvasEntityBinding, CanvasGroup, CanvasRenderMode,
    CanvasScaleMode, CanvasScaler, CanvasSpriteRef, ContentFitMode, ContentSizeFitter,
    DropdownOption, EntityRecord, FloatValueBinding, GridConstraint, GridLayout, GridStartAxis,
    GridStartCorner, InlineSpriteBinding, InlineSpriteRef, InputContentType, InputFieldEditStyle,
    InputLineType, InputTextBinding, IntValueBinding, LayoutAlignment, LayoutGroupKind,
    LayoutPadding, LinearLayout, LocalizedParamValue, LocalizedTextBinding, MeshTextureRef,
    MeshTextureRefs, NavAgent3D, NavMeshLink3D, NavMeshSurface3D, NavigationMode, PrefabAsset,
    PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, RectTransform, SCENE_SCHEMA_VERSION,
    SceneAsset, SceneName, ScrollMovementType, SelectableTransition, SerializedAnimationBinding2D,
    SerializedAnimationPlayer2D, SerializedAudioListener, SerializedAudioSource,
    SerializedCamera3D, SerializedCameraFollow2D, SerializedCameraStack2D, SerializedCanvasGroup,
    SerializedCompositeMember2D, SerializedFixedJoint2D, SerializedFixedJoint3D,
    SerializedHingeJoint2D, SerializedHingeJoint3D, SerializedLight2D, SerializedLodGroup,
    SerializedNavAgent3D, SerializedNavMeshSurface3D, SerializedPrefabLink, SerializedRectMask2D,
    SerializedRectTransform, SerializedScrollRect, SerializedShadowCaster2D,
    SerializedSkinnedMesh3D, SerializedSpriteMask2D, SerializedSpriteRenderer,
    SerializedSpriteSkin2D, SerializedUiButton, SerializedUiCanvas, SerializedUiDragSource,
    SerializedUiDropZone, SerializedUiDropdown, SerializedUiEventTrigger, SerializedUiImage,
    SerializedUiInputField, SerializedUiMask, SerializedUiNavigation, SerializedUiScrollbar,
    SerializedUiSlider, SerializedUiText, SerializedUiToggle, SerializedUiVirtualList,
    SliderDirection, UiButton, UiCanvas, UiDropdownData, UiImage, UiImageGradientDirection,
    UiImageLinearGradient, UiLayoutElement, UiLayoutGroup, UiNavigation, UiOutline, UiRawImage,
    UiShadow, UiText, UiTextAlignH, UiTextAlignV, UiTextAutoSize, UiTextLinks, UiTextOverflow,
    UiToggleGroup, prefab_diff, prefab_instance, restore_scene_snapshot, save_scene_ron,
    skinning_3d,
};
pub use me_scene::{capture_scene_document, save_scene_bin, scene_record_id};
pub use me_scene::format::{
    BinaryPreviewNode, SCENE_BIN_MAGIC, SceneFormatError, SceneLoadDiagnostics,
};

#[cfg(any(test, feature = "qa-harness"))]
pub mod edge_collider_2d_probe;
pub mod format;
pub mod legacy_camera;
pub mod legacy_directional_light;
pub mod legacy_environment;
pub mod legacy_pbr;
pub(crate) mod mesh_textures;
#[cfg(any(test, feature = "qa-harness"))]
pub mod particle_prewarm_evidence;
pub mod preview;
#[cfg(any(test, feature = "qa-harness"))]
pub mod trail_legacy_evidence;

pub use format::{
    decode_scene_bin, decode_scene_bin_with_diagnostics, decode_scene_ron,
    decode_scene_ron_with_diagnostics, load_scene_bin, load_scene_bin_bytes_with_diagnostics,
    load_scene_bin_with_diagnostics, load_scene_ron, load_scene_ron_bytes_with_diagnostics,
    load_scene_ron_with_diagnostics, prepare_scene_ron_save,
};
pub use preview::read_binary_scene_preview;
