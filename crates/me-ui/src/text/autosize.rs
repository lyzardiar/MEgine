//! Auto Size measures the whole shaped paragraph before clipping and ellipsis.
use super::{CachedLayout, CanvasTextStyle, TextEngine, TextRun, line_width};
use crate::ParsedRichText;
use std::{collections::HashMap, sync::{Arc, Weak}};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    maximum_layout: usize,
    dimensions: [u32; 2],
    bounds: [u32; 2],
    scale: u32,
}

// The maximum layout already keys the resolved font stack and epoch, text, wrap,
// rich runs, line height and inline sprite dimensions. A weak handle prevents address reuse.
#[derive(Default)]
pub(super) struct SizeCache(HashMap<Key, (Weak<CachedLayout>, f32)>);

impl TextEngine {
    /// Return a base size in logical Canvas units. Fixed rich-text size tags and
    /// pixel spacing keep their authored values. Overflow still applies at minimum.
    pub fn fit_canvas_font_size(&mut self, parsed: Option<&ParsedRichText>, run: TextRun<'_>,
        style: CanvasTextStyle<'_>, bounds: [f32; 2], scale: f32, explicit_visible: bool,
    ) -> f32 {
        let [min, max] = bounds;
        if !min.is_finite() || min <= 0.0 { return 1.0; }
        let width = line_width(run);
        let height = run.rect.height;
        if !max.is_finite() || max <= min || !scale.is_finite() || scale <= 0.0 || !(max * scale).is_finite()
            || !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 { return min; }
        if run.text.is_empty() { return max; }

        let shape = |engine: &mut Self, size| {
            let run = TextRun { font_size: size * scale, ..run };
            if let Some(parsed) = parsed {
                engine.shape_canvas_rich_text_mode(parsed, run, style, explicit_visible)
            } else {
                engine.shape_canvas_text(run.text, run.font_size, run.font, style, Some(width), false)
            }
        };
        let fits = |layout: &CachedLayout| layout.metrics.width <= width && layout.metrics.height <= height;
        let maximum = shape(self, max);
        if fits(&maximum) { return max; }
        let key = Key { maximum_layout: Arc::as_ptr(&maximum) as usize, dimensions: [width.to_bits(), height.to_bits()],
            bounds: bounds.map(f32::to_bits), scale: scale.to_bits() };
        if let Some((weak, size)) = self.auto_size_cache.0.get(&key)
            && weak.strong_count() > 0
        {
            return *size;
        }

        // Quarter-unit steps from the exact lower bound, with the exact upper
        // bound already checked. At most eleven probes for a 1..512 Canvas range.
        let mut low = 0u32;
        let mut high = ((max - min) * 4.0).ceil() as u32;
        while high - low > 1 {
            let mid = low + (high - low) / 2;
            if fits(&shape(self, min + mid as f32 * 0.25)) { low = mid; } else { high = mid; }
        }
        let size = min + low as f32 * 0.25;
        if self.auto_size_cache.0.len() >= 256 {
            self.auto_size_cache.0.retain(|_, (weak, _)| weak.strong_count() > 0);
            if self.auto_size_cache.0.len() >= 256 {
                self.auto_size_cache.0.clear();
            }
        }
        self.auto_size_cache.0.insert(key, (Arc::downgrade(&maximum), size));
        size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CanvasTextLayout, FontKind, TextAlign, UiRect, parse_rich_text};

    fn run(text: &str) -> TextRun<'_> {
        TextRun { text, font_size: 24.0, font: FontKind::Sans, color: [1.0; 4], align: TextAlign::Left,
            rect: UiRect { width: 260.0, height: 33.0, ..Default::default() }, clip: [0.0; 4], ellipsis: false }
    }

    #[test]
    fn auto_size_measures_full_runs_before_overflow_and_reuses_the_search() {
        let mut engine = TextEngine::new();
        let style: CanvasTextStyle<'_> = CanvasTextLayout { wrap: false, pixel_perfect: false,
            line_height_scale: 1.25, vertical: Default::default() }.into();
        let parsed = parse_rich_text("<b><i><cspace=2px>Canvas</cspace></i></b>");
        let run = run(parsed.text());
        let bounds = [5.0, 512.0];
        let size = engine.fit_canvas_font_size(Some(&parsed), run, style, bounds, 1.0, true);
        let [hits, shapes] = engine.canvas_layout_counts();
        assert!(shapes <= 12 && size > bounds[0] && size < bounds[1]);
        assert_eq!(engine.fit_canvas_font_size(Some(&parsed), run, style, bounds, 1.0, true), size);
        assert_eq!(engine.canvas_layout_counts(), [hits + 1, shapes]);
        for (size, expected) in [(size, true), (size + 0.25, false)] {
            let full = engine.shape_canvas_rich_text_mode(&parsed, TextRun { font_size: size, ..run }, style, true).metrics();
            assert_eq!(full.width <= run.rect.width && full.height <= run.rect.height, expected);
        }
        let mut narrow = run;
        narrow.rect.width = 1.0;
        assert_eq!(engine.fit_canvas_font_size(Some(&parsed), narrow, style, bounds, 1.0, true), 5.0);
        narrow.rect.height = 0.0;
        assert_eq!(engine.fit_canvas_font_size(None, narrow, style, [8.5, 30.0], 1.0, false), 8.5);
        assert_eq!(engine.fit_canvas_font_size(None, run, style, [8.5, 12.75], 1.0, false), 12.75);
        assert!(engine.fit_canvas_font_size(None, run, style, bounds, 2.0, false) < size);
    }
}
