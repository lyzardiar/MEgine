//! Shared nine-slice geometry. Coordinates use a top-left origin in both source and target.

use crate::AssetGuid;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SpriteDrawMode {
    #[default]
    Simple,
    Sliced,
    Tiled,
}

pub const MAX_SPRITE_QUADS: usize = 4096;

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
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SpriteGeometryDiagnostics {
    pub zero_border: bool,
    pub tile_limit: bool,
}

struct RegionPlan {
    horizontal: Axis,
    vertical: Axis,
    source_size: [f64; 2],
    invalid_border: bool,
    diagnostics: SpriteGeometryDiagnostics,
}

impl SpriteGeometry {
    /// Inspect the draw decision without expanding its quads.
    pub fn diagnostics(mode: SpriteDrawMode, target: [f32; 2], source: [u32; 2], border: [f32; 4], units: [f32; 2]) -> SpriteGeometryDiagnostics {
        RegionPlan::new(mode, target, source, border, units).map_or_else(SpriteGeometryDiagnostics::default, |plan| plan.diagnostics)
    }

    /// `target_units_per_pixel` converts each source pixel into target units.
    /// The input is the complete sprite, before target clipping and pixel snapping.
    pub fn build(mode: SpriteDrawMode, target: [f32; 2], source: [u32; 2], border: [f32; 4], target_units_per_pixel: [f32; 2], flip: [bool; 2]) -> Self {
        let Some(plan) = RegionPlan::new(mode, target, source, border, target_units_per_pixel) else { return Self::default() };
        let tile_limit = plan.diagnostics.tile_limit;
        let tiled = mode == SpriteDrawMode::Tiled && !tile_limit;
        let cols = plan.horizontal.segments(tiled, flip[0]);
        let rows = plan.vertical.segments(tiled, flip[1]);
        let [width, height] = plan.source_size;
        let whole = [0.0, 0.0, width as f32, height as f32];
        let mut quads = Vec::with_capacity(cols.len() * rows.len());
        for row in rows {
            for col in &cols {
                let target = [col.target[0], row.target[0], col.target[1], row.target[1]];
                if target[0] >= target[2] || target[1] >= target[3] { continue; }
                quads.push(SpriteQuadRegion {
                    target,
                    source: [col.source[0], row.source[0], col.source[1], row.source[1]],
                    sample: if tiled { [col.sample[0], row.sample[0], col.sample[1], row.sample[1]] } else { whole },
                });
            }
        }
        Self { quads, invalid_border: plan.invalid_border, tile_limit }
    }
}

impl RegionPlan {
    fn new(mode: SpriteDrawMode, target: [f32; 2], source: [u32; 2], border: [f32; 4], units: [f32; 2]) -> Option<Self> {
        if source.contains(&0) || target.into_iter().chain(units).any(|v| !v.is_finite() || v <= 0.0) {
            return None;
        }
        let [width, height] = source.map(f64::from);
        let [left, bottom, right, top] = if mode == SpriteDrawMode::Simple { [0.0; 4] } else { border.map(f64::from) };
        let invalid_border = [left, bottom, right, top].iter().any(|v| !v.is_finite() || *v < 0.0)
            || left + right > width || top + bottom > height;
        let [left, bottom, right, top] = if invalid_border { [0.0; 4] } else { [left, bottom, right, top] };
        let [w, h] = target.map(f64::from);
        let [sx, sy] = units.map(f64::from);
        let horizontal = Axis::new(width, w, [left, right], sx);
        let vertical = Axis::new(height, h, [top, bottom], sy);
        let tiled = mode == SpriteDrawMode::Tiled;
        let tile_limit = tiled && horizontal.segment_count().zip(vertical.segment_count())
            .and_then(|(cols, rows)| cols.checked_mul(rows)).is_none_or(|count| count > MAX_SPRITE_QUADS);
        let diagnostics = SpriteGeometryDiagnostics { zero_border: [left, bottom, right, top] == [0.0; 4], tile_limit };
        Some(Self { horizontal, vertical, source_size: [width, height], invalid_border, diagnostics })
    }
}

struct Axis {
    target: [f64; 4],
    source: [f64; 4],
    scale: f64,
}

struct Segment {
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
        (count <= MAX_SPRITE_QUADS as f64).then_some(count as usize)
    }

    fn segment_count(&self) -> Option<usize> {
        Some(usize::from(self.has_area(0)) + self.center_tiles()? + usize::from(self.has_area(2)))
    }

    fn segments(&self, tiled: bool, flip: bool) -> Vec<Segment> {
        let mut segments = Vec::new();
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
                    segments.push(Segment { target: [start as f32, end as f32], source: [source[0] as f32, end_source as f32], sample: source.map(|v| v as f32) });
                }
            } else {
                let source = source.map(|v| v as f32);
                segments.push(Segment { target: target.map(|v| v as f32), source, sample: source });
            }
        }
        if flip {
            segments.reverse();
            let end = self.target[3] as f32;
            for segment in &mut segments {
                segment.target = [end - segment.target[1], end - segment.target[0]];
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
