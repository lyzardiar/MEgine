//! `.mscene.ron` + `rkyv` `.mscene.bin` scene serialization, Prefabs, and World snapshot/restore.
//!
//! Extension points for new scene components:
//! - Add `format/<component_group>.rs` for serialization helpers and entity bindings.
//! - Register the flat optional field on `EntityRecord` below (keep it flat to preserve RON/rkyv layout).
//! - Wire capture in `format/capture.rs`, validation/restore in `format/restore.rs`, spawn in `format/spawn.rs`, and patching in `format/prefab_edit.rs`.

use crate::animation_2d::AnimationRuntime2D;
use crate::{AnimationPlayer2D, CanvasGroup, SerializedAnimationPlayer2D};
pub use crate::canvas_group::SerializedCanvasGroup;
use crate::{UiMask, UiOutline, UiShadow, UiTextLinks, UiTextOverflow};
use crate::canvas::{CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiText};
use crate::{RectMask2D, RuntimeCanvasEntityBinding, ScrollRect, UiDropdown, UiInputField, UiNavigation, UiSlider, UiToggle};
use crate::record_keys::{assign_document_ids, record_id};
pub use crate::canvas::SerializedUiCanvas;
use crate::{AspectRatioFitter, ContentSizeFitter, UiLayoutElement, UiLayoutGroup};
pub use crate::canvas_controls::{SerializedScrollRect, SerializedUiInputField};
pub use crate::{SerializedUiDropdown, SerializedUiNavigation, SerializedUiSlider, SerializedUiToggle, UiToggleGroup};
use bevy_ecs::prelude::*;
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, SiblingOrdinal, sibling_sort_key};
pub use me_ecs::SceneActive;
pub use me_physics::SceneLayer;
use me_physics::{AreaDirectionalForce2D, BuoyancyEffector2D, OneWayPlatform2D, Collider2D, Collider3D, CompositeCollider2D, CompositeMember2D, ConstantForce2D, PhysicsSettings2D, PhysicsSettings3D, PhysicsWorld2D, PhysicsWorld3D, RigidBody2D, RigidBody3D, SerializedTilemapCollider2D, SurfaceEffector2D, reset_physics_2d, reset_physics_3d, set_physics_settings_2d, set_physics_settings_3d};
use me_render::{Camera3D, DirectionalLight, LineRenderer2D, MeshRenderer, PointLight, SpriteRenderer};
use me_render::sprite_skin::{SharedSpriteSkeleton2D, SpriteSkin2D};
use me_script::model::{ScriptComponents, ScriptSlot};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
#[cfg(test)]
use std::path::Path;

pub mod binary;
mod capture;
pub(crate) use capture::{
    SceneRecordData, authored_scene_entity, capture_scene, capture_selection_records, snapshot_record,
};
pub use capture::{
    capture_entity_record, capture_scene_document, capture_scene_snapshot, document_fingerprint,
    live_document_fingerprint,
};

