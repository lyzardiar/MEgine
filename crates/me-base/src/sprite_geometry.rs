//! Shared nine-slice geometry. Coordinates use a top-left origin in both source and target.

use crate::AssetGuid;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

#[cfg(test)]
mod adaptive_tests;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SpriteDrawMode {
    #[default]
    Simple,
    Sliced,
    Tiled,
    Filled,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SpriteTileMode {
    #[default]
    Continuous,
    Adaptive,
}

pub const DEFAULT_ADAPTIVE_THRESHOLD: f32 = 0.5;

pub fn effective_adaptive_threshold(value: f32) -> f32 {
    if !value.is_finite() { DEFAULT_ADAPTIVE_THRESHOLD } else if value <= 0.0 { 0.0 } else { value.min(1.0) }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SpriteCenterMode {
    #[default]
    NoCenter,
    Stretch,
    Tile,
}

impl SpriteCenterMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::NoCenter => "No center",
            Self::Stretch => "Stretch",
            Self::Tile => "Tile",
        }
    }
}

const MAX_QUADS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteQuadRegion {
    /// Target edges [left, top, right, bottom] in local units.
    pub target: [f32; 4],
    /// Source edges in pixels; the endpoints can be reversed after flipping.
    pub source: [f32; 4],
    /// Ordered edges of the sampling region, in source pixels.
    pub sample: [f32; 4],
}

#[derive(Debug, Default)]
pub struct SpriteGeometry {
    pub quads: Vec<SpriteQuadRegion>,
    pub invalid_border: bool,
    pub tile_limit: bool,
    pub center_modes: [SpriteCenterMode; 2],
}

impl SpriteGeometry {
    /// `target_units_per_pixel` converts each source pixel into target units.
    /// The input is the complete sprite, before target clipping and pixel snapping.
    pub fn build(mode: SpriteDrawMode, target: [f32; 2], source: [u32; 2], border: [f32; 4], target_units_per_pixel: [f32; 2], flip: [bool; 2]) -> Self {
        Self::build_regions(mode, target, source, border, target_units_per_pixel.map(f64::from), flip, None, true, None)
    }

    /// Canvas slices can omit the center, tile only the remaining edges, and isolate
    /// each block's samples. World sprites retain their own filtering and tile policy.
    pub fn build_canvas(mode: SpriteDrawMode, target: [f32; 2], source: [u32; 2], border: [f32; 4], target_units_per_pixel: [f32; 2], fill_center: bool) -> Self {
        Self::build_regions(mode, target, source, border, target_units_per_pixel.map(f64::from), [false; 2], None, true, Some(fill_center))
    }

    pub fn build_adaptive(target: [f32; 2], source: [u32; 2], border: [f32; 4], pixels_per_unit: f32, flip: [bool; 2], threshold: f32) -> Self {
        let scale = 1.0 / f64::from(pixels_per_unit.max(1.0));
        Self::build_regions(SpriteDrawMode::Tiled, target, source, border, [scale; 2], flip, Some(f64::from(effective_adaptive_threshold(threshold))), true, None)
    }

    /// Inspect the same world partitions and tile cap without allocating quads.
    pub fn inspect_world(mode: SpriteDrawMode, target: [f32; 2], source: [u32; 2], border: [f32; 4], pixels_per_unit: f32, adaptive_threshold: Option<f32>) -> Self {
        let threshold = adaptive_threshold.filter(|_| mode == SpriteDrawMode::Tiled).map(|value| f64::from(effective_adaptive_threshold(value)));
        let pixels_per_unit = pixels_per_unit.max(1.0);
        let scale = if threshold.is_some() { 1.0 / f64::from(pixels_per_unit) } else { f64::from(1.0 / pixels_per_unit) };
        Self::build_regions(mode, target, source, border, [scale; 2], [false; 2], threshold, false, None)
    }

