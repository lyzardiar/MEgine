//! MSCENE08 archive from the Canvas auto-layout release. Preserve field and variant order.

use super::super::{EntityRecord, SceneAsset, SceneFormatError};
use super::common::{ButtonV4, DirLightRecord, MeshRecord, PointLightRecord, ScalerV4, TextV4};
use super::v4::{CameraV4, ImageV4, SpriteV4};
use super::v5::{CanvasV5, RectV5};
use super::v6::{ColliderV6, PhysicsSettingsV6, RigidBodyV6, TilemapColliderV6};
use super::v7::AnimationPlayerV7;
use crate::{GridConstraint, GridLayout, GridStartAxis, GridStartCorner, LayoutAlignment, LayoutGroupKind, LayoutPadding, LinearLayout, UiLayoutElement, UiLayoutGroup};
use me_physics::PhysicsSettings2D;
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
struct LayoutPaddingV8 {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

#[derive(Archive, Deserialize)]
enum LayoutAlignmentV8 {
    UpperLeft,
    UpperCenter,
    UpperRight,
    MiddleLeft,
    MiddleCenter,
    MiddleRight,
    LowerLeft,
    LowerCenter,
    LowerRight,
}

#[derive(Archive, Deserialize)]
struct LinearLayoutV8 {
    spacing: f32,
    reverse_arrangement: bool,
    child_control_width: bool,
    child_control_height: bool,
    child_force_expand_width: bool,
    child_force_expand_height: bool,
}

#[derive(Archive, Deserialize)]
enum GridStartCornerV8 {
    UpperLeft,
    UpperRight,
    LowerLeft,
    LowerRight,
}

#[derive(Archive, Deserialize)]
enum GridStartAxisV8 {
    Horizontal,
    Vertical,
}

#[derive(Archive, Deserialize)]
enum GridConstraintV8 {
    Flexible,
    FixedColumnCount(u32),
    FixedRowCount(u32),
}

#[derive(Archive, Deserialize)]
struct GridLayoutV8 {
    cell_size: [f32; 2],
    spacing: [f32; 2],
    start_corner: GridStartCornerV8,
    start_axis: GridStartAxisV8,
    constraint: GridConstraintV8,
}

#[derive(Archive, Deserialize)]
enum LayoutGroupKindV8 {
    Horizontal(LinearLayoutV8),
    Vertical(LinearLayoutV8),
    Grid(GridLayoutV8),
}

#[derive(Archive, Deserialize)]
pub(super) struct UiLayoutGroupV8 {
    enabled: bool,
    padding: LayoutPaddingV8,
    child_alignment: LayoutAlignmentV8,
    kind: LayoutGroupKindV8,
}

#[derive(Archive, Deserialize)]
pub(super) struct UiLayoutElementV8 {
    ignore_layout: bool,
    min_width: Option<f32>,
    min_height: Option<f32>,
    preferred_width: Option<f32>,
    preferred_height: Option<f32>,
    flexible_width: Option<f32>,
    flexible_height: Option<f32>,
}

impl From<LayoutAlignmentV8> for LayoutAlignment {
    fn from(value: LayoutAlignmentV8) -> Self {
        match value {
            LayoutAlignmentV8::UpperLeft => Self::UpperLeft,
            LayoutAlignmentV8::UpperCenter => Self::UpperCenter,
            LayoutAlignmentV8::UpperRight => Self::UpperRight,
            LayoutAlignmentV8::MiddleLeft => Self::MiddleLeft,
            LayoutAlignmentV8::MiddleCenter => Self::MiddleCenter,
            LayoutAlignmentV8::MiddleRight => Self::MiddleRight,
            LayoutAlignmentV8::LowerLeft => Self::LowerLeft,
            LayoutAlignmentV8::LowerCenter => Self::LowerCenter,
            LayoutAlignmentV8::LowerRight => Self::LowerRight,
        }
    }
}

impl From<LinearLayoutV8> for LinearLayout {
    fn from(value: LinearLayoutV8) -> Self {
        let LinearLayoutV8 { spacing, reverse_arrangement, child_control_width, child_control_height, child_force_expand_width, child_force_expand_height } = value;
        Self { spacing, reverse_arrangement, child_control_width, child_control_height, child_force_expand_width, child_force_expand_height }
    }
}

impl From<GridLayoutV8> for GridLayout {
    fn from(value: GridLayoutV8) -> Self {
        let start_corner = match value.start_corner {
            GridStartCornerV8::UpperLeft => GridStartCorner::UpperLeft,
            GridStartCornerV8::UpperRight => GridStartCorner::UpperRight,
            GridStartCornerV8::LowerLeft => GridStartCorner::LowerLeft,
            GridStartCornerV8::LowerRight => GridStartCorner::LowerRight,
        };
        let start_axis = match value.start_axis {
            GridStartAxisV8::Horizontal => GridStartAxis::Horizontal,
            GridStartAxisV8::Vertical => GridStartAxis::Vertical,
        };
        let constraint = match value.constraint {
            GridConstraintV8::Flexible => GridConstraint::Flexible,
            GridConstraintV8::FixedColumnCount(count) => GridConstraint::FixedColumnCount(count),
            GridConstraintV8::FixedRowCount(count) => GridConstraint::FixedRowCount(count),
        };
        Self { cell_size: value.cell_size, spacing: value.spacing, start_corner, start_axis, constraint }
    }
}

impl From<UiLayoutGroupV8> for UiLayoutGroup {
    fn from(value: UiLayoutGroupV8) -> Self {
        let LayoutPaddingV8 { left, right, top, bottom } = value.padding;
        let kind = match value.kind {
            LayoutGroupKindV8::Horizontal(layout) => LayoutGroupKind::Horizontal(layout.into()),
            LayoutGroupKindV8::Vertical(layout) => LayoutGroupKind::Vertical(layout.into()),
            LayoutGroupKindV8::Grid(layout) => LayoutGroupKind::Grid(layout.into()),
        };
        Self { enabled: value.enabled, padding: LayoutPadding { left, right, top, bottom }, child_alignment: value.child_alignment.into(), kind }
    }
}

impl From<UiLayoutElementV8> for UiLayoutElement {
    fn from(value: UiLayoutElementV8) -> Self {
        let UiLayoutElementV8 { ignore_layout, min_width, min_height, preferred_width, preferred_height, flexible_width, flexible_height } = value;
        Self { ignore_layout, min_width, min_height, preferred_width, preferred_height, flexible_width, flexible_height }
    }
}

#[derive(Archive, Deserialize)]
struct EntityV8 {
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
    animation_player_2d: Option<AnimationPlayerV7>,
    layout_group: Option<UiLayoutGroupV8>,
    layout_element: Option<UiLayoutElementV8>,
}

impl From<EntityV8> for EntityRecord {
    fn from(entity: EntityV8) -> Self {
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
            grid_2d: None, tilemap: None,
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
struct SceneV8 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettingsV6,
    entities: Vec<EntityV8>,
}

pub(in crate::format) fn decode_bin_v8(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV8, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 8 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        audio_startup_snapshot: None,
        schema_version: 8, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        physics_3d: Default::default(),
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
