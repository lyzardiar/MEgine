//! MEngine v2 Layer-3 Scene & Unified TransactionLog crate.
//!
//! Owns `.mscene.ron` (human-editable source), `rkyv` `.mscene.bin` (fast cooked runtime),
//! Prefab instantiation/overrides, World snapshot/restore (for instant Play Mode), and
//! the engine's single `TransactionLog` shared by `me-agent` and `me-editor` (`Ctrl+Z`).

pub mod animation_2d;
#[cfg(all(feature = "script", feature = "ron-format", not(target_arch = "wasm32"), any(windows, unix)))]
pub mod project_scripts;
#[cfg(all(feature = "devtools-probes", feature = "native-audio"))]
pub mod spatial_audio_replay;
#[cfg(feature = "navigation")]
pub mod navigation;
#[cfg(not(feature = "navigation"))]
#[path = "navigation_stub.rs"]
pub mod navigation;
pub use navigation::*;
mod nav_obstacle_3d;
pub use nav_obstacle_3d::{NavMeshObstacle3D, NavObstacleShape3D};
pub mod sprite_parts_2d;
pub mod sprite_shape_references;
#[cfg(feature = "physics-2d")]
pub mod sprite_shape_collider;
mod audio;
pub use audio::{SceneStartupSnapshot, SerializedAudioListener, SerializedAudioSource};
#[cfg(any(target_arch = "wasm32", test))]
mod web_audio;
#[cfg(target_arch = "wasm32")]
pub use web_audio::{BuiltInAudioClip, WebClipId, WebOneShot, WebOneShotAudio};
#[cfg(all(target_arch = "wasm32", feature = "audio"))]
pub use web_audio::{WebGainRamp, WebMixer};
mod canvas;
mod canvas_overlays;
pub use canvas_overlays::{DEFAULT_TOOLTIP_DELAY_MS, DEFAULT_TOOLTIP_MAX_WIDTH, MAX_TOOLTIP_DELAY_MS, MAX_TOOLTIP_TEXT_BYTES, SerializedUiSafeArea, TooltipAnchorMode, TooltipPlacementSide, UiSafeArea, UiTooltipTrigger};
mod canvas_image_gradient;
mod canvas_group;
mod canvas_event_trigger;
pub use canvas_event_trigger::{CanvasTriggerKind, SerializedUiEventTrigger, SerializedUiEventTriggerBinding, UiEventTrigger, UiEventTriggerBinding, UiEventTriggerBindingData, UiEventTriggerData};
pub mod canvas_virtual_list;
mod virtual_list_topology;
mod virtual_list_template;
pub use canvas_virtual_list::{SerializedUiVirtualList, TransientSceneEntity, UiVirtualList, UiVirtualListData, VirtualListRowBinding, VirtualListRowInstance, VirtualListRuntimeData, VirtualRowKey, VirtualRowRecord, VirtualRowValue};
pub use virtual_list_topology::{VirtualListDiagnostics, VirtualListTopology, resolve_virtual_list};
pub use virtual_list_template::VirtualListTemplateSnapshot;
pub use animation_2d::{AnimationDriver2D, AnimationPlayer2D, AnimationTarget2D, RuntimeAnimationTarget2D, SerializedAnimationBinding2D, SerializedAnimationPlayer2D};
mod canvas_layout;
mod canvas_controls;
mod canvas_scroll_rect;
mod canvas_progress_bar;
mod canvas_drag_drop;
pub use canvas_drag_drop::{DragPreviewMode, DragScrollConflictPolicy, DragSourceBinding, DragSourceBindingData, DropZoneBinding, DropZoneBindingData,
    SerializedDragSourceBinding, SerializedDropZoneBinding, SerializedUiDragSource, SerializedUiDropZone, UiDragSource, UiDragSourceData, UiDropZone, UiDropZoneData};