    fn build_regions(mode: SpriteDrawMode, target: [f32; 2], source: [u32; 2], border: [f32; 4], scale: [f64; 2], flip: [bool; 2], threshold: Option<f64>, emit_quads: bool, canvas_fill: Option<bool>) -> Self {
        if source.contains(&0) || target.into_iter().any(|v| !v.is_finite() || v <= 0.0) || scale.into_iter().any(|v| !v.is_finite() || v <= 0.0) {
            return Self::default();
        }
        let [width, height] = source.map(f64::from);
        let [left, bottom, right, top] = if matches!(mode, SpriteDrawMode::Simple | SpriteDrawMode::Filled) { [0.0; 4] } else { border.map(f64::from) };
        let invalid_border = [left, bottom, right, top].iter().any(|v| !v.is_finite() || *v < 0.0)
            || left + right > width || top + bottom > height;
        let [left, bottom, right, top] = if invalid_border { [0.0; 4] } else { [left, bottom, right, top] };
        let [w, h] = target.map(f64::from);
        let [sx, sy] = scale;
        let horizontal = Axis::new(width, w, [left, right], sx);
        let vertical = Axis::new(height, h, [top, bottom], sy);
        let tiled = mode == SpriteDrawMode::Tiled;
        // A borderless Sliced image is a Simple image. Borderless Tiled still
        // honors Fill Center. Count only tiles that can actually be emitted.
        let fill_center = canvas_fill.unwrap_or(true) || !matches!(mode, SpriteDrawMode::Sliced | SpriteDrawMode::Tiled)
            || (mode == SpriteDrawMode::Sliced && [left, bottom, right, top] == [0.0; 4]);
        let x_borders = horizontal.border_count();
        let y_borders = vertical.border_count();
        let tile_x = tiled && (fill_center || y_borders > 0) && horizontal.should_tile(threshold);
        let tile_y = tiled && (fill_center || x_borders > 0) && vertical.should_tile(threshold);
        let cols = horizontal.segment_count(tile_x);
        let rows = vertical.segment_count(tile_y);
        let center_modes = [horizontal.center_mode(tile_x), vertical.center_mode(tile_y)];
        if threshold.is_some() && (cols == Some(0) || rows == Some(0)) {
            return Self { invalid_border, center_modes, ..Self::default() };
        }
        let tile_limit = tiled && cols.zip(rows)
            .is_none_or(|(cols, rows)| {
                // Each counted axis is bounded by MAX_QUADS + 2.
                let count = if fill_center { cols * rows } else { cols * y_borders + x_borders * (rows - y_borders) };
                count > MAX_QUADS
            });
        if tile_limit && threshold.is_some() {
            let mut sliced = Self::build_regions(SpriteDrawMode::Sliced, target, source, border, scale.map(|s| f64::from(s as f32)), flip, None, emit_quads, canvas_fill);
            sliced.tile_limit = true;
            return sliced;
        }
        let center_modes = if tile_limit { [horizontal.center_mode(false), vertical.center_mode(false)] } else { center_modes };
        if !emit_quads { return Self { invalid_border, tile_limit, center_modes, ..Self::default() }; }
        let isolate = (tiled && !tile_limit) || canvas_fill.is_some();
        let cols = horizontal.segments(tile_x && !tile_limit, flip[0], threshold.is_some() && !tile_limit);
        let rows = vertical.segments(tile_y && !tile_limit, flip[1], threshold.is_some() && !tile_limit);
        let whole = [0.0, 0.0, width as f32, height as f32];
        let border_cols: Vec<_> = if fill_center { Vec::new() } else { cols.iter().copied().filter(|col| !col.center).collect() };
        let count = if fill_center { cols.len() * rows.len() } else { cols.len() * y_borders + border_cols.len() * (rows.len() - y_borders) };
        let mut quads = Vec::with_capacity(count);
        for row in rows {
            let columns = if row.center && !fill_center { &border_cols } else { &cols };
            for col in columns {
                let target = [col.target[0], row.target[0], col.target[1], row.target[1]];
                if target[0] >= target[2] || target[1] >= target[3] { continue; }
                quads.push(SpriteQuadRegion {
                    target,
                    source: [col.source[0], row.source[0], col.source[1], row.source[1]],
                    sample: if isolate { [col.sample[0], row.sample[0], col.sample[1], row.sample[1]] } else { whole },
                });
            }
        }
        Self { quads, invalid_border, tile_limit, center_modes }
    }
}

