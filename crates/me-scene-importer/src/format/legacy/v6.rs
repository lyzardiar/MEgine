//! MSCENE06 archive layout. Keep fields and discriminants in their original order.

use super::super::{EntityRecord, SceneAsset, SceneFormatError};
use super::common::{ButtonV4, DirLightRecord, MeshRecord, PointLightRecord, ScalerV4, TextV4};
use super::v4::{CameraV4, ImageV4, SpriteV4};
use super::v5::{CanvasV5, RectV5};
use me_physics::{BodyKind, Collider2D, ColliderShape2D, PhysicsSettings2D, RigidBody2D, RigidBodyInterpolation2D, TileColliderGeometryMode, TilemapCollider2D};
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
pub(super) struct PhysicsSettingsV6 {
    pub(super) gravity: [f32; 2],
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(Default, serde::Deserialize))]
enum BodyKindV6 {
    Fixed,
    #[cfg_attr(test, default)]
    Dynamic,
    KinematicPosition,
}

/// Frozen 2D rigid body layout shared by MSCENE06 through MSCENE44.
#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(Default, serde::Deserialize))]
pub(super) struct RigidBodyV6 {
    enabled: bool,
    kind: BodyKindV6,
    gravity_scale: f32,
    linear_damping: f32,
    angular_damping: f32,
    linear_velocity: [f32; 2],
    angular_velocity: f32,
    lock_rotation: bool,
    ccd_enabled: bool,
    can_sleep: bool,
}

impl From<RigidBodyV6> for RigidBody2D {
    fn from(body: RigidBodyV6) -> Self {
        let kind = match body.kind {
            BodyKindV6::Fixed => BodyKind::Fixed,
            BodyKindV6::Dynamic => BodyKind::Dynamic,
            BodyKindV6::KinematicPosition => BodyKind::KinematicPosition,
        };
        Self {
            enabled: body.enabled, kind, gravity_scale: body.gravity_scale, linear_damping: body.linear_damping,
            angular_damping: body.angular_damping, linear_velocity: body.linear_velocity, angular_velocity: body.angular_velocity,
            lock_rotation: body.lock_rotation, ccd_enabled: body.ccd_enabled, can_sleep: body.can_sleep,
            interpolation: RigidBodyInterpolation2D::None,
        }
    }
}

/// The four authored variants shared by the binary archives through MSCENE34.
#[derive(Archive, Deserialize, rkyv::Serialize)]
enum ColliderShapeV6 {
    Cuboid { half_extents: [f32; 2] },
    Ball { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleX { half_height: f32, radius: f32 },
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) struct ColliderV6 {
    enabled: bool,
    shape: ColliderShapeV6,
    offset: [f32; 2],
    friction: f32,
    restitution: f32,
    density: f32,
    is_sensor: bool,
    collision_mask: u32,
}

impl From<ColliderV6> for Collider2D {
    fn from(collider: ColliderV6) -> Self {
        let shape = match collider.shape {
            ColliderShapeV6::Cuboid { half_extents } => ColliderShape2D::Cuboid { half_extents },
            ColliderShapeV6::Ball { radius } => ColliderShape2D::Ball { radius },
            ColliderShapeV6::CapsuleY { half_height, radius } => ColliderShape2D::CapsuleY { half_height, radius },
            ColliderShapeV6::CapsuleX { half_height, radius } => ColliderShape2D::CapsuleX { half_height, radius },
        };
        Self {
            enabled: collider.enabled, shape, offset: collider.offset, friction: collider.friction,
            restitution: collider.restitution, density: collider.density, is_sensor: collider.is_sensor, collision_mask: collider.collision_mask, material: None,
        }
    }
}

#[derive(Archive, Deserialize)]
enum TileColliderGeometryV6 {
    MergedRects,
    OutlinePolylines,
}

#[derive(Archive, Deserialize)]
pub(super) struct TilemapColliderV6 {
    enabled: bool,
    geometry_mode: TileColliderGeometryV6,
    offset: [f32; 2],
    friction: f32,
    restitution: f32,
    is_sensor: bool,
    collision_mask: u32,
}

impl From<TilemapColliderV6> for TilemapCollider2D {
    fn from(tilemap: TilemapColliderV6) -> Self {
        let geometry_mode = match tilemap.geometry_mode {
            TileColliderGeometryV6::MergedRects => TileColliderGeometryMode::MergedRects,
            TileColliderGeometryV6::OutlinePolylines => TileColliderGeometryMode::OutlinePolylines,
        };
        Self {
            enabled: tilemap.enabled, geometry_mode, offset: tilemap.offset, friction: tilemap.friction,
            restitution: tilemap.restitution, is_sensor: tilemap.is_sensor, collision_mask: tilemap.collision_mask, material: None,
        }
    }
}

#[derive(Archive, Deserialize)]
struct EntityV6 {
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
    sprite: Option<SpriteV4>,
    rect_transform: Option<RectV5>,
    ui_canvas: Option<CanvasV5>,
    canvas_scaler: Option<ScalerV4>,
    ui_image: Option<ImageV4>,
    ui_text: Option<TextV4>,
    ui_button: Option<ButtonV4>,
    rigid_body_2d: Option<RigidBodyV6>,
    collider_2d: Option<ColliderV6>,
    tilemap_collider_2d: Option<TilemapColliderV6>,
}

impl From<EntityV6> for EntityRecord {
    fn from(entity: EntityV6) -> Self {
        Self {
            line_renderer_2d: None, trail_renderer_2d: None, particle_system_3d: None,
            sorting_group: None, shared_sprite_skeleton_2d: None, virtual_camera_2d: None, virtual_camera_rig_2d: None, area_directional_force_2d: None,
            stable_id: entity.stable_id, name: entity.name, tag: entity.tag, active: entity.active, layer: entity.layer,
            is_static: entity.is_static, parent_id: entity.parent_id, sibling_index: entity.sibling_index, translation: entity.translation,
            rotation: entity.rotation, scale: entity.scale, mesh: entity.mesh.map(Into::into), camera: entity.camera.map(Into::into),
            dir_light: entity.dir_light.map(Into::into), spot_light: None, point_light: entity.point_light.map(Into::into), sprite: entity.sprite.map(Into::into),
            rect_transform: entity.rect_transform.map(Into::into), ui_canvas: entity.ui_canvas.map(Into::into),
            canvas_scaler: entity.canvas_scaler.map(Into::into), ui_image: entity.ui_image.map(Into::into),
            ui_text: entity.ui_text.map(Into::into), ui_button: entity.ui_button.map(Into::into),
            rigid_body_2d: entity.rigid_body_2d.map(Into::into), collider_2d: entity.collider_2d.map(Into::into),
            tilemap_collider_2d: entity.tilemap_collider_2d.map(Into::into), animation_player_2d: None, layout_group: None, layout_element: None, grid_2d: None, tilemap: None,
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
struct SceneV6 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettingsV6,
    entities: Vec<EntityV6>,
}

pub(in crate::format) fn decode_bin_v6(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV6, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 6 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        audio_startup_snapshot: None,
        schema_version: 6, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        physics_3d: Default::default(),
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
