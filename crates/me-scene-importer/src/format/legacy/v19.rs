//! Frozen MSCENE19 layout, including the 2D joint records.

use super::super::{EntityRecord, SceneAsset, SceneFormatError};
use super::common::{DirLightRecord, MeshRecord, PointLightRecord, ScalerV4, TextV4};
use super::v4::{CameraV4, ImageV4};
use super::v5::RectV5;
use super::v6::{ColliderV6, PhysicsSettingsV6, RigidBodyV6, TilemapColliderV6};
use super::v7::AnimationPlayerV7;
use super::v8::{UiLayoutElementV8, UiLayoutGroupV8};
use super::v9::GridV9;
use super::v10::{InputV10, RectMaskV10, ScrollV10};
use super::v11::SlotV11;
use super::v12::{CasterV12, LightV12, SpriteV12, TilemapV12};
use super::v13::{CanvasV13, NavigationV13};
use super::v14::particle_v17::ParticleV17;
use super::v15::FitterV15;
use super::v16::controls::{DropdownV16, ToggleGroupV16};

use super::v18::controls::{ButtonV18, CanvasGroupV18, SliderV18, ToggleV18};
use me_physics::{JointAngleLimits2D, JointMotor2D, PhysicsSettings2D, SerializedBodyBinding};
use super::super::{SerializedFixedJoint2D, SerializedHingeJoint2D};
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
pub(super) struct FixedJointV19 {
    enabled: bool,
    connected_body: BodyBindingV19,
    collide_connected: bool,
    auto_configure_connected_anchor: bool,
    local_anchor_a: [f32; 2],
    local_anchor_b: [f32; 2],
    reference_angle_deg: f32,
}

impl From<FixedJointV19> for SerializedFixedJoint2D {
    fn from(old: FixedJointV19) -> Self {
        Self { enabled: old.enabled, connected_body: old.connected_body.into(), collide_connected: old.collide_connected, auto_configure_connected_anchor: old.auto_configure_connected_anchor, local_anchor_a: old.local_anchor_a, local_anchor_b: old.local_anchor_b, reference_angle_deg: old.reference_angle_deg }
    }
}

#[derive(Archive, Deserialize)]
pub(super) struct HingeJointV19 {
    enabled: bool,
    connected_body: BodyBindingV19,
    collide_connected: bool,
    auto_configure_connected_anchor: bool,
    local_anchor_a: [f32; 2],
    local_anchor_b: [f32; 2],
    reference_angle_deg: f32,
    use_limits: bool,
    limits: LimitsV19,
    use_motor: bool,
    motor: MotorV19,
}

impl From<HingeJointV19> for SerializedHingeJoint2D {
    fn from(old: HingeJointV19) -> Self {
        Self { enabled: old.enabled, connected_body: old.connected_body.into(), collide_connected: old.collide_connected, auto_configure_connected_anchor: old.auto_configure_connected_anchor, local_anchor_a: old.local_anchor_a, local_anchor_b: old.local_anchor_b, reference_angle_deg: old.reference_angle_deg, use_limits: old.use_limits, limits: old.limits.into(), use_motor: old.use_motor, motor: old.motor.into() }
    }
}

#[derive(Archive, Deserialize)]
enum BodyBindingV19 { Unassigned, Entity(u64), Missing(u64) }

impl From<BodyBindingV19> for SerializedBodyBinding {
    fn from(old: BodyBindingV19) -> Self {
        match old {
            BodyBindingV19::Unassigned => Self::Unassigned,
            BodyBindingV19::Entity(id) => Self::Entity(id),
            BodyBindingV19::Missing(id) => Self::Missing(id),
        }
    }
}

#[derive(Archive, Deserialize)]
struct LimitsV19 { min_angle_deg: f32, max_angle_deg: f32 }

impl From<LimitsV19> for JointAngleLimits2D {
    fn from(old: LimitsV19) -> Self { Self { min_angle_deg: old.min_angle_deg, max_angle_deg: old.max_angle_deg } }
}

#[derive(Archive, Deserialize)]
struct MotorV19 { target_speed_deg: f32, max_torque: f32 }

impl From<MotorV19> for JointMotor2D {
    fn from(old: MotorV19) -> Self { Self { target_speed_deg: old.target_speed_deg, max_torque: old.max_torque } }
}

#[derive(Archive, Deserialize)]
struct EntityV19 {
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
    ui_button: Option<ButtonV18>,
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
    particle_system_2d: Option<ParticleV17>,
    content_size_fitter: Option<FitterV15>,
    ui_slider: Option<SliderV18>,
    ui_toggle: Option<ToggleV18>,
    ui_toggle_group: Option<ToggleGroupV16>,
    ui_dropdown: Option<DropdownV16>,
    ui_canvas_group: Option<CanvasGroupV18>,
    fixed_joint_2d: Option<FixedJointV19>,
    hinge_joint_2d: Option<HingeJointV19>,
}

impl From<EntityV19> for EntityRecord {
    fn from(entity: EntityV19) -> Self {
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
            ui_navigation: entity.ui_navigation.map(Into::into), particle_system_2d: entity.particle_system_2d.map(Into::into), content_size_fitter: entity.content_size_fitter.map(Into::into),
            ui_slider: entity.ui_slider.map(Into::into), ui_toggle: entity.ui_toggle.map(Into::into),
            ui_toggle_group: entity.ui_toggle_group.map(Into::into), ui_dropdown: entity.ui_dropdown.map(Into::into),
            ui_canvas_group: entity.ui_canvas_group.map(Into::into),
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
            fixed_joint_2d: entity.fixed_joint_2d.map(Into::into),
            hinge_joint_2d: entity.hinge_joint_2d.map(Into::into),
            skinned_mesh_3d: None,
            sprite_skin_2d: None,
            camera_follow_2d: None,
            audio_source: None, audio_listener: None,
            rigid_body_3d: None, collider_3d: None, fixed_joint_3d: None, hinge_joint_3d: None, snapshot_record_id: None, prefab_link: None,
        }
    }
}

#[derive(Archive, Deserialize)]
struct SceneV19 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettingsV6,
    entities: Vec<EntityV19>,
}

pub(in crate::format) fn decode_bin_v19(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV19, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 19 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        audio_startup_snapshot: None,
        schema_version: 19, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        physics_3d: Default::default(),
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