struct Axis {
    target: [f64; 4],
    source: [f64; 4],
    scale: f64,
}

#[derive(Clone, Copy)]
struct Segment {
    center: bool,
    target: [f32; 2],
    source: [f32; 2],
    sample: [f32; 2],
}

impl Axis {
    fn new(source_size: f64, target_size: f64, [first, last]: [f64; 2], scale: f64) -> Self {
        let border_span = (first + last) * scale;
        let a = first * scale;
        let b = target_size - last * scale;
        let (a, b) = if border_span > target_size {
            let split = first * scale * (target_size / border_span);
            (split, split)
        } else { (a, b.max(a)) };
        Self { source: [0.0, first, source_size - last, source_size], target: [0.0, a, b, target_size], scale }
    }

    fn has_area(&self, zone: usize) -> bool {
        self.target[zone] < self.target[zone + 1] && self.source[zone] < self.source[zone + 1]
    }

    fn center_tiles(&self) -> Option<usize> {
        if !self.has_area(1) { return Some(0); }
        let span = (self.target[2] - self.target[1]) / ((self.source[2] - self.source[1]) * self.scale);
        let whole = span.round();
        // The authored target and pixel scale arrive as f32. Preserve whole periods
        // that differ from an integer only by the input's representable precision.
        let count = if whole >= 1.0 && (span - whole).abs() <= span * f64::from(f32::EPSILON) { whole } else { span.ceil() };
        (count <= MAX_QUADS as f64).then_some(count as usize)
    }

    fn should_tile(&self, threshold: Option<f64>) -> bool {
        threshold.is_none_or(|threshold| {
            let center = self.target[3] - self.source[1] * self.scale - (self.source[3] - self.source[2]) * self.scale;
            let period = (self.source[2] - self.source[1]) * self.scale;
            self.has_area(1) && center >= period * (1.0 + threshold)
        })
    }

    fn center_mode(&self, tiled: bool) -> SpriteCenterMode {
        if !self.has_area(1) { SpriteCenterMode::NoCenter } else if tiled { SpriteCenterMode::Tile } else { SpriteCenterMode::Stretch }
    }

    fn border_count(&self) -> usize { usize::from(self.has_area(0)) + usize::from(self.has_area(2)) }

    fn segment_count(&self, tiled: bool) -> Option<usize> {
        let center = if tiled { self.center_tiles()? } else { usize::from(self.has_area(1)) };
        Some(self.border_count() + center)
    }