mod canvas_sprite_swap;
pub use canvas_sprite_swap::{CanvasSpriteRef, CanvasSpriteSlots, SelectableTransition};
mod canvas_navigation;
mod control_bindings;
#[cfg(test)]
mod scrollbar_tests;
#[cfg(test)]
mod joints_v106_tests;
#[cfg(test)]
mod v107_tests;
#[cfg(test)]
mod v108_tests;
#[cfg(test)]
mod v109_tests;
#[cfg(test)]
mod v110_tests;
#[cfg(test)]
mod v111_tests;
#[cfg(test)]
mod v112_tests;
#[cfg(test)]
mod v113_tests;
#[cfg(test)]
mod v114_tests;
pub mod ai_runtime;
pub mod cloth_runtime;
pub mod dlc_runtime;
pub mod net_runtime;
pub use dlc_runtime::{DlcMountRegistry, MountedDlcBundle};
pub use net_runtime::{
    NetworkAuthority, NetworkObject3D, NetworkPlugin3D, NetworkTransform3D, NetworkWorld3D,
    clear_net_runtime, effective_net_id, poll_network_in_3d_system, publish_network_out_3d_system,
};
pub use ai_runtime::{
    AiBehaviorFixedUpdate, AiNoiseQueue3D, AiPerception3D, AiPerceptionRuntime3D, AiPlugin3D,
    AiStimulusSource3D, BehaviorTreeAgent3D, BehaviorTreeRegistry3D, BehaviorTreeRuntime3D,
    EmittedBtAction, step_ai_perception_3d_system, step_behavior_trees_3d_system,
};
pub use cloth_runtime::{
    ClothSoftBodyPlugin3D, ClothSoftBodyPreviewSync3D, step_cloth_softbody_3d_system,
    sync_cloth_softbody_preview,
};
pub mod terrain_runtime;
pub mod lightmap_bake;
pub mod humanoid_retarget;
pub use humanoid_retarget::{HumanoidAvatar3D, build_avatar, retarget_clip_into_animator};
pub mod timeline_director;
pub use timeline_director::{SerializedTimelineDirector, TimelineDirector, TimelineDirectorPlugin, evaluate_timeline_director_at, step_timeline_directors_system};
mod environment_settings;
pub use environment_settings::{apply_main_light_shadows, normalized_background_intensity, project_scene_environment};
pub mod format;
pub mod play_snapshot;
#[cfg(all(feature = "probe-baking", any(windows, unix)))]
pub mod probe_bake;
pub use play_snapshot::{BaseEntityRecord, PlayWorldSnapshot};
pub mod mesh_textures;
pub use mesh_textures::{MeshTextureRef, MeshTextureRefs};
pub mod mesh_surface_shader;
pub use mesh_surface_shader::MeshSurfaceShaderRef;
mod material_maps;
pub mod project_textures;
pub use project_textures::ProjectTextures;
pub use material_maps::{MaterialMap, MaterialMaps, TextureReference};
#[cfg(not(target_arch = "wasm32"))]
pub mod scene_switch;
pub mod vfs_io;
mod render_texture_binding;
pub use me_render::{CameraTargetTexture, DecalProjector, PostProcessVolume3D, PostProcessVolumeShape, ReflectionProbe3D, RenderTextureFrameState, RenderTextureState, RenderTextureStatus};
pub use vfs_io::{SceneVfsError, load_scene_from_vfs, restore_scene_from_vfs};
pub mod prefab_image_fill;
pub mod prefab_diff;
pub use prefab_diff::{PrefabVariantMaterializationError, materialize_scene_prefabs, materialize_scene_variants};
pub mod prefab_instance;
pub mod prefab_variant;
pub use prefab_instance::{
    PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, SerializedPrefabLink,
    capture_nested_prefab_subtree, capture_prefab_subtree, instantiate_linked_prefab, save_prefab_subtree, upgrade_prefab,
};
pub mod rig_3d;
pub mod ragdoll_3d;
pub use ragdoll_3d::{
    Ragdoll3D, RagdollImpulseTarget, RagdollRuntime3D, apply_ragdoll_impulse_3d,
    build_ragdoll_sources_from_skeleton, disable_ragdoll_3d, enable_ragdoll_3d,
    register_ragdoll_3d_systems, sync_ragdoll_3d_after_physics, sync_ragdoll_3d_before_physics,
};
pub mod skinning_3d;
pub use rig_3d::{
    RIG_CONSTRAINTS_FIELD, RIG_FOOT_IK_FIELD, RIG_LAYERS_FIELD, RIG_ROOT_MOTION_FIELD,
    RIG_TWO_BONE_IK_FIELD, RigAimConstraint3D, RigAvatarMask3D, RigConstraint3D, RigEditError3D,
    RigFootChain3D, RigFootGroundingIk3D, RigJointRef3D, RigLayer3D, RigParentConstraint3D,
    RigPositionConstraint3D, RigRootMotion3D, RigRotationConstraint3D, RigTwoBoneIk3D,
    SerializedRig3D, validate_rig_edit_3d,
};
pub use skinning_3d::{RigBindingDiagnostic3D, RigChoices3D, RigClipChoice3D, RigJointChoice3D, RigPreview3D, RigPreviewCache3D, RigPreviewError3D, SerializedSkinnedMesh3D, preview_rig_3d, rig_choices_3d, set_runtime_foot_ik_weight_3d, set_runtime_rig_constraint_weight_3d, validate_rig_bindings_3d};
mod hierarchy;
mod joint_bindings;
mod prefab_particle_fields;
mod particle_references;
pub mod particle_modules_3d;
pub use prefab_particle_fields::{PrefabParticleField, PrefabParticleOverrideError};
mod record_keys;
pub mod camera_follow_2d;
pub use camera_follow_2d::camera_follow_polygon_screen_role;
#[cfg(feature = "devtools-probes")]
pub mod camera_polygon_replay;
pub mod virtual_camera_2d;
mod script_host;
pub use script_host::{PendingReflectionProbeRenders, SceneScriptHost, ScriptImageSpriteChanges, has_script_component};
#[cfg(all(test, not(target_arch = "wasm32")))]
mod body_mass_properties_2d_tests;
pub mod static_flags;
pub use static_flags::SceneStaticFlags;
pub mod transaction;
pub mod physics_material_2d;
pub mod physics_material_3d;
pub mod physics_3d_inspector;
pub mod tilemap_physics;
pub mod tilemap_navigation;

