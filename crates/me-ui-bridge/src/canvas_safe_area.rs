//! Resolve the safe parent interval without editing authored RectTransform data.

use crate::{CanvasView, canvas_projection::{CanvasProjection, ScreenMap}};
use me_scene::{CanvasRenderMode, UiSafeArea};
use me_ui::rect_layout::CanvasRect;

pub(crate) fn root_safe_area(view: CanvasView, mode: CanvasRenderMode, projection: CanvasProjection, rect: CanvasRect) -> Option<CanvasRect> {
    if view.safe_insets == crate::SafeAreaInsets::ZERO { return None; }
    if let Some((reference, _)) = view.overlay_preview {
        if mode != CanvasRenderMode::ScreenSpaceOverlay { return None; }
        let bounds = reference.target_rect();
        let safe = view.safe_insets.target_rect(reference)?;
        let screen = ScreenMap { rect: bounds, size: rect.size().into() };
        let min = screen.to_plane([safe.x, safe.y + safe.height].into());
        let max = screen.to_plane([safe.x + safe.width, safe.y].into());
        return Some(CanvasRect { min: min.to_array(), max: max.to_array() });
    }
    let screen = projection.screen?;
    let safe = view.safe_insets.target_rect(view.viewport)?;
    let visible = projection.visible;
    let [x0, x1] = overlap([safe.x, safe.x + safe.width], [visible.x, visible.x + visible.width]);
    let [y0, y1] = overlap([safe.y, safe.y + safe.height], [visible.y, visible.y + visible.height]);
    let min = screen.to_plane([x0, y1].into()).clamp(rect.min.into(), rect.max.into());
    let max = screen.to_plane([x1, y0].into()).clamp(rect.min.into(), rect.max.into());
    Some(CanvasRect { min: min.to_array(), max: max.to_array() })
}

pub(crate) fn overlap(interval: [f32; 2], limits: [f32; 2]) -> [f32; 2] {
    interval.map(|edge| edge.clamp(limits[0], limits[1]))
}

pub(crate) fn safe_parent_axis(parent: [f32; 2], safe: CanvasRect, settings: UiSafeArea, axis: usize, origin: f32, scale: f32) -> [f32; 2] {
    if !origin.is_finite() || !scale.is_finite() || scale == 0.0 { return parent; }
    let (apply_min, apply_max) = if axis == 0 { (settings.apply_left, settings.apply_right) }
        else { (settings.apply_bottom, settings.apply_top) };
    let boundary = [(safe.min[axis] - origin) / scale, (safe.max[axis] - origin) / scale];
    let (min, max) = if scale > 0.0 { (apply_min.then_some(boundary[0]), apply_max.then_some(boundary[1])) }
        else { (apply_max.then_some(boundary[1]), apply_min.then_some(boundary[0])) };
    [min.unwrap_or(parent[0]).clamp(parent[0], parent[1]), max.unwrap_or(parent[1]).clamp(parent[0], parent[1])]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CanvasViewport, SafeAreaInsets};

    #[test]
    fn scene_overlay_uses_reference_insets_and_world_space_ignores_them() {
        let reference = CanvasViewport::from_target(400, 200, 1.0);
        let mut view = CanvasView::from(CanvasViewport::from_target(900, 900, 1.0));
        view.safe_insets = SafeAreaInsets { left: 20.0, top: 10.0, right: 40.0, bottom: 30.0 };
        view.overlay_preview = Some((reference, None));
        let rect = CanvasRect { min: [0.0; 2], max: [200.0, 100.0] };
        let projection = CanvasProjection::overlay(view.viewport.target_size, ScreenMap { rect: view.viewport.target_rect(), size: rect.size() });
        let safe = root_safe_area(view, CanvasRenderMode::ScreenSpaceOverlay, projection, rect);
        assert_eq!(safe, Some(CanvasRect { min: [10.0, 15.0], max: [180.0, 95.0] }));
        assert!(root_safe_area(view, CanvasRenderMode::WorldSpace, projection, rect).is_none());
    }
}
