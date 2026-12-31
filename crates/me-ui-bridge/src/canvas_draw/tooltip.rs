//! Tooltip layout and paint in the final screen overlay band.

use super::*;
use me_scene::{TooltipAnchorMode, TooltipPlacementSide as Side};
use me_ui::TextAlignV;

impl CanvasRuntime {
    pub(super) fn append_tooltip(&self, world: &World, gpu: &GpuDevice, atlas: &mut GlyphAtlas, engine: &mut TextEngine, out: &mut Vec<OrderedPrimitive>) {
        let Some((source, anchor, trigger)) = self.tooltip_paint(world) else { return; };
        let frame = self.frame();
        let Some(view) = frame.view() else { return; };
        let Some(root) = frame.root(source.canvas) else { return; };
        let Some(safe) = view.safe_insets.target_rect(view.viewport).and_then(|safe| intersect_rect(safe, root.projection.visible)) else { return; };
        let Some(host) = frame.clipped_screen_rect(source.entity) else { return; };
        let project = |point| view.viewport.window_to_target_unbounded(point);
        let Some(([x, y], [right, bottom])) = project([host.x, host.y]).zip(project([host.x + host.width, host.y + host.height])) else { return; };
        let Some(cursor) = project(anchor) else { return; };
        let target = UiRect { x, y, width: right - x, height: bottom - y };
        let scale = root.projection.screen.map_or(1.0, |screen| screen.to_target(me_base::Vec2::Y).distance(screen.to_target(me_base::Vec2::ZERO))).clamp(0.25, 8.0);
        let margin = 8.0 * scale;
        let limit = inset(safe, [margin, margin]);
        let pad = [10.0 * scale, 8.0 * scale];
        let cap = (trigger.width() * scale).min(limit.width);
        let text_width = cap - 2.0 * pad[0];
        if text_width <= 1.0 || limit.height <= 2.0 * pad[1] { return; }
        let layout = CanvasTextLayout { line_height_scale: 1.25, vertical: TextAlignV::Middle, wrap: true, pixel_perfect: false };
        let font_size = 16.0 * scale;
        let text = trigger.text();
        let metrics = engine.measure_canvas_text(text, font_size, layout, Some(text_width));
        let size = [(metrics.width.ceil() + 2.0 * pad[0]).max(48.0 * scale).min(cap), (metrics.height.ceil() + 2.0 * pad[1]).max(32.0 * scale).min(limit.height)];
        if !size.into_iter().all(|v| v.is_finite() && v > 0.0) { return; }
        let offset = trigger.offset().map(|value| value * scale);
        let rect = place(limit, size, target, cursor, offset, scale, trigger.anchor_mode, trigger.preferred_side);
        let border = [0.0, 1.0, 1.0, 1.0];
        let background = [16.0 / 255.0, 56.0 / 255.0, 72.0 / 255.0, 1.0];
        let clip = Some(xywh(safe));
        out.push(OrderedPrimitive::Quad(OrderedQuad::solid(xywh(rect), border, 0.0, clip)));
        out.push(OrderedPrimitive::Quad(OrderedQuad::solid(xywh(inset(rect, [scale, scale])), background, 0.0, clip)));
        let text_rect = inset(rect, pad);
        let mut glyphs = Vec::new();
        let run = TextRun { text, font_size, font: FontKind::Sans, color: [0.96, 0.98, 1.0, 1.0], rect: text_rect, clip: xywh(text_rect), align: TextAlign::Left, ellipsis: false };
        engine.emit_canvas_text(gpu, atlas, run, layout, &mut glyphs);
        out.extend(glyphs.into_iter().map(|glyph| OrderedPrimitive::Quad(OrderedQuad::glyph(glyph.bounds, glyph.uv_rect, glyph.color, Some(xywh(text_rect))))));
    }
}

fn inset(rect: UiRect, [x, y]: [f32; 2]) -> UiRect {
    UiRect { x: rect.x + x, y: rect.y + y, width: rect.width - 2.0 * x, height: rect.height - 2.0 * y }
}

fn place(limit: UiRect, [width, height]: [f32; 2], target: UiRect, [cx, cy]: [f32; 2], [dx, dy]: [f32; 2], scale: f32, mode: TooltipAnchorMode, preferred: Side) -> UiRect {
    let max_x = limit.x + limit.width - width;
    let max_y = limit.y + limit.height - height;
    let [x, y] = if mode == TooltipAnchorMode::CursorOffset {
        let right = cx + dx;
        let left = cx - dx - width;
        let below = cy + dy;
        let above = cy - dy.min(12.0 * scale) - height;
        [if right > max_x && left - limit.x > max_x - right { left } else { right },
         if below > max_y && above - limit.y > max_y - below { above } else { below }]
    } else {
        let right = target.x + target.width + dx;
        let left = target.x - dx - width;
        let bottom = target.y + target.height + dx;
        let top = target.y - dx - height;
        let center_x = target.x + (target.width - width) * 0.5;
        let center_y = target.y + (target.height - height) * 0.5;
        let right_space = max_x - right;
        let left_space = left - limit.x;
        let bottom_space = max_y - bottom;
        let top_space = top - limit.y;
        match preferred {
            Side::Right => [if right_space < 0.0 && left_space > right_space { left } else { right }, center_y],
            Side::Left => [if left_space < 0.0 && right_space > left_space { right } else { left }, center_y],
            Side::Bottom => [center_x, if bottom_space < 0.0 && top_space > bottom_space { top } else { bottom }],
            Side::Top => [center_x, if top_space < 0.0 && bottom_space > top_space { bottom } else { top }],
        }
    };
    UiRect { x: x.clamp(limit.x, max_x.max(limit.x)), y: y.clamp(limit.y, max_y.max(limit.y)), width, height }
}

fn xywh(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

#[test]
fn tooltip_cursor_prefers_more_space_before_clamping() {
    let limit = UiRect { x: 8.0, y: 8.0, width: 100.0, height: 100.0 };
    let solve = |cursor, size, scale| xywh(place(limit, size, limit, cursor, [16.0, 20.0], scale, TooltipAnchorMode::CursorOffset, Side::Right));
    assert_eq!(solve([28.0, 28.0], [80.0; 2], 1.0), [28.0, 28.0, 80.0, 80.0]);
    assert_eq!(solve([85.0, 85.0], [80.0; 2], 1.0), [8.0, 8.0, 80.0, 80.0]);
    assert_eq!(solve([100.0, 100.0], [36.0; 2], 2.0), [48.0, 44.0, 36.0, 36.0]);
}
