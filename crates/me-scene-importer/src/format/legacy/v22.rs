//! Frozen MSCENE22 layout with Canvas Image fill and before Particle2D flipbooks.

use super::super::{EntityRecord, SceneAsset, SceneFormatError, UiImage};
use super::common::{DirLightRecord, MeshRecord, PointLightRecord, ScalerV4, TextV4};
use super::{v4::CameraV4, v5::RectV5};
use super::v6::{ColliderV6, PhysicsSettingsV6, RigidBodyV6, TilemapColliderV6};
use super::v7::AnimationPlayerV7;
use super::v8::{UiLayoutElementV8, UiLayoutGroupV8};
use super::v9::GridV9;
use super::v10::{InputV10, RectMaskV10, ScrollV10};
use super::v11::SlotV11;
use super::v12::{CasterV12, LightModeV12, LightV12, TilemapV12};
use super::v13::{CanvasV13, NavigationV13};
use super::v14::particle_v17::ParticleV17;
use super::v15::FitterV15;
use super::v16::controls::{DropdownV16, ToggleGroupV16};
use super::v18::controls::{ButtonV18, CanvasGroupV18, SliderV18, ToggleV18};
use super::v19::{FixedJointV19, HingeJointV19};
use super::v20::SkinnedMeshV20;
use super::v21::SpriteSkinV21;
use me_base::{AssetGuid, ImageFillConfig, ImageFillMethod, SpriteDrawMode};
use me_physics::PhysicsSettings2D;
use me_render::SpriteRenderer;
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(super) enum DrawModeV22 { Simple, Sliced, Tiled, Filled }

impl From<DrawModeV22> for SpriteDrawMode {
    fn from(mode: DrawModeV22) -> Self {
        match mode {
            DrawModeV22::Simple => Self::Simple, DrawModeV22::Sliced => Self::Sliced,
            DrawModeV22::Tiled => Self::Tiled, DrawModeV22::Filled => Self::Filled,
        }
    }
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
enum FillMethodV22 { Horizontal, Vertical, Radial90, Radial180, Radial360 }

impl From<FillMethodV22> for ImageFillMethod {
    fn from(method: FillMethodV22) -> Self {
        match method {
            FillMethodV22::Horizontal => Self::Horizontal, FillMethodV22::Vertical => Self::Vertical,
            FillMethodV22::Radial90 => Self::Radial90, FillMethodV22::Radial180 => Self::Radial180, FillMethodV22::Radial360 => Self::Radial360,
        }
    }
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
struct FillV22 { method: FillMethodV22, origin: u8, amount: f32, clockwise: bool }

#[cfg(test)]
impl Default for FillV22 {
    fn default() -> Self { Self { method: FillMethodV22::Radial360, origin: 0, amount: 1.0, clockwise: true } }
}

/// Frozen Canvas Image layout shared by the fill-era archives through MSCENE46.
#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(super) struct ImageV22 {
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    draw_mode: DrawModeV22,
    color: [f32; 4],
    preserve_aspect: bool,
    corner_radius: f32,
    clip_children: bool,
    raycast_target: bool,
    #[cfg_attr(test, serde(default))]
    fill: FillV22,
}

#[cfg(test)]
pub(super) fn alpha_fixture_image() -> ImageV22 {
    ImageV22 { sprite_guid: None, sprite_path: "assets/old-image.png".into(), sprite_slice_id: 3, draw_mode: DrawModeV22::Sliced,
        color: [1.0; 4], preserve_aspect: false, corner_radius: 2.0, clip_children: false, raycast_target: true, fill: FillV22::default() }
}

impl From<ImageV22> for UiImage {
    fn from(image: ImageV22) -> Self {
        Self {
            sprite_guid: image.sprite_guid, sprite_path: image.sprite_path, sprite_slice_id: image.sprite_slice_id, draw_mode: image.draw_mode.into(),
            color: image.color, preserve_aspect: image.preserve_aspect, corner_radius: image.corner_radius,
            clip_children: image.clip_children, raycast_target: image.raycast_target,
            fill: ImageFillConfig { method: image.fill.method.into(), origin: image.fill.origin, amount: image.fill.amount, clockwise: image.fill.clockwise },
            alpha_hit_threshold: None, ..Self::default()
        }
    }
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) struct SpriteV22 {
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
}

impl From<SpriteV22> for SpriteRenderer {
    fn from(sprite: SpriteV22) -> Self {
        Self {
            enabled: sprite.enabled, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path, sprite_slice_id: sprite.sprite_slice_id,
            draw_mode: sprite.draw_mode.into(), size: sprite.size, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y,
            sorting_layer: sprite.sorting_layer, order_in_layer: sprite.order_in_layer, light_mode: sprite.light_mode.into(), normal_scale: 1.0, mask_interaction: Default::default(), ..Self::default()
        }
    }
}

#[derive(Archive, Deserialize)]
struct EntityV22 {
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
    sprite: Option<SpriteV22>,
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
    skinned_mesh_3d: Option<SkinnedMeshV20>,
    sprite_skin_2d: Option<SpriteSkinV21>,
    // The runtime snapshot record ID occupied no archive bytes (rkyv::with::Skip).
}

impl From<EntityV22> for EntityRecord {
    fn from(entity: EntityV22) -> Self {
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
            camera_follow_2d: None, rigid_body_3d: None, collider_3d: None, fixed_joint_3d: None, hinge_joint_3d: None, snapshot_record_id: None, prefab_link: None,
        }
    }
}

#[derive(Archive, Deserialize)]
struct SceneV22 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettingsV6,
    entities: Vec<EntityV22>,
}

pub(in crate::format) fn decode_bin_v22(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV22, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 22 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        audio_startup_snapshot: None,
        schema_version: 22, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        physics_3d: Default::default(),
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
