//! Frozen MSCENE14 layout, including the initial 2D particle author fields.

use super::super::{EntityRecord, SceneAsset, SceneFormatError};
use super::common::{DirLightRecord, MeshRecord, PointLightRecord, ScalerV4, TextV4};
use super::v4::{CameraV4, ImageV4};
use super::v5::{RectV5};
use super::v6::{ColliderV6, PhysicsSettingsV6, RigidBodyV6, TilemapColliderV6};
use super::v7::AnimationPlayerV7;
use super::v8::{UiLayoutElementV8, UiLayoutGroupV8};
use super::v9::GridV9;
use super::v10::{InputV10, RectMaskV10, ScrollV10};
use super::v11::SlotV11;
use super::v12::{CasterV12, LightV12, SpriteV12, TilemapV12};
use super::v13::{ButtonV13, CanvasV13, NavigationV13};
use me_base::AssetGuid;
use me_vfx::{ParticleBlendMode, ParticleBurst, ParticleColorKey, ParticleLightMode2D, ParticleSeed, ParticleShape, ParticleSimulationSpace, ParticleSizeKey, ParticleSortMode, ParticleSystem2D};
use me_physics::PhysicsSettings2D;
use rkyv::{Archive, Deserialize, Serialize};

pub(super) mod particle_v17;
pub(super) mod particle_v23;

#[derive(Archive, Deserialize, Serialize)]
struct ParticleBurstV14 {
    time_seconds: f64,
    count: u32,
}

#[derive(Archive, Deserialize, Serialize)]
enum ParticleShapeV14 {
    Point,
    Box { half_extents: [f32; 2] },
    Disk { inner_radius: f32, radius: f32 },
}

#[derive(Archive, Deserialize, Serialize)]
enum ParticleSeedV14 {
    Fixed(u32),
    RandomOnPlay,
}

#[derive(Archive, Deserialize, Serialize)]
enum ParticleSimulationSpaceV14 {
    Local,
    World,
}

#[derive(Archive, Deserialize, Serialize)]
enum ParticleSortModeV14 {
    OldestFirst,
    YoungestFirst,
}

#[derive(Archive, Deserialize, Serialize)]
enum ParticleBlendModeV14 {
    Alpha,
    Additive,
}

#[derive(Archive, Deserialize, Serialize)]
struct ParticleSizeKeyV14 {
    t: f32,
    value: f32,
}

#[derive(Archive, Deserialize, Serialize)]
struct ParticleColorKeyV14 {
    t: f32,
    value: [f32; 4],
}

#[derive(Archive, Deserialize)]
pub(super) struct ParticleV14 {
    enabled: bool,
    play_on_awake: bool,
    duration: f64,
    looping: bool,
    rate_per_second: f64,
    bursts: Vec<ParticleBurstV14>,
    max_particles: u32,
    shape: ParticleShapeV14,
    direction_degrees: [f32; 2],
    start_speed: [f32; 2],
    lifetime: [f64; 2],
    acceleration: [f32; 2],
    start_size: [f32; 2],
    size_curve: Vec<ParticleSizeKeyV14>,
    start_color: [f32; 4],
    color_gradient: Vec<ParticleColorKeyV14>,
    seed: ParticleSeedV14,
    simulation_space: ParticleSimulationSpaceV14,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    sorting_layer: String,
    order_in_layer: i32,
    sort_mode: ParticleSortModeV14,
    blend_mode: ParticleBlendModeV14,
}

impl From<ParticleV14> for ParticleSystem2D {
    fn from(old: ParticleV14) -> Self {
        let shape = match old.shape {
            ParticleShapeV14::Point => ParticleShape::Point,
            ParticleShapeV14::Box { half_extents } => ParticleShape::Box { half_extents },
            ParticleShapeV14::Disk { inner_radius, radius } => ParticleShape::Disk { inner_radius, radius },
        };
        let seed = match old.seed {
            ParticleSeedV14::Fixed(seed) => ParticleSeed::Fixed(seed),
            ParticleSeedV14::RandomOnPlay => ParticleSeed::RandomOnPlay,
        };
        let simulation_space = match old.simulation_space {
            ParticleSimulationSpaceV14::Local => ParticleSimulationSpace::Local,
            ParticleSimulationSpaceV14::World => ParticleSimulationSpace::World,
        };
        let sort_mode = match old.sort_mode {
            ParticleSortModeV14::OldestFirst => ParticleSortMode::OldestFirst,
            ParticleSortModeV14::YoungestFirst => ParticleSortMode::YoungestFirst,
        };
        let blend_mode = match old.blend_mode {
            ParticleBlendModeV14::Alpha => ParticleBlendMode::Alpha,
            ParticleBlendModeV14::Additive => ParticleBlendMode::Additive,
        };
        Self {
            prewarm: false,
            trails: None, limit_velocity: Default::default(),
            simulation_backend: Default::default(),
            enabled: old.enabled, play_on_awake: old.play_on_awake, duration: old.duration, looping: old.looping, rate_per_second: old.rate_per_second,
            bursts: old.bursts.into_iter().map(|burst| ParticleBurst { time_seconds: burst.time_seconds, count: burst.count }).collect(),
            max_particles: old.max_particles, shape, direction_degrees: old.direction_degrees, start_speed: old.start_speed,
            lifetime: old.lifetime, acceleration: old.acceleration, start_size: old.start_size,
            size_curve: old.size_curve.into_iter().map(|key| ParticleSizeKey { t: key.t, value: key.value }).collect(),
            start_color: old.start_color, color_gradient: old.color_gradient.into_iter().map(|key| ParticleColorKey { t: key.t, value: key.value }).collect(),
            seed, simulation_space, sprite_guid: old.sprite_guid, sprite_path: old.sprite_path, sprite_slice_id: old.sprite_slice_id,
            sorting_layer: old.sorting_layer, order_in_layer: old.order_in_layer, sort_mode, blend_mode, light_mode: ParticleLightMode2D::Unlit,
            flipbook: Default::default(), collision: Default::default(),
            trigger_only: false, sub_emitters: Default::default(), noise: Default::default(), ring_buffer: Default::default(),
        }
    }
}

#[derive(Archive, Deserialize)]
struct EntityV14 {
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
    particle_system_2d: Option<ParticleV14>,
}

impl From<EntityV14> for EntityRecord {
    fn from(entity: EntityV14) -> Self {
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
            ui_navigation: entity.ui_navigation.map(Into::into), particle_system_2d: entity.particle_system_2d.map(Into::into), content_size_fitter: None,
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
struct SceneV14 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettingsV6,
    entities: Vec<EntityV14>,
}

pub(in crate::format) fn decode_bin_v14(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV14, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 14 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        audio_startup_snapshot: None,
        schema_version: 14, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        physics_3d: Default::default(),
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
