//! `.mscene.ron` + `rkyv` `.mscene.bin` scene serialization, Prefabs, and World snapshot/restore.

use crate::animation_2d::AnimationRuntime2D;
use crate::{AnimationPlayer2D, CanvasGroup, SerializedAnimationPlayer2D};
#[cfg(test)]
use crate::AnimationTarget2D;
pub use crate::canvas_group::SerializedCanvasGroup;
use crate::{UiMask, UiOutline, UiShadow, UiTextLinks, UiTextOverflow};
use crate::canvas::{CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiText};
use crate::{RectMask2D, RuntimeCanvasEntityBinding, ScrollRect, UiDropdown, UiInputField, UiNavigation, UiSlider, UiToggle};
use crate::record_keys::{assign_document_ids, record_id};
#[cfg(test)]
use crate::record_keys::SceneRecordId;
pub use crate::canvas::SerializedUiCanvas;
use crate::{AspectRatioFitter, ContentSizeFitter, UiLayoutElement, UiLayoutGroup};
pub use crate::canvas_controls::{SerializedScrollRect, SerializedUiInputField};
pub use crate::{SerializedUiDropdown, SerializedUiNavigation, SerializedUiSlider, SerializedUiToggle, UiToggleGroup};
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal, sibling_sort_key};
pub use me_ecs::SceneActive;
pub use me_physics::SceneLayer;
use me_physics::{AreaDirectionalForce2D, BuoyancyEffector2D, OneWayPlatform2D, Collider2D, Collider3D, CompositeCollider2D, CompositeMember2D, ConstantForce2D, PhysicsSettings2D, PhysicsSettings3D, PhysicsWorld2D, PhysicsWorld3D, RigidBody2D, RigidBody3D, SerializedTilemapCollider2D, SurfaceEffector2D, reset_physics_2d, reset_physics_3d, set_physics_settings_2d, set_physics_settings_3d};
use me_render::{Camera3D, DirectionalLight, LineRenderer2D, MeshRenderer, PointLight, SpriteRenderer};
use me_render::sprite_skin::{SharedSpriteSkeleton2D, SpriteSkin2D};
use me_script::model::{ScriptComponents, ScriptSlot};
#[cfg(test)]
use me_script::model::ScriptEntityRef;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

mod binary;
mod legacy_animation;
pub use legacy_animation::{SerializedAnimatorController, SerializedTimelinePlayer, start_scene_timelines};
#[cfg(test)]
mod buoyancy_effector_archive_tests;
pub use crate::audio::{SerializedAudioListener, SerializedAudioSource};
#[cfg(test)]
mod audio_tests;
#[cfg(test)]
mod edge_collider_archive_tests;
#[cfg(test)]
mod line_renderer_archive_tests;
pub use crate::skinning_3d::SerializedSkinnedMesh3D;
pub(crate) mod camera_follow;
pub(crate) mod camera_stack;
#[cfg(test)]
mod render_texture_tests;
pub(crate) mod lod_group;
pub(crate) mod composite_2d;
pub use composite_2d::SerializedCompositeMember2D;
#[cfg(test)]
mod composite_archive_tests;
pub use lod_group::{SerializedLodGroup, SerializedLodLevel, SerializedLodMemberRef};
#[cfg(test)]
mod lod_archive_tests;
pub(crate) mod virtual_camera;
pub use virtual_camera::SerializedVirtualCameraRig2D;
pub use camera_stack::{SerializedCameraStack2D, SerializedCameraStackOverlay2D};
#[cfg(test)]
mod camera_stack_tests;
mod canvas_bindings;
mod virtual_list;
#[cfg(test)]
mod virtual_list_tests;
mod drag_drop;
#[cfg(test)]
mod drag_drop_tests;
pub(crate) mod font;
#[cfg(test)]
mod font_tests;
mod legacy;
pub(crate) use legacy::encode_ppw_v70;
mod joints_2d;
mod joints_3d;
#[cfg(test)]
mod joints_3d_tests;
#[cfg(test)]
mod camera_follow_tests;
#[cfg(test)]
mod image_fill_tests;
#[cfg(test)]
mod image_alpha_tests;
#[cfg(test)]
mod image_linear_gradient_tests;
#[cfg(test)]
mod joints_2d_tests;
pub use joints_2d::{SerializedFixedJoint2D, SerializedHingeJoint2D};
pub(crate) mod relative_joint_2d;
pub use relative_joint_2d::{RelativeJointNumericField, SerializedRelativeBodyBinding2D, SerializedRelativeJoint2D};
pub(crate) use joints_2d::JointComponents;
pub use joints_3d::{SerializedFixedJoint3D, SerializedHingeJoint3D};
pub(crate) use joints_3d::JointComponents3D;
mod tilemap;
mod canvas_group;
mod spawn;
mod prefab_edit;
pub(crate) use prefab_edit::{capture_document_record, apply_record_patch, prepare_map_patch};
mod sprite_skin_2d;
pub(crate) mod sprite_ik;
#[cfg(test)]
mod sprite_ik_tests;
pub use sprite_ik::{SerializedSpriteIk2D, SerializedTwoBoneIkChain2D};
#[cfg(test)]
mod sprite_mask_tests;
#[cfg(test)]
mod sprite_skin_2d_tests;
mod upgrade;
pub use sprite_skin_2d::SerializedSpriteSkin2D;
pub use me_render::SpriteShape2D as SerializedSpriteShape2D;
pub(crate) use spawn::spawn_prepared_records;
pub(crate) use spawn::{prepare_spawn_records, spawn_record, spawn_records};
pub(crate) use upgrade::scene_for_save;
use upgrade::upgrade_scene_with_diagnostics;
#[cfg(test)]
mod canvas_group_tests;
#[cfg(test)]
mod canvas_effects_tests;
#[cfg(test)]
mod canvas_mask_tests;
#[cfg(test)]
mod canvas_text_links_tests;
#[cfg(test)]
mod canvas_inline_sprites_tests;
#[cfg(test)]
mod tilemap_tests;
pub(crate) use binary::{SCENE_BIN_MAGIC, decode_scene_bin};
pub use binary::{BinaryPreviewNode, read_binary_scene_preview};
pub use binary::{encode_scene_bin, load_scene_bin, load_scene_bin_bytes_with_diagnostics, load_scene_bin_with_diagnostics, save_scene_bin};
#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod standard_control_tests;
#[cfg(test)]
mod scrollbar_archive_tests;
#[cfg(test)]
mod aspect_ratio_archive_tests;
mod scripts;
mod lighting_2d;
#[cfg(test)]
mod lighting_2d_tests;
#[cfg(test)]
mod particle_2d_tests;
#[cfg(test)]
mod particle_3d_tests;
#[cfg(test)]
mod particle_subemitter_tests;
#[cfg(test)]
mod prefab_instance_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod content_fit_tests;
#[cfg(test)]
mod navigation_tests;
#[cfg(test)]
mod physics_tests;
mod one_way;
#[cfg(test)]
mod one_way_tests;
#[cfg(test)]
mod area_force_archive_tests;
#[cfg(test)]
mod surface_effector_archive_tests;
#[cfg(test)]
mod constant_force_archive_tests;
#[cfg(test)]
mod sprite_shape_2d_tests;
#[cfg(test)]
mod sprite_adaptive_archive_tests;
#[cfg(test)]
mod polygon_collider_tests;
#[cfg(test)]
mod physics_3d_tests;
#[cfg(test)]
mod script_tests;
#[cfg(test)]
mod tests;

