//! Fill-only Scene overlay. The clip geometry comes from me-base.

use super::source;
use crate::rect_tool_layout::{GuideProjection, named_stroke_segment};
use crate::rect_tool_projection::window_point;
use crate::state::EditorState;
use me_base::{ImageFillConfig, ImageFillGeometry, ImageFillMethod, SpriteDrawMode, Vec2};
use me_scene::UiImage;
use me_ui::{UiNodeId, UiTree};

pub(crate) const START: &str = "scene_view::fill_guide::Start";
pub(crate) const FRONT: &str = "scene_view::fill_guide::Front";

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, projected: GuideProjection<'_>, image: &UiImage) {
    let entity = projected.node.entity;
    if !state.scene_is_2d || state.is_playing || state.selected != Some(entity) || image.draw_mode != SpriteDrawMode::Filled
        || projected.frame.view().is_none_or(|view| view.id != 0) { return; }
    let Some([start, front]) = guide_edges(image.fill) else { return; };
    let size = if image.preserve_aspect { source::resolve(state, image).size() } else { None };
    let Some((rect, local)) = projected.frame.image_fill_frame(entity, image, size) else { return; };
    let point = |uv: Vec2| {
        let pixel = [rect.x + rect.width * uv.x, rect.y + rect.height * uv.y];
        if local { projected.point([pixel[0], -pixel[1]]) } else { window_point(projected.frame, pixel) }
    };
    for (edge, color, dashed, id) in [(start, 0x38BDF8BF, false, START), (front, 0xFFFFFFBF, true, FRONT)] {
        if let [Some(a), Some(b)] = edge.map(point) {
            named_stroke_segment(tree, parent, projected.viewport, [a, b], crate::canvas_ops::rgba(color), 1.0, dashed, id);
        }
    }
}

pub(crate) fn guide_edges(config: ImageFillConfig) -> Option<[[Vec2; 2]; 2]> {
    let config = config.normalized();
    match config.build_geometry() {
        ImageFillGeometry::Empty | ImageFillGeometry::Full => None,
        ImageFillGeometry::Bar([l, t, r, b]) => {
            let edge = match config.method {
                ImageFillMethod::Horizontal => |x| [Vec2::new(x, 0.0), Vec2::new(x, 1.0)],
                _ => |y| [Vec2::new(0.0, y), Vec2::new(1.0, y)],
            };
            let (start, front) = match (config.method, config.origin) {
                (ImageFillMethod::Horizontal, 0) => (l, r),
                (ImageFillMethod::Horizontal, _) => (r, l),
                (_, 0) => (b, t),
                _ => (t, b),
            };
            Some([edge(start), edge(front)])
        }
        ImageFillGeometry::Radial(sectors) => {
            let first = sectors.as_slice().first()?.as_slice();
            let last = sectors.as_slice().last()?.as_slice();
            let start = if config.clockwise { first[1] } else { *first.last()? };
            let front = if config.clockwise { *last.last()? } else { last[1] };
            Some([[first[0], start], [last[0], front]])
        }
    }
}
