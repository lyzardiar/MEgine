//! Frozen MSCENE12 layout. Earlier frozen payload types are reused where the wire layout stayed the same.

use super::super::{EntityRecord, SceneAsset, SceneFormatError, SerializedTileCell, SerializedTileChunk, SerializedTileRef, SerializedTilemap};
use super::common::{ButtonV4, DirLightRecord, DrawModeV4, MeshRecord, PointLightRecord, ScalerV4, TextV4};
use super::v4::{CameraV4, ImageV4};
use super::v5::{CanvasV5, RectV5};
use super::v6::{ColliderV6, PhysicsSettingsV6, RigidBodyV6, TilemapColliderV6};
use super::v7::AnimationPlayerV7;
use super::v8::{UiLayoutElementV8, UiLayoutGroupV8};
use super::v9::GridV9;
use super::v10::{InputV10, RectMaskV10, ScrollV10};
use super::v11::SlotV11;
use me_base::AssetGuid;
use me_physics::PhysicsSettings2D;
use me_render::{Light2D, Light2DKind, LightMode2D, ShadowCaster2D, ShadowShape2D, SortingLayerMask2D, SpriteRenderer};
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) enum LightModeV12 {
    Lit,
    Unlit,
}

impl From<LightModeV12> for LightMode2D {
    fn from(mode: LightModeV12) -> Self {
        match mode { LightModeV12::Lit => Self::Lit, LightModeV12::Unlit => Self::Unlit }
    }
}

#[derive(Archive, Deserialize)]
pub(super) struct SpriteV12 {
    enabled: bool,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    draw_mode: DrawModeV4,
    size: Option<[f32; 2]>,
    color: [f32; 4],
    flip_x: bool,
    flip_y: bool,
    sorting_layer: String,
    order_in_layer: i32,
    light_mode: LightModeV12,
}

impl From<SpriteV12> for SpriteRenderer {
    fn from(sprite: SpriteV12) -> Self {
        Self {
            enabled: sprite.enabled, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path, sprite_slice_id: sprite.sprite_slice_id,
            draw_mode: sprite.draw_mode.into(), size: sprite.size, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y,
            sorting_layer: sprite.sorting_layer, order_in_layer: sprite.order_in_layer, light_mode: sprite.light_mode.into(), normal_scale: 1.0, mask_interaction: Default::default(), ..Self::default()
        }
    }
}

#[derive(Archive, Deserialize)]
struct TileRefV12 {
    tile_guid: AssetGuid,
    tile_path: String,
}

#[derive(Archive, Deserialize)]
struct TileCellV12 {
    index: u8,
    tile_index: u32,
}

#[derive(Archive, Deserialize)]
struct TileChunkV12 {
    coord: [i32; 2],
    cells: Vec<TileCellV12>,
}

#[derive(Archive, Deserialize)]
pub(super) struct TilemapV12 {
    enabled: bool,
    sorting_layer: String,
    order_in_layer: i32,
    color: [f32; 4],
    light_mode: LightModeV12,
    tiles: Vec<TileRefV12>,
    chunks: Vec<TileChunkV12>,
}

impl From<TilemapV12> for SerializedTilemap {
    fn from(map: TilemapV12) -> Self {
        Self {
            enabled: map.enabled, sorting_layer: map.sorting_layer, order_in_layer: map.order_in_layer, color: map.color, light_mode: map.light_mode.into(),
            tiles: map.tiles.into_iter().map(|tile| SerializedTileRef { tile_guid: tile.tile_guid, tile_path: tile.tile_path }).collect(),
            chunks: map.chunks.into_iter().map(|chunk| SerializedTileChunk {
                coord: chunk.coord,
                cells: chunk.cells.into_iter().map(|cell| SerializedTileCell { index: cell.index, tile_index: cell.tile_index }).collect(),
            }).collect(),
        }
    }
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) enum LayerMaskV12 {
    All,
    Layers(Vec<String>),
}

impl From<LayerMaskV12> for SortingLayerMask2D {
    fn from(mask: LayerMaskV12) -> Self {
        match mask { LayerMaskV12::All => Self::All, LayerMaskV12::Layers(layers) => Self::Layers(layers) }
    }
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) enum LightKindV12 {
    Global,
    Point,
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
pub(super) struct LightV12 {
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
}

impl From<LightV12> for Light2D {
    fn from(light: LightV12) -> Self {
        let kind = match light.kind { LightKindV12::Global => Light2DKind::Global, LightKindV12::Point => Light2DKind::Point };
        Self {
            enabled: light.enabled, kind, color: light.color, intensity: light.intensity, target_sorting_layers: light.target_sorting_layers.into(),
            inner_radius: light.inner_radius, outer_radius: light.outer_radius, falloff_exponent: light.falloff_exponent,
            shadows_enabled: light.shadows_enabled, shadow_strength: light.shadow_strength, height: 1.0,
            ..Default::default()
        }
    }
}

#[derive(Archive, Deserialize)]
enum ShadowShapeV12 {
    Rect { size: [f32; 2], offset: [f32; 2] },
    SpriteBounds,
    Polygon { vertices: Vec<[f32; 2]> },
    TilemapSolidCells,
}

#[derive(Archive, Deserialize)]
pub(super) struct CasterV12 {
    enabled: bool,
    shape: ShadowShapeV12,
    self_shadows: bool,
    target_sorting_layers: LayerMaskV12,
}

impl From<CasterV12> for ShadowCaster2D {
    fn from(caster: CasterV12) -> Self {
        let shape = match caster.shape {
            ShadowShapeV12::Rect { size, offset } => ShadowShape2D::Rect { size, offset },
            ShadowShapeV12::SpriteBounds => ShadowShape2D::SpriteBounds,
            ShadowShapeV12::Polygon { vertices } => ShadowShape2D::Polygon { vertices },
            ShadowShapeV12::TilemapSolidCells => ShadowShape2D::TilemapSolidCells,
        };
        Self { enabled: caster.enabled, shape, self_shadows: caster.self_shadows, target_sorting_layers: caster.target_sorting_layers.into() }
    }
}

#[derive(Archive, Deserialize)]
struct EntityV12 {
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
    ui_canvas: Option<CanvasV5>,
    canvas_scaler: Option<ScalerV4>,
    ui_image: Option<ImageV4>,
    ui_text: Option<TextV4>,
    ui_button: Option<ButtonV4>,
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
    scripts: Vec<SlotV11>,
    scripts_next_slot_id: Option<u32>,
    light_2d: Option<LightV12>,
    shadow_caster_2d: Option<CasterV12>,
}

impl From<EntityV12> for EntityRecord {
    fn from(entity: EntityV12) -> Self {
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
            ui_navigation: None, particle_system_2d: None, content_size_fitter: None,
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
struct SceneV12 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettingsV6,
    entities: Vec<EntityV12>,
}

pub(in crate::format) fn decode_bin_v12(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV12, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 12 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        audio_startup_snapshot: None,
        schema_version: 12, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        physics_3d: Default::default(),
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