/// Single source of truth for plain `Option<T>` component capture & spawn on `EntityRecord`.
/// Keeps `format/capture.rs` and `format/spawn.rs` in lockstep without changing serialization layout.
macro_rules! plain_record_components {
    (@body $mode:ident, $a:expr, $b:expr, $c:expr; clone: [$($cf:ident : $ct:ty),* $(,)?]; copy: [$($kf:ident : $kt:ty),* $(,)?]) => {
        plain_record_components!(@emit $mode, $a, $b, $c; clone: [$($cf : $ct),*]; copy: [$($kf : $kt),*]);
    };
    (@emit capture, $world:expr, $e:expr, $rec:expr; clone: [$($cf:ident : $ct:ty),*]; copy: [$($kf:ident : $kt:ty),*]) => {{
        $( $rec.$cf = $world.get::<$ct>($e).cloned(); )*
        $( $rec.$kf = $world.get::<$kt>($e).copied(); )*
    }};
    (@emit spawn, $cmd:expr, $rec:expr, $_u:expr; clone: [$($cf:ident : $ct:ty),*]; copy: [$($kf:ident : $kt:ty),*]) => {{
        $( if let Some(v) = &$rec.$cf { $cmd.insert(v.clone()); } )*
        $( if let Some(v) = $rec.$kf { $cmd.insert(v); } )*
    }};
    (capture: $world:expr, $e:expr, $rec:expr) => {
        plain_record_components!(@table capture, $world, $e, $rec);
    };
    (spawn: $cmd:expr, $rec:expr) => {
        plain_record_components!(@table spawn, $cmd, $rec, ());
    };
    (@table $mode:ident, $a:expr, $b:expr, $c:expr) => {
        plain_record_components!(@body $mode, $a, $b, $c;
            clone: [
                trail_renderer_2d: me_render::TrailRenderer2D,
                line_renderer_2d: me_render::LineRenderer2D,
                sorting_group: me_render::SortingGroup,
                shared_sprite_skeleton_2d: me_render::sprite_skin::SharedSpriteSkeleton2D,
                ui_raw_image: crate::UiRawImage,
                navmesh_surface_3d: crate::NavMeshSurface3D,
                instanced_foliage_3d: me_render::InstancedFoliage3D,
                humanoid_avatar_3d: crate::HumanoidAvatar3D,
                terrain_3d: me_render::Terrain3D,
                behavior_tree_3d: crate::BehaviorTreeAgent3D,
                ai_perception_3d: crate::AiPerception3D,
                ai_stimulus_3d: crate::AiStimulusSource3D,
                vehicle_3d: me_physics::Vehicle3D,
                cloth_3d: me_physics::Cloth3D,
                soft_body_3d: me_physics::SoftBody3D,
                network_object_3d: crate::NetworkObject3D,
                network_transform_3d: crate::NetworkTransform3D,
                light_2d: crate::format::SerializedLight2D,
                shadow_caster_2d: crate::format::SerializedShadowCaster2D,
                particle_system_2d: crate::format::SerializedParticleSystem2D,
                particle_system_3d: crate::format::SerializedParticleSystem3D,
                particle_modules_3d: me_vfx::SerializedParticleModules3D,
                rig_3d: crate::SerializedRig3D,
                collider_2d: me_physics::Collider2D,
                collider_geometry_3d: me_physics::ColliderGeometry3D,
                sprite_shape_2d: crate::format::SerializedSpriteShape2D,
                mesh_surface_shader: crate::MeshSurfaceShaderRef,
                sprite_mask_2d: crate::format::SerializedSpriteMask2D,
                ui_text_links: crate::UiTextLinks,
                localized_text: crate::LocalizedTextBinding,
                camera_target_texture: crate::CameraTargetTexture,
            ];
            copy: [
                virtual_camera_2d: me_render::VirtualCamera2D,
                canvas_renderer: crate::format::CanvasRendererSettings,
                rigid_body_2d: me_physics::RigidBody2D,
                tilemap_collider_2d: me_physics::SerializedTilemapCollider2D,
                content_size_fitter: crate::ContentSizeFitter,
                aspect_ratio_fitter: crate::AspectRatioFitter,
                ui_mask: crate::UiMask,
                ui_toggle_group: crate::UiToggleGroup,
                navmesh_link_3d: crate::NavMeshLink3D,
                navmesh_obstacle_3d: crate::NavMeshObstacle3D,
                water_surface_3d: me_render::WaterSurface3D,
                foliage_sway_3d: me_render::FoliageSway3D,
                advanced_pbr_3d: me_render::AdvancedPbr3D,
                baked_lightmap_3d: me_render::BakedLightmap3D,
                render_target_layers_3d: me_render::RenderTargetLayers3D,
                nav_agent_3d: crate::NavAgent3D,
                rigid_body_3d: me_physics::RigidBody3D,
                character_controller_3d: me_physics::CharacterController3D,
                composite_collider_2d: me_physics::CompositeCollider2D,
            ]
        );
    };
}
pub(super) use plain_record_components;
mod canvas_renderer;
pub use canvas_renderer::CanvasRendererSettings;
mod error;
pub use error::SceneFormatError;
pub(crate) use error::particle_record_errors;
mod mesh_lighting;
pub use mesh_lighting::{SerializedDirLight, SerializedMeshRenderer, SerializedPointLight};
pub mod physics_material;
pub use physics_material::PhysicsMaterial2DPaths;
mod restore;
pub(crate) use restore::{prepare_scene_records, restore_prepared_scene, validate_line_renderers};
pub use restore::{
    PreparedSceneRestore, instantiate_prefab, instantiate_prefab_with_map, prepare_scene_restore,
    restore_scene_snapshot, try_restore_scene_snapshot, validate_scene_for_restore,
};
mod legacy_animation;
pub(crate) use legacy_animation::validate_timeline_curves;
pub use legacy_animation::{SerializedAnimatorController, SerializedTimelinePlayer, start_scene_timelines};
#[cfg(feature = "ron-format")]
mod ron_io;
#[cfg(feature = "ron-format")]
pub use ron_io::{
    decode_scene_ron, load_scene_ron, load_scene_ron_bytes_with_diagnostics,
    load_scene_ron_with_diagnostics, prepare_scene_ron_canonical, prepare_scene_ron_save,
    resolve_and_backfill_scene_ron, save_scene_ron,
};
#[cfg(all(test, feature = "ron-format"))]
pub(crate) use ron_io::{fixture_ron_bytes_as_current, load_fixture_ron_as_current};
pub use crate::audio::{SerializedAudioListener, SerializedAudioSource};
pub use crate::skinning_3d::SerializedSkinnedMesh3D;
pub(crate) mod camera_follow;
pub(crate) mod camera_stack;
pub(crate) mod lod_group;
pub(crate) mod composite_2d;
pub use composite_2d::SerializedCompositeMember2D;
pub use lod_group::{SerializedLodFadeMode, SerializedLodGroup, SerializedLodLevel, SerializedLodMemberRef};
pub(crate) mod post_process_volume;
pub use post_process_volume::{
    SerializedColorGradingSettings, SerializedPostProcessVolume3D,
    SerializedPostProcessVolumeShape, SerializedVignetteSettings,
};
pub(crate) mod virtual_camera;
pub use virtual_camera::SerializedVirtualCameraRig2D;
pub use camera_stack::{SerializedCameraStack2D, SerializedCameraStackOverlay2D};
mod canvas_bindings;
mod virtual_list;
mod drag_drop;
pub(crate) mod font;
mod joints_2d;
mod joints_3d;
mod ragdoll_3d;
pub use joints_2d::{SerializedDistanceJoint2D, SerializedFixedJoint2D, SerializedHingeJoint2D, SerializedPrismaticJoint2D, SerializedSpringJoint2D};
pub(crate) mod relative_joint_2d;
pub use relative_joint_2d::{RelativeJointNumericField, SerializedRelativeBodyBinding2D, SerializedRelativeJoint2D};
pub(crate) use joints_2d::JointComponents;
pub use joints_3d::{SerializedConfigurableJoint3D, SerializedDistanceJoint3D, SerializedFixedJoint3D, SerializedHingeJoint3D, SerializedPrismaticJoint3D, SerializedSpringJoint3D};
pub(crate) use joints_3d::JointComponents3D;
mod tilemap;
mod canvas_group;
mod spawn;
mod prefab_edit;
pub use prefab_edit::{apply_record_patch, capture_document_record};
pub(crate) use prefab_edit::prepare_map_patch;
mod sprite_skin_2d;
pub(crate) mod sprite_ik;
pub use sprite_ik::{SerializedSpriteIk2D, SerializedTwoBoneIkChain2D};
mod upgrade;
pub use sprite_skin_2d::SerializedSpriteSkin2D;
pub use me_render::SpriteShape2D as SerializedSpriteShape2D;
pub(crate) use spawn::spawn_prepared_records;
pub(crate) use spawn::{prepare_spawn_records, resolve_record_bindings, spawn_record, spawn_record_with_id, spawn_records};
pub use upgrade::{normalize_current_scene_with_diagnostics, scene_for_save};
pub(crate) use upgrade::normalize_scene_for_save_in_place;
pub use binary::SCENE_BIN_MAGIC;
pub use binary::decode_scene_bin;
pub use binary::{BinaryPreviewNode, read_binary_scene_preview};
pub use binary::{backfill_scene_bin, encode_scene_bin, load_scene_bin, load_scene_bin_bytes_with_diagnostics, load_scene_bin_with_diagnostics, save_scene_bin};
mod scripts;
mod decals;
mod lighting_2d;
pub(crate) mod one_way;
#[cfg(test)]
mod one_way_tests;

