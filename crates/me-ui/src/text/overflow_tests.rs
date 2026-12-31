use super::*;
use crate::{CanvasVisibleAtomKind, CanvasVisibleOverflow::*, CanvasVisibleText, InlineSpriteBinding, ParsedRichText, hit_link, parse_rich_text, parse_rich_text_with_sprites};

fn fixed_fonts() -> TextEngine {
    let primary = face_key(1, 0);
    let cjk = face_key(2, 0);
    canvas_fonts(vec![
        make_face(primary, "ABCDe. …אבגדהוז1234", 500, 500, 800, 200, 400),
        make_face(cjk, "中👩💻🇨🇳", 1000, 500, 800, 200, 400),
    ], vec![primary, cjk])
}

fn visible(engine: &mut TextEngine, parsed: &ParsedRichText, [width, height]: [f32; 2], overflow: crate::CanvasVisibleOverflow, wrap: bool, align: TextAlign) -> CanvasVisibleText {
    let mut style = query(&[]);
    style.layout = CanvasTextLayout { line_height_scale: 1.2, wrap, ..CANVAS };
    let rect = UiRect { x: 40.0, y: 40.0, width, height };
    engine.shape_canvas_visible_text(Some(parsed), TextRun { rect, align, ..run(parsed.text(), width) }, style, overflow)
}

fn atoms(text: &ParsedRichText, visible: &crate::CanvasVisibleLine) -> String {
    visible.atoms.iter().map(|atom| &text.text()[atom.source_bytes.clone()]).collect()
}

#[test]
fn text_word_paragraph_spacing_changes_space_advance_and_wrap() {
    let mut engine = fixed_fonts();
    let plain = parse_rich_text("A B");
    let word = parse_rich_text("<wspace=9px>A B</wspace>");
    let characters = parse_rich_text("<cspace=2px>A B</cspace>");
    let both = parse_rich_text("<cspace=2px><wspace=9px>A B</wspace></cspace>");
    let width = |engine: &mut TextEngine, text| visible(engine, text, [100.0, 100.0], Clip, false, TextAlign::Left).intrinsic_size()[0];
    let plain_width = width(&mut engine, &plain);
    near(width(&mut engine, &word), plain_width + 9.0);
    let character_width = width(&mut engine, &characters);
    near(width(&mut engine, &both), character_width + 9.0);
    let area = [plain_width + 4.0, 100.0];
    assert_eq!(visible(&mut engine, &plain, area, Clip, true, TextAlign::Left).lines().len(), 1);
    assert_eq!(visible(&mut engine, &word, area, Clip, true, TextAlign::Left).lines().len(), 2);

    let text = "中中	<sprite=dot>AB";
    let sprites = [InlineSpriteBinding { key: "dot", width_em: 0.75, height_em: 1.0, alt: "dot" }];
    let inline = parse_rich_text_with_sprites(text, &sprites);
    let spaced = parse_rich_text_with_sprites(&format!("<wspace=128px>{text}</wspace>"), &sprites);
    near(width(&mut engine, &inline), width(&mut engine, &spaced));
}

#[test]
fn text_word_paragraph_spacing_moves_explicit_lines_links_and_sprites() {
    let mut engine = fixed_fonts();
    let sprites = [InlineSpriteBinding { key: "dot", width_em: 0.75, height_em: 1.0, alt: "dot" }];
    let canvas = CanvasTextLayout { line_height_scale: 1.2, wrap: false, ..CANVAS };
    for separator in ["
", "
", "
"] {
        let source = format!("A{separator}<link=go>B<sprite=dot></link>");
        let base = parse_rich_text_with_sprites(&source, &sprites);
        let spaced = parse_rich_text_with_sprites(&format!("<pspace=9px>{source}</pspace>"), &sprites);
        let suppressed = parse_rich_text_with_sprites(&format!("<pspace=9px>A<pspace=0>{separator}</pspace><link=go>B<sprite=dot></link></pspace>"), &sprites);
        assert_eq!(base.text(), spaced.text());
        assert_eq!(base.links(), spaced.links());
        let text_run = run(base.text(), 150.0);
        let base_shape = engine.shape_canvas_rich_text(&base, text_run, canvas.into());
        let spaced_shape = engine.shape_canvas_rich_text(&spaced, text_run, canvas.into());
        let suppressed_shape = engine.shape_canvas_rich_text(&suppressed, text_run, canvas.into());
        let repeated_shape = engine.shape_canvas_rich_text(&spaced, text_run, canvas.into());
        assert!(std::sync::Arc::ptr_eq(&base_shape, &suppressed_shape));
        assert!(std::sync::Arc::ptr_eq(&spaced_shape, &repeated_shape));
        near(spaced_shape.metrics().height, base_shape.metrics().height + 9.0);
        near(spaced_shape.metrics().width, base_shape.metrics().width);
        let base_sprite = &base_shape.canvas_inline_sprites(&base, text_run, canvas)[0];
        let spaced_sprite = &spaced_shape.canvas_inline_sprites(&spaced, text_run, canvas)[0];
        near(spaced_sprite.rect.y, base_sprite.rect.y + 9.0);
        let base_links = crate::link_hit_segments(&base, &base_shape.canvas_geometry(text_run, canvas), 1.0);
        let spaced_links = crate::link_hit_segments(&spaced, &spaced_shape.canvas_geometry(text_run, canvas), 1.0);
        near(spaced_links[0].rect.y, base_links[0].rect.y + 9.0);
        near(spaced_links[0].underline_y, base_links[0].underline_y + 9.0);
        let height = base_shape.metrics().height;
        let clipped = visible(&mut engine, &spaced, [150.0, height], Ellipsis, false, TextAlign::Left);
        assert_eq!(clipped.lines().len(), 1);
        assert!(clipped.lines()[0].marker.is_some());
        assert!(clipped.link_segments(1.0).is_empty());
    }
}