pub use me_render::{Camera3D as SerializedCamera3D, SerializedCameraFollow2D};
use me_vfx::{ParticleValidationError, reset_particle_simulation_2d, reset_particle_simulation_3d};
pub use me_vfx::{ParticleSystem3D as SerializedParticleSystem3D, SerializedParticleSystem2D};
pub use me_render::{Light2D as SerializedLight2D, ShadowCaster2D as SerializedShadowCaster2D, SpriteMask2D as SerializedSpriteMask2D, SpriteRenderer as SerializedSpriteRenderer};
pub use tilemap::{SerializedGrid2D, SerializedGridLayout2D, SerializedTileCell, SerializedTileChunk, SerializedTileRef, SerializedTilemap};
pub(crate) use tilemap::validate_tile_ref;
use me_ecs::tilemap::{Grid2D, Tilemap};
pub type SerializedRectTransform = RectTransform;
pub type SerializedUiImage = UiImage;
pub type SerializedUiText = UiText;
pub type SerializedUiButton = UiButton;
pub type SerializedRectMask2D = RectMask2D;
pub type SerializedUiMask = UiMask;

pub const SCENE_SCHEMA_VERSION: u32 = 89;

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneName(pub String);

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneTag(pub String);

pub use me_ecs::SceneStatic;

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_tiling() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_cast_on() -> u8 {
    1
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedMeshRenderer {
    pub mesh_id: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub shading_model: u32,
    #[serde(default)]
    pub albedo_tex: u32,
    #[serde(default)]
    pub normal_tex: u32,
    #[serde(default)]
    pub orm_tex: u32,
    #[serde(default)]
    pub emissive_tex: u32,
    #[serde(default)]
    pub alpha_cutoff: f32,
    #[serde(default)]
    pub double_sided: bool,
    #[serde(default)]
    pub transparent: bool,
    #[serde(default = "default_cast_on")]
    pub cast_shadows: u8,
    #[serde(default = "default_true")]
    pub receive_shadows: bool,
    #[serde(default = "default_true")]
    pub dynamic_occlusion: bool,
    #[serde(default = "default_one")]
    pub normal_scale: f32,
    #[serde(default = "default_tiling")]
    pub uv_tiling: [f32; 2],
    #[serde(default)]
    pub uv_offset: [f32; 2],
}

impl From<&MeshRenderer> for SerializedMeshRenderer {
    fn from(m: &MeshRenderer) -> Self {
        Self {
            mesh_id: m.mesh_id,
            enabled: m.enabled,
            base_color: m.base_color,
            metallic: m.metallic,
            roughness: m.roughness,
            emissive: m.emissive,
            shading_model: m.shading_model,
            albedo_tex: m.albedo_tex,
            normal_tex: m.normal_tex,
            orm_tex: m.orm_tex,
            emissive_tex: m.emissive_tex,
            alpha_cutoff: m.alpha_cutoff,
            double_sided: m.double_sided,
            transparent: m.transparent,
            cast_shadows: m.cast_shadows as u8,
            receive_shadows: m.receive_shadows,
            dynamic_occlusion: m.dynamic_occlusion,
            normal_scale: m.normal_scale,
            uv_tiling: m.uv_tiling,
            uv_offset: m.uv_offset,
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedDirLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub cast_shadows: bool,
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedPointLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct EntityRecord {
    pub stable_id: u64,
    pub name: String,
    pub tag: String,
    #[serde(default = "default_true")]
    pub active: bool,
    #[serde(default)]
    pub layer: u8,
    #[serde(default)]
    pub is_static: bool,
    pub parent_id: Option<u64>,
    #[serde(default)]
    pub sibling_index: u32,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    #[serde(default)]
    pub mesh: Option<SerializedMeshRenderer>,
    #[serde(default)]
    pub camera: Option<SerializedCamera3D>,
    #[serde(default)]
    pub dir_light: Option<SerializedDirLight>,
    #[serde(default)]
    pub point_light: Option<SerializedPointLight>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot_light: Option<me_render::SpotLight>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<SerializedSpriteRenderer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect_transform: Option<SerializedRectTransform>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_canvas: Option<SerializedUiCanvas>,
    /// Standalone scaler. Scalers on Canvas roots are stored in `ui_canvas`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas_scaler: Option<CanvasScaler>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_image: Option<SerializedUiImage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_text: Option<SerializedUiText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_shadow: Option<UiShadow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_outline: Option<UiOutline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_button: Option<SerializedUiButton>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rigid_body_2d: Option<RigidBody2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider_2d: Option<Collider2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilemap_collider_2d: Option<SerializedTilemapCollider2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation_player_2d: Option<SerializedAnimationPlayer2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_group: Option<UiLayoutGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_element: Option<UiLayoutElement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_2d: Option<SerializedGrid2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilemap: Option<SerializedTilemap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_rect_mask_2d: Option<SerializedRectMask2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_scroll_rect: Option<SerializedScrollRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_scrollbar: Option<crate::SerializedUiScrollbar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_input_field: Option<SerializedUiInputField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_navigation: Option<SerializedUiNavigation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<ScriptSlot>,
    /// Omitted if the next ID can be inferred from the surviving slots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripts_next_slot_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light_2d: Option<SerializedLight2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_caster_2d: Option<SerializedShadowCaster2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub particle_system_2d: Option<SerializedParticleSystem2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub particle_system_3d: Option<SerializedParticleSystem3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_size_fitter: Option<ContentSizeFitter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_slider: Option<SerializedUiSlider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_toggle: Option<SerializedUiToggle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_toggle_group: Option<UiToggleGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_dropdown: Option<SerializedUiDropdown>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_canvas_group: Option<SerializedCanvasGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_joint_2d: Option<SerializedFixedJoint2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hinge_joint_2d: Option<SerializedHingeJoint2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skinned_mesh_3d: Option<SerializedSkinnedMesh3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_skin_2d: Option<SerializedSpriteSkin2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_follow_2d: Option<SerializedCameraFollow2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rigid_body_3d: Option<RigidBody3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider_3d: Option<Collider3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_joint_3d: Option<SerializedFixedJoint3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hinge_joint_3d: Option<SerializedHingeJoint3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_source: Option<SerializedAudioSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_listener: Option<SerializedAudioListener>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_shape_2d: Option<SerializedSpriteShape2D>,
    /// Authored ID for an in-memory snapshot keyed by ECS handles.
    #[doc(hidden)]
    #[serde(skip)]
    #[rkyv(with = rkyv::with::Skip)]
    pub snapshot_record_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefab_link: Option<crate::SerializedPrefabLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_mask: Option<SerializedUiMask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_mask_2d: Option<SerializedSpriteMask2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_text_links: Option<UiTextLinks>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_stack_2d: Option<SerializedCameraStack2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratio_fitter: Option<AspectRatioFitter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lod_group: Option<SerializedLodGroup>,
    #[serde(default, skip_serializing_if = "UiTextOverflow::omit", deserialize_with = "UiTextOverflow::deserialize_optional")]
    pub ui_text_overflow: Option<UiTextOverflow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composite_collider_2d: Option<CompositeCollider2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composite_member_2d: Option<SerializedCompositeMember2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trail_renderer_2d: Option<me_render::TrailRenderer2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sorting_group: Option<me_render::SortingGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area_directional_force_2d: Option<AreaDirectionalForce2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub virtual_camera_2d: Option<me_render::VirtualCamera2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub virtual_camera_rig_2d: Option<SerializedVirtualCameraRig2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_sprite_skeleton_2d: Option<SharedSpriteSkeleton2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub localized_text: Option<crate::LocalizedTextBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_target_texture: Option<crate::CameraTargetTexture>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_drag_source: Option<crate::SerializedUiDragSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_drop_zone: Option<crate::SerializedUiDropZone>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_virtual_list: Option<crate::SerializedUiVirtualList>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_renderer_2d: Option<LineRenderer2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_ik_2d: Option<SerializedSpriteIk2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navmesh_surface_3d: Option<crate::SerializedNavMeshSurface3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nav_agent_3d: Option<crate::SerializedNavAgent3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_event_trigger: Option<crate::SerializedUiEventTrigger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_effector_2d: Option<SurfaceEffector2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_raw_image: Option<crate::UiRawImage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constant_force_2d: Option<ConstantForce2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_joint_2d: Option<SerializedRelativeJoint2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buoyancy_effector_2d: Option<BuoyancyEffector2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navmesh_link_3d: Option<crate::NavMeshLink3D>,
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "one_way::serialize_platform")]
    pub one_way_platform_2d: Option<OneWayPlatform2D>,
    /// Invalid source values retained in memory for Inspector repair and undo.
    #[serde(skip)]
    #[rkyv(with = rkyv::with::Skip)]
    pub one_way_platform_2d_source: Option<OneWayPlatform2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_player: Option<SerializedTimelinePlayer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animator_controller: Option<SerializedAnimatorController>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider_material_3d: Option<me_physics::ColliderMaterial3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>,
    /// Pre-88 instances could have local audio edits without override keys.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prefab_audio_tracked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_textures: Option<crate::MeshTextureRefs>,
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SceneAsset {
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub physics_2d: PhysicsSettings2D,
    #[serde(default)]
    pub physics_3d: PhysicsSettings3D,
    /// Explicit initial mixer snapshot override, resolved by the scene load caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_startup_snapshot: Option<me_project::audio_mixer::MixerSnapshotId>,
    pub entities: Vec<EntityRecord>,
}

/// Diagnostics for one archive read, keyed by the authored entity ID.
#[derive(Default)]
pub struct SceneLoadDiagnostics {
    pub relative_joint_normalization: HashMap<u64, Vec<RelativeJointNumericField>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrefabOverride {
    pub target_name: String,
    pub translation: Option<[f32; 3]>,
    pub base_color: Option<[f32; 4]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrefabAsset {
    pub schema_version: u32,
    pub name: String,
    pub entities: Vec<EntityRecord>,
}

#[derive(Debug, thiserror::Error)]
pub enum SceneFormatError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("ron parse error: {0}")]
    RonDe(#[from] ron::error::SpannedError),
    #[error("ron serialize error: {0}")]
    RonSer(#[from] ron::Error),
    #[error("binary scene decode error: {0}")]
    Binary(String),
    #[error("unsupported scene schema version {0}")]
    UnsupportedVersion(u32),
    #[error("invalid Prefab: {0}")]
    InvalidPrefab(String),
    #[error("entity {entity} ({name}): invalid line_renderer_2d.{reason}")]
    InvalidLineRenderer2D { entity: u64, name: String, reason: String },
    #[error("invalid world, owner or content for a transient virtual-list row")]
    InvalidVirtualListRowTarget,
    #[error("entity {entity}: {reason}")]
    InvalidTilemap { entity: u64, reason: String },
    #[error("entity {entity} ({name}): invalid ParticleSystem2D {source}")]
    InvalidParticleSettings { entity: u64, name: String, source: ParticleValidationError },
    #[error("entity {entity} ({name}): invalid ParticleSystem3D {source}")]
    InvalidParticle3DSettings { entity: u64, name: String, source: ParticleValidationError },
}

type SceneRecordData = (
    Entity,
    Option<&'static SceneName>,
    Option<&'static SceneTag>,
    Option<&'static SceneActive>,
    Option<&'static SceneLayer>,
    Option<&'static SceneStatic>,
    Option<&'static ParentEntity>,
    Option<&'static LocalTransform>,
    Option<&'static MeshRenderer>,
    Option<&'static Camera3D>,
    Option<&'static DirectionalLight>,
    Option<&'static PointLight>,
    Option<&'static SiblingIndex>,
    Option<&'static SiblingOrdinal>,
    (Option<&'static SpriteRenderer>, Option<&'static RectTransform>, Option<&'static UiCanvas>, Option<&'static CanvasScaler>,
     Option<&'static UiImage>, Option<&'static UiText>, Option<&'static UiButton>, Option<&'static AnimationPlayer2D>, Option<&'static UiLayoutGroup>, Option<&'static UiLayoutElement>,
     Option<&'static RectMask2D>, Option<&'static ScrollRect>, Option<&'static UiInputField>),
);

/// Snapshot all live scene entities from `World` into a deterministic `SceneAsset`.
/// Uses ECS handle bits for Play/Stop and existing callers that rebind by those bits.
pub fn capture_scene_snapshot(world: &mut World, name: impl Into<String>) -> SceneAsset {
    let mut snapshot = capture_scene(world, name.into(), |_, entity| entity.to_bits());
    let has_id_bindings = snapshot.entities.iter().any(|record| record.prefab_link.is_some() || record.audio_source.is_some() || record.audio_listener.is_some() || joints_3d::has_joint(record) || record.fixed_joint_2d.is_some() || record.hinge_joint_2d.is_some() || record.relative_joint_2d.is_some() || record.sprite_skin_2d.is_some() || record.sprite_ik_2d.is_some() || record.camera_follow_2d.is_some() || record.camera_stack_2d.is_some() || record.virtual_camera_rig_2d.is_some()
        || record.particle_system_2d.as_ref().is_some_and(|particle| particle.trigger_only || !particle.sub_emitters.is_empty()));
    let has_id_bindings = has_id_bindings || snapshot.entities.iter().any(|record| record.ui_event_trigger.is_some() || record.ui_virtual_list.is_some() || record.ui_scrollbar.is_some() || drag_drop::has_components(record) || record.lod_group.is_some() || record.composite_collider_2d.is_some() || record.composite_member_2d.is_some() || record.navmesh_link_3d.is_some());
    let preserve_document_ids = has_id_bindings || snapshot.entities.iter().any(|record| record.buoyancy_effector_2d.is_some() || record.one_way_platform_2d.is_some());
    if preserve_document_ids { assign_document_ids(world); }
    if preserve_document_ids || snapshot.physics_3d != PhysicsSettings3D::default()
        || snapshot.entities.iter().any(|record| record.rigid_body_3d.is_some() || record.collider_3d.is_some() || record.ui_mask.is_some()
            || record.sprite_mask_2d.is_some() || record.sprite.as_ref().is_some_and(|sprite| sprite.mask_interaction != me_render::SpriteMaskInteraction::None))
    {
        for record in &mut snapshot.entities {
            let entity = Entity::from_bits(record.stable_id);
            record.snapshot_record_id = crate::record_keys::scene_record_id(world, entity).filter(|&id| id != record.stable_id);
        }
    }
    snapshot
}

/// Capture a document for saving. Retains IDs from the loaded file and assigns IDs to new records.
pub fn capture_scene_document(world: &mut World, name: impl Into<String>) -> SceneAsset {
    assign_document_ids(world);
    capture_scene(world, name.into(), record_id)
}

/// Compare authored state within this process, including sparse script slot IDs.
/// Do not apply save-time migrations or path canonicalization to either side.
/// This is not a disk revision and need not be stable across engine versions.
pub fn document_fingerprint(scene: &SceneAsset) -> Option<blake3::Hash> {
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(scene).ok()?;
    Some(blake3::hash(&bytes))
}

/// A history check must never allocate IDs or rebind live references. A new,
/// unidentified entity cannot match a document that was loaded or saved.
pub fn live_document_fingerprint(world: &mut World, name: &str) -> Option<blake3::Hash> {
    let mut missing = world.query_filtered::<(), (With<LocalTransform>, Without<me_ecs::SceneRecordId>, Without<crate::TransientSceneEntity>)>();
    if missing.iter(world).next().is_some() { return None; }
    document_fingerprint(&capture_scene(world, name.to_owned(), record_id))
}

pub(crate) fn capture_scene(world: &mut World, name: String, id_of: impl Fn(&World, Entity) -> u64) -> SceneAsset {
    let mut query = world.query_filtered::<SceneRecordData, (With<LocalTransform>, Without<crate::TransientSceneEntity>)>();
    let live_parent = |parent| authored_scene_entity(world, parent).then(|| id_of(world, parent));
    let mut entities: Vec<_> = query.iter(world).map(|row| snapshot_record(world, row, &id_of, live_parent)).collect();
    entities.sort_unstable_by_key(|(key, _)| *key);
    let mut entities: Vec<_> = entities.into_iter().map(|(_, record)| record).collect();
    let mirrors: std::collections::HashSet<_> = canvas_bindings::password_text_mirrors(&entities).collect();
    if !mirrors.is_empty() {
        for record in &mut entities {
            if mirrors.contains(&record.stable_id) && let Some(text) = record.ui_text.as_mut() {
                text.text.clear();
            }
        }
    }
    SceneAsset {
        schema_version: SCENE_SCHEMA_VERSION,
        name,
        physics_2d: world.get_resource::<PhysicsSettings2D>().copied().unwrap_or_default(),
        physics_3d: world.get_resource::<PhysicsSettings3D>().copied().unwrap_or_default(),
        audio_startup_snapshot: world.get_resource::<crate::SceneStartupSnapshot>().map(|snapshot| snapshot.0),
        entities,
    }
}

pub(crate) fn authored_scene_entity(world: &World, entity: Entity) -> bool {
    world.get::<LocalTransform>(entity).is_some() && world.get::<crate::TransientSceneEntity>(entity).is_none()
}

pub(crate) fn capture_entity_record(world: &mut World, entity: Entity) -> Option<EntityRecord> {
    let mut query = world.query_filtered::<SceneRecordData, Without<crate::TransientSceneEntity>>();
    let row = query.get(world, entity).ok()?;
    // Delete transactions retain the raw parent handle so Undo can rebind a removed hierarchy.
    Some(snapshot_record(world, row, &|_, entity| entity.to_bits(), |parent| Some(parent.to_bits())).1)
}

fn snapshot_record(world: &World, row: <SceneRecordData as QueryData>::Item<'_, '_>, id_of: &impl Fn(&World, Entity) -> u64,
    parent_id_of: impl Fn(Entity) -> Option<u64>) -> ((u32, usize, u32), EntityRecord) {
    let (e, sname, stag, sact, slay, sstat, parent, local, mesh, cam, dlight, plight, sibling, ordinal, canvas_components) = row;
    let (sprite, rect, canvas, scaler, image, text, button, animation, layout_group, layout_element, mask, scroll, input) = canvas_components;
    let key = sibling_sort_key(e, sibling, ordinal);
    let local = local.copied().unwrap_or_default();
    let target_id = |entity| authored_scene_entity(world, entity).then(|| id_of(world, entity));
    let control_binding = |binding: RuntimeCanvasEntityBinding| binding.serialize_with(target_id);
    let joints = JointComponents::capture(world, e);
    let joints_3d = JointComponents3D::capture(world, e);
    let skinned_mesh_3d = world.get::<me_render::SkinnedMesh3D>(e).map(Into::into);
    let mesh_textures = mesh.and_then(|_| world.get::<crate::MeshTextureRefs>(e)).filter(|refs| !refs.is_empty());
    let static_mesh_3d = mesh.filter(|_| skinned_mesh_3d.is_none()).and_then(|_| world.get::<crate::skinning_3d::StaticMesh3D>(e)).cloned();
    let mut record = EntityRecord {
        trail_renderer_2d: world.get::<me_render::TrailRenderer2D>(e).cloned(),
        line_renderer_2d: world.get::<LineRenderer2D>(e).cloned(),
        sorting_group: world.get::<me_render::SortingGroup>(e).cloned(),
        shared_sprite_skeleton_2d: world.get::<SharedSpriteSkeleton2D>(e).cloned(),
        stable_id: id_of(world, e),
        name: sname.map(|s| s.0.clone()).unwrap_or_else(|| format!("Entity_{}", e.index_u32())),
        tag: stag.map(|t| t.0.clone()).unwrap_or_default(),
        active: sact.map(|a| a.0).unwrap_or(true),
        layer: slay.map(|l| l.0).unwrap_or(0),
        is_static: sstat.map(|s| s.0).unwrap_or(false),
        parent_id: parent.and_then(|p| parent_id_of(p.0)),
        sibling_index: key.0,
        translation: local.translation,
        rotation: local.rotation,
        scale: local.scale,
        mesh: mesh.map(|mesh| {
            let mut record = SerializedMeshRenderer::from(mesh);
            if let Some(refs) = mesh_textures {
                refs.clear_resident_layers(&mut record.albedo_tex, &mut record.normal_tex);
            }
            if skinned_mesh_3d.is_some() || static_mesh_3d.is_some()
                || (record.mesh_id >= 6 && stag.is_some_and(|tag| tag.0 == "ImportedGLB")) {
                record.mesh_id = crate::skinning_3d::UNRESOLVED_MESH;
            }
            record
        }),
        camera: cam.copied(),
        camera_follow_2d: world.get::<me_render::CameraFollow2D>(e).cloned().map(|follow| camera_follow::capture(follow, target_id)),
        audio_source: world.get::<me_audio::AudioSource>(e).map(Into::into),
        audio_listener: world.get::<me_audio::AudioListener>(e).copied().map(Into::into),
        dir_light: dlight.map(|l| SerializedDirLight {
            color: l.color,
            intensity: l.intensity,
            cast_shadows: l.cast_shadows,
        }),
        spot_light: world.get::<me_render::SpotLight>(e).copied(),
        point_light: plight.map(|l| SerializedPointLight {
            color: l.color,
            intensity: l.intensity,
            range: l.range,
        }),
        sprite: sprite.cloned(),
        rect_transform: rect.copied().map(RectTransform::normalized),
        ui_canvas: canvas.map(|c| SerializedUiCanvas::from_components(*c, scaler.copied().unwrap_or_default(), target_id)),
        canvas_scaler: scaler.copied().filter(|_| canvas.is_none()),
        ui_image: image.cloned().map(UiImage::normalized),
        ui_raw_image: world.get::<crate::UiRawImage>(e).cloned(),
        relative_joint_2d: joints.relative.map(|joint| SerializedRelativeJoint2D::capture(joint, target_id)),
        ui_text: text.cloned().map(font::normalize_ui_text_fonts),
        ui_text_overflow: UiTextOverflow::canonical(world.get::<UiTextOverflow>(e).copied()),
        ui_shadow: world.get::<UiShadow>(e).copied(),
        ui_outline: world.get::<UiOutline>(e).copied(),
        ui_button: button.cloned(),
        rigid_body_2d: world.get::<RigidBody2D>(e).copied(),
        collider_2d: world.get::<Collider2D>(e).cloned(),
        area_directional_force_2d: world.get::<AreaDirectionalForce2D>(e).map(|value| value.normalized()),
        tilemap_collider_2d: world.get::<SerializedTilemapCollider2D>(e).copied(),
        animation_player_2d: animation.map(|player| player.serialize_with(target_id)),
        timeline_player: world.get::<me_anim::TimelinePlayer>(e).map(Into::into),
        animator_controller: world.get::<me_anim::AnimatorController>(e).map(Into::into),
        layout_group: layout_group.copied(),
        layout_element: layout_element.copied(),
        content_size_fitter: world.get::<ContentSizeFitter>(e).copied(),
        aspect_ratio_fitter: world.get::<AspectRatioFitter>(e).copied(),
        grid_2d: world.get::<Grid2D>(e).copied().map(Into::into),
        tilemap: world.get::<Tilemap>(e).map(|map| SerializedTilemap {
            light_mode: world.get::<me_render::LightMode2D>(e).copied().unwrap_or_default(), ..map.into()
        }),
        ui_rect_mask_2d: mask.copied(),
        ui_virtual_list: virtual_list::capture(world, e, control_binding),
        ui_event_trigger: world.get::<crate::UiEventTrigger>(e).cloned().map(|trigger| trigger.map_targets(control_binding)),
        navmesh_surface_3d: world.get::<crate::NavMeshSurface3D>(e).cloned(),
        navmesh_link_3d: world.get::<crate::NavMeshLink3D>(e).copied(),
        one_way_platform_2d: world.get::<OneWayPlatform2D>(e).copied(),
        one_way_platform_2d_source: None,
        nav_agent_3d: world.get::<crate::NavAgent3D>(e).copied(),
        surface_effector_2d: world.get::<SurfaceEffector2D>(e).map(|value| value.normalized()),
        constant_force_2d: world.get::<ConstantForce2D>(e).map(|value| value.normalized()),
        buoyancy_effector_2d: world.get::<BuoyancyEffector2D>(e).map(|value| value.normalized()),
        ui_scroll_rect: scroll.copied().map(|scroll| scroll.map_bindings(control_binding)),
        ui_scrollbar: world.get::<crate::UiScrollbar>(e).copied().map(|bar| bar.map_bindings(control_binding)),
        ui_input_field: input.cloned().map(|input| input.map_bindings(control_binding)),
        ui_navigation: world.get::<UiNavigation>(e).map(|nav| nav.map_bindings(control_binding)),
        scripts: Vec::new(),
        scripts_next_slot_id: None,
        light_2d: world.get::<SerializedLight2D>(e).cloned(),
        shadow_caster_2d: world.get::<SerializedShadowCaster2D>(e).cloned(),
        particle_system_2d: world.get::<SerializedParticleSystem2D>(e).cloned(),
        particle_system_3d: world.get::<SerializedParticleSystem3D>(e).cloned(),
        ui_slider: world.get::<UiSlider>(e).cloned().map(|slider| slider.map_bindings(control_binding)),
        ui_toggle: world.get::<UiToggle>(e).cloned().map(|toggle| toggle.map_bindings(control_binding)),
        ui_toggle_group: world.get::<UiToggleGroup>(e).copied(),
        ui_drag_source: world.get::<crate::UiDragSource>(e).cloned().map(|source| source.map_bindings(control_binding)),
        ui_drop_zone: world.get::<crate::UiDropZone>(e).cloned().map(|zone| zone.map_bindings(control_binding)),
        ui_dropdown: world.get::<UiDropdown>(e).cloned().map(|dropdown| dropdown.map_bindings(control_binding)),
        ui_canvas_group: world.get::<CanvasGroup>(e).copied().map(CanvasGroup::normalized),
        fixed_joint_2d: joints.fixed.map(|joint| SerializedFixedJoint2D::capture(joint, target_id)),
        hinge_joint_2d: joints.hinge.map(|joint| SerializedHingeJoint2D::capture(joint, target_id)),
        skinned_mesh_3d,
        static_mesh_3d,
        sprite_skin_2d: world.get::<SpriteSkin2D>(e).map(SerializedSpriteSkin2D::from),
        sprite_ik_2d: sprite_ik::capture(world, e, target_id),
        rigid_body_3d: world.get::<RigidBody3D>(e).copied(),
        collider_3d: world.get::<Collider3D>(e).copied(),
        collider_material_3d: world.get::<Collider3D>(e).and_then(|_| world.get::<me_physics::ColliderMaterial3D>(e)).cloned(),
        fixed_joint_3d: joints_3d.fixed.map(|joint| joints_3d::capture_fixed(joint, target_id)),
        hinge_joint_3d: joints_3d.hinge.map(|joint| joints_3d::capture_hinge(joint, target_id)),
        sprite_shape_2d: world.get::<SerializedSpriteShape2D>(e).cloned(),
        snapshot_record_id: None,
        prefab_link: world.get::<crate::PrefabInstanceNode>(e).map(crate::PrefabInstanceNode::serialized_link),
        mesh_textures: mesh_textures.cloned(),
        prefab_audio_tracked: world.get::<crate::PrefabInstanceNode>(e).is_some_and(|node| node.audio_tracked),
        ui_mask: world.get::<UiMask>(e).copied(),
        sprite_mask_2d: world.get::<SerializedSpriteMask2D>(e).cloned(),
        ui_text_links: world.get::<UiTextLinks>(e).cloned(),
        localized_text: world.get::<crate::LocalizedTextBinding>(e).cloned(),
        camera_target_texture: world.get::<crate::CameraTargetTexture>(e).cloned(),
        lod_group: world.get::<me_render::LodGroup>(e).map(|group| lod_group::capture(world, group, target_id)),
        composite_collider_2d: world.get::<CompositeCollider2D>(e).copied(),
        composite_member_2d: world.get::<CompositeMember2D>(e).map(|member| composite_2d::capture(world, *member, target_id)),
        virtual_camera_2d: world.get::<me_render::VirtualCamera2D>(e).copied(),
        virtual_camera_rig_2d: world.get::<me_render::VirtualCameraRig2D>(e).map(|rig| virtual_camera::capture(world, rig, target_id)),
        camera_stack_2d: world.get::<me_render::CameraStack2D>(e).map(|stack| camera_stack::capture(world, stack, target_id)),
    };
    if let Some(scripts) = world.get::<ScriptComponents>(e) { record.capture_scripts(scripts, target_id); }
    if let Some(runtime) = world.get_resource::<AnimationRuntime2D>() { runtime.capture_authored_channels(e, &mut record); }
    (key, record)
}

/// Clear scene entities in `World` and restore from a `SceneAsset` snapshot.
pub fn restore_scene_snapshot(world: &mut World, scene: &SceneAsset) -> HashMap<u64, Entity> {
    try_restore_scene_snapshot(world, scene).unwrap_or_else(|err| {
        tracing::warn!(%err, "scene snapshot restore rejected");
        HashMap::new()
    })
}

fn particle_record_errors(record: &EntityRecord) -> impl Iterator<Item = SceneFormatError> + '_ {
    let particle_2d = record.particle_system_2d.as_ref().and_then(|particle| particle.validate().err())
        .map(|source| SceneFormatError::InvalidParticleSettings { entity: record.stable_id, name: record.name.clone(), source });
    particle_2d.into_iter().chain(record.particle_system_3d.as_ref().and_then(|particle| particle.validate().err())
        .map(|source| SceneFormatError::InvalidParticle3DSettings { entity: record.stable_id, name: record.name.clone(), source }))
}

pub(crate) fn validate_line_renderers(records: &[EntityRecord]) -> Result<(), SceneFormatError> {
    for record in records {
        if let Some(line) = &record.line_renderer_2d {
            line.validate().map_err(|reason| SceneFormatError::InvalidLineRenderer2D { entity: record.stable_id, name: record.name.clone(), reason })?;
        }
    }
    Ok(())
}

/// Check records before replacing the scene. Keep bad authored emitter values available for repair.
/// The particle simulation validates the same values and leaves those emitters inactive.
pub fn validate_scene_for_restore(scene: &SceneAsset) -> Result<(), SceneFormatError> {
    prepare_scene_records(scene).map(|_| ())
}

pub fn try_restore_scene_snapshot(world: &mut World, scene: &SceneAsset) -> Result<HashMap<u64, Entity>, SceneFormatError> {
    let tilemaps = prepare_scene_records(scene)?;
    Ok(restore_prepared_scene(world, scene, tilemaps))
}

pub(crate) fn restore_prepared_scene(world: &mut World, scene: &SceneAsset, tilemaps: Vec<Option<me_ecs::tilemap::Tilemap>>) -> HashMap<u64, Entity> {
    for err in scene.entities.iter().flat_map(particle_record_errors) {
        tracing::warn!(%err, "invalid particle emitter retained for repair");
    }
    me_audio::stop_all_scene_voices(world);
    if let Some(snapshot) = scene.audio_startup_snapshot {
        world.insert_resource(crate::SceneStartupSnapshot(snapshot));
    } else {
        world.remove_resource::<crate::SceneStartupSnapshot>();
    }
    AnimationRuntime2D::stop(world);
    reset_particle_simulation_2d(world);
    reset_particle_simulation_3d(world);
    let existing: Vec<Entity> = world
        .query_filtered::<Entity, With<LocalTransform>>()
        .iter(world)
        .collect();
    for e in existing {
        world.despawn(e);
    }
    if world.contains_resource::<PhysicsWorld2D>() {
        reset_physics_2d(world, scene.physics_2d);
    } else {
        set_physics_settings_2d(world, scene.physics_2d);
        if let Some(mut time) = world.get_resource_mut::<me_app::Time>() {
            time.reset();
        }
    }
    if world.contains_resource::<PhysicsWorld3D>() {
        reset_physics_3d(world, scene.physics_3d);
    } else {
        set_physics_settings_3d(world, scene.physics_3d);
    }
    spawn_prepared_records(world, &scene.entities, scene.schema_version, None, None, None, None, tilemaps)
}

pub(crate) fn prepare_scene_records(scene: &SceneAsset) -> Result<Vec<Option<me_ecs::tilemap::Tilemap>>, SceneFormatError> {
    validate_line_renderers(&scene.entities)?;
    tilemap::prepare_records(&scene.entities)
}

pub fn instantiate_prefab(
    world: &mut World,
    prefab: &PrefabAsset,
    root_offset: Vec3,
    overrides: &[PrefabOverride],
) -> Vec<Entity> {
    instantiate_prefab_with_map(world, prefab, root_offset, overrides).into_values().collect()
}

/// Instantiate a Prefab and retain the source stable ID for each spawned entity.
pub fn instantiate_prefab_with_map(world: &mut World, prefab: &PrefabAsset, root_offset: Vec3, overrides: &[PrefabOverride]) -> HashMap<u64, Entity> {
    if let Err(err) = crate::particle_references::validate_prefab_closure(&prefab.entities) {
        tracing::warn!(%err, "prefab instantiation rejected");
        return HashMap::new();
    }
    let mut canonical;
    let (records, document_ids) = if prefab.entities.iter().any(|record| record.relative_joint_2d.is_some()) {
        canonical = prefab.entities.clone();
        relative_joint_2d::normalize_records(&mut canonical);
        let ids = crate::prefab_instance::allocate_instance_ids(world, &canonical);
        (canonical.as_slice(), Some(ids))
    } else {
        (prefab.entities.as_slice(), None)
    };
    let map = match spawn_records(world, records, prefab.schema_version, Some(root_offset), None, None, document_ids.as_ref()) {
        Ok(map) => map,
        Err(err) => {
            tracing::warn!(%err, "prefab instantiation rejected");
            return HashMap::new();
        }
    };
    let particle_bindings = prefab.entities.iter().any(crate::particle_references::has_slots);
    if particle_bindings || prefab.entities.iter().any(|record| record.camera_follow_2d.is_some() || record.camera_stack_2d.is_some() || record.virtual_camera_rig_2d.is_some() || record.ui_scrollbar.is_some() || drag_drop::has_components(record) || record.lod_group.is_some() || record.composite_member_2d.is_some() || record.navmesh_link_3d.is_some()) { assign_document_ids(world); }
    if particle_bindings {
        let ids = map.iter().map(|(&source, &entity)| (source, record_id(world, entity))).collect();
        crate::particle_references::remap_live(world, map.values().copied(), &ids);
    }
    for ov in overrides {
        for &e in map.values() {
            let matches = world
                .get::<SceneName>(e)
                .is_some_and(|n| n.0 == ov.target_name);
            if matches {
                if let Some(t) = ov.translation
                    && let Some(mut lt) = world.get_mut::<LocalTransform>(e)
                {
                    lt.translation = t;
                }
                if let Some(c) = ov.base_color
                    && let Some(mut mr) = world.get_mut::<MeshRenderer>(e)
                {
                    mr.base_color = c;
                }
            }
        }
    }
    map
}

/// Prepare canonical RON for a destination, or return `None` to keep an unchanged text scene's bytes.
pub fn prepare_scene_ron_save(path: &Path, scene: &SceneAsset) -> Result<Option<String>, SceneFormatError> {
    let mut scene = scene_for_save(scene)?;
    crate::render_texture_binding::refresh_for_save(path, &mut scene);
    crate::navigation::registry::refresh_scene_navmesh_for_save(path, &mut scene);
    let text = ron::ser::to_string_pretty(scene.as_ref(), ron::ser::PrettyConfig::default())?;
    let preserve_bytes = upgrade::matches_existing_scene_ron(path, &text,
        scene.entities.iter().all(|record| record.sprite_shape_2d.is_none()),
        scene.entities.iter().any(|record| record.ui_text.is_some()));
    Ok((!preserve_bytes).then_some(text))
}

pub fn save_scene_ron(path: &Path, scene: &SceneAsset) -> Result<(), SceneFormatError> {
    let Some(text) = prepare_scene_ron_save(path, scene)? else { return Ok(()) };
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

pub fn load_scene_ron(path: &Path) -> Result<SceneAsset, SceneFormatError> {
    load_scene_ron_with_diagnostics(path).map(|(scene, _)| scene)
}

pub fn load_scene_ron_with_diagnostics(path: &Path) -> Result<(SceneAsset, SceneLoadDiagnostics), SceneFormatError> {
    load_scene_ron_bytes_with_diagnostics(path, &std::fs::read(path)?)
}

pub fn load_scene_ron_bytes_with_diagnostics(path: &Path, bytes: &[u8]) -> Result<(SceneAsset, SceneLoadDiagnostics), SceneFormatError> {
    let text = std::str::from_utf8(bytes).map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let mut diagnostics = SceneLoadDiagnostics::default();
    let mut scene = decode_scene_ron_with_diagnostics(text, &mut diagnostics)?;
    crate::physics_material_3d::resolve_scene(path, &mut scene);
    Ok((crate::render_texture_binding::backfill_for_load(path, scene), diagnostics))
}

pub(crate) fn decode_scene_ron(text: &str) -> Result<SceneAsset, SceneFormatError> {
    decode_scene_ron_with_diagnostics(text, &mut SceneLoadDiagnostics::default())
}

fn decode_scene_ron_with_diagnostics(text: &str, diagnostics: &mut SceneLoadDiagnostics) -> Result<SceneAsset, SceneFormatError> {
    let mut scene: SceneAsset = ron::from_str(text)?;
    upgrade::restore_legacy_input_focus(&mut scene, text)?;
    upgrade_scene_with_diagnostics(scene, diagnostics)
}

#[cfg(test)]
fn upgrade_scene(scene: SceneAsset) -> Result<SceneAsset, SceneFormatError> {
    upgrade_scene_with_diagnostics(scene, &mut SceneLoadDiagnostics::default())
}
