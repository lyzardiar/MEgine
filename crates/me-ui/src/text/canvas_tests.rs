use super::*;
use me_gpu::GpuDeviceConfig;

const CANVAS: CanvasTextLayout = CanvasTextLayout { line_height_scale: 1.25, vertical: TextAlignV::Top, wrap: true, pixel_perfect: true };
const SHORT_STORY: &str = "Short note";
const LONG_STORY: &str = "Calm waves roll past quiet shores as ocean winds chase white clouds.";

#[test]
fn empty_canvas_text_has_zero_metrics() {
    let mut engine = TextEngine::new();
    for width in [None, Some(140.0)] {
        let m = engine.measure_canvas_text("", 16.0, CANVAS, width);
        assert_eq!((m.width, m.height, m.line_count, m.line_height, m.glyph_count), (0.0, 0.0, 0, 0.0, 0));
    }
    assert!(engine.layout_cache.is_empty());
}

#[test]
fn canvas_natural_size_counts_explicit_and_trailing_lines() {
    let mut engine = TextEngine::new();
    let first = engine.measure_canvas_text("Canvas layout", 16.0, CANVAS, None);
    let second = engine.measure_canvas_text("第二行", 16.0, CANVAS, None);
    let text = "Canvas layout\n\n第二行\n";
    let natural = engine.measure_canvas_text(text, 16.0, CANVAS, None);
    assert_eq!(natural.width, first.width.max(second.width));
    assert_eq!(natural.glyph_count, first.glyph_count + second.glyph_count);
    assert_eq!((natural.line_count, natural.line_height, natural.height), (4, 20.0, 80.0));
    let no_wrap = CanvasTextLayout { wrap: false, vertical: TextAlignV::Bottom, pixel_perfect: false, ..CANVAS };
    let bounded = engine.measure_canvas_text(text, 16.0, no_wrap, Some(24.0));
    assert_eq!((bounded.width, bounded.height, bounded.line_count), (natural.width, natural.height, natural.line_count));
    assert_eq!(engine.layout_cache.len(), 3);
    assert!(engine.measure_canvas_text(text, 16.0, CANVAS, Some(24.0)).line_count > natural.line_count);
}

#[test]
fn canvas_plain_line_height_floor_is_shared_with_drawing() {
    let mut engine = TextEngine::new();
    let canvas = CanvasTextLayout { line_height_scale: 0.25, ..CANVAS };
    let measured = engine.measure_canvas_text("one\ntwo", 16.0, canvas, Some(140.0));
    let shaped = engine.shape_canvas_cached("one\ntwo", 16.0, FontKind::Sans, canvas, Some(140.0), false);
    assert_eq!((measured.line_height, measured.height), (18.0, 36.0));
    assert_eq!(shaped.metrics.line_height, measured.line_height);
    assert_eq!(engine.layout_cache.len(), 1);
}

#[test]
fn canvas_fixture_measures_and_draws_one_two_and_four_cached_lines() {
    let mut engine = TextEngine::new();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut atlas = GlyphAtlas::new(&gpu, 256);
    assert_eq!(engine.measure_canvas_text(LONG_STORY, 16.0, CANVAS, None).line_count, 1);
    for (text, width, lines) in [(SHORT_STORY, 260.0, 1), (LONG_STORY, 260.0, 2), (LONG_STORY, 140.0, 4)] {
        let measured = engine.measure_canvas_text(text, 16.0, CANVAS, Some(width));
        assert_eq!((measured.line_count, measured.line_height, measured.height), (lines, 20.0, lines as f32 * 20.0), "width {width}");
        assert!(measured.width > 0.0 && measured.width <= width);
        let cache_len = engine.layout_cache.len();
        let cached = engine.shape_canvas_cached(text, 16.0, FontKind::Sans, CANVAS, Some(width), false);
        let rect = UiRect { x: 0.0, y: 0.0, width, height: measured.height };
        let run = TextRun { text, font_size: 16.0, font: FontKind::Sans, color: [1.0; 4], rect, clip: [0.0, 0.0, width, rect.height], align: TextAlign::Left, ellipsis: false };
        let mut quads = Vec::new();
        engine.emit_canvas_text(&gpu, &mut atlas, run, CANVAS, &mut quads);
        let drawn_rows: std::collections::BTreeSet<_> = quads.iter().map(|quad| (quad.bounds[1] / 20.0).floor() as i32).collect();
        assert_eq!(drawn_rows.into_iter().collect::<Vec<_>>(), (0..lines as i32).collect::<Vec<_>>());
        let again = engine.measure_canvas_text(text, 16.0, CANVAS, Some(width));
        assert_eq!((again.width, again.height, again.glyph_count), (measured.width, measured.height, measured.glyph_count));
        assert_eq!(engine.layout_cache.len(), cache_len);
        assert!(engine.layout_cache.values().any(|layout| Arc::ptr_eq(layout, &cached)));
    }
}