#[test]
fn text_word_paragraph_spacing_distinguishes_unicode_paragraph_and_line_separators() {
    let sprite = [InlineSpriteBinding { key: "dot", width_em: 0.75, height_em: 1.0, alt: "dot" }];
    for mut engine in [fixed_fonts(), TextEngine::new()] {
        for sprites in [&sprite[..0], sprite.as_slice()] {
            let sprite_tag = if sprites.is_empty() { "" } else { "<sprite=dot>" };
            for (separator, expected_gap) in [("\u{2029}", 9.0), ("\u{2028}", 0.0), ("\r\u{2029}", 18.0)] {
                let source = format!("A{separator}<link=go>B{sprite_tag}</link>");
                let base = parse_rich_text_with_sprites(&source, sprites);
                let spaced = parse_rich_text_with_sprites(&format!("<pspace=9px>{source}</pspace>"), sprites);
                let canvas = CanvasTextLayout { line_height_scale: 1.2, wrap: false, ..CANVAS };
                let run = run(base.text(), 150.0);
                let base_shape = engine.shape_canvas_rich_text(&base, run, canvas.into());
                let spaced_shape = engine.shape_canvas_rich_text(&spaced, run, canvas.into());
                assert_eq!(spaced_shape.metrics().line_count, if expected_gap == 18.0 { 3 } else { 2 });
                near(spaced_shape.metrics().height, base_shape.metrics().height + expected_gap);

                let base_links = crate::link_hit_segments(&base, &base_shape.canvas_geometry(run, canvas), 1.0);
                let spaced_links = crate::link_hit_segments(&spaced, &spaced_shape.canvas_geometry(run, canvas), 1.0);
                assert_eq!(spaced_links.len(), 1);
                near(spaced_links[0].rect.y, base_links[0].rect.y + expected_gap);
                near(spaced_links[0].rect.height, base_links[0].rect.height);
                let bounds = spaced_links[0].rect;
                assert_eq!(hit_link(&spaced_links, [bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5])
                    .map(|link| link.line_index as usize), Some(spaced_shape.metrics().line_count - 1));
                if !sprites.is_empty() {
                    let base_sprite = &base_shape.canvas_inline_sprites(&base, run, canvas)[0];
                    let spaced_sprite = &spaced_shape.canvas_inline_sprites(&spaced, run, canvas)[0];
                    near(spaced_sprite.rect.y, base_sprite.rect.y + expected_gap);
                }
            }
        }
    }
}

