use super::{Ready, UiPaintBand, pk, with_alpha};
use std::cell::RefCell;

pub(super) struct TimelineStack {
    span_ms: f32,
    passes: Box<[(f32, [f32; 4])]>,
    projection: RefCell<StackProjection>,
}

#[derive(Default)]
struct StackProjection {
    heights: Option<[u32; 2]>,
    bands: Vec<UiPaintBand>,
}

impl TimelineStack {
    pub(super) fn new(ready: &Ready) -> Option<Self> {
        let span_ms = ready.span_ms.filter(|&span| span > 0.0)? as f32;
        let timed_ms = |&ms: &f64| ms > 0.0 && ms.is_finite();
        let pass_sum = ready.sum_ms.filter(timed_ms).unwrap_or_else(|| ready.passes.iter().filter_map(|pass| pass.ms.filter(timed_ms)).sum());
        if !timed_ms(&pass_sum) { return None; }
        let passes = ready.passes.iter().filter_map(|pass| Some(((pass.ms.filter(timed_ms)? / pass_sum) as f32, pass.tint))).collect::<Box<[_]>>();
        if passes.is_empty() { return None; }
        Some(Self { span_ms, passes, projection: RefCell::default() })
    }

    pub(super) fn append_bands(&self, bands: &mut Vec<UiPaintBand>, lane_h: f32, plot_h: f32, scale: f32) -> f32 {
        let total_bar_h = (plot_h * self.span_ms / scale).clamp(1.0, plot_h);
        let top = (lane_h - total_bar_h).max(0.0);
        let heights = Some([lane_h.to_bits(), total_bar_h.to_bits()]);
        // Keep only the latest projection. A changed peak can reuse the pass fractions and band storage.
        let mut projection = self.projection.borrow_mut();
        if projection.heights != heights {
            projection.bands.clear();
            let mut bottom = lane_h;
            for &(fraction, tint) in &self.passes {
                let size = total_bar_h * fraction;
                stack_band(&mut projection.bands, bottom - size, bottom, tint);
                bottom -= size;
            }
            projection.heights = heights;
        }
        bands.extend_from_slice(&projection.bands);
        if total_bar_h > 1.5 { bands.push(UiPaintBand { top, bottom: top + 1.0, color: with_alpha(pk::WHITE, 0.25) }); }
        top
    }
}

pub(super) fn stack_band(bands: &mut Vec<UiPaintBand>, top: f32, bottom: f32, color: [f32; 4]) {
    if bottom <= top || !top.is_finite() || !bottom.is_finite() { return; }
    if let Some(last) = bands.last_mut() && last.top == bottom && last.color == color {
        last.top = top;
    } else {
        bands.push(UiPaintBand { top, bottom, color });
    }
}