/// Resolve the project policy before either desktop host synchronizes its first colliders.
#[cfg(feature = "ron-format")]
pub fn load_project_physics_layers(root: &std::path::Path) -> me_project::Result<me_physics::PhysicsLayerMatrix> {
    if root.as_os_str().is_empty() { return Ok(Default::default()); }
    let settings = me_project::physics_layers::ProjectPhysicsLayers::load(root)?;
    Ok(me_physics::PhysicsLayerMatrix { layers_2d: settings.layers_2d, layers_3d: settings.layers_3d })
}

#[cfg(feature = "devtools-probes")]
pub mod rigidbody_2d_interpolation_probe;
#[cfg(feature = "devtools-probes")]
pub mod area_force_2d_probe;
#[cfg(feature = "devtools-probes")]
pub mod buoyancy_effector_2d_probe;
#[cfg(feature = "devtools-probes")]
pub mod relative_joint_2d_probe;
#[cfg(feature = "devtools-probes")]
pub mod surface_effector_2d_probe;
#[cfg(feature = "devtools-probes")]
pub mod constant_force_2d_probe;
#[cfg(feature = "devtools-probes")]
pub mod sprite_swap_replay;
#[cfg(feature = "devtools-probes")]
pub mod box_cast_2d_probe;
#[cfg(feature = "devtools-probes")]
pub mod capsule_cast_2d_probe;
#[cfg(feature = "devtools-probes")]
pub mod capsule_overlap_2d_probe;
#[cfg(feature = "devtools-probes")]
pub mod collider_distance_2d_probe;
#[cfg(all(not(target_arch = "wasm32"), feature = "devtools-probes"))]
pub mod overlap_point_2d_probe;
#[cfg(feature = "devtools-probes")]
pub mod physics_read_2d_replay;

