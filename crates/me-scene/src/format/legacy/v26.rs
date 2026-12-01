//! Frozen MSCENE26 with Sprite lighting, Camera Follow, and 3D rigid bodies before 3D joints.

use super::super::{EntityRecord, SceneAsset, SceneFormatError};
use super::common::{DirLightRecord, MeshRecord, PointLightRecord, ScalerV4, TextV4};
use super::{v4::CameraV4, v5::RectV5};
use super::v6::{ColliderV6, PhysicsSettingsV6, RigidBodyV6, TilemapColliderV6};
use super::v7::AnimationPlayerV7;
use super::v8::{UiLayoutElementV8, UiLayoutGroupV8};
use super::v9::GridV9;
use super::v10::{InputV10, RectMaskV10, ScrollV10};
use super::v11::SlotV11;
use super::v12::{CasterV12, TilemapV12};
use super::v13::{CanvasV13, NavigationV13};
use super::v14::particle_v23::ParticleV23;
use super::v15::FitterV15;
use super::v16::controls::{DropdownV16, ToggleGroupV16};
use super::v18::controls::{ButtonV18, CanvasGroupV18, SliderV18, ToggleV18};
use super::v19::{FixedJointV19, HingeJointV19};
use super::v20::SkinnedMeshV20;
use super::v21::SpriteSkinV21;
use super::v22::ImageV22;
use super::v24::FollowV24;
use super::v25::{LightV25, SpriteV25};
use me_base::Vec3;
use me_physics::{BodyKind, Collider3D, ColliderShape3D, PhysicsSettings2D, PhysicsSettings3D, RigidBody3D};
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
enum KindV26 { Fixed, Dynamic, KinematicPosition }

#[derive(Archive, Deserialize)]
struct BodyV26 {
    enabled: bool,
    kind: KindV26,
    gravity_scale: f32,
    linear_damping: f32,
    angular_damping: f32,
    linear_velocity: [f32; 3],
    angular_velocity: [f32; 3],
    lock_rotation: [bool; 3],
    ccd_enabled: bool,
    can_sleep: bool,
}

impl From<BodyV26> for RigidBody3D {
    fn from(body: BodyV26) -> Self {
        let kind = match body.kind {
            KindV26::Fixed => BodyKind::Fixed, KindV26::Dynamic => BodyKind::Dynamic,
            KindV26::KinematicPosition => BodyKind::KinematicPosition,
        };
        Self { enabled: body.enabled, kind, gravity_scale: body.gravity_scale, linear_damping: body.linear_damping,
            angular_damping: body.angular_damping, linear_velocity: body.linear_velocity, angular_velocity: body.angular_velocity,
            lock_rotation: body.lock_rotation, ccd_enabled: body.ccd_enabled, can_sleep: body.can_sleep }
    }
}

