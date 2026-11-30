//! Geometry for a transient dropdown in the Y-up Canvas root plane.

use crate::rect_layout::CanvasRect;
use me_base::Vec2;
use std::ops::Range;

const PADDING: f64 = 4.0;
pub const SCROLLBAR_WIDTH: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupPlacement { Below, Above }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropdownLayout {
    pub placement: PopupPlacement,
    pub popup: CanvasRect,
    pub viewport: CanvasRect,
    pub scrollbar: Option<CanvasRect>,
    pub item_height: f64,
    pub max_scroll: f64,
    count: usize,
    viewport_height: f64,
}

impl DropdownLayout {
    /// The caller supplies the effective count, visible limit and row height from the schema.
    pub fn solve(bounds: CanvasRect, host: CanvasRect, count: usize, max_visible: u32, item_height: f32) -> Option<Self> {
        let bounds = edges(bounds);
        let host = edges(host);
        let [left, bottom, right, top] = bounds;
        let [host_left, host_bottom, host_right, host_top] = host;
        if !bounds.into_iter().chain(host).all(f64::is_finite)
            || right <= left || top <= bottom || host_right <= host_left || host_top <= host_bottom
            || count == 0 || max_visible == 0 || !item_height.is_finite() || item_height <= 0.0 { return None; }

        let item_height = f64::from(item_height);
        let ideal = count.min(max_visible as usize) as f64 * item_height + 2.0 * PADDING;
        let below = (host_bottom - bottom).max(0.0);
        let above = (top - host_top).max(0.0);
        let placement = if below < ideal && above > below { PopupPlacement::Above } else { PopupPlacement::Below };
        let min_height = (item_height + 2.0 * PADDING).min(top - bottom);
        let height = below.max(above).max(min_height).min(ideal).min(top - bottom);
        let y = match placement { PopupPlacement::Below => host_bottom - height, PopupPlacement::Above => host_top };
        let y = y.clamp(bottom, (top - height).max(bottom));
        let width = (host_right - host_left).max(64.0).min(right - left);
        let x = host_left.clamp(left, (right - width).max(left));
        let popup = rect(x, y, (x + width).min(right), (y + height).min(top));

        let pad_x = PADDING.min(width * 0.5);
        let pad_y = PADDING.min(height * 0.5);
        let viewport_height = (height - 2.0 * pad_y).max(0.0);
        let max_scroll = (count as f64 * item_height - viewport_height).max(0.0);
        let scroll_width = if max_scroll > 0.0 { f64::from(SCROLLBAR_WIDTH).min(width - 2.0 * pad_x) } else { 0.0 };
        let inner_right = x + width - pad_x;
        let viewport = rect(x + pad_x, y + pad_y, inner_right - scroll_width, y + height - pad_y);
        let scrollbar = (scroll_width > 0.0 && viewport_height > 0.0)
            .then(|| rect(inner_right - scroll_width, y + pad_y, inner_right, y + height - pad_y));
        Some(Self { placement, popup, viewport, scrollbar, item_height, max_scroll, count, viewport_height })
    }

    pub fn clamp_scroll(self, offset: f64) -> f64 {
        if offset.is_nan() { 0.0 } else { offset.clamp(0.0, self.max_scroll) }
    }

    pub fn ensure_item_visible(self, offset: f64, index: usize) -> f64 {
        let offset = self.clamp_scroll(offset);
        if index >= self.count { return offset; }
        let height = self.viewport_height;
        let top = index as f64 * self.item_height;
        if top < offset { self.clamp_scroll(top) }
        else if top + self.item_height > offset + height { self.clamp_scroll(top + self.item_height - height) }
        else { offset }
    }

    pub fn visible_items(self, offset: f64) -> Range<usize> {
        let height = self.viewport_height;
        if height <= 0.0 || self.viewport.max[0] <= self.viewport.min[0] { return 0..0; }
        let offset = self.clamp_scroll(offset);
        let first = (offset / self.item_height).floor() as usize;
        let end = ((offset + height) / self.item_height).ceil() as usize;
        first.min(self.count)..end.min(self.count)
    }

    pub fn row(self, index: usize, offset: f64) -> CanvasRect {
        let top = f64::from(self.viewport.max[1]) - (index as f64 * self.item_height - self.clamp_scroll(offset));
        rect(self.viewport.min[0].into(), top - self.item_height, self.viewport.max[0].into(), top)
    }

    pub fn hit_item(self, point: Vec2, offset: f64) -> Option<usize> {
        if !self.viewport.contains(point) { return None; }
        let depth = f64::from(self.viewport.max[1]) - f64::from(point.y);
        let index = ((depth + self.clamp_scroll(offset)) / self.item_height).floor() as usize;
        (index < self.count).then_some(index)
    }

    pub fn scroll_thumb(self, offset: f64) -> Option<CanvasRect> {
        let track = self.scrollbar?;
        let [left, bottom, right, top] = edges(track);
        let height = top - bottom;
        let thumb_height = height * height / (self.count as f64 * self.item_height);
        let thumb_top = top - (height - thumb_height) * (self.clamp_scroll(offset) / self.max_scroll);
        Some(rect(left, thumb_top - thumb_height, right, thumb_top))
    }
}

fn edges(rect: CanvasRect) -> [f64; 4] {
    [rect.min[0].into(), rect.min[1].into(), rect.max[0].into(), rect.max[1].into()]
}

fn rect(left: f64, bottom: f64, right: f64, top: f64) -> CanvasRect {
    let to_f32 = |value: f64| value.clamp(-f64::from(f32::MAX), f64::from(f32::MAX)) as f32;
    CanvasRect { min: [to_f32(left), to_f32(bottom)], max: [to_f32(right), to_f32(top)] }
}
