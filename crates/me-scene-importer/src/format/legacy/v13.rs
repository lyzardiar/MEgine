//! Frozen MSCENE13 layout, including Canvas focus fields.

use super::super::{EntityRecord, SceneAsset, SceneFormatError};
use super::common::{DirLightRecord, MeshRecord, PointLightRecord, ScaleModeV4, ScalerV4, TextV4};
use super::v4::{CameraV4, ImageV4};
use super::v5::{CameraBindingV5, RectV5, RenderModeV5};
use super::v6::{ColliderV6, PhysicsSettingsV6, RigidBodyV6, TilemapColliderV6};
use super::v7::AnimationPlayerV7;
use super::v8::{UiLayoutElementV8, UiLayoutGroupV8};
use super::v9::GridV9;
use super::v10::{InputV10, RectMaskV10, ScrollV10};
use super::v11::SlotV11;
use super::v12::{CasterV12, LightV12, SpriteV12, TilemapV12};
use crate::{ButtonClickBinding, NavigationMode, SerializedUiCanvas, SerializedUiNavigation, UiButton};
use me_physics::PhysicsSettings2D;
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
pub(super) struct CanvasV13 {
    render_mode: RenderModeV5,
    sorting_order: i32,
    pixel_perfect: bool,
    scale_mode: ScaleModeV4,
    reference_resolution: [f32; 2],
    match_width_or_height: f32,
    scale_factor: f32,
    camera_binding: CameraBindingV5,
    plane_distance: f32,
    world_pixels_per_unit: f32,
    first_selected: CameraBindingV5,
    send_navigation_events: bool,
}

impl From<CanvasV13> for SerializedUiCanvas {
    fn from(canvas: CanvasV13) -> Self {
        Self {
            render_mode: canvas.render_mode.into(), sorting_order: canvas.sorting_order, pixel_perfect: canvas.pixel_perfect,
            scale_mode: canvas.scale_mode.into(), reference_resolution: canvas.reference_resolution,
            match_width_or_height: canvas.match_width_or_height, scale_factor: canvas.scale_factor,
            camera_binding: canvas.camera_binding.into(), plane_distance: canvas.plane_distance,
            world_pixels_per_unit: canvas.world_pixels_per_unit, first_selected: canvas.first_selected.into(),
            send_navigation_events: canvas.send_navigation_events,
        }
    }
}

#[derive(Archive, Deserialize)]
enum NavigationModeV13 {
    Automatic,
    Horizontal,
    Vertical,
    Explicit,
    None,
}

#[derive(Archive, Deserialize)]
pub(super) struct NavigationV13 {
    mode: NavigationModeV13,
    select_on_up: CameraBindingV5,
    select_on_down: CameraBindingV5,
    select_on_left: CameraBindingV5,
    select_on_right: CameraBindingV5,
    wrap_around: bool,
}

impl From<NavigationV13> for SerializedUiNavigation {
    fn from(nav: NavigationV13) -> Self {
        let mode = match nav.mode {
            NavigationModeV13::Automatic => NavigationMode::Automatic,
            NavigationModeV13::Horizontal => NavigationMode::Horizontal,
            NavigationModeV13::Vertical => NavigationMode::Vertical,
            NavigationModeV13::Explicit => NavigationMode::Explicit,
            NavigationModeV13::None => NavigationMode::None,
        };
        Self {
            mode, select_on_up: nav.select_on_up.into(), select_on_down: nav.select_on_down.into(),
            select_on_left: nav.select_on_left.into(), select_on_right: nav.select_on_right.into(), wrap_around: nav.wrap_around,
        }
    }
}

#[derive(Archive, Deserialize)]
enum ClickBindingV13 {
    None,
    SetText { target_name: String, template: String },
    ToggleEntityActive { target_name: String },
    DemoCounterAndSwapSpriteOrder { counter_text_name: String, sprite_entity_name: String, alt_order: i32 },
    ScriptCallback { fn_name: String },
    SetButtonInteractable { target_name: String, interactable: bool },
}

#[derive(Archive, Deserialize)]
pub(super) struct ButtonV13 {
    interactable: bool,
    normal_color: [f32; 4],
    hovered_color: [f32; 4],
    focused_color: [f32; 4],
    pressed_color: [f32; 4],
    disabled_color: [f32; 4],
    on_click: ClickBindingV13,
}

