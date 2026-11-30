//! Frozen MSCENE08 archive including Canvas layout. All nested archived types are versioned.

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
struct PaddingV8 {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

#[derive(Archive, Deserialize)]
enum AlignmentV8 {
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
struct LinearV8 {
    spacing: f32,
    reverse_arrangement: bool,
    child_control_width: bool,
    child_control_height: bool,
    child_force_expand_width: bool,
    child_force_expand_height: bool,
}

impl From<LinearV8> for LinearLayout {
    fn from(layout: LinearV8) -> Self {
        Self { spacing: layout.spacing, reverse_arrangement: layout.reverse_arrangement, child_control_width: layout.child_control_width,
            child_control_height: layout.child_control_height, child_force_expand_width: layout.child_force_expand_width, child_force_expand_height: layout.child_force_expand_height }
    }
}

#[derive(Archive, Deserialize)]
enum GridCornerV8 { UpperLeft, UpperRight, LowerLeft, LowerRight }

#[derive(Archive, Deserialize)]
enum GridAxisV8 { Horizontal, Vertical }

#[derive(Archive, Deserialize)]
enum GridConstraintV8 { Flexible, FixedColumnCount(u32), FixedRowCount(u32) }

#[derive(Archive, Deserialize)]
struct GridV8 {
    cell_size: [f32; 2],
    spacing: [f32; 2],
    start_corner: GridCornerV8,
    start_axis: GridAxisV8,
    constraint: GridConstraintV8,
}

impl From<GridV8> for GridLayout {
    fn from(layout: GridV8) -> Self {
        let start_corner = match layout.start_corner {
            GridCornerV8::UpperLeft => GridStartCorner::UpperLeft,
            GridCornerV8::UpperRight => GridStartCorner::UpperRight,
            GridCornerV8::LowerLeft => GridStartCorner::LowerLeft,
            GridCornerV8::LowerRight => GridStartCorner::LowerRight,
        };
        let start_axis = match layout.start_axis { GridAxisV8::Horizontal => GridStartAxis::Horizontal, GridAxisV8::Vertical => GridStartAxis::Vertical };
        let constraint = match layout.constraint {
            GridConstraintV8::Flexible => GridConstraint::Flexible,
            GridConstraintV8::FixedColumnCount(count) => GridConstraint::FixedColumnCount(count),
            GridConstraintV8::FixedRowCount(count) => GridConstraint::FixedRowCount(count),
        };
        Self { cell_size: layout.cell_size, spacing: layout.spacing, start_corner, start_axis, constraint }
    }
}

#[derive(Archive, Deserialize)]
enum GroupKindV8 { Horizontal(LinearV8), Vertical(LinearV8), Grid(GridV8) }

#[derive(Archive, Deserialize)]
struct LayoutGroupV8 {
    enabled: bool,
    padding: PaddingV8,
    child_alignment: AlignmentV8,
    kind: GroupKindV8,
}

impl From<LayoutGroupV8> for UiLayoutGroup {
    fn from(layout: LayoutGroupV8) -> Self {
        let PaddingV8 { left, right, top, bottom } = layout.padding;
        let child_alignment = match layout.child_alignment {
            AlignmentV8::UpperLeft => LayoutAlignment::UpperLeft,
            AlignmentV8::UpperCenter => LayoutAlignment::UpperCenter,
            AlignmentV8::UpperRight => LayoutAlignment::UpperRight,
            AlignmentV8::MiddleLeft => LayoutAlignment::MiddleLeft,
            AlignmentV8::MiddleCenter => LayoutAlignment::MiddleCenter,
            AlignmentV8::MiddleRight => LayoutAlignment::MiddleRight,
            AlignmentV8::LowerLeft => LayoutAlignment::LowerLeft,
            AlignmentV8::LowerCenter => LayoutAlignment::LowerCenter,
            AlignmentV8::LowerRight => LayoutAlignment::LowerRight,
        };
        let kind = match layout.kind {
            GroupKindV8::Horizontal(kind) => LayoutGroupKind::Horizontal(kind.into()),
            GroupKindV8::Vertical(kind) => LayoutGroupKind::Vertical(kind.into()),
            GroupKindV8::Grid(kind) => LayoutGroupKind::Grid(kind.into()),
        };
        Self { enabled: layout.enabled, padding: LayoutPadding { left, right, top, bottom }, child_alignment, kind }
    }
}

#[derive(Archive, Deserialize)]
struct LayoutElementV8 {
    ignore_layout: bool,
    min_width: Option<f32>,
    min_height: Option<f32>,
    preferred_width: Option<f32>,
    preferred_height: Option<f32>,
    flexible_width: Option<f32>,
    flexible_height: Option<f32>,
}

impl From<LayoutElementV8> for UiLayoutElement {
    fn from(layout: LayoutElementV8) -> Self {
        Self { ignore_layout: layout.ignore_layout, min_width: layout.min_width, min_height: layout.min_height, preferred_width: layout.preferred_width,
            preferred_height: layout.preferred_height, flexible_width: layout.flexible_width, flexible_height: layout.flexible_height }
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
    layout_group: Option<LayoutGroupV8>,
    layout_element: Option<LayoutElementV8>,
}

impl From<EntityV8> for EntityRecord {
    fn from(entity: EntityV8) -> Self {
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
            scripts: Vec::new(), scripts_next_slot_id: None,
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
        schema_version: 8, name: scene.name, physics_2d: PhysicsSettings2D { gravity: scene.physics_2d.gravity },
        entities: scene.entities.into_iter().map(Into::into).collect(),
    })
}