#[test]
fn text_word_paragraph_spacing_leaves_soft_wrap_compact_and_reduces_auto_size() {
    let mut engine = fixed_fonts();
    let base = parse_rich_text("A B C
D");
    let spaced = parse_rich_text("<pspace=8px>A B C
D</pspace>");
    let area = [24.0, 200.0];
    let base_visible = visible(&mut engine, &base, area, Clip, true, TextAlign::Left);
    let spaced_visible = visible(&mut engine, &spaced, area, Clip, true, TextAlign::Left);
    assert!(base_visible.lines().len() > 2);
    assert_eq!(base_visible.lines().len(), spaced_visible.lines().len());
    for (index, (a, b)) in base_visible.lines().iter().zip(spaced_visible.lines()).enumerate() {
        let gap = if index + 1 == base_visible.lines().len() { 8.0 } else { 0.0 };
        near(b.rect.y, a.rect.y + gap);
        near(b.baseline, a.baseline + gap);
    }
    let mut style = query(&[]);
    style.layout = CanvasTextLayout { line_height_scale: 1.2, wrap: true, ..CANVAS };
    let text_run = TextRun { rect: UiRect { width: area[0], height: base_visible.intrinsic_size()[1], ..Default::default() }, ..run(base.text(), area[0]) };
    let bounds = [5.0, 20.0];
    assert_eq!(engine.fit_canvas_font_size(Some(&base), text_run, style, bounds, 1.0, true), 20.0);
    assert!(engine.fit_canvas_font_size(Some(&spaced), text_run, style, bounds, 1.0, true) < 20.0);
}

#[test]
fn rich_typography_ellipsis_replays_authored_style_and_spacing_on_the_visible_prefix() {
    let mut engine = fixed_fonts();
    let text = parse_rich_text("<link=id><b><i><cspace=3>ABC</cspace></i></b></link>");
    let cut = visible(&mut engine, &text, [31.0, 24.0], Ellipsis, false, TextAlign::Left);
    near(cut.intrinsic_size()[0], 39.0);
    assert_eq!(atoms(&text, &cut.lines()[0]), "A");
    near(cut.lines()[0].marker.unwrap().x, 53.0);
    near(cut.link_segments(1.0)[0].rect.width, 13.0);
    let glyph = cut.layout().runs[0].glyphs[0].0;
    assert_eq!(glyph.font_weight, cosmic_text::Weight::BOLD);
    assert!(glyph.flags.contains(cosmic_text::CacheKeyFlags::FAKE_ITALIC));
}

#[test]
fn canvas_overflow_to02_clip_and_intrinsic_measurement() {
    let mut engine = fixed_fonts();
    let text = parse_rich_text("A中B");
    let clip = visible(&mut engine, &text, [25.0, 24.0], Clip, false, TextAlign::Left);
    assert_eq!(clip.intrinsic_size(), [40.0, 24.0]);
    assert_eq!(atoms(&text, &clip.lines()[0]), "A中B");
    assert!(clip.lines()[0].marker.is_none());
    near(clip.layout().metrics.width, 40.0);
    let repeated = visible(&mut engine, &text, [25.0, 24.0], Clip, false, TextAlign::Left);
    assert!(std::ptr::eq(clip.lines(), repeated.lines()));
    let linked = parse_rich_text("<link=a>A</link>中B");
    let linked = visible(&mut engine, &linked, [25.0, 24.0], Clip, false, TextAlign::Left);
    assert_eq!(linked.link_segments(1.0).len(), 1);
    let cut = visible(&mut engine, &text, [25.0, 24.0], Ellipsis, false, TextAlign::Left);
    assert_eq!(cut.intrinsic_size(), clip.intrinsic_size());
    let line = &cut.lines()[0];
    assert_eq!(atoms(&text, line), "A");
    assert_eq!(line.marker, Some(UiRect { x: 50.0, y: 40.0, width: 10.0, height: 24.0 }));
    near(line.baseline, 58.0);
    assert_eq!(cut.layout().runs[0].rich_glyphs.len(), 1);
    assert_eq!(cut.layout().runs[0].glyphs.len(), 2);
    let full = visible(&mut engine, &text, [40.0, 24.0], Ellipsis, false, TextAlign::Left);
    assert_eq!(atoms(&text, &full.lines()[0]), "A中B");
    assert!(full.lines()[0].marker.is_none());
    let mut style = query(&[]);
    style.layout.wrap = false;
    let plain = engine.shape_canvas_visible_text(None, run(r"\<size=20>", 500.0), style, Clip);
    assert_eq!(plain.lines()[0].source_bytes, 0..r"\<size=20>".len());
}

#[test]
fn canvas_overflow_to03_whole_graphemes_and_partial_links() {
    let mut engine = fixed_fonts();
    let text = parse_rich_text("A<link=partial>e</link>\u{301}中");
    for (width, expected) in [(29.0, "A"), (30.0, "Ae\u{301}")] {
        let cut = visible(&mut engine, &text, [width, 24.0], Ellipsis, false, TextAlign::Left);
        assert_eq!(atoms(&text, &cut.lines()[0]), expected);
        assert!(cut.link_segments(1.0).is_empty());
    }
    for cluster in ["👩‍💻", "🇨🇳", "A\u{fe0f}"] {
        let text = parse_rich_text(&format!("{cluster}AB"));
        let original = visible(&mut engine, &text, [100.0, 24.0], Clip, false, TextAlign::Left);
        assert_eq!(original.lines()[0].atoms[0].source_bytes, 0..cluster.len());
        let boundary = original.lines()[0].atoms[0].rect.width + 10.0;
        for (width, expected) in [(boundary - 1.0, ""), (boundary + 1.0, cluster)] {
            let cut = visible(&mut engine, &text, [width, 24.0], Ellipsis, false, TextAlign::Left);
            assert_eq!(atoms(&text, &cut.lines()[0]), expected);
            assert!(cut.lines()[0].marker.is_some());
        }
    }
}

#[test]
fn canvas_overflow_to03_reshapes_crossing_ligature_and_keeps_longest_prefix() {
    let text = parse_rich_text("fiAB");
    let key = face_key(1, 0);
    for (advance, width, expected, first_glyph) in [(1000, 20.0, "f", b'f'), (250, 15.0, "fi", b'F')] {
        let font = make_face_with_ligature(key, "fiFAB. …", 500, 500, 750, 250, 400, Some(advance));
        let mut engine = canvas_fonts(vec![font], vec![key]);
        let original = visible(&mut engine, &text, [100.0, 24.0], Clip, false, TextAlign::Left);
        assert_eq!(original.layout().runs[0].rich_glyphs[0].char_range, 0..2);
        let cut = visible(&mut engine, &text, [width, 24.0], Ellipsis, false, TextAlign::Left);
        assert_eq!(atoms(&text, &cut.lines()[0]), expected);
        assert_eq!(cut.layout().runs[0].rich_glyphs[0].char_range, 0..expected.len());
        assert_eq!(cut.layout().runs[0].glyphs[0].0.glyph_id, u16::from(first_glyph) - 31);
    }
}

#[test]
fn canvas_overflow_to04_rtl_digits_and_visual_fragments() {
    let mut engine = fixed_fonts();
    for (source, width, expected) in [("אבגד", 30.0, "בא"), ("אב12גד", 50.0, "12בא"), ("12אבגד", 30.0, "12"), ("אב<link=mixed>ג1</link>2דהוז", 80.0, "הד12גבא")] {
        let text = parse_rich_text(source);
        let cut = visible(&mut engine, &text, [width, 24.0], Ellipsis, false, TextAlign::Right);
        let line = &cut.lines()[0];
        assert!(line.rtl);
        assert_eq!(atoms(&text, line), expected);
        assert_eq!(line.marker.unwrap().x, 40.0);
        if !text.links().is_empty() {
            let hits = cut.link_segments(1.0);
            assert_eq!(hits.iter().map(|hit| [hit.rect.x, hit.rect.width]).collect::<Vec<_>>(), [[70.0, 10.0], [90.0, 10.0]]);
            assert!(hit_link(&hits, [85.0, 52.0]).is_none());
        }
    }
    let text = parse_rich_text("Aאבגדה");
    let cut = visible(&mut engine, &text, [40.0, 24.0], Ellipsis, false, TextAlign::Left);
    assert_eq!(atoms(&text, &cut.lines()[0]), "Aבא");
    near(cut.lines()[0].marker.unwrap().x, 70.0);
    let text = parse_rich_text("\u{202e}AB\u{202c}中");
    let cut = visible(&mut engine, &text, [30.0, 24.0], Ellipsis, false, TextAlign::Left);
    assert_eq!(atoms(&text, &cut.lines()[0]), "BA");
    assert!(!cut.lines()[0].rtl);
    near(cut.lines()[0].marker.unwrap().x, 60.0);
}

#[test]
fn canvas_overflow_to05_sprite_source_range_and_marker_has_no_link() {
    let mut engine = fixed_fonts();
    let source = "A<link=claim>中<sprite=coin>B</link><link=extra>C</link>";
    let text = parse_rich_text_with_sprites(source, &[InlineSpriteBinding { key: "coin", width_em: 0.8, height_em: 0.6, alt: "金币" }]);
    for (width, with_sprite, advance) in [(48.0, false, 20.0), (56.0, true, 36.0)] {
        let cut = visible(&mut engine, &text, [width, 24.0], Ellipsis, false, TextAlign::Left);
        let line = &cut.lines()[0];
        assert_eq!(atoms(&text, line), if with_sprite { "A中\u{fffc}" } else { "A中" });
        assert_eq!(line.atoms.iter().any(|atom| atom.kind == CanvasVisibleAtomKind::InlineSprite(0)), with_sprite);
        assert_eq!(!cut.layout().runs[0].inline.is_empty(), with_sprite);
        assert_eq!(cut.link_segments(1.0).iter().map(|hit| (hit.span_index, hit.rect.x, hit.rect.width)).collect::<Vec<_>>(), [(0, 50.0, advance)]);
        let marker = line.marker.unwrap();
        assert!(hit_link(&cut.link_segments(1.0), [marker.x + 1.0, 52.0]).is_none());
        assert_eq!(text.semantic_text(), "A中金币BC");
        if with_sprite {
            let sprite = &cut.layout().runs[0].inline[0];
            let sprite = sprite.aligned(&text, 0, 40.0, 40.0).unwrap();
            assert_eq!(sprite.rect, UiRect { x: 70.0, y: 46.0, width: 16.0, height: 12.0 });
            assert_eq!(&source[sprite.source_range], "<sprite=coin>");
        }
    }
}

#[test]
fn canvas_overflow_to06_whole_lines_aligned_clip_wrap_and_empty() {
    let mut engine = fixed_fonts();
    let text = parse_rich_text("A中\n<link=line>B</link>\nC");
    for (height, expected) in [(48.0, vec!["A中", "B"]), (47.0, vec!["A中"]), (23.0, vec![])] {
        let cut = visible(&mut engine, &text, [40.0, height], Ellipsis, false, TextAlign::Left);
        assert_eq!(cut.intrinsic_size(), [30.0, 72.0]);
        assert_eq!(cut.lines().iter().map(|line| atoms(&text, line)).collect::<Vec<_>>(), expected);
        if let Some(line) = cut.lines().last() { near(line.marker.unwrap().y, 40.0 + 24.0 * (expected.len() - 1) as f32); }
    }
    let clip = visible(&mut engine, &text, [40.0, 30.0], Clip, false, TextAlign::Left);
    let hits = clip.link_segments(1.0);
    assert_eq!(hits[0].rect, UiRect { x: 40.0, y: 64.0, width: 10.0, height: 6.0 });
    assert!(hit_link(&hits, [45.0, 69.0]).is_some());
    assert!(hit_link(&hits, [45.0, 70.0]).is_none());
    for width in [0.0, f32::NAN] {
        let cut = visible(&mut engine, &text, [width, 48.0], Clip, false, TextAlign::Left);
        assert_eq!(cut.layout().metrics.line_count, 0);
    }
    let no_marker = visible(&mut engine, &text, [9.0, 24.0], Ellipsis, false, TextAlign::Left);
    assert!(no_marker.lines()[0].atoms.is_empty() && no_marker.lines()[0].marker.is_none());
    let sprite = parse_rich_text_with_sprites("A中<sprite=coin>B", &[InlineSpriteBinding { key: "coin", width_em: 0.8, height_em: 0.6, alt: "" }]);
    let wrap = visible(&mut engine, &sprite, [45.0, 24.0], Ellipsis, true, TextAlign::Left);
    assert_eq!(atoms(&sprite, &wrap.lines()[0]), "A中");
    assert_eq!(wrap.intrinsic_size(), [56.0, 48.0]);
    let tall = parse_rich_text_with_sprites("A\n<sprite=coin>", &[InlineSpriteBinding { key: "coin", width_em: 0.8, height_em: 2.0, alt: "" }]);
    let cut = visible(&mut engine, &tall, [45.0, 48.0], Ellipsis, false, TextAlign::Left);
    assert_eq!(cut.lines().len(), 1);
    assert!(cut.lines()[0].marker.is_some());
    assert!(cut.intrinsic_size()[1] > 48.0);
}

#[test]
fn canvas_overflow_to06_marker_fallback_and_block_alignment() {
    let key = face_key(1, 0);
    let text = parse_rich_text("A  B\nC");
    for (coverage, marker_width, glyph_count) in [("ABC. ", 30.0, 3), ("ABC ", 10.0, 1)] {
        let mut engine = canvas_fonts(vec![make_face(key, coverage, 500, 500, 800, 200, 400)], vec![key]);
        let mut style = query(&[]);
        style.layout = CanvasTextLayout { line_height_scale: 1.2, vertical: TextAlignV::Bottom, wrap: false, ..CANVAS };
        let width = marker_width + 10.0;
        let rect = UiRect { height: 35.0, ..run(text.text(), width).rect };
        let cut = engine.shape_canvas_visible_text(Some(&text), TextRun { rect, ..run(text.text(), width) }, style, Ellipsis);
        assert_eq!(atoms(&text, &cut.lines()[0]), "A");
        assert_eq!(cut.lines()[0].marker, Some(UiRect { x: 10.0, y: 11.0, width: marker_width, height: 24.0 }));
        assert_eq!(cut.layout().runs[0].glyphs.len(), 1 + glyph_count);
        assert_eq!(cut.layout().runs[0].rich_glyphs.len(), 1);
    }
}