    fn segments(&self, tiled: bool, flip: bool, precise: bool) -> Vec<Segment> {
        let mut segments = Vec::new();
        let target_edges = |target: [f64; 2]| {
            if flip && precise { [(self.target[3] - target[1]) as f32, (self.target[3] - target[0]) as f32] }
            else { target.map(|v| v as f32) }
        };
        for zone in 0..3 {
            if !self.has_area(zone) { continue; }
            let source = [self.source[zone], self.source[zone + 1]];
            let target = [self.target[zone], self.target[zone + 1]];
            if tiled && zone == 1 {
                let period = (source[1] - source[0]) * self.scale;
                let count = self.center_tiles().expect("tiled axis was bounded before expansion");
                for i in 0..count {
                    let start = target[0] + period * i as f64;
                    let end = if i + 1 == count { target[1] } else { target[0] + period * (i + 1) as f64 };
                    let end_source = (source[0] + (end - start) / self.scale).min(source[1]);
                    segments.push(Segment { center: true, target: target_edges([start, end]), source: [source[0] as f32, end_source as f32], sample: source.map(|v| v as f32) });
                }
            } else {
                let source = source.map(|v| v as f32);
                segments.push(Segment { center: zone == 1, target: target_edges(target), source, sample: source });
            }
        }
        if flip {
            segments.reverse();
            let end = self.target[3] as f32;
            for segment in &mut segments {
                if !precise { segment.target = [end - segment.target[1], end - segment.target[0]]; }
                segment.source.reverse();
            }
        }
        segments
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpriteGeometryIssue {
    InvalidBorder,
    InvalidSize,
    TileLimit,
}

pub fn warn_sprite_geometry(guid: Option<AssetGuid>, path: &str, slice_id: u32, issue: SpriteGeometryIssue) {
    type Warning = (Option<AssetGuid>, String, u32, SpriteGeometryIssue);
    static WARNED: OnceLock<Mutex<HashSet<Warning>>> = OnceLock::new();
    let is_new = WARNED.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner()).insert((guid, path.to_owned(), slice_id, issue));
    if !is_new { return; }
    let message = match issue {
        SpriteGeometryIssue::InvalidBorder => "Invalid sprite border; using zero border",
        SpriteGeometryIssue::InvalidSize => "Invalid sprite size; using natural size",
        SpriteGeometryIssue::TileLimit => "Tiled sprite exceeds 4096 quads; using Sliced",
    };
    tracing::warn!(?guid, path, slice_id, "{message}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiled_tail_mirrors_both_axes_and_keeps_full_texture_bounds() {
        let make = |flip| SpriteGeometry::build(SpriteDrawMode::Tiled, [31.0, 21.0], [16, 12], [2.0, 3.0, 4.0, 1.0], [1.0; 2], flip).quads;
        let quads = make([false; 2]);
        assert_eq!(quads.len(), 25);
        let tail = quads[18];
        assert_eq!(tail.target, [22.0, 17.0, 27.0, 18.0]);
        assert_eq!(tail.source, [2.0, 1.0, 7.0, 2.0]);
        assert_eq!(tail.sample, [2.0, 1.0, 12.0, 9.0]);
        let mirrored = make([true; 2]);
        assert_eq!(mirrored[6].target, [4.0, 3.0, 9.0, 4.0]);
        assert_eq!(mirrored[6].source, [7.0, 2.0, 2.0, 1.0]);
        assert_eq!(mirrored[6].sample, tail.sample);
    }

    #[test]
    fn squeezed_borders_and_zero_source_centers_skip_empty_blocks() {
        let squeeze = SpriteGeometry::build(SpriteDrawMode::Sliced, [3.0, 2.0], [16, 12], [2.0, 3.0, 4.0, 1.0], [1.0; 2], [false; 2]);
        assert_eq!(squeeze.quads.len(), 4);
        assert_eq!(squeeze.quads[0].target, [0.0, 0.0, 1.0, 0.5]);
        assert_eq!(squeeze.quads[3].target, [1.0, 0.5, 3.0, 2.0]);
        let zero_center = SpriteGeometry::build(SpriteDrawMode::Tiled, [20.0; 2], [2; 2], [1.0; 4], [1.0; 2], [false; 2]);
        assert_eq!(zero_center.quads.len(), 4);
        assert_eq!(zero_center.quads[3].target, [19.0, 19.0, 20.0, 20.0]);
    }

    #[test]
    fn tiling_is_bounded_and_invalid_borders_fall_back_to_zero() {
        let large = SpriteGeometry::build(SpriteDrawMode::Tiled, [100.0; 2], [1, 1], [0.0; 4], [1.0; 2], [false; 2]);
        assert_eq!(large.quads.len(), 1);
        assert!(large.tile_limit);
        let exact = SpriteGeometry::build(SpriteDrawMode::Tiled, [64.0; 2], [1, 1], [0.0; 4], [1.0; 2], [false; 2]);
        assert_eq!(exact.quads.len(), 4096);
        assert!(!exact.tile_limit);
        let invalid = SpriteGeometry::build(SpriteDrawMode::Sliced, [3.0, 2.0], [2, 2], [f32::NAN, 0.0, 3.0, 0.0], [1.0; 2], [false; 2]);
        assert!(invalid.invalid_border);
        assert_eq!(invalid.quads[0].source, [0.0, 0.0, 2.0, 2.0]);
    }
}
