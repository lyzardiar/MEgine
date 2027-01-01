use super::actions;
use crate::state::{EditorState, FocusPanel, FocusedInput};
use me_app::App;
use me_base::{Vec2, spline_shape_2d::{SplineParamField, SplineShapeError, SplineTangentMode}};
use me_ecs::Entity;
use me_render::SpriteShape2D;

const ORDER: &str = "Input_ShapeOrderInLayer";
const SLIDERS: [(&str, &str, f32, f32); 5] = [
    ("Slider_ShapeDetailTol", "Input_ShapeDetailTol", 0.001, 0.5),
    ("Slider_ShapePtEdgeScale", "Input_ShapePtEdgeScale", 0.1, 8.0),
    ("Slider_ShapeEdgeWidth", "Input_ShapeEdgeWidth", 0.001, 64.0),
    ("Slider_ShapeEdgeOffset", "Input_ShapeEdgeOffset", -1.0, 1.0),
    ("Slider_ShapeMiterLimit", "Input_ShapeMiterLimit", 1.0, 8.0),
];

#[derive(Clone, Copy)]
enum Field { Detail, Position(usize), Left(usize), Right(usize), Scale, Ppu, Uv(usize), Width, Offset, Miter, Order, CapLength, SimplifyTol }

impl Field {
    fn named(id: &str) -> Option<Self> {
        Some(match id {
            "Input_ShapeDetailTol" => Self::Detail,
            "Input_ShapePtPosX" => Self::Position(0), "Input_ShapePtPosY" => Self::Position(1),
            "Input_ShapeLeftTanX" => Self::Left(0), "Input_ShapeLeftTanY" => Self::Left(1),
            "Input_ShapeRightTanX" => Self::Right(0), "Input_ShapeRightTanY" => Self::Right(1),
            "Input_ShapePtEdgeScale" => Self::Scale, "Input_ShapeFillPpuScale" => Self::Ppu,
            "Input_ShapeFillUvOffX" => Self::Uv(0), "Input_ShapeFillUvOffY" => Self::Uv(1),
            "Input_ShapeEdgeWidth" => Self::Width, "Input_ShapeEdgeOffset" => Self::Offset,
            "Input_ShapeMiterLimit" => Self::Miter, ORDER => Self::Order,
            "Input_ShapeCapLength" => Self::CapLength,
            "Input_ShapeSimplifyTol" => Self::SimplifyTol,
            _ => return None,
        })
    }

    fn read(self, shape: &SpriteShape2D, point: Option<usize>) -> Option<String> {
        let point = || point.and_then(|index| shape.control_points.get(index));
        let value = match self {
            Self::Detail => shape.spline_detail_tolerance, Self::Position(axis) => point()?.position[axis],
            Self::Left(axis) => point()?.left_tangent[axis], Self::Right(axis) => point()?.right_tangent[axis],
            Self::Scale => point()?.edge_scale, Self::Ppu => shape.fill_pixels_per_unit_scale, Self::Uv(axis) => shape.fill_uv_offset[axis],
            Self::Width => shape.edge_width, Self::Offset => shape.edge_offset, Self::Miter => shape.miter_limit,
            Self::CapLength => shape.end_cap_length,
            Self::SimplifyTol => shape.collider_simplify_tolerance,
            Self::Order => return Some(shape.order_in_layer.to_string()),
        };
        Some(value.to_string())
    }

    fn write(self, shape: &mut SpriteShape2D, index: Option<usize>, input: &str) {
        if matches!(self, Self::Order) {
            if let Ok(order) = input.trim().parse() { shape.order_in_layer = order; }
            return;
        }
        let Some(value) = finite(input) else { return };
        let point = index.and_then(|i| shape.control_points.get_mut(i));
        match self {
            Self::Detail => shape.spline_detail_tolerance = value.clamp(0.001, 0.5),
            Self::Scale => { if let Some(point) = point { point.edge_scale = value.clamp(0.1, 8.0); } }
            Self::Position(axis) => { if let Some(point) = point { point.position[axis] = value; } }
            Self::Left(axis) | Self::Right(axis) => {
                let Some(point) = point.filter(|p| p.mode != SplineTangentMode::Linear) else { return };
                let (active, opposite) = if matches!(self, Self::Left(_)) { (&mut point.left_tangent, &mut point.right_tangent) } else { (&mut point.right_tangent, &mut point.left_tangent) };
                active[axis] = value;
                let vector = Vec2::from_array(*active);
                if point.mode == SplineTangentMode::Continuous && vector.length() > 1.0e-5 {
                    *opposite = (-vector.normalize() * Vec2::from_array(*opposite).length()).to_array();
                }
            }
            Self::Ppu => shape.fill_pixels_per_unit_scale = value.clamp(0.05, 64.0),
            Self::Uv(axis) => shape.fill_uv_offset[axis] = value,
            Self::Width => shape.edge_width = value.clamp(0.001, 64.0),
            Self::Offset => shape.edge_offset = value.clamp(-1.0, 1.0),
            Self::Miter => shape.miter_limit = value.clamp(1.0, 8.0),
            Self::CapLength => shape.end_cap_length = value.clamp(0.0, 16.0),
            Self::SimplifyTol => shape.collider_simplify_tolerance = value.clamp(0.0, 4.0),
            Self::Order => {}
        }
    }
}