pub use me_render::{Camera3D as SerializedCamera3D, SerializedCameraFollow2D};
use me_vfx::{reset_particle_simulation_2d, reset_particle_simulation_3d};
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

pub const SCENE_SCHEMA_VERSION: u32 = 114;

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneName(pub String);

#[derive(Component, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SceneTag(pub String);

pub use me_ecs::SceneStatic;

fn default_true() -> bool {
    true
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
    #[rkyv(with = rkyv::with::Map<physics_material::WithMaterial>)]
    pub collider_2d: Option<Collider2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[rkyv(with = rkyv::with::Map<physics_material::WithMaterial>)]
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
    pub ui_progress_bar: Option<crate::SerializedUiProgressBar>,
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
    pub physics_combine_3d: Option<me_physics::PhysicsCombine3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub static_mesh_3d: Option<crate::skinning_3d::StaticMesh3D>,
    /// Pre-88 instances could have local audio edits without override keys.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prefab_audio_tracked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_textures: Option<crate::MeshTextureRefs>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub collider_2d_material_path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tilemap_collider_2d_material_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas_renderer: Option<CanvasRendererSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider_geometry_3d: Option<me_physics::ColliderGeometry3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character_controller_3d: Option<me_physics::CharacterController3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_surface_shader: Option<crate::MeshSurfaceShaderRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub particle_modules_3d: Option<me_vfx::SerializedParticleModules3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rig_3d: Option<crate::SerializedRig3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ragdoll_3d: Option<crate::Ragdoll3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navmesh_obstacle_3d: Option<crate::NavMeshObstacle3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decal_projector: Option<me_render::DecalProjector>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_safe_area: Option<crate::UiSafeArea>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_tooltip: Option<crate::UiTooltipTrigger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_target_layers_3d: Option<me_render::RenderTargetLayers3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_process_volume_3d: Option<SerializedPostProcessVolume3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance_joint_2d: Option<SerializedDistanceJoint2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spring_joint_2d: Option<SerializedSpringJoint2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prismatic_joint_2d: Option<SerializedPrismaticJoint2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance_joint_3d: Option<SerializedDistanceJoint3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spring_joint_3d: Option<SerializedSpringJoint3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prismatic_joint_3d: Option<SerializedPrismaticJoint3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configurable_joint_3d: Option<SerializedConfigurableJoint3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflection_probe: Option<me_render::ReflectionProbe3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub water_surface_3d: Option<me_render::WaterSurface3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foliage_sway_3d: Option<me_render::FoliageSway3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instanced_foliage_3d: Option<me_render::InstancedFoliage3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advanced_pbr_3d: Option<me_render::AdvancedPbr3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub morph_targets_3d: Option<me_anim::MorphTargets3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub humanoid_avatar_3d: Option<crate::HumanoidAvatar3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_director: Option<crate::SerializedTimelineDirector>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terrain_3d: Option<me_render::Terrain3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baked_lightmap_3d: Option<me_render::BakedLightmap3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behavior_tree_3d: Option<crate::BehaviorTreeAgent3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_perception_3d: Option<crate::AiPerception3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_stimulus_3d: Option<crate::AiStimulusSource3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vehicle_3d: Option<me_physics::Vehicle3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloth_3d: Option<me_physics::Cloth3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soft_body_3d: Option<me_physics::SoftBody3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_object_3d: Option<crate::NetworkObject3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_transform_3d: Option<crate::NetworkTransform3D>,
}

