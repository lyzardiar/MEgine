//! Single-line editor labels, buttons and icons have no rich spans, inline
//! sprites or raster scaling. Reuse successful atlas lookups for the same
//! shaped glyphs while their layout and atlas generation both remain live.
use super::{CachedLayout, CanvasRichTextItem, EllipsisLayout, FontKind, TextEngine, TextRun, block_y, line_x};
use me_gpu::{GlyphAtlas, GpuDevice, TextQuadInstance};
use std::sync::Arc;

// Cap the extra storage per editor LRU entry. Long labels and multiline text
// keep the general path without another allocation proportional to input size.
const MAX_WIDGET_GLYPHS: usize = 64;

impl TextEngine {
    pub(super) fn emit_widget_line(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>,
        layout: &Arc<CachedLayout>, out: &mut Vec<TextQuadInstance>) -> bool {
        let [line] = layout.runs.as_slice() else { return false; };
        if line.glyphs.len() > MAX_WIDGET_GLYPHS { return false; }
        if line.glyphs.is_empty() { return true; }
        let generation = self.editor_raster.bind_atlas(atlas);
        let Some(regions) = self.layout_cache.widget_regions(layout, generation, line.glyphs.len()) else { return false; };

        let base_x = line_x(run, line.line_w, false);
        let base_y = block_y(run, layout, None) + line.line_y;
        out.reserve(line.glyphs.len());
        for ((key, gx, gy), slot) in line.glyphs.iter().zip(regions) {
            // A frozen or full atlas can fail to upload. Leave the slot empty
            // for a retry, preserving glyph traversal and allocation order.
            if let Some(cached) = *slot {
                if atlas.is_region_live(cached.region) {
                    atlas.touch_region(cached.region);
                } else {
                    *slot = None;
                }
            }
            if slot.is_none() {
                #[cfg(feature = "font")]
                { *slot = self.editor_raster.fetch_or_upload(&mut self.editor_font_system, gpu, atlas, *key); }
                #[cfg(not(feature = "font"))]
                { *slot = self.editor_raster.fetch_or_upload(gpu, atlas, key, 1.0); }
            }
            let Some(cached) = slot else { continue; };
            let region = &cached.region;
            let x = (base_x + *gx + cached.left as f32).round();
            let y = (base_y + *gy - cached.top as f32).round();
            out.push(TextQuadInstance {
                bounds: [x, y, region.width as f32, region.height as f32],
                uv_rect: [region.uv_min[0], region.uv_min[1], region.uv_max[0], region.uv_max[1]],
                color: run.color, clip_rect: run.clip,
            });
        }
        true
    }

    pub fn measure_single_line(&mut self, text: &str, font_size: f32, font: FontKind) -> f32 {
        if text.is_empty() || !font_size.is_finite() || font_size <= 0.0 { return 0.0; }
        let layout = self.shape_ellipsis_unwrapped(text, font_size, font, EllipsisLayout::Full);
        layout.runs.first().map_or(0.0, |line| line.line_w)
    }

    /// Emit one unwrapped line clipped to `run.clip`, scrolling left on overflow
    /// so the trailing edge (such as a focused caret) remains visible.
    pub fn emit_single_line_tail(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas,
        run: TextRun<'_>, out_quads: &mut Vec<TextQuadInstance>) -> f32 {
        let rect = run.rect;
        if run.text.is_empty() || rect.width < 4.0 || rect.height < 4.0 || !run.font_size.is_finite() || run.font_size <= 0.0 {
            return 0.0;
        }
        let layout = self.shape_ellipsis_unwrapped(run.text, run.font_size, run.font, EllipsisLayout::Full);
        let text_w = layout.runs.first().map_or(0.0, |line| line.line_w);
        let (pad_l, pad_r) = if run.align == super::TextAlign::Auto { (6.0, 4.0) } else { (0.0, 0.0) };
        let avail_w = (rect.width - pad_l - pad_r).max(0.0);
        let scroll_x = (text_w - avail_w).max(0.0);
        let clip = if scroll_x > 0.0 {
            let left = run.clip[0].max(rect.x + pad_l);
            let right = (run.clip[0] + run.clip[2]).min(rect.x + rect.width - (pad_r - 2.0).max(0.0));
            [left, run.clip[1], (right - left).max(0.0), run.clip[3]]
        } else {
            run.clip
        };
        let shifted = if scroll_x > 0.0 {
            TextRun {
                rect: super::UiRect { x: rect.x - scroll_x, width: text_w + 16.0, ..rect },
                clip,
                align: if matches!(run.align, super::TextAlign::Center | super::TextAlign::Right) {
                    super::TextAlign::Left
                } else { run.align },
                ..run
            }
        } else {
            TextRun { clip, ..run }
        };
        self.emit_layout_items(gpu, atlas, shifted, None, &layout, None, 1.0, |item| {
            if let CanvasRichTextItem::Glyph(quad) = item { out_quads.push(quad); }
        }, |_| run.color);
        scroll_x
    }
}

