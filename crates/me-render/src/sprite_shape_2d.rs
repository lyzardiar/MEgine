use crate::{LightMode2D, sprite_assets::SpriteReference};
use me_base::AssetGuid;
use me_base::spline_shape_2d::{SplineControlPoint2D, SplineTangentMode};
pub use me_base::spline_shape_2d::SplineEndCapMode2D;
use me_ecs::{Component, LocalTransform, WorldTransform};

pub const MAX_FILL_GRID_CELLS: usize = 16_384;
pub const MAX_FILL_SUB_TRIANGLES: usize = 8_192;
pub const MAX_EDGE_PERIODS: usize = 4_096;
pub const MAX_EDGE_SUB_TRIANGLES: usize = 8_192;

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Hash,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
pub enum SpriteShapeColliderSync {
    #[default]
    None,
    Edge,
    Polygon,
}

impl SpriteShapeColliderSync {
    pub fn is_none(&self) -> bool { *self == Self::None }
}

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Hash,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
pub enum EdgeUvMode {
    #[default]
    SeamlessStretch,
    ContinuousArcLength,
}

pub fn default_sprite_shape_true() -> bool { true }
pub fn is_true(value: &bool) -> bool { *value }
pub fn is_zero_f32(value: &f32) -> bool { *value == 0.0 }
pub fn default_collider_simplify_tolerance() -> f32 { 0.05 }
pub fn is_default_collider_simplify_tolerance(value: &f32) -> bool {
    (*value - default_collider_simplify_tolerance()).abs() <= f32::EPSILON
}
pub fn default_spline_detail_tolerance() -> f32 { 0.01 }
pub fn default_white_rgba() -> [f32; 4] { [1.0, 1.0, 1.0, 1.0] }
pub fn default_ppu_scale() -> f32 { 1.0 }
pub fn default_edge_width() -> f32 { 0.25 }
pub fn default_miter_limit() -> f32 { 2.0 }
pub fn default_sorting_layer() -> String { "Default".to_string() }