fn finite(input: &str) -> Option<f32> { input.trim().parse::<f32>().ok().filter(|n| n.is_finite()) }

pub(super) fn valid(id: &str, input: &str) -> bool {
    if id == ORDER { input.trim().parse::<i32>().is_ok() } else { finite(input).is_some() }
}

pub(super) fn matches_error(id: &str, error: Option<SplineShapeError>) -> bool {
    use SplineParamField as P;
    let Some(SplineShapeError::OutOfRangeParameter(param) | SplineShapeError::NonFiniteValue(param)) = error else { return false };
    matches!((Field::named(id), param),
        (Some(Field::Detail), P::SplineDetailTolerance) | (Some(Field::Position(_)), P::Position(_))
        | (Some(Field::Left(_)), P::LeftTangent(_)) | (Some(Field::Right(_)), P::RightTangent(_))
        | (Some(Field::Scale), P::EdgeScale(_)) | (Some(Field::Ppu), P::FillPixelsPerUnitScale)
        | (Some(Field::Uv(_)), P::FillUvOffset) | (Some(Field::Width), P::EdgeWidth)
        | (Some(Field::Offset), P::EdgeOffset) | (Some(Field::Miter), P::MiterLimit))
}

pub(crate) fn keep_focus(state: &EditorState, id: &str) -> bool {
    Field::named(id).is_some() && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(id)
}

pub(crate) fn blocks_submit(state: &EditorState) -> bool {
    state.numeric_field.as_deref().is_some_and(|id| keep_focus(state, id) && !valid(id, &state.numeric_draft))
}

pub(super) fn focus(state: &mut EditorState, app: &App, owner: Entity, shape: &SpriteShape2D, id: &str) -> bool {
    let Some(field) = Field::named(id) else { return false };
    let point = actions::selected_point(state, app, owner);
    if !keep_focus(state, id) && let Some(value) = field.read(shape, point) {
        state.canvas_controls.sprite_shape.draft = Some((owner, point));
        state.numeric_draft = value;
        state.numeric_field = Some(id.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = FocusPanel::Inspector;
        state.canvas_replace_draft = true;
    }
    true
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    let Some(field) = Field::named(id) else { return false };
    if let Some((owner, point)) = state.canvas_controls.sprite_shape.draft.take()
        && state.inspected_entity() == Some(owner) && valid(id, &state.numeric_draft) {
        let draft = state.numeric_draft.clone();
        actions::edit(state, app, owner, |shape| field.write(shape, point, &draft));
    }
    true
}

pub(super) fn slider_for_field(field: &str) -> Option<(&'static str, f32, f32)> {
    SLIDERS.iter().find(|(_, id, _, _)| *id == field).map(|&(slider, _, min, max)| (slider, min, max))
}

#[derive(Clone, Copy)]
pub(crate) struct Slider { owner: Entity, point: Option<usize>, field: Field, bounds: me_ui::UiRect, min: f32, max: f32, thumb_x: Option<f32> }

impl Slider {
    pub(crate) fn press(state: &mut EditorState, app: &mut App, bounds: me_ui::UiRect, id: &str, x: f32, thumb_x: Option<f32>) -> bool {
        let Some(&(_, field, min, max)) = SLIDERS.iter().find(|(slider, _, _, _)| *slider == id) else { return false };
        if let Some(owner) = state.inspected_entity() && actions::begin(state, app, owner) {
            state.canvas_controls.sprite_shape.slider = Some(Self { owner, point: actions::selected_point(state, app, owner), field: Field::named(field).unwrap(), bounds, min, max, thumb_x });
            Self::motion(state, app, x);
        }
        true
    }

    pub(crate) fn motion(state: &mut EditorState, app: &mut App, x: f32) -> bool {
        let Some(drag) = state.canvas_controls.sprite_shape.slider.as_mut() else { return false };
        if drag.thumb_x == Some(x) { return true; }
        drag.thumb_x = None;
        let drag = *drag;
        let value = drag.min + (drag.max - drag.min) * ((x - drag.bounds.x) / drag.bounds.width.max(1.0)).clamp(0.0, 1.0);
        actions::preview(state, app, drag.owner, |shape| drag.field.write(shape, drag.point, &value.to_string()));
        true
    }

    pub(crate) fn finish(state: &mut EditorState, app: &mut App, save: bool) -> bool {
        if state.canvas_controls.sprite_shape.slider.take().is_none() { return false; }
        actions::finish(state, app, save);
        true
    }
}
