//! Closed-form geometry for fixed-height Canvas virtual lists.

use crate::rect_layout::{CanvasRect, ScrollMovement};
use std::ops::Range;

pub const MAX_VIRTUAL_LIST_ITEMS: usize = 100_000;
pub const MIN_ROW_HEIGHT: f32 = 1.0;
pub const DEFAULT_ROW_HEIGHT: f32 = 48.0;
pub const MAX_VIRTUAL_METRIC: f32 = 16_384.0;
pub const DEFAULT_OVERSCAN_ROWS: u32 = 1;
pub const MAX_OVERSCAN_ROWS: u32 = 16;
pub const DEFAULT_MAX_POOL_EXTRA: u32 = 4;
pub const MAX_POOL_EXTRA_LIMIT: u32 = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VirtualListPadding {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VirtualListMetrics {
    item_count: usize,
    row_height: f32,
    row_spacing: f32,
    padding: VirtualListPadding,
    overscan_rows: usize,
    max_pool_extra: usize,
}

impl VirtualListMetrics {
    pub fn new(item_count: usize, row_height: f32, row_spacing: f32, padding: VirtualListPadding, overscan_rows: u32, max_pool_extra: u32) -> Self {
        let sanitize = |value| finite_f32(input(value, 0.0).clamp(0.0, f64::from(MAX_VIRTUAL_METRIC)));
        Self {
            item_count: item_count.min(MAX_VIRTUAL_LIST_ITEMS),
            row_height: finite_f32(input(row_height, DEFAULT_ROW_HEIGHT).clamp(f64::from(MIN_ROW_HEIGHT), f64::from(MAX_VIRTUAL_METRIC))),
            row_spacing: sanitize(row_spacing),
            padding: VirtualListPadding { left: sanitize(padding.left), right: sanitize(padding.right), top: sanitize(padding.top), bottom: sanitize(padding.bottom) },
            overscan_rows: overscan_rows.min(MAX_OVERSCAN_ROWS) as usize,
            max_pool_extra: max_pool_extra.min(MAX_POOL_EXTRA_LIMIT) as usize,
        }
    }

    pub fn content_height(self) -> f32 {
        finite_f32(self.content_height_f64())
    }

    pub fn max_scroll(self, viewport_height: f32) -> f32 {
        finite_f32(self.overflow(viewport_height))
    }

    /// Pass `None` on the first frame or when the authored normalized position changes.
    pub fn clamp_scroll_offset(self, viewport_height: f32, previous_scroll_y: Option<f32>, authored_normalized_y: f32, movement: ScrollMovement) -> f32 {
        let overflow = self.overflow(viewport_height);
        let offset = previous_scroll_y.filter(|offset| offset.is_finite()).map_or_else(
            || (1.0 - input(authored_normalized_y, 1.0)) * overflow,
            f64::from,
        );
        finite_f32(match movement {
            ScrollMovement::Clamped | ScrollMovement::Elastic => offset.clamp(0.0, overflow),
            ScrollMovement::Unrestricted => offset,
        })
    }

    pub fn normalized_vertical(self, viewport_height: f32, scroll_y: f32, movement: ScrollMovement) -> f32 {
        let overflow = self.overflow(viewport_height);
        if overflow == 0.0 { return 1.0; }
        let offset = input(scroll_y, 0.0);
        match movement {
            ScrollMovement::Clamped if offset >= f64::from(finite_f32(overflow)) => 0.0,
            ScrollMovement::Clamped => finite_f32((1.0 - offset / overflow).clamp(0.0, 1.0)),
            ScrollMovement::Elastic | ScrollMovement::Unrestricted => finite_f32(1.0 - offset / overflow),
        }
    }

    pub fn row_top_offset(self, index: usize) -> Option<f32> {
        (index < self.item_count).then(|| finite_f32(self.row_depth(index as f64)))
    }

    pub fn row_rect(self, content_local: CanvasRect, index: usize) -> Option<CanvasRect> {
        if index >= self.item_count { return None; }
        let x_min = input(content_local.min[0], 0.0) + f64::from(self.padding.left);
        let x_max = input(content_local.max[0], 0.0) - f64::from(self.padding.right);
        let content_top = input(content_local.max[1], 0.0);
        let depth = self.row_depth(index as f64);
        Some(CanvasRect {
            min: [finite_f32(x_min), finite_f32(content_top - (depth + f64::from(self.row_height)))],
            max: [finite_f32(x_max), finite_f32(content_top - depth)],
        })
    }

    pub fn visible_range(self, viewport_height: f32, scroll_y: f32) -> Range<usize> {
        self.window(viewport_height, scroll_y, 0)
    }

    pub fn overscan_range(self, viewport_height: f32, scroll_y: f32) -> Range<usize> {
        self.window(viewport_height, scroll_y, self.overscan_rows)
    }

    /// Return the nearest clamped offset that shows the full row, or keeps a tall row
    /// filling the viewport when the full row cannot fit.
    pub fn ensure_row_visible(self, viewport_height: f32, scroll_y: f32, index: usize) -> f32 {
        let height = input(viewport_height, 0.0).max(0.0);
        let overflow = self.overflow(viewport_height);
        let offset = input(scroll_y, 0.0).clamp(0.0, overflow);
        if index >= self.item_count || height == 0.0 { return finite_f32(offset); }
        let top = self.row_depth(index as f64);
        let bottom_aligned = top + f64::from(self.row_height) - height;
        finite_f32(offset.clamp(top.min(bottom_aligned), top.max(bottom_aligned)).clamp(0.0, overflow))
    }

    pub fn max_active_rows_bound(self, viewport_height: f32) -> usize {
        let height = input(viewport_height, 0.0);
        if height <= 0.0 { return 0; }
        let visible_bound = (height / self.stride()).ceil() + 1.0;
        (visible_bound + (2 * self.overscan_rows) as f64).min(self.item_count as f64) as usize
    }

    pub fn max_total_instances_bound(self, viewport_height: f32) -> usize {
        self.max_active_rows_bound(viewport_height) + self.max_pool_extra
    }

    fn stride(self) -> f64 {
        f64::from(self.row_height) + f64::from(self.row_spacing)
    }

    fn row_depth(self, index: f64) -> f64 {
        f64::from(self.padding.top) + index * self.stride()
    }

    fn content_height_f64(self) -> f64 {
        if self.item_count == 0 { return 0.0; }
        self.row_depth((self.item_count - 1) as f64) + f64::from(self.row_height) + f64::from(self.padding.bottom)
    }

    fn overflow(self, viewport_height: f32) -> f64 {
        (self.content_height_f64() - input(viewport_height, 0.0).max(0.0)).max(0.0)
    }

    fn window(self, viewport_height: f32, scroll_y: f32, extra: usize) -> Range<usize> {
        let height = input(viewport_height, 0.0);
        if self.item_count == 0 || height <= 0.0 { return 0..0; }
        let scroll = input(scroll_y, 0.0);
        let top = f64::from(self.padding.top);
        let stride = self.stride();
        let count = self.item_count as f64;
        let limit = (self.overscan_rows + 1) as f64;
        let first = ((scroll - top - f64::from(self.row_height)) / stride).clamp(-limit, count + limit).floor() + 1.0;
        let bottom = scroll + height;
        let mut end = ((bottom - top) / stride).clamp(-limit, count + limit).ceil();
        // Preserve a positive overlap when adding a tiny height or offset rounds to the row top.
        let remainder = if scroll.abs() >= height { (scroll - bottom) + height } else { (height - bottom) + scroll };
        if end < count && (bottom - self.row_depth(end)) + remainder > 0.0 { end += 1.0; }
        let first = (first - extra as f64).clamp(0.0, count) as usize;
        let end = (end + extra as f64).clamp(0.0, count) as usize;
        if first < end { first..end } else { 0..0 }
    }
}

fn input(value: f32, fallback: f32) -> f64 {
    f64::from(if value.is_finite() { value } else { fallback })
}

fn finite_f32(value: f64) -> f32 {
    let limit = f64::from(f32::MAX);
    let value = value.clamp(-limit, limit) as f32;
    if value == 0.0 { 0.0 } else { value }
}
