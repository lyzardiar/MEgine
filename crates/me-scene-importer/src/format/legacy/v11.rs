//! Frozen MSCENE11 layout, including script slots and their field variants.

use super::super::{EntityRecord, SceneAsset, SceneFormatError};
use super::common::{ButtonV4, DirLightRecord, MeshRecord, PointLightRecord, ScalerV4, TextV4};
use super::v4::{CameraV4, ImageV4, SpriteV4};
use super::v5::{CanvasV5, RectV5};
use super::v6::{ColliderV6, PhysicsSettingsV6, RigidBodyV6, TilemapColliderV6};
use super::v7::AnimationPlayerV7;
use super::v8::{UiLayoutElementV8, UiLayoutGroupV8};
use super::v9::{GridV9, TilemapV9};
use super::v10::{InputV10, RectMaskV10, ScrollV10};
use me_base::AssetGuid;
use me_physics::PhysicsSettings2D;
use me_script::model::{ScriptEntityRef, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
use rkyv::{Archive, Deserialize};

#[cfg(test)]
fn default_true() -> bool { true }

// The slot layout remained identical through MSCENE45 on rewrite/v2.
#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(Default, serde::Deserialize))]
pub(super) struct SlotV11 {
    slot_id: u32,
    #[cfg_attr(test, serde(default = "default_true"))]
    enabled: bool,
    #[cfg_attr(test, serde(default))]
    script_guid: Option<AssetGuid>,
    #[cfg_attr(test, serde(default))]
    script_path: String,
    #[cfg_attr(test, serde(default))]
    fields: Vec<FieldV11>,
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
struct FieldV11 {
    name: String,
    value: ValueV11,
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
enum ValueV11 {
    Bool(bool),
    I32(i32),
    F32(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Color([f32; 4]),
    Str(String),
    EntityRef(ReferenceV11),
    AssetRef { guid: Option<AssetGuid>, path: String },
}

#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(serde::Deserialize))]
enum ReferenceV11 {
    Unassigned,
    Entity(u64),
    Missing(u64),
    Bound { entity_bits: u64, stable_id: u64 },
}

impl From<SlotV11> for ScriptSlot {
    fn from(slot: SlotV11) -> Self {
        Self {
            slot_id: slot.slot_id, enabled: slot.enabled, execution_priority: 0, script_guid: slot.script_guid, script_path: slot.script_path,
            fields: slot.fields.into_iter().map(|field| ScriptFieldEntry { name: field.name, value: field.value.into() }).collect(),
        }
    }
}

#[cfg(test)]
pub(super) fn priority_fixture_slots() -> Vec<SlotV11> {
    vec![
        SlotV11 { slot_id: 41, enabled: true, script_guid: Some(AssetGuid::from_hash(b"priority legacy")), script_path: "assets/Shared.js".into(),
            fields: vec![FieldV11 { name: "signed".into(), value: ValueV11::I32(i32::MIN) }] },
        SlotV11 { slot_id: 7, enabled: false, script_guid: None, script_path: "assets/Other.js".into(),
            fields: vec![FieldV11 { name: "text".into(), value: ValueV11::Str("保留".into()) }] },
    ]
}

impl From<ValueV11> for ScriptFieldValue {
    fn from(value: ValueV11) -> Self {
        match value {
            ValueV11::Bool(value) => Self::Bool(value),
            ValueV11::I32(value) => Self::I32(value),
            ValueV11::F32(value) => Self::F32(value),
            ValueV11::Vec2(value) => Self::Vec2(value),
            ValueV11::Vec3(value) => Self::Vec3(value),
            ValueV11::Color(value) => Self::Color(value),
            ValueV11::Str(value) => Self::Str(value),
            ValueV11::EntityRef(value) => Self::EntityRef(match value {
                ReferenceV11::Unassigned => ScriptEntityRef::Unassigned,
                ReferenceV11::Entity(id) => ScriptEntityRef::Entity(id),
                ReferenceV11::Missing(id) => ScriptEntityRef::Missing(id),
                ReferenceV11::Bound { entity_bits, stable_id } => ScriptEntityRef::Bound { entity_bits, stable_id },
            }),
            ValueV11::AssetRef { guid, path } => Self::AssetRef { guid, path },
        }
    }
}

#[derive(Archive, Deserialize)]
struct EntityV11 {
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
    grid_2d: Option<GridV9>,
    tilemap: Option<TilemapV9>,
    ui_rect_mask_2d: Option<RectMaskV10>,
    ui_scroll_rect: Option<ScrollV10>,
    ui_input_field: Option<InputV10>,
    scripts: Vec<SlotV11>,
    scripts_next_slot_id: Option<u32>,
}

impl From<EntityV11> for EntityRecord {
    fn from(entity: EntityV11) -> Self {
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
struct SceneV11 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettingsV6,
    entities: Vec<EntityV11>,
}

pub(in crate::format) fn decode_bin_v11(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV11, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 11 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        audio_startup_snapshot: None,
        schema_version: 11, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        physics_3d: Default::default(),
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
