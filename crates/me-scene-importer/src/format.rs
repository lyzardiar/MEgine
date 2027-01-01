//! Legacy-aware scene archive decoding and upgrade entry points.

pub use me_scene::format::{
    BinaryPreviewNode, CanvasRendererSettings, EntityRecord, PhysicsMaterial2DPaths, PrefabAsset,
    PrefabOverride, PreparedSceneRestore, SCENE_BIN_MAGIC, SCENE_SCHEMA_VERSION, SceneAsset,
    SceneFormatError, SceneLoadDiagnostics, SerializedAnimatorController, SerializedCamera3D,
    SerializedCameraFollow2D, SerializedCameraStack2D, SerializedCameraStackOverlay2D,
    SerializedCompositeMember2D, SerializedDirLight, SerializedDistanceJoint2D,
    SerializedDistanceJoint3D, SerializedFixedJoint2D,
    SerializedFixedJoint3D, SerializedGrid2D, SerializedGridLayout2D, SerializedHingeJoint2D,
    SerializedHingeJoint3D, SerializedLight2D, SerializedLodFadeMode, SerializedLodGroup,
    SerializedLodLevel, SerializedLodMemberRef, SerializedMeshRenderer,
    SerializedParticleSystem2D, SerializedParticleSystem3D, SerializedPointLight,
    SerializedColorGradingSettings, SerializedPostProcessVolume3D,
    SerializedPostProcessVolumeShape, SerializedPrismaticJoint2D, SerializedPrismaticJoint3D,
    SerializedSpringJoint2D, SerializedSpringJoint3D, SerializedVignetteSettings, SerializedRectMask2D,
    SerializedRectTransform, SerializedRelativeBodyBinding2D, SerializedRelativeJoint2D,
    SerializedScrollRect, SerializedShadowCaster2D, SerializedSkinnedMesh3D,
    SerializedSpriteIk2D, SerializedSpriteMask2D, SerializedSpriteRenderer,
    SerializedSpriteShape2D, SerializedSpriteSkin2D, SerializedTileCell, SerializedTileChunk,
    SerializedTileRef, SerializedTilemap, SerializedTimelinePlayer, SerializedTwoBoneIkChain2D,
    SerializedUiButton, SerializedUiCanvas, SerializedUiDropdown, SerializedUiImage,
    SerializedUiInputField, SerializedUiMask, SerializedUiNavigation, SerializedUiSlider,
    SerializedUiText, SerializedUiToggle, SerializedVirtualCameraRig2D,
    capture_scene_document, capture_scene_snapshot, encode_scene_bin, instantiate_prefab,
    instantiate_prefab_with_map, physics_material, prepare_scene_restore,
    prepare_scene_ron_canonical, restore_scene_snapshot, save_scene_bin,
    scene_for_save, try_restore_scene_snapshot, validate_scene_for_restore,
};
// Re-exported for legacy archive struct definitions (`use crate::format::*;`).
pub use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal};
pub use me_physics::{
    AreaDirectionalForce2D, BuoyancyEffector2D, Collider2D, Collider3D, CompositeCollider2D,
    CompositeMember2D, ConstantForce2D, OneWayPlatform2D, PhysicsSettings2D, PhysicsSettings3D,
    RigidBody2D, RigidBody3D, SerializedTilemapCollider2D, SurfaceEffector2D,
};
pub use me_render::{LineRenderer2D, MeshRenderer, SpriteRenderer};
pub use me_render::sprite_skin::{SharedSpriteSkeleton2D, SpriteSkin2D};
pub use me_script::model::ScriptSlot;
#[cfg(test)]
pub(crate) use me_base::Vec3;
#[cfg(test)]
pub(crate) use me_ecs::{Entity, SceneRecordId, World, tilemap::{Grid2D, Tilemap}};
#[cfg(test)]
pub(crate) use bevy_ecs::prelude::With;
#[cfg(test)]
pub(crate) use me_physics::PhysicsWorld2D;
#[cfg(test)]
pub(crate) use me_render::{Camera3D, DirectionalLight};
#[cfg(test)]
pub(crate) use me_scene::format::{apply_record_patch, capture_document_record, capture_entity_record};
#[cfg(test)]
pub(crate) use me_physics::set_physics_settings_2d;
#[cfg(test)]
pub(crate) use me_scene::{
    AnimationPlayer2D, AnimationTarget2D, CanvasGroup, RectMask2D,
    RuntimeCanvasEntityBinding, SceneActive, SceneLayer, SceneName, ScrollRect,
    UiButton, UiCanvas, UiDropdown, UiInputField, UiMask, UiNavigation, UiSlider, UiToggle,
};
#[cfg(test)]
pub(crate) use me_scene::record_id;
#[cfg(test)]
pub(crate) use me_script::model::{ScriptComponents, ScriptEntityRef};
#[cfg(test)]
pub(crate) use std::{collections::HashMap, path::Path};
#[cfg(test)]
pub(crate) fn upgrade_scene(scene: SceneAsset) -> Result<SceneAsset, SceneFormatError> {
    upgrade_scene_with_diagnostics(scene, &mut SceneLoadDiagnostics::default())
}
pub use me_scene::{
    AspectRatioFitter, CanvasScaler, ContentSizeFitter, RectTransform, SerializedAnimationPlayer2D,
    SerializedAudioListener, SerializedAudioSource, SerializedCanvasGroup, SerializedUiScrollbar,
    UiImage, UiLayoutElement, UiLayoutGroup, UiOutline, UiShadow, UiText, UiTextLinks,
    UiTextOverflow, UiToggleGroup,
};
pub use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};