mod raw_image;
pub use raw_image::{RawImageTexture, UiRawImage};
pub use canvas::{ButtonClickBinding, CanvasCameraBinding, CanvasRenderMode, CanvasScaleMode, CanvasScaler, RectTransform, RuntimeCanvasCameraBinding, UiButton, UiCanvas, UiImage, UiText, UiTextAlignH, UiTextAlignV, UiTextAutoSize, UiTextOverflow, UiTextRenderMode};
pub use canvas_image_gradient::{UI_IMAGE_LINEAR_GRADIENT_KEY, UiImageGradientDirection, UiImageLinearGradient};
mod canvas_effects;
pub use canvas_effects::{UiOutline, UiShadow};
mod canvas_text_links;
pub mod localization;
pub use localization::{LocalizedParamValue, LocalizedTextBinding, StringTableRef};
pub use canvas_text_links::{TextLinkClickBinding, UiTextLinks};
mod canvas_inline_sprites;
pub use canvas_inline_sprites::{InlineSpriteBinding, InlineSpriteBindingError, InlineSpriteRef, MAX_INLINE_SPRITE_ALT_BYTES, MAX_INLINE_SPRITE_BINDINGS, MAX_INLINE_SPRITE_KEY_BYTES, is_valid_inline_sprite_key};
pub use canvas_group::{CanvasGroup, SerializedCanvasGroup, UiCanvasGroup};
pub use canvas_layout::{AspectRatioFitMode, AspectRatioFitter, ContentFitMode, ContentSizeFitter, GridConstraint, GridLayout, GridStartAxis, GridStartCorner, LayoutAlignment, LayoutGroupKind, LayoutPadding, LinearLayout, UiLayoutElement, UiLayoutGroup};
pub use canvas_controls::{InputContentType, InputLineType, InputTextBinding, MAX_UI_MASK_DEPTH, RectMask2D, UiMask,
    ScrollMovementType, ScrollRect, ScrollbarAxis, SerializedScrollRect, SerializedUiInputField, SerializedUiScrollbar, UiInputField, UiScrollbar, InputFieldEditStyle};
pub use canvas_progress_bar::{ProgressBarDirection, SerializedUiProgressBar, UiProgressBar, UiProgressBarData};
pub use canvas_controls::{BoolValueBinding, DROPDOWN_MAX_OPTIONS, DropdownOption, FloatValueBinding, IntValueBinding,
    SerializedUiDropdown, SerializedUiSlider, SerializedUiToggle, UiDropdown, UiDropdownData, UiSlider, UiToggle, UiToggleGroup,
    normalize_dropdown_item_height, normalize_dropdown_max_visible_items, normalize_dropdown_value, normalize_state_color};
pub use me_base::slider_math::{SliderDirection, SliderValues, normalize_slider};
pub use canvas_navigation::{CanvasEntityBinding, NavigationMode, RuntimeCanvasEntityBinding, SerializedUiNavigation, UiNavigation};
pub use control_bindings::{CanvasBindingError, CanvasBindingSlot, ScrollbarScrollTarget, apply_canvas_group_overrides, resolve_canvas_group_target, resolve_scrollbar_scroll_rect};
pub use format::{SerializedRelativeBodyBinding2D, SerializedRelativeJoint2D, SerializedSpriteIk2D, SerializedTwoBoneIkChain2D};
pub use hierarchy::{scene_preorder, selected_subtrees};
pub use transaction::{NOOP_TRANSACTION_ID, reparent_local_preserving_world, validate_reparent};
pub use transaction::bind_sprite_ik_target;
#[cfg(feature = "ron-format")]
pub use format::{load_scene_ron, save_scene_ron};
pub use format::{
    capture_scene_document, capture_scene_snapshot, instantiate_prefab, load_scene_bin,
    restore_scene_snapshot, save_scene_bin, EntityRecord, PrefabAsset,
    CanvasRendererSettings, PhysicsMaterial2DPaths, PrefabOverride, SceneActive, SceneAsset, SceneLayer, SceneName, SceneStatic, SceneTag,
    SerializedDistanceJoint2D, SerializedFixedJoint2D, SerializedHingeJoint2D, SerializedPrismaticJoint2D, SerializedSpringJoint2D,
    SerializedLight2D, SerializedParticleSystem2D, SerializedShadowCaster2D, SerializedSpriteSkin2D,
    SerializedCompositeMember2D, SerializedConfigurableJoint3D, SerializedDistanceJoint3D, SerializedFixedJoint3D, SerializedHingeJoint3D, SerializedPrismaticJoint3D, SerializedSpringJoint3D,
    SerializedLodGroup, SerializedLodLevel, SerializedLodMemberRef,
    SCENE_SCHEMA_VERSION, SerializedCamera3D, SerializedCameraFollow2D, SerializedCameraStack2D, SerializedCameraStackOverlay2D,
    SerializedRectTransform, SerializedSpriteMask2D, SerializedSpriteRenderer, SerializedUiButton,
    SerializedRectMask2D, SerializedUiCanvas, SerializedUiImage, SerializedUiMask, SerializedUiText,
};
pub use me_ecs::{HierarchyOrder, SiblingIndex, SiblingOrdinal, sibling_sort_key};
pub use record_keys::{ensure_relative_joint_target_id, occupied_document_ids, record_id, scene_record_id};
mod audio_listener;
pub use audio_listener::resolve_scene_audio_listener;
pub use transaction::CanvasComponentEdit;
pub use transaction::Joint3DEdit;
pub use transaction::{lod_member_binding, lod_member_issue, recalculate_lod_bounds, valid_lod_thresholds};
pub use transaction::CanvasComponentEdit as CanvasEdit;
pub use transaction::{
    CommittedTransaction, DryRunReport, Physics3DPreset, SceneOp, SceneSubtree, TransactionBatch, TransactionLog, TxError, capture_scene_subtree, reciprocate_collision_mask_3d, is_camera_follow_target_allowed, camera_stack_overlay_binding,
};

