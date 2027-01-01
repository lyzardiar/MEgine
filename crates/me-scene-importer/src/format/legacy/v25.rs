//! Frozen MSCENE25 layout written by the Sprite normal lighting candidate.

use super::super::{EntityRecord, SceneAsset, SceneFormatError};
use super::common::{DirLightRecord, MeshRecord, PointLightRecord, ScalerV4, TextV4};
use super::{v4::CameraV4, v5::RectV5};
use super::v6::{ColliderV6, PhysicsSettingsV6, RigidBodyV6, TilemapColliderV6};
use super::v7::AnimationPlayerV7;
use super::v8::{UiLayoutElementV8, UiLayoutGroupV8};
use super::v9::GridV9;
use super::v10::{InputV10, RectMaskV10, ScrollV10};
use super::v11::SlotV11;
use super::v12::{CasterV12, LayerMaskV12, LightKindV12, LightModeV12, TilemapV12};
use super::v13::{CanvasV13, NavigationV13};
use super::v14::particle_v23::ParticleV23;
use super::v15::FitterV15;
use super::v16::controls::{DropdownV16, ToggleGroupV16};
use super::v18::controls::{ButtonV18, CanvasGroupV18, SliderV18, ToggleV18};
use super::v19::{FixedJointV19, HingeJointV19};
use super::v20::SkinnedMeshV20;
use super::v21::SpriteSkinV21;
use super::v22::{DrawModeV22, ImageV22};
use super::v24::FollowV24;
use me_base::AssetGuid;
use me_physics::PhysicsSettings2D;
use me_render::{Light2D, Light2DKind, SpriteRenderer};
use rkyv::{Archive, Deserialize};

// SpriteRenderer retained this archived layout through MSCENE33.
#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) struct SpriteV25 {
    enabled: bool,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    draw_mode: DrawModeV22,
    size: Option<[f32; 2]>,
    color: [f32; 4],
    flip_x: bool,
    flip_y: bool,
    sorting_layer: String,
    order_in_layer: i32,
    light_mode: LightModeV12,
    normal_scale: f32,
}

impl From<SpriteV25> for SpriteRenderer {
    fn from(sprite: SpriteV25) -> Self {
        Self {
            enabled: sprite.enabled, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path, sprite_slice_id: sprite.sprite_slice_id,
            draw_mode: sprite.draw_mode.into(), size: sprite.size, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y,
            sorting_layer: sprite.sorting_layer, order_in_layer: sprite.order_in_layer, light_mode: sprite.light_mode.into(), normal_scale: sprite.normal_scale, mask_interaction: Default::default(), ..Self::default()
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) struct LightV25 {
    enabled: bool,
    kind: LightKindV12,
    color: [f32; 3],
    intensity: f32,
    target_sorting_layers: LayerMaskV12,
    inner_radius: f32,
    outer_radius: f32,
    falloff_exponent: f32,
    shadows_enabled: bool,
    shadow_strength: f32,
    height: f32,
}

impl From<LightV25> for Light2D {
    fn from(light: LightV25) -> Self {
        let kind = match light.kind { LightKindV12::Global => Light2DKind::Global, LightKindV12::Point => Light2DKind::Point };
        Self {
            enabled: light.enabled, kind, color: light.color, intensity: light.intensity, target_sorting_layers: light.target_sorting_layers.into(),
            inner_radius: light.inner_radius, outer_radius: light.outer_radius, falloff_exponent: light.falloff_exponent,
            shadows_enabled: light.shadows_enabled, shadow_strength: light.shadow_strength, height: light.height,
            ..Default::default()
        }
    }
}

#[derive(Archive, Deserialize)]
struct EntityV25 {
    stable_id: u64, name: String, tag: String,
    active: bool, layer: u8, is_static: bool,
    parent_id: Option<u64>,
    sibling_index: u32,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    mesh: Option<MeshRecord>,
    camera: Option<CameraV4>,
    dir_light: Option<DirLightRecord>,
    point_light: Option<PointLightRecord>,
    sprite: Option<SpriteV25>,
    rect_transform: Option<RectV5>,
    ui_canvas: Option<CanvasV13>,
    canvas_scaler: Option<ScalerV4>,
    ui_image: Option<ImageV22>,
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
    light_2d: Option<LightV25>,
    shadow_caster_2d: Option<CasterV12>,
    particle_system_2d: Option<ParticleV23>,
    content_size_fitter: Option<FitterV15>,
    ui_slider: Option<SliderV18>,
    ui_toggle: Option<ToggleV18>,
    ui_toggle_group: Option<ToggleGroupV16>,
    ui_dropdown: Option<DropdownV16>,
    ui_canvas_group: Option<CanvasGroupV18>,
    fixed_joint_2d: Option<FixedJointV19>,
    hinge_joint_2d: Option<HingeJointV19>,
    skinned_mesh_3d: Option<SkinnedMeshV20>,
    sprite_skin_2d: Option<SpriteSkinV21>,
    camera_follow_2d: Option<FollowV24>,
    #[rkyv(with = rkyv::with::Skip)]
    _snapshot_record_id: Option<u64>,
}

impl From<EntityV25> for EntityRecord {
    fn from(entity: EntityV25) -> Self {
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
            skinned_mesh_3d: entity.skinned_mesh_3d.map(Into::into),
            sprite_skin_2d: entity.sprite_skin_2d.map(Into::into),
            audio_source: None, audio_listener: None,
            camera_follow_2d: entity.camera_follow_2d.map(Into::into), rigid_body_3d: None, collider_3d: None, fixed_joint_3d: None, hinge_joint_3d: None, snapshot_record_id: None, prefab_link: None,
        }
    }
}

#[derive(Archive, Deserialize)]
struct SceneV25 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettingsV6,
    entities: Vec<EntityV25>,
}

pub(in crate::format) fn decode_bin_v25(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV25, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 25 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        audio_startup_snapshot: None,
        schema_version: 25, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        physics_3d: Default::default(),
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
