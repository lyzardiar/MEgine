//! Legacy scene compatibility adapter for editor and toolchain crates.
//!
//! Reads and upgrades archived scene versions prior to `me_scene::SCENE_SCHEMA_VERSION`
//! (`MSCENE03`–`MSCENE99`, unprefixed v2 binary, and v2–v99 RON) as well as legacy
//! Orca JSON scenes. Runtime players and `me-scene` itself only accept the current format.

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
    UiImageLinearGradient, UiLayoutElement, UiLayoutGroup, UiOutline, UiRawImage, UiShadow,
    UiText, UiTextAlignH, UiTextAlignV, UiTextAutoSize, UiTextLinks, UiTextOverflow, UiToggleGroup,
    UiNavigation, prefab_diff, prefab_instance, restore_scene_snapshot, save_scene_ron, skinning_3d,
};
pub use me_scene::{capture_scene_document, save_scene_bin, scene_record_id};
#[cfg(test)]
pub(crate) use me_scene::{
    AspectRatioFitMode, CanvasBindingError, CanvasBindingSlot, CanvasComponentEdit, CanvasEdit,
    HierarchyOrder, InlineSpriteBindingError, Joint3DEdit, MAX_UI_MASK_DEPTH, Physics3DPreset,
    PrefabInstanceNode, PrefabParticleField, RuntimeCanvasCameraBinding,
    RuntimeAnimationTarget2D, RuntimeCanvasEntityBinding,
    SceneActive, SceneOp, SceneParticlePlugin2D, ScenePlugin, SceneScriptHost,
    SceneStartupSnapshot, SceneSubtree, ScrollRect, ScrollbarAxis, SiblingIndex, TextLinkClickBinding,
    TransactionBatch, TransactionLog, TransientSceneEntity, TxError, UI_IMAGE_LINEAR_GRADIENT_KEY,
    UiDragSource, UiDropZone, UiEventTrigger, UiScrollbar, UiVirtualList, VirtualListDiagnostics,
    VirtualListRowInstance, VirtualListRuntimeData, VirtualListTemplateSnapshot, VirtualRowKey,
    animation_2d, apply_canvas_group_overrides, area_force_2d_probe, bind_sprite_ik_target,
    camera_stack_overlay_binding, capture_prefab_subtree, capture_scene_subtree,
    instantiate_linked_prefab, materialize_scene_prefabs, materialize_scene_variants,
    normalize_slider, normalize_state_color, particle_limit_velocity_evidence,
    particle_subemitter_evidence, prefab_image_fill, prefab_variant,
    reciprocate_collision_mask_3d, resolve_canvas_group_target, resolve_virtual_list,
    save_prefab_subtree, transaction, upgrade_prefab,
};
#[cfg(test)]
pub(crate) mod record_keys {
    pub(crate) use me_ecs::SceneRecordId;
    pub(crate) use me_scene::occupied_document_ids;
}
pub use me_scene::format::{
    BinaryPreviewNode, SCENE_BIN_MAGIC, SceneFormatError, SceneLoadDiagnostics,
};

pub mod format;
pub mod legacy_camera;
pub mod legacy_directional_light;
pub mod legacy_environment;
pub mod legacy_pbr;
pub(crate) mod mesh_textures;
pub mod edge_collider_2d_probe;
pub mod particle_prewarm_evidence;
pub mod preview;
pub mod trail_legacy_evidence;

pub use format::{
    decode_scene_bin, decode_scene_bin_with_diagnostics, decode_scene_ron,
    decode_scene_ron_with_diagnostics, load_scene_bin, load_scene_bin_bytes_with_diagnostics,
    load_scene_bin_with_diagnostics, load_scene_ron, load_scene_ron_bytes_with_diagnostics,
    load_scene_ron_with_diagnostics, prepare_scene_ron_save,
};
pub use preview::read_binary_scene_preview;