pub mod binary;
mod legacy;
mod ron_io;
mod upgrade;

pub use binary::{
    decode_scene_bin, decode_scene_bin_with_diagnostics, load_scene_bin,
    load_scene_bin_bytes_with_diagnostics, load_scene_bin_with_diagnostics,
};
pub use crate::preview::read_binary_scene_preview;
pub use legacy::encode_ppw_v70;
pub(crate) use legacy::{
    preview_v88, preview_v89, preview_v90, preview_v91, preview_v92, preview_v93, preview_v94,
    preview_v95, preview_v96, preview_v97, preview_v98, preview_v99, preview_v100, preview_v101, preview_v102, preview_v103, preview_v104, preview_v105, preview_v106, preview_v107, preview_v108, preview_v109, preview_v110, preview_v111, preview_v112, preview_v113,
};
pub use ron_io::{
    decode_scene_ron, decode_scene_ron_with_diagnostics, load_scene_ron,
    load_scene_ron_bytes_with_diagnostics, load_scene_ron_with_diagnostics, prepare_scene_ron_save,
    save_scene_ron,
};
use upgrade::upgrade_scene_with_diagnostics;

#[cfg(test)]
mod area_force_archive_tests;
#[cfg(test)]
mod aspect_ratio_archive_tests;
#[cfg(test)]
mod audio_tests;
#[cfg(test)]
mod buoyancy_effector_archive_tests;
#[cfg(test)]
mod camera_follow_tests;
#[cfg(test)]
mod camera_stack_tests;
#[cfg(test)]
mod canvas_effects_tests;
#[cfg(test)]
mod canvas_group_tests;
#[cfg(test)]
mod canvas_inline_sprites_tests;
#[cfg(test)]
mod canvas_mask_tests;
#[cfg(test)]
mod canvas_text_links_tests;
#[cfg(test)]
mod composite_archive_tests;
#[cfg(test)]
mod constant_force_archive_tests;
#[cfg(test)]
mod content_fit_tests;
#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod drag_drop_tests;
#[cfg(test)]
mod edge_collider_archive_tests;
#[cfg(test)]
mod font_tests;
#[cfg(test)]
mod image_alpha_tests;
#[cfg(test)]
mod image_fill_tests;
#[cfg(test)]
mod image_linear_gradient_tests;
#[cfg(test)]
mod joints_2d_tests;
#[cfg(test)]
mod joints_3d_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod legacy_extra_tests;
#[cfg(test)]
mod lighting_2d_tests;
#[cfg(test)]
mod line_renderer_archive_tests;
#[cfg(test)]
mod lod_archive_tests;
#[cfg(test)]
mod navigation_tests;
#[cfg(test)]
mod particle_2d_tests;
#[cfg(test)]
mod particle_3d_tests;
#[cfg(test)]
mod particle_subemitter_tests;
#[cfg(test)]
mod physics_3d_tests;
#[cfg(test)]
mod physics_tests;
#[cfg(test)]
mod polygon_collider_tests;
#[cfg(test)]
mod prefab_instance_tests;
#[cfg(test)]
mod render_texture_tests;
#[cfg(test)]
mod script_tests;
#[cfg(test)]
mod scrollbar_archive_tests;
#[cfg(test)]
mod sprite_adaptive_archive_tests;
#[cfg(test)]
mod sprite_ik_tests;
#[cfg(test)]
mod sprite_mask_tests;
#[cfg(test)]
mod sprite_shape_2d_tests;
#[cfg(test)]
mod sprite_skin_2d_tests;
#[cfg(test)]
mod standard_control_tests;
#[cfg(test)]
mod surface_effector_archive_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tilemap_tests;
#[cfg(test)]
mod virtual_list_tests;