impl From<ButtonV13> for UiButton {
    fn from(button: ButtonV13) -> Self {
        let on_click = match button.on_click {
            ClickBindingV13::None => ButtonClickBinding::None,
            ClickBindingV13::SetText { target_name, template } => ButtonClickBinding::SetText { target_name, template },
            ClickBindingV13::ToggleEntityActive { target_name } => ButtonClickBinding::ToggleEntityActive { target_name },
            ClickBindingV13::DemoCounterAndSwapSpriteOrder { counter_text_name, sprite_entity_name, alt_order } =>
                ButtonClickBinding::DemoCounterAndSwapSpriteOrder { counter_text_name, sprite_entity_name, alt_order },
            ClickBindingV13::ScriptCallback { fn_name } => ButtonClickBinding::ScriptCallback { fn_name },
            ClickBindingV13::SetButtonInteractable { target_name, interactable } => ButtonClickBinding::SetButtonInteractable { target_name, interactable },
        };
        Self {
            interactable: button.interactable, normal_color: button.normal_color, hovered_color: button.hovered_color,
            focused_color: button.focused_color, pressed_color: button.pressed_color, disabled_color: button.disabled_color, on_click,
            ..Self::default()
        }
    }
}

#[derive(Archive, Deserialize)]
struct EntityV13 {
    stable_id: u64,
    name: String,
    tag: String,
    active: bool,
    layer: u8,
    is_static: bool,
    parent_id: Option<u64>,
    sibling_index: u32,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    mesh: Option<MeshRecord>,
    camera: Option<CameraV4>,
    dir_light: Option<DirLightRecord>,
    point_light: Option<PointLightRecord>,
    sprite: Option<SpriteV12>,
    rect_transform: Option<RectV5>,
    ui_canvas: Option<CanvasV13>,
    canvas_scaler: Option<ScalerV4>,
    ui_image: Option<ImageV4>,
    ui_text: Option<TextV4>,
    ui_button: Option<ButtonV13>,
    rigid_body_2d: Option<RigidBodyV6>,
    collider_2d: Option<ColliderV6>,
    tilemap_collider_2d: Option<TilemapColliderV6>,
    animation_player_2d: Option<AnimationPlayerV7>,
    layout_group: Option<UiLayoutGroupV8>,
    layout_element: Option<UiLayoutElementV8>,
    grid_2d: Option<GridV9>,
    tilemap: Option<TilemapV12>,
    ui_rect_mask_2d: Option<RectMaskV10>,
    ui_scroll_rect: Option<ScrollV10>,
    ui_input_field: Option<InputV10>,
    ui_navigation: Option<NavigationV13>,
    scripts: Vec<SlotV11>,
    scripts_next_slot_id: Option<u32>,
    light_2d: Option<LightV12>,
    shadow_caster_2d: Option<CasterV12>,
}