use me_app::{App, PhysicsFixedUpdate, Plugin, Stage};
use bevy_ecs::schedule::{IntoScheduleConfigs, common_conditions::{any_with_component, resource_exists}};
use me_vfx::ParticleSystem3D;
#[cfg(feature = "vfx")]
use me_vfx::{ParticleRuntime2D, ParticleRuntime3D, ParticleSystem2D, particle_fixed_update_2d, particle_fixed_update_3d};

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn name(&self) -> &'static str {
        "me.scene"
    }

    fn build(&self, app: &mut App) {
        app.insert_resource(hierarchy::HierarchyOrderRevision::default());
        app.add_plugin(NavigationPlugin3D);
        app.add_plugin(TimelineDirectorPlugin);
        app.add_plugin(AiPlugin3D);
        app.add_plugin(ClothSoftBodyPlugin3D);
        app.add_plugin(NetworkPlugin3D);
        app.insert_resource(DlcMountRegistry::default());
        #[cfg(all(feature = "script", feature = "animation"))]
        skinning_3d::events::install(app);
        #[cfg(all(not(feature = "script"), feature = "physics-3d", feature = "animation"))]
        app.add_systems(
            Stage::FixedUpdate,
            skinning_3d::foot_ik::update_foot_grounding_3d_system
                .after(PhysicsFixedUpdate)
                .before(me_anim::SkinPlaybackSet3D)
                .run_if(skinning_3d::foot_ik::should_update_foot_grounding),
        );
        app.world.register_component::<UiDragSource>();
        app.world.register_component::<UiDropZone>();
        app.world.register_component::<me_render::CameraFollow2D>();
        app.world.register_component::<me_render::TrailRenderer2D>();
        app.world.register_component::<me_render::LineRenderer2D>();
        app.world.register_component::<me_render::SpriteShape2D>();
        app.world.register_component::<me_render::SortingGroup>();
        app.world.register_component::<me_render::DecalProjector>();
        app.world.register_component::<me_render::ReflectionProbe3D>();
        app.world.register_component::<me_render::WaterSurface3D>();
        app.world.register_component::<me_render::FoliageSway3D>();
        app.world.register_component::<me_render::InstancedFoliage3D>();
        app.world.register_component::<me_render::AdvancedPbr3D>();
        app.world.register_component::<me_render::PostProcessVolume3D>();
        app.world.register_component::<me_render::Terrain3D>();
        app.world.register_component::<me_render::TerrainRuntimeTextures3D>();
        app.world.register_component::<me_render::TerrainFoliageMeshes3D>();
        app.world.register_component::<me_render::BakedLightmap3D>();
        app.world.register_component::<terrain_runtime::TerrainColliderSync3D>();
        app.world.register_component::<lightmap_bake::BakedLightmapRuntimeMesh3D>();
        #[cfg(feature = "physics-3d")]
        app.add_systems(
            Stage::FixedUpdate,
            terrain_runtime::sync_terrain_colliders_system
                .before(PhysicsFixedUpdate)
                .run_if(terrain_runtime::should_sync_terrain_colliders),
        );
        use me_render::trail_2d::{TrailRenderer2D, TrailRuntime2D, prune_trail_history, sample_trails_fixed};
        app.add_systems(Stage::FixedUpdate, (me_ecs::propagate_transforms_system.run_if(any_with_component::<TrailRenderer2D>), sample_trails_fixed)
            .chain().after(PhysicsFixedUpdate).after(me_app::ParticleFixedUpdate2D).after(me_script::ScriptPhysicsEvents)
            .run_if(resource_exists::<TrailRuntime2D>));
        app.add_systems(Stage::PostUpdate, prune_trail_history.after(me_ecs::propagate_transforms_system).run_if(resource_exists::<TrailRuntime2D>));
        app.insert_resource(TransactionLog::default());
        #[cfg(feature = "audio")]
        {
            app.insert_resource(me_audio::ListenerFrame::default());
            app.add_systems(Stage::PostUpdate, (
                hierarchy::sync_hierarchy_order,
                audio_listener::collect_audio_listener_frame_system.after(me_ecs::propagate_transforms_system),
            ).chain().before(me_audio::sync_audio_sources_system));
            #[cfg(all(not(target_arch = "wasm32"), feature = "native-audio", feature = "physics-3d"))]
            app.add_systems(Stage::PostUpdate, audio_listener::sync_scene_voice_occlusion.after(audio_listener::collect_audio_listener_frame_system).before(me_audio::sync_audio_sources_system));
        }
        #[cfg(not(feature = "audio"))]
        app.add_systems(Stage::PostUpdate, hierarchy::sync_hierarchy_order);
    }
}