impl Default for EntityRecord {
    fn default() -> Self {
        Self {
            stable_id: 0, name: String::new(), tag: String::new(), active: true, layer: 0, is_static: false,
            parent_id: None, sibling_index: 0, translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3],
            mesh: None, camera: None, dir_light: None, point_light: None, spot_light: None, sprite: None,
            rect_transform: None, ui_canvas: None, canvas_scaler: None, ui_image: None, ui_text: None,
            ui_shadow: None, ui_outline: None, ui_button: None, rigid_body_2d: None, collider_2d: None,
            tilemap_collider_2d: None, animation_player_2d: None, layout_group: None, layout_element: None,
            grid_2d: None, tilemap: None, ui_rect_mask_2d: None, ui_scroll_rect: None, ui_scrollbar: None, ui_progress_bar: None,
            ui_input_field: None, ui_navigation: None, scripts: Vec::new(), scripts_next_slot_id: None,
            light_2d: None, shadow_caster_2d: None, particle_system_2d: None, particle_system_3d: None,
            content_size_fitter: None, ui_slider: None, ui_toggle: None, ui_toggle_group: None,
            ui_dropdown: None, ui_canvas_group: None, fixed_joint_2d: None, hinge_joint_2d: None,
            skinned_mesh_3d: None, sprite_skin_2d: None, camera_follow_2d: None, rigid_body_3d: None,
            collider_3d: None, fixed_joint_3d: None, hinge_joint_3d: None, audio_source: None,
            audio_listener: None, sprite_shape_2d: None, snapshot_record_id: None, prefab_link: None,
            ui_mask: None, sprite_mask_2d: None, ui_text_links: None, camera_stack_2d: None,
            aspect_ratio_fitter: None, lod_group: None, ui_text_overflow: None, composite_collider_2d: None,
            composite_member_2d: None, trail_renderer_2d: None, sorting_group: None, area_directional_force_2d: None,
            virtual_camera_2d: None, virtual_camera_rig_2d: None, shared_sprite_skeleton_2d: None,
            localized_text: None, camera_target_texture: None, ui_drag_source: None, ui_drop_zone: None,
            ui_virtual_list: None, line_renderer_2d: None, sprite_ik_2d: None, navmesh_surface_3d: None,
            nav_agent_3d: None, ui_event_trigger: None, surface_effector_2d: None, ui_raw_image: None,
            constant_force_2d: None, relative_joint_2d: None, buoyancy_effector_2d: None, navmesh_link_3d: None,
            one_way_platform_2d: None, one_way_platform_2d_source: None, timeline_player: None,
            animator_controller: None, collider_material_3d: None, physics_combine_3d: None,
            static_mesh_3d: None, prefab_audio_tracked: false, mesh_textures: None,
            collider_geometry_3d: None, character_controller_3d: None, mesh_surface_shader: None,
            particle_modules_3d: None, collider_2d_material_path: String::new(),
            tilemap_collider_2d_material_path: String::new(), canvas_renderer: None, rig_3d: None,
            ragdoll_3d: None, navmesh_obstacle_3d: None, decal_projector: None, reflection_probe: None,
            water_surface_3d: None, foliage_sway_3d: None, instanced_foliage_3d: None, advanced_pbr_3d: None,
            morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None,
            baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None,
            vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None,
            network_transform_3d: None, render_target_layers_3d: None, post_process_volume_3d: None,
            distance_joint_2d: None, spring_joint_2d: None, prismatic_joint_2d: None,
            distance_joint_3d: None, spring_joint_3d: None, prismatic_joint_3d: None,
            configurable_joint_3d: None, ui_safe_area: None, ui_tooltip: None,
        }
    }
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
pub struct SceneLoadDiagnostics {
    pub source_schema_version: u32,
    pub relative_joint_normalization: HashMap<u64, Vec<RelativeJointNumericField>>,
}

impl Default for SceneLoadDiagnostics {
    fn default() -> Self {
        Self {
            source_schema_version: SCENE_SCHEMA_VERSION,
            relative_joint_normalization: HashMap::new(),
        }
    }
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