#[cfg(all(test, feature = "font"))]
mod tests {
    use super::*;
    use crate::text::{EllipsisLayout, FontKind, LayoutMode, TextAlign, line_width};
    use crate::UiRect;

    fn same_quads(actual: &[TextQuadInstance], expected: &[TextQuadInstance]) {
        assert_eq!(actual.len(), expected.len());
        for (a, b) in actual.iter().zip(expected) {
            for (a, b) in [(a.bounds, b.bounds), (a.uv_rect, b.uv_rect), (a.color, b.color), (a.clip_rect, b.clip_rect)] {
                assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
            }
        }
    }

    #[test]
    fn ui_paint_widget_line_matches_general_emission_and_retries_after_atlas_changes() {
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        let mut atlas = GlyphAtlas::new(&gpu, 512);
        let mut other = GlyphAtlas::new(&gpu, 512);
        let mut engine = TextEngine::new();
        let mut run = TextRun {
            text: "Hello A", font: FontKind::Sans, font_size: 13.0, align: TextAlign::Center, ellipsis: false,
            rect: UiRect { x: 20.5, y: 18.25, width: 180.0, height: 23.0 },
            clip: [4.0, 12.0, 62.0, 28.0], color: [1.0; 4],
        };
        let compare = |engine: &mut TextEngine, atlas: &mut GlyphAtlas, run: TextRun<'_>| {
            let mut actual = Vec::new();
            engine.emit_text(&gpu, atlas, run, &mut actual);
            assert!(!actual.is_empty());
            let uploads = atlas.upload_count();
            let mode = if run.ellipsis { LayoutMode::Ellipsis } else { LayoutMode::Widget };
            let layout = engine.shape_cached(run.text, run.font_size, run.font, line_width(run), run.rect.height, mode);
            let mut expected = Vec::new();
            engine.emit_layout(&gpu, atlas, run, None, &layout, &mut expected, |_| run.color);
            same_quads(&actual, &expected);
            assert_eq!(uploads, atlas.upload_count());
            actual
        };
        let cold = compare(&mut engine, &mut atlas, run);
        let uploads = atlas.upload_count();
        let layout = engine.shape_cached(run.text, run.font_size, run.font, line_width(run), run.rect.height, LayoutMode::Widget);
        let generation = engine.editor_raster.bind_atlas(&atlas);
        let regions = engine.layout_cache.widget_regions(&layout, generation, layout.runs[0].glyphs.len()).unwrap();
        assert_eq!(regions.iter().flatten().count(), cold.len());
        for align in [TextAlign::Left, TextAlign::Right, TextAlign::Auto] {
            run.align = align;
            run.rect.x += 0.375;
            run.rect.y -= 3.5;
            run.color = [0.3, 0.6, 0.2, 0.5];
            run.clip[0] += 3.0;
            compare(&mut engine, &mut atlas, run);
        }
        assert_eq!(atlas.upload_count(), uploads);
        compare(&mut engine, &mut other, TextRun { text: "X", ..run });
        compare(&mut engine, &mut atlas, run);
        assert!(atlas.upload_count() > uploads);
        let uploads = atlas.upload_count();
        atlas.clear();
        compare(&mut engine, &mut atlas, run);
        assert!(atlas.upload_count() > uploads);
        let icon = TextRun { text: "\u{e154}", font: FontKind::Icon, ..run };
        let mut failed = Vec::new();
        engine.emit_text(&gpu, &mut atlas.read_handle(), icon, &mut failed);
        assert!(failed.is_empty());
        compare(&mut engine, &mut atlas, icon);
        compare(&mut engine, &mut atlas, TextRun { text: "A\nB", rect: UiRect { height: 64.0, ..run.rect }, ..run });
        compare(&mut engine, &mut atlas, TextRun { text: "Long label with spaces       and emoji 🌊", ellipsis: true, ..run });
    }

    #[test]
    fn ui_paint_empty_button_preserves_child_clip_layer_and_text_input_state() {
        use crate::{UiPainter, UiStyle, UiTree, WidgetKind};
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        let mut atlas = GlyphAtlas::new(&gpu, 512);
        let mut engine = TextEngine::new();
        let mut tree = UiTree::new();
        let button = tree.spawn("clip", WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle { clip_children: true, ..Default::default() });
        tree.set_root(button);
        tree.get_mut(button).unwrap().computed_rect = UiRect { x: 10.0, y: 9.0, width: 92.0, height: 24.0 };
        let input = |value: &str| WidgetKind::TextInput {
            value: value.into(), placeholder: "File".into(), focused: false, ime_preedit: String::new(),
        };
        let overlay = [0.3, 0.2, 0.5, 1.0];
        let popup = [0.1, 0.9, 0.2, 0.5];
        for (name, kind, style) in [
            ("placeholder", input(""), UiStyle::default()),
            ("value", input("File"), UiStyle { overlay: true, text_color: overlay, ..Default::default() }),
            ("popup", input("File"), UiStyle { popup: true, text_color: popup, ..Default::default() }),
            ("outside", input("never shaped"), UiStyle::default()),
        ] {
            let id = tree.spawn(name, kind, style);
            tree.add_child(button, id);
            tree.get_mut(id).unwrap().computed_rect = UiRect {
                x: if name == "outside" { 120.0 } else { 7.0 }, y: 14.0, width: 98.0, height: 40.0,
            };
        }
        let output = UiPainter::collect_with_text(&tree, &gpu, &mut atlas, &mut engine);
        assert_eq!(engine.layout_cache.len(), 1);
        for (quads, color) in [(&output.text_quads, [0.46, 0.50, 0.58, 1.0]), (&output.overlay_text_quads, overlay), (&output.popup_text_quads, popup)] {
            assert!(!quads.is_empty());
            assert_eq!(quads.len(), output.text_quads.len());
            assert!(quads.iter().all(|q| q.clip_rect == [10.0, 14.0, 92.0, 19.0] && q.color == color));
        }
    }

    #[test]
    fn ui_paint_ellipsis_reuses_exact_prefix_across_frame_labels() {
        let mut engine = TextEngine::new();
        let mode = LayoutMode::Ellipsis;
        let font = FontKind::Sans;
        let prefix = "Profiler panel…";
        let first_text = "Profiler panel build  12.34 ms";
        let second_text = "Profiler panel build  15.67 ms";
        let expected = engine.shape_raw(prefix, 10.0, font, 0.0, 0.0, mode);
        let width = expected.runs[0].line_w + 0.01;
        let first = engine.shape_cached(first_text, 10.0, font, width, 20.0, mode);
        let second = engine.shape_cached(second_text, 10.0, font, width + 0.05, 30.0, mode);
        assert_eq!(first.runs[0].glyphs, expected.runs[0].glyphs);
        assert!(Arc::ptr_eq(&first, &second));

        let long_text = first_text.repeat(16);
        let long = engine.shape_cached(&long_text, 10.0, font, width, 20.0, mode);
        assert_eq!(long.runs[0].glyphs, expected.runs[0].glyphs);
        assert!(!Arc::ptr_eq(&first, &long));

        let larger = engine.shape_ellipsis_unwrapped(prefix, 10.001, font, EllipsisLayout::Candidate);
        let mono = engine.shape_ellipsis_unwrapped(prefix, 10.0, FontKind::Mono, EllipsisLayout::Candidate);
        assert!(!Arc::ptr_eq(&first, &larger));
        assert!(!Arc::ptr_eq(&first, &mono));
        let wide_first = engine.shape_cached(first_text, 10.0, font, 400.0, 20.0, mode);
        let wide_second = engine.shape_cached(second_text, 10.0, font, 400.0, 20.0, mode);
        assert_ne!(wide_first.runs[0].glyphs, wide_second.runs[0].glyphs);
    }

    #[test]
    fn ui_paint_ellipsis_reuses_full_layout_across_exact_widths() {
        let mut engine = TextEngine::new();
        let (text, size, font, mode) = ("PrepareViews", 10.0, FontKind::Sans, LayoutMode::Ellipsis);
        let expected = engine.shape_raw(text, size, font, 0.0, 0.0, mode);
        let width = expected.runs[0].line_w;
        let narrow = f32::from_bits(width.to_bits() - 1);
        let cut = engine.shape_cached(text, size, font, narrow, 20.0, mode);
        let full = engine.shape_cached(text, size, font, width, 20.0, mode);
        let wider = engine.shape_cached(text, size, font, width + 12.0, 30.0, mode);
        assert_ne!(cut.runs[0].glyphs, expected.runs[0].glyphs);
        assert_eq!(full.runs[0].glyphs, expected.runs[0].glyphs);
        assert_eq!(full.runs[0].line_y.to_bits(), expected.runs[0].line_y.to_bits());
        assert_eq!(full.runs[0].line_w.to_bits(), expected.runs[0].line_w.to_bits());
        assert!(Arc::ptr_eq(&full, &wider));
        assert!(Arc::ptr_eq(&full, &engine.shape_ellipsis_unwrapped(text, size, font, EllipsisLayout::Full)));
        assert!(Arc::ptr_eq(&cut, &engine.shape_cached(text, size, font, narrow, 20.0, mode)));
        let large = engine.shape_cached(text, size + 0.001, font, width + 100.0, 20.0, mode);
        let mono = engine.shape_cached(text, size, FontKind::Mono, width + 100.0, 20.0, mode);
        assert!(!Arc::ptr_eq(&full, &large));
        assert!(!Arc::ptr_eq(&full, &mono));
    }

    #[test]
    fn ui_paint_ellipsis_matches_original_scalar_search_with_unicode_and_spaces() {
        let mut engine = TextEngine::new();
        let text = "Aé  中文 e\u{301}  →  🏝️  project textures";
        let chars: Vec<_> = text.chars().collect();
        for width in [5.0, 20.0, 48.0, 100.0, 172.0, 400.0] {
            let font = FontKind::Sans;
            let mode = LayoutMode::Ellipsis;
            let mut expected = engine.shape_raw(text, 14.0, font, width, 24.0, mode);
            if expected.runs.first().is_some_and(|line| line.line_w > width) {
                expected = engine.shape_raw("…", 14.0, font, width, 24.0, mode);
                let (mut lo, mut hi) = (0, chars.len());
                while lo < hi {
                    let mid = (lo + hi).div_ceil(2);
                    let candidate = chars[..mid].iter().collect::<String>().trim_end().to_owned() + "…";
                    let shaped = engine.shape_raw(&candidate, 14.0, font, width, 24.0, mode);
                    if shaped.runs.first().is_none_or(|line| line.line_w <= width) {
                        expected = shaped;
                        lo = mid;
                    } else {
                        hi = mid - 1;
                    }
                }
            }
            let actual = engine.shape_cached(text, 14.0, font, width, 24.0, mode);
            assert_eq!(actual.runs[0].glyphs, expected.runs[0].glyphs);
            assert_eq!(actual.runs[0].line_w, expected.runs[0].line_w);
        }
    }

    #[test]
    fn single_line_text_input_scrolls_focused_tail_and_prevents_unfocused_wrap() {
        use crate::{UiPainter, UiStyle, UiTree, WidgetKind};
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        let mut atlas = GlyphAtlas::new(&gpu, 512);
        let mut engine = TextEngine::new();
        let long = r"C:\Users\Administrator\AppData\Local\Temp\.mengine-stage-0123456789abcdef\godot-tps-demo3";
        let one_line = |quads: &[TextQuadInstance]| {
            assert!(!quads.is_empty());
            let min_y = quads.iter().map(|q| q.bounds[1]).fold(f32::INFINITY, f32::min);
            let max_y = quads.iter().map(|q| q.bounds[1] + q.bounds[3]).fold(f32::NEG_INFINITY, f32::max);
            assert!(max_y - min_y <= 20.0, "expected single line, got y span {}", max_y - min_y);
        };
        for focused in [true, false] {
            let mut tree = UiTree::new();
            let id = tree.spawn("ExternalPath", WidgetKind::TextInput {
                value: long.into(), placeholder: "Absolute path".into(), focused, ime_preedit: String::new(),
            }, UiStyle { padding: 8.0, ..Default::default() });
            tree.set_root(id);
            tree.get_mut(id).unwrap().computed_rect = UiRect { x: 12.0, y: 76.0, width: 204.0, height: 30.0 };
            let output = UiPainter::collect_with_text(&tree, &gpu, &mut atlas, &mut engine);
            one_line(&output.text_quads);
            if focused {
                let last = output.text_quads.last().unwrap();
                let right = last.bounds[0] + last.bounds[2];
                assert!(right <= 12.0 + 204.0 && right >= 12.0 + 204.0 - 16.0,
                    "focused caret must stay visible near right edge, got right={right}");
                assert!(last.clip_rect[0] >= 18.0 - 0.5, "scrolled text clip must preserve left inset");
            }
        }
        // Multiline inputs taller than a single-line box keep wrapping.
        let mut tree = UiTree::new();
        let multi = tree.spawn("AgentPromptInput::draft", WidgetKind::TextInput {
            value: long.replace('\\', " "), placeholder: String::new(), focused: false, ime_preedit: String::new(),
        }, UiStyle { font_size: 13.0, text_align: TextAlign::Left, ..Default::default() });
        tree.set_root(multi);
        tree.get_mut(multi).unwrap().computed_rect = UiRect { x: 0.0, y: 0.0, width: 160.0, height: 80.0 };
        let output = UiPainter::collect_with_text(&tree, &gpu, &mut atlas, &mut engine);
        let min_y = output.text_quads.iter().map(|q| q.bounds[1]).fold(f32::INFINITY, f32::min);
        let max_y = output.text_quads.iter().map(|q| q.bounds[1] + q.bounds[3]).fold(f32::NEG_INFINITY, f32::max);
        assert!(max_y - min_y > 24.0, "multiline input should keep wrapping, got y span {}", max_y - min_y);
    }
}