/// Integrates the shared particle step into the scene and script schedule.
pub struct SceneParticlePlugin2D;

impl Plugin for SceneParticlePlugin2D {
    fn name(&self) -> &'static str { "me.scene.particle_2d" }

    fn build(&self, app: &mut App) {
        #[cfg(feature = "vfx")]
        {
            app.add_plugin(me_vfx::ParticlePlugin2D);
            app.add_systems(Stage::FixedUpdate, hierarchy::sync_hierarchy_order.after(PhysicsFixedUpdate).before(particle_fixed_update_2d)
                .run_if(resource_exists::<ParticleRuntime2D>).run_if(any_with_component::<ParticleSystem2D>));
        }
        #[cfg(not(feature = "vfx"))]
        let _ = app;
    }
}

/// Publish the 3D session after fixed simulation has committed the scene pose.
pub struct SceneParticlePlugin3D;

impl Plugin for SceneParticlePlugin3D {
    fn name(&self) -> &'static str { "me.scene.particle_3d" }

    fn build(&self, app: &mut App) {
        app.world.register_component::<ParticleSystem3D>();
        #[cfg(feature = "vfx")]
        app.add_systems(Stage::FixedUpdate, (
            (hierarchy::sync_hierarchy_order, me_ecs::propagate_transforms_system).chain().run_if(any_with_component::<ParticleSystem3D>),
            particle_fixed_update_3d,
        ).chain().after(me_script::ScriptFixedUpdate).after(PhysicsFixedUpdate).after(me_script::ScriptPhysicsEvents).run_if(resource_exists::<ParticleRuntime3D>));
    }
}

#[cfg(feature = "render-evidence")]
pub mod trail_evidence;
#[cfg(feature = "devtools-probes")]
pub mod particle_collision_evidence;
#[cfg(feature = "devtools-probes")]
pub mod particle_limit_velocity_evidence;
#[cfg(feature = "render-evidence")]
pub mod particle_subemitter_evidence;
pub mod toggle_group;