#[derive(Archive, Deserialize)]
enum ShapeV26 {
    Cuboid { half_extents: [f32; 3] },
    Ball { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleX { half_height: f32, radius: f32 },
    CapsuleZ { half_height: f32, radius: f32 },
}

#[derive(Archive, Deserialize)]
struct ColliderV26 {
    enabled: bool,
    shape: ShapeV26,
    offset: [f32; 3],
    friction: f32,
    restitution: f32,
    density: f32,
    is_sensor: bool,
    collision_mask: u32,
}

impl From<ColliderV26> for Collider3D {
    fn from(collider: ColliderV26) -> Self {
        let shape = match collider.shape {
            ShapeV26::Cuboid { half_extents } => ColliderShape3D::Cuboid { half_extents: Vec3::from_array(half_extents) },
            ShapeV26::Ball { radius } => ColliderShape3D::Ball { radius },
            ShapeV26::CapsuleY { half_height, radius } => ColliderShape3D::CapsuleY { half_height, radius },
            ShapeV26::CapsuleX { half_height, radius } => ColliderShape3D::CapsuleX { half_height, radius },
            ShapeV26::CapsuleZ { half_height, radius } => ColliderShape3D::CapsuleZ { half_height, radius },
        };
        Self { enabled: collider.enabled, shape, offset: collider.offset, friction: collider.friction,
            restitution: collider.restitution, density: collider.density, is_sensor: collider.is_sensor, collision_mask: collider.collision_mask }
    }
}

#[derive(Archive, Deserialize)]
struct SettingsV26 { gravity: [f32; 3] }

#[derive(Archive, Deserialize)]
struct EntityV26 {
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
    rigid_body_3d: Option<BodyV26>,
    collider_3d: Option<ColliderV26>,
    #[rkyv(with = rkyv::with::Skip)]
    _snapshot_record_id: Option<u64>,
}

impl From<EntityV26> for EntityRecord {
    fn from(entity: EntityV26) -> Self {
        Self {
            stable_id: entity.stable_id, name: entity.name, tag: entity.tag, active: entity.active, layer: entity.layer,
            is_static: entity.is_static, parent_id: entity.parent_id, sibling_index: entity.sibling_index, translation: entity.translation,
            rotation: entity.rotation, scale: entity.scale, mesh: entity.mesh.map(Into::into), camera: entity.camera.map(Into::into),
            dir_light: entity.dir_light.map(Into::into), point_light: entity.point_light.map(Into::into), sprite: entity.sprite.map(Into::into),
            rect_transform: entity.rect_transform.map(Into::into), ui_canvas: entity.ui_canvas.map(Into::into),
            canvas_scaler: entity.canvas_scaler.map(Into::into), ui_image: entity.ui_image.map(Into::into), ui_text: entity.ui_text.map(Into::into),
            ui_button: entity.ui_button.map(Into::into), rigid_body_2d: entity.rigid_body_2d.map(Into::into),
            collider_2d: entity.collider_2d.map(Into::into), tilemap_collider_2d: entity.tilemap_collider_2d.map(Into::into),
            animation_player_2d: entity.animation_player_2d.map(Into::into), layout_group: entity.layout_group.map(Into::into), layout_element: entity.layout_element.map(Into::into),
            grid_2d: entity.grid_2d.map(Into::into), tilemap: entity.tilemap.map(Into::into),
            ui_rect_mask_2d: entity.ui_rect_mask_2d.map(Into::into), ui_scroll_rect: entity.ui_scroll_rect.map(Into::into), ui_input_field: entity.ui_input_field.map(Into::into),
            scripts: entity.scripts.into_iter().map(Into::into).collect(), scripts_next_slot_id: entity.scripts_next_slot_id,
            light_2d: entity.light_2d.map(Into::into), shadow_caster_2d: entity.shadow_caster_2d.map(Into::into),
            ui_navigation: entity.ui_navigation.map(Into::into), particle_system_2d: entity.particle_system_2d.map(Into::into), content_size_fitter: entity.content_size_fitter.map(Into::into),
            ui_slider: entity.ui_slider.map(Into::into), ui_toggle: entity.ui_toggle.map(Into::into),
            ui_toggle_group: entity.ui_toggle_group.map(Into::into), ui_dropdown: entity.ui_dropdown.map(Into::into),
            ui_canvas_group: entity.ui_canvas_group.map(Into::into),
            fixed_joint_2d: entity.fixed_joint_2d.map(Into::into),
            hinge_joint_2d: entity.hinge_joint_2d.map(Into::into),
            skinned_mesh_3d: entity.skinned_mesh_3d.map(Into::into),
            sprite_skin_2d: entity.sprite_skin_2d.map(Into::into),
            camera_follow_2d: entity.camera_follow_2d.map(Into::into), rigid_body_3d: entity.rigid_body_3d.map(Into::into), collider_3d: entity.collider_3d.map(Into::into), fixed_joint_3d: None, hinge_joint_3d: None, snapshot_record_id: None,
        }
    }
}

#[derive(Archive, Deserialize)]
struct SceneV26 {
    schema_version: u32,
    name: String,
    physics_2d: PhysicsSettingsV6,
    physics_3d: SettingsV26,
    entities: Vec<EntityV26>,
}

pub(in crate::format) fn decode_bin_v26(payload: &[u8]) -> Result<SceneAsset, SceneFormatError> {
    let scene = rkyv::from_bytes::<SceneV26, rkyv::rancor::Error>(payload).map_err(|e| SceneFormatError::Binary(e.to_string()))?;
    if scene.schema_version != 26 { return Err(SceneFormatError::UnsupportedVersion(scene.schema_version)); }
    Ok(SceneAsset {
        schema_version: 26, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        physics_3d: PhysicsSettings3D { gravity: scene.physics_3d.gravity },
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