/// 默认逆时针（CCW）2×2 四点闭合正方形：局部范围 [-1, 1] × [-1, 1]，面积 4.0，周长 8.0。
pub fn default_square_control_points() -> Vec<SplineControlPoint2D> {
    [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
        .into_iter()
        .map(|position| SplineControlPoint2D {
            position,
            mode: SplineTangentMode::Linear,
            left_tangent: [0.0, 0.0],
            right_tangent: [0.0, 0.0],
            edge_scale: 1.0,
        })
        .collect()
}

#[derive(
    Component, Clone, Debug, PartialEq,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SpriteShape2D {
    #[serde(default = "default_sprite_shape_true")]
    pub enabled: bool,
    #[serde(default = "default_square_control_points")]
    pub control_points: Vec<SplineControlPoint2D>,
    #[serde(default = "default_spline_detail_tolerance")]
    pub spline_detail_tolerance: f32,
    #[serde(default = "default_sprite_shape_true", skip_serializing_if = "is_true")]
    pub is_closed: bool,
    #[serde(default, skip_serializing_if = "SplineEndCapMode2D::is_none")]
    pub end_cap_mode: SplineEndCapMode2D,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub end_cap_length: f32,
    #[serde(default, skip_serializing_if = "SpriteShapeColliderSync::is_none")]
    pub collider_sync: SpriteShapeColliderSync,
    #[serde(default = "default_collider_simplify_tolerance", skip_serializing_if = "is_default_collider_simplify_tolerance")]
    pub collider_simplify_tolerance: f32,

    #[serde(default = "default_sprite_shape_true")]
    pub fill_enabled: bool,
    #[serde(default)]
    pub fill_sprite_guid: Option<AssetGuid>,
    #[serde(default)]
    pub fill_sprite_path: String,
    #[serde(default)]
    pub fill_sprite_slice_id: u32,
    #[serde(default = "default_white_rgba")]
    pub fill_color: [f32; 4],
    #[serde(default = "default_ppu_scale")]
    pub fill_pixels_per_unit_scale: f32,
    #[serde(default)]
    pub fill_uv_offset: [f32; 2],

    #[serde(default = "default_sprite_shape_true")]
    pub edge_enabled: bool,
    #[serde(default)]
    pub edge_sprite_guid: Option<AssetGuid>,
    #[serde(default)]
    pub edge_sprite_path: String,
    #[serde(default)]
    pub edge_sprite_slice_id: u32,
    #[serde(default = "default_white_rgba")]
    pub edge_color: [f32; 4],
    #[serde(default = "default_edge_width")]
    pub edge_width: f32,
    #[serde(default)]
    pub edge_offset: f32,
    #[serde(default)]
    pub edge_uv_mode: EdgeUvMode,
    #[serde(default = "default_miter_limit")]
    pub miter_limit: f32,

    #[serde(default = "default_sorting_layer")]
    pub sorting_layer: String,
    #[serde(default)]
    pub order_in_layer: i32,
    #[serde(default, skip_serializing_if = "LightMode2D::is_lit")]
    pub light_mode: LightMode2D,
}

impl Default for SpriteShape2D {
    fn default() -> Self {
        Self {
            enabled: true,
            control_points: default_square_control_points(),
            spline_detail_tolerance: 0.01,
            is_closed: true,
            end_cap_mode: SplineEndCapMode2D::None,
            end_cap_length: 0.0,
            collider_sync: SpriteShapeColliderSync::None,
            collider_simplify_tolerance: default_collider_simplify_tolerance(),
            fill_enabled: true,
            fill_sprite_guid: None,
            fill_sprite_path: String::new(),
            fill_sprite_slice_id: 0,
            fill_color: [1.0, 1.0, 1.0, 1.0],
            fill_pixels_per_unit_scale: 1.0,
            fill_uv_offset: [0.0, 0.0],
            edge_enabled: true,
            edge_sprite_guid: None,
            edge_sprite_path: String::new(),
            edge_sprite_slice_id: 0,
            edge_color: [1.0, 1.0, 1.0, 1.0],
            edge_width: 0.25,
            edge_offset: 0.0,
            edge_uv_mode: EdgeUvMode::SeamlessStretch,
            miter_limit: 2.0,
            sorting_layer: "Default".to_string(),
            order_in_layer: 0,
            light_mode: LightMode2D::Lit,
        }
    }
}
impl SpriteShape2D {
    /// Enabled, nonempty draw references for resource binding and Player preflight.
    pub fn sprite_references(&self) -> impl Iterator<Item = (&'static str, SpriteReference)> + '_ {
        [
            (self.is_closed && self.fill_enabled, "fill", self.fill_sprite_guid, self.fill_sprite_path.as_str(), self.fill_sprite_slice_id),
            (self.edge_enabled, "edge", self.edge_sprite_guid, self.edge_sprite_path.as_str(), self.edge_sprite_slice_id),
        ].into_iter().filter_map(|(enabled, channel, guid, path, slice_id)| {
            (self.enabled && enabled && (guid.is_some() || !path.is_empty() || slice_id != 0))
                .then(|| (channel, SpriteReference { guid, path: path.to_owned(), slice_id }))
        })
    }

    /// The shared render and authoring geometry input, in entity-local units.
    pub fn spline_params(&self) -> me_base::spline_shape_2d::SplineShapeParams2D {
        me_base::spline_shape_2d::SplineShapeParams2D {
            spline_detail_tolerance: self.spline_detail_tolerance,
            edge_width: self.edge_width,
            edge_offset: self.edge_offset,
            miter_limit: self.miter_limit,
            is_closed: self.is_closed,
            end_cap_mode: self.end_cap_mode,
            end_cap_length: self.end_cap_length,
        }
    }

    /// Sample and simplify contour vertices in entity-local XY for collider synchronization.
    pub fn sample_collider_vertices(&self, max_vertices: usize) -> Option<Vec<[f32; 2]>> {
        let prepared = me_base::spline_shape_2d::prepare_spline_shape_2d(&self.control_points, self.spline_params()).ok()?;
        let pts: Vec<[f32; 2]> = prepared.ring.iter().map(|vertex| [vertex.position.x as f32, vertex.position.y as f32]).collect();
        let simplified = me_base::spline_shape_2d::simplify_polyline_rdp_2d(
            &pts,
            self.collider_simplify_tolerance.max(0.0),
            max_vertices,
            self.is_closed,
        );
        (!simplified.is_empty()).then_some(simplified)
    }

    /// Checks the numeric values stored in the component. Geometry preparation diagnoses the contour.
    pub fn validate_params(&self) -> Result<(), me_base::spline_shape_2d::SplineShapeError> {
        self.validate_uv_inputs()?;
        me_base::spline_shape_2d::validate_spline_shape_params_2d(&self.control_points, self.spline_params())
    }

    pub(crate) fn validate_uv_inputs(&self) -> Result<(), me_base::spline_shape_2d::SplineShapeError> {
        use me_base::spline_shape_2d::{SplineParamField as Field, SplineShapeError as Error};
        for (field, values) in [
            (Field::FillColor, self.fill_color.as_slice()),
            (Field::EdgeColor, self.edge_color.as_slice()),
            (Field::FillUvOffset, self.fill_uv_offset.as_slice()),
            (Field::FillPixelsPerUnitScale, std::slice::from_ref(&self.fill_pixels_per_unit_scale)),
        ] {
            if values.iter().any(|value| !value.is_finite()) { return Err(Error::NonFiniteValue(field)); }
        }
        if !(0.05..=64.0).contains(&self.fill_pixels_per_unit_scale) {
            return Err(Error::OutOfRangeParameter(Field::FillPixelsPerUnitScale));
        }
        Ok(())
    }
}
