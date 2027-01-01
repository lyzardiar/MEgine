//! The MSCENE03 layout predates Sprite slices, draw modes and pixel cameras.

use super::super::{EntityRecord, SceneAsset, SceneFormatError, UiImage};
use super::common::{ButtonV4, ClearFlagsV4, DirLightRecord, MeshRecord, PointLightRecord, ProjectionV4, ScalerV4, TextV4};
use super::v4::{CanvasV4, RectV4};
use me_base::AssetGuid;
use me_render::{Camera3D, SpriteRenderer};
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
struct CameraV3 {
    projection: ProjectionV4,
    orthographic_size: f32,
    clear_flags: ClearFlagsV4,
    fov_y_degrees: f32,
    near: f32,
    far: f32,
    clear_color: [f32; 4],
    active: bool,
}

impl From<CameraV3> for Camera3D {
    fn from(camera: CameraV3) -> Self {
        Self { projection: camera.projection.into(), orthographic_size: camera.orthographic_size, clear_flags: camera.clear_flags.into(),
            fov_y_degrees: camera.fov_y_degrees, near: camera.near, far: camera.far, clear_color: camera.clear_color,
            active: camera.active, pixel_perfect_2d: None }
    }
}

#[derive(Archive, Deserialize)]
struct SpriteV3 {
    enabled: bool,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    color: [f32; 4],
    flip_x: bool,
    flip_y: bool,
    sorting_layer: String,
    order_in_layer: i32,
}

impl From<SpriteV3> for SpriteRenderer {
    fn from(sprite: SpriteV3) -> Self {
        Self { enabled: sprite.enabled, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path, color: sprite.color,
            flip_x: sprite.flip_x, flip_y: sprite.flip_y, sorting_layer: sprite.sorting_layer, order_in_layer: sprite.order_in_layer, light_mode: me_render::LightMode2D::Lit,
            normal_scale: 1.0, ..Self::default() }
    }
}

#[derive(Archive, Deserialize)]
struct ImageV3 {
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    color: [f32; 4],
    preserve_aspect: bool,
    corner_radius: f32,
    clip_children: bool,
    raycast_target: bool,
}

impl From<ImageV3> for UiImage {
    fn from(image: ImageV3) -> Self {
        Self { sprite_guid: image.sprite_guid, sprite_path: image.sprite_path, color: image.color, preserve_aspect: image.preserve_aspect,
            corner_radius: image.corner_radius, clip_children: image.clip_children, raycast_target: image.raycast_target,
            fill: me_base::ImageFillConfig::DEFAULT, ..Self::default() }
    }
}

#[derive(Archive, Deserialize)]
struct EntityV3 {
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
    camera: Option<CameraV3>,
    dir_light: Option<DirLightRecord>,
    point_light: Option<PointLightRecord>,
    sprite: Option<SpriteV3>,
    rect_transform: Option<RectV4>,
    ui_canvas: Option<CanvasV4>,
    canvas_scaler: Option<ScalerV4>,
    ui_image: Option<ImageV3>,
    ui_text: Option<TextV4>,
    ui_button: Option<ButtonV4>,
}

impl From<EntityV3> for EntityRecord {
    fn from(entity: EntityV3) -> Self {
        Self {
            line_renderer_2d: None, trail_renderer_2d: None, particle_system_3d: None,
            sorting_group: None, shared_sprite_skeleton_2d: None, virtual_camera_2d: None, virtual_camera_rig_2d: None, area_directional_force_2d: None, stable_id: entity.stable_id, name: entity.name, tag: entity.tag, active: entity.active, layer: entity.layer,
            is_static: entity.is_static, parent_id: entity.parent_id, sibling_index: entity.sibling_index, translation: entity.translation,
            rotation: entity.rotation, scale: entity.scale, mesh: entity.mesh.map(Into::into), camera: entity.camera.map(Into::into), dir_light: entity.dir_light.map(Into::into),
            spot_light: None, point_light: entity.point_light.map(Into::into), sprite: entity.sprite.map(Into::into), rect_transform: entity.rect_transform.map(Into::into), ui_canvas: entity.ui_canvas.map(Into::into),
            canvas_scaler: entity.canvas_scaler.map(Into::into), ui_image: entity.ui_image.map(Into::into), ui_text: entity.ui_text.map(Into::into), ui_button: entity.ui_button.map(Into::into),
            rigid_body_2d: None, collider_2d: None, tilemap_collider_2d: None, animation_player_2d: None, layout_group: None, layout_element: None, grid_2d: None, tilemap: None,
            ui_rect_mask_2d: None, ui_scroll_rect: None, ui_scrollbar: None, aspect_ratio_fitter: None, lod_group: None, ui_text_overflow: None, composite_collider_2d: None, composite_member_2d: None, ui_input_field: None,
            scripts: Vec::new(), scripts_next_slot_id: None,
            ui_navigation: None, particle_system_2d: None, content_size_fitter: None, light_2d: None, shadow_caster_2d: None,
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
struct SceneV3 {
    schema_version: u32,
    name: String,
    entities: Vec<EntityV3>,
}

pub(in crate::format) fn decode_bin_v3(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV3, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 3 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset { schema_version: 3, name: scene.name, physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities: scene.entities.into_iter().map(Into::into).collect() })
}