impl From<EntityV13> for EntityRecord {
    fn from(entity: EntityV13) -> Self {
        Self {
            line_renderer_2d: None, trail_renderer_2d: None, particle_system_3d: None,
            sorting_group: None, shared_sprite_skeleton_2d: None, virtual_camera_2d: None, virtual_camera_rig_2d: None, area_directional_force_2d: None,
            stable_id: entity.stable_id, name: entity.name, tag: entity.tag, active: entity.active, layer: entity.layer,
            is_static: entity.is_static, parent_id: entity.parent_id, sibling_index: entity.sibling_index, translation: entity.translation,
            rotation: entity.rotation, scale: entity.scale, mesh: entity.mesh.map(Into::into), camera: entity.camera.map(Into::into),
            dir_light: entity.dir_light.map(Into::into), spot_light: None, point_light: entity.point_light.map(Into::into), sprite: entity.sprite.map(Into::into),
            rect_transform: entity.rect_transform.map(Into::into), ui_canvas: entity.ui_canvas.map(Into::into),
            canvas_scaler: entity.canvas_scaler.map(Into::into), ui_image: entity.ui_image.map(Into::into), ui_text: entity.ui_text.map(Into::into),
            ui_button: entity.ui_button.map(Into::into), rigid_body_2d: entity.rigid_body_2d.map(Into::into),
            collider_2d: entity.collider_2d.map(Into::into), tilemap_collider_2d: entity.tilemap_collider_2d.map(Into::into),
            animation_player_2d: entity.animation_player_2d.map(Into::into), layout_group: entity.layout_group.map(Into::into), layout_element: entity.layout_element.map(Into::into),
            grid_2d: entity.grid_2d.map(Into::into), tilemap: entity.tilemap.map(Into::into),
            ui_rect_mask_2d: entity.ui_rect_mask_2d.map(Into::into), ui_scroll_rect: entity.ui_scroll_rect.map(Into::into), ui_scrollbar: None, aspect_ratio_fitter: None, lod_group: None, ui_text_overflow: None, composite_collider_2d: None, composite_member_2d: None, ui_input_field: entity.ui_input_field.map(Into::into),
            scripts: entity.scripts.into_iter().map(Into::into).collect(), scripts_next_slot_id: entity.scripts_next_slot_id,
            light_2d: entity.light_2d.map(Into::into), shadow_caster_2d: entity.shadow_caster_2d.map(Into::into),
            ui_navigation: entity.ui_navigation.map(Into::into), particle_system_2d: None, content_size_fitter: None,
            ui_slider: None, ui_toggle: None, ui_toggle_group: None, ui_dropdown: None,
            ui_canvas_group: None,
            ui_shadow: None,
            ui_outline: None,
            ui_mask: None,
            sprite_mask_2d: None,
            ui_text_links: None, localized_text: None, camera_target_texture: None, ui_drag_source: None, ui_drop_zone: None, ui_virtual_list: None,
            sprite_ik_2d: None, navmesh_surface_3d: None, nav_agent_3d: None, ui_event_trigger: None, surface_effector_2d: None, ui_raw_image: None, constant_force_2d: None, relative_joint_2d: None, buoyancy_effector_2d: None, sprite_shape_2d: None, navmesh_link_3d: None, one_way_platform_2d: None, one_way_platform_2d_source: None,
            timeline_player: None, animator_controller: None, collider_material_3d: None, static_mesh_3d: None, prefab_audio_tracked: false, mesh_textures: None,
            collider_geometry_3d: None, character_controller_3d: None, mesh_surface_shader: None, particle_modules_3d: None, rig_3d: None, ragdoll_3d: None, navmesh_obstacle_3d: None, decal_projector: None, reflection_probe: None, water_surface_3d: None, foliage_sway_3d: None, instanced_foliage_3d: None, advanced_pbr_3d: None, morph_targets_3d: None, humanoid_avatar_3d: None, timeline_director: None, terrain_3d: None, baked_lightmap_3d: None, behavior_tree_3d: None, ai_perception_3d: None, ai_stimulus_3d: None, vehicle_3d: None, cloth_3d: None, soft_body_3d: None, network_object_3d: None, network_transform_3d: None, ui_safe_area: None, ui_tooltip: None, physics_combine_3d: None, render_target_layers_3d: None, post_process_volume_3d: None, distance_joint_2d: None, spring_joint_2d: None, prismatic_joint_2d: None, distance_joint_3d: None, spring_joint_3d: None, prismatic_joint_3d: None, configurable_joint_3d: None,
            collider_2d_material_path: String::new(), tilemap_collider_2d_material_path: String::new(),
            canvas_renderer: None,
            camera_stack_2d: None,
            fixed_joint_2d: None,
            hinge_joint_2d: None,
            skinned_mesh_3d: None,
            sprite_skin_2d: None,
            camera_follow_2d: None,
            audio_source: None, audio_listener: None,
            rigid_body_3d: None, collider_3d: None, fixed_joint_3d: None, hinge_joint_3d: None, snapshot_record_id: None, prefab_link: None,
        }
    }
}

#[derive(Archive, Deserialize)]
struct SceneV13 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettingsV6,
    entities: Vec<EntityV13>,
}

pub(in crate::format) fn decode_bin_v13(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV13, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 13 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        audio_startup_snapshot: None,
        schema_version: 13, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        physics_3d: Default::default(),
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
