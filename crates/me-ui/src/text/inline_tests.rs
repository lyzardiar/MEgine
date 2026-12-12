use super::*;
use crate::{CanvasFontCatalog, CanvasFontFace, CanvasFontFaceKey, InlineSpriteBinding, RichTextDiagnosticCode, TextAlign, TextAlignV, hit_link,
    link_hit_segments, parse_rich_text, parse_rich_text_with_sprites};
use crate::canvas_font::CanvasFontRegistry;
use me_base::AssetGuid;
use std::sync::Arc;

const COIN: InlineSpriteBinding<'_> = InlineSpriteBinding { key: "coin", width_em: 0.8, height_em: 0.6, alt: "金币" };
const CANVAS: CanvasTextLayout = CanvasTextLayout { line_height_scale: 1.2, vertical: TextAlignV::Top, wrap: true, pixel_perfect: false };

fn engine() -> TextEngine {
    let mut engine = TextEngine::new();
    let fonts: [&[u8]; 2] = [
        include_bytes!("../../../../assets/canvas-font-assets/assets/Fonts/MeTestLatin.ttf"),
        include_bytes!("../../../../assets/canvas-font-assets/assets/Fonts/MeTestCjk.ttf"),
    ];
    let faces: Vec<_> = fonts.iter().enumerate().map(|(i, &bytes)| CanvasFontFace {
        key: CanvasFontFaceKey { guid: AssetGuid([i as u8 + 1; 16]), face_index: 0 }, bytes: Arc::from(bytes),
    }).collect();
    let project_stack = faces.iter().map(|face| face.key).collect();
    engine.canvas_registry = CanvasFontRegistry::new(CanvasFontCatalog { faces, project_stack, allow_system_fallback: false }, engine.editor_font_system.db());
    engine
}

fn run(text: &str, width: f32) -> TextRun<'_> {
    TextRun { text, font_size: 20.0, font: FontKind::Sans, color: [1.0; 4], align: TextAlign::Left, ellipsis: false,
        rect: UiRect { x: 40.0, y: 40.0, width, height: 100.0 }, clip: [40.0, 40.0, width, 100.0] }
}

fn near(values: &[f32], expected: &[f32]) {
    assert_eq!(values.len(), expected.len());
    for (&got, &want) in values.iter().zip(expected) {
        assert!((got - want).abs() < 0.002, "got {got}, expected {want}");
    }
}

fn rect(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

#[test]
fn rich_typography_tracks_across_sprites_without_stretching_their_quads() {
    let mut engine = engine();
    let source = "<link=x><b><cspace=2px>A<sprite=coin><i>B</i></cspace></b></link>";
    let parsed = parse_rich_text_with_sprites(source, &[COIN]);
    let run = run(parsed.text(), 100.0);
    let shaped = engine.shape_canvas_rich_text(&parsed, run, CANVAS.into());
    near(&[shaped.preferred_size()[0], shaped.metrics().width], &[42.0, 42.0]);
    let sprite = &shaped.canvas_inline_sprites(&parsed, run, CANVAS)[0];
    near(&[sprite.rect.x, sprite.rect.width], &[52.0, 16.0]);
    assert!(sprite.style.bold && !sprite.style.italic);
    assert_eq!(sprite.logical_index, 1);
    assert_eq!(shaped.runs[0].rich_glyphs[1].char_range, 2..3);
    assert_eq!(parsed.links()[0].char_range, 0..3);
    let segments = link_hit_segments(&parsed, &shaped.canvas_geometry(run, CANVAS), 1.0);
    near(&[segments[0].rect.width], &[42.0]);
}

#[test]
fn inline_sprites_mixed_wrap_baseline_and_preferred() {
    let mut engine = engine();
    let source = "A中 <sprite=coin>B";
    let parsed = parse_rich_text_with_sprites(source, &[COIN]);
    let unwrapped = run(parsed.text(), 100.0);
    let shaped = engine.shape_canvas_rich_text(&parsed, unwrapped, CANVAS.into());
    let sprite = &shaped.canvas_inline_sprites(&parsed, unwrapped, CANVAS)[0];
    near(&shaped.preferred_size(), &[61.0, 24.0]);
    near(&rect(sprite.rect), &[75.0, 46.0, 16.0, 12.0]);
    assert_eq!((sprite.key, sprite.logical_index, sprite.line_index), ("coin", 3, 0));
    assert_eq!(&source[sprite.source_range.clone()], "<sprite=coin>");
    assert_eq!(shaped.runs[0].inline[0].glyph_offset, 2);
    assert_eq!(shaped.metrics().glyph_count, 3);
    assert!(shaped.missing_codepoints().is_empty());
    assert_eq!(parsed.semantic_text(), "A中 金币B");

    let wrapped = run(parsed.text(), 45.0);
    let shaped = engine.shape_canvas_rich_text(&parsed, wrapped, CANVAS.into());
    near(&shaped.preferred_size(), &[61.0, 48.0]);
    near(&shaped.lines().map(|(_, width, _)| width).collect::<Vec<_>>(), &[30.0, 26.0]);
    near(&shaped.canvas_geometry(wrapped, CANVAS).lines().iter().map(|line| line.baseline).collect::<Vec<_>>(), &[58.0, 82.0]);
    near(&rect(shaped.canvas_inline_sprites(&parsed, wrapped, CANVAS)[0].rect), &[40.0, 70.0, 16.0, 12.0]);

    let tall = parse_rich_text_with_sprites("A<sprite=coin>\nB", &[InlineSpriteBinding { height_em: 1.25, ..COIN }]);
    let wrapped = run(tall.text(), 45.0);
    let shaped = engine.shape_canvas_rich_text(&tall, wrapped, CANVAS.into());
    let geometry = shaped.canvas_geometry(wrapped, CANVAS);
    near(&[geometry.lines()[0].baseline, geometry.lines()[0].height, geometry.lines()[1].top, geometry.lines()[1].baseline], &[65.0, 31.0, 71.0, 89.0]);
    near(&shaped.preferred_size(), &[26.0, 55.0]);
}

#[test]
fn inline_sprites_oversized_occupy_one_row_even_at_paragraph_edges() {
    let mut engine = engine();
    for legacy in [false, true] {
        if legacy { engine = TextEngine::new(); }
        for (source, expected_line, line_count) in [
            ("A <sprite=coin> B", 1, 3),
            ("<sprite=coin>A", 0, 2),
            ("A<sprite=coin>", 1, 2),
            ("<sprite=coin><sprite=coin>", 0, 2),
            ("<sprite=coin>", 0, 1),
        ] {
            let parsed = parse_rich_text_with_sprites(source, &[InlineSpriteBinding { width_em: 4.0, ..COIN }]);
            let run = run(parsed.text(), 25.0);
            let shaped = engine.shape_canvas_rich_text(&parsed, run, CANVAS.into());
            let items = shaped.canvas_inline_sprites(&parsed, run, CANVAS);
            assert_eq!(shaped.metrics().line_count, line_count, "{source} legacy={legacy}");
            assert_eq!(items[0].line_index, expected_line, "{source} legacy={legacy}");
            for item in items {
                near(&[item.rect.x, item.rect.width], &[40.0, 80.0]);
                let line = &shaped.runs[item.line_index];
                assert!(line.glyphs.is_empty(), "{source}");
                assert_eq!(line.edit_line.as_ref().unwrap().spans.len(), 1);
            }
        }
    }
}

#[test]
fn inline_sprites_link_fragments_include_transparent_geometry_and_icon_only_links() {
    let mut engine = engine();
    let parsed = parse_rich_text_with_sprites("<link=reward>中<sprite=coin>A</link>", &[COIN]);
    let wrapped = run(parsed.text(), 36.0);
    let shaped = engine.shape_canvas_rich_text(&parsed, wrapped, CANVAS.into());
    let geometry = shaped.canvas_geometry(wrapped, CANVAS);
    let fragments = link_hit_segments(&parsed, &geometry, 1.0);
    assert_eq!(fragments.len(), 2);
    near(&rect(fragments[0].rect), &[40.0, 40.0, 36.0, 24.0]);
    near(&rect(fragments[1].rect), &[40.0, 64.0, 10.0, 24.0]);
    assert_eq!(hit_link(&fragments, [67.0, 52.0]).unwrap().span_index, 0);
    assert!(hit_link(&fragments, [51.0, 70.0]).is_none());
    assert_eq!(parsed.links()[0].char_range, 0..3);

    let icon = parse_rich_text_with_sprites("<link=solo><size=30><sprite=coin></size></link>", &[COIN]);
    let run = run(icon.text(), 120.0);
    let shape = engine.shape_canvas_rich_text(&icon, run, CANVAS.into());
    assert_eq!(icon.links()[0].char_range, 0..1);
    let item = &shape.canvas_inline_sprites(&icon, run, CANVAS)[0];
    near(&[item.font_size, item.rect.width, item.rect.height], &[30.0, 24.0, 18.0]);
    assert_eq!(shape.metrics().glyph_count, 0);
    assert!(hit_link(&link_hit_segments(&icon, &shape.canvas_geometry(run, CANVAS), 1.0), [49.0, 52.0]).is_some());
}

#[test]
fn inline_sprites_semantics_literal_fallback_bounds_and_dedup() {
    use RichTextDiagnosticCode::*;
    let source = r#"<color=#f00>A</color><link=x><SpRiTe=coin><sprite=dec></link> \<sprite=coin> <sprite=Coin><SPRITE=Coin><sprite="coin"></sprite> <sprite=bad>"#;
    let bad = InlineSpriteBinding { key: "bad", width_em: f32::NAN, ..COIN };
    let parsed = parse_rich_text_with_sprites(source, &[COIN, InlineSpriteBinding { key: "dec", alt: "", ..COIN }, bad]);
    assert_eq!(parsed.semantic_text(), r#"A金币 <sprite=coin> <sprite=Coin><SPRITE=Coin><sprite="coin"></sprite> <sprite=bad>"#);
    assert_eq!(parsed.inline_sprites().len(), 2);
    assert_eq!(parsed.links()[0].char_range, 1..3);
    assert_eq!(parsed.diagnostics().iter().map(|diag| diag.code).collect::<Vec<_>>(), [UnknownSpriteBinding, InvalidSpriteTag, InvalidSpriteTag, InvalidSpriteBinding]);
    assert!(parse_rich_text(source).inline_sprites().is_empty());
    assert_eq!(parse_rich_text("<sprite=coin>").text(), "<sprite=coin>");
    for (len, legal) in [(1, true), (64, true), (65, false)] {
        let key = "a".repeat(len);
        let source = format!("<sprite={key}>");
        let parsed = parse_rich_text_with_sprites(&source, &[InlineSpriteBinding { key: &key, ..COIN }]);
        assert_eq!(parsed.inline_sprites().len(), usize::from(legal));
        if !legal { assert_eq!(parsed.diagnostics()[0].code, InvalidSpriteTag); }
    }
    let oversized_alt = "你".repeat(86);
    for alt in [oversized_alt.as_str(), "a\u{2028}b"] {
        let parsed = parse_rich_text_with_sprites("<sprite=coin>", &[InlineSpriteBinding { alt, ..COIN }]);
        assert_eq!(parsed.diagnostics()[0].code, InvalidSpriteBinding);
        assert_eq!(parsed.semantic_text(), "<sprite=coin>");
    }

    let keys: Vec<_> = (0..65).map(|i| format!("key_{i}")).collect();
    let bindings: Vec<_> = keys.iter().map(|key| InlineSpriteBinding { key, ..COIN }).collect();
    let parsed = parse_rich_text_with_sprites("<sprite=key_63><sprite=key_64>", &bindings);
    assert_eq!(parsed.inline_sprites()[0].key, "key_63");
    assert_eq!(parsed.diagnostics()[0].code, UnknownSpriteBinding);
    let source = "<sprite=coin>".repeat(258);
    let parsed = parse_rich_text_with_sprites(&source, &[COIN]);
    assert_eq!(parsed.inline_sprites().len(), 256);
    assert_eq!(parsed.diagnostics().len(), 1);
    assert_eq!(parsed.diagnostics()[0].code, SpriteInterpretationLimit);
    assert!(parsed.semantic_text().ends_with("<sprite=coin><sprite=coin>"));
}

#[test]
fn inline_sprites_cache_tracks_geometry_and_leaves_edit_contents_literal() {
    let mut engine = engine();
    let parsed = parse_rich_text_with_sprites("A<sprite=coin>B", &[COIN]);
    let metadata = parse_rich_text_with_sprites("A<sprite=rebound>B", &[InlineSpriteBinding { key: "rebound", alt: "", ..COIN }]);
    let reflow = parse_rich_text_with_sprites("A<sprite=coin>B", &[InlineSpriteBinding { width_em: 1.0, ..COIN }]);
    let run = run(parsed.text(), 100.0);
    let shaped = engine.shape_canvas_rich_text(&parsed, run, CANVAS.into());
    assert!(Arc::ptr_eq(&shaped, &engine.shape_canvas_rich_text(&metadata, run, CANVAS.into())));
    assert!(!Arc::ptr_eq(&shaped, &engine.shape_canvas_rich_text(&reflow, run, CANVAS.into())));
    let rebound = &shaped.canvas_inline_sprites(&metadata, run, CANVAS)[0];
    assert_eq!((rebound.key, rebound.source_range.clone()), ("rebound", 1..17));
    assert_eq!(metadata.semantic_text(), "AB");
    let edit = engine.shape_canvas_text("<sprite=coin>", 20.0, FontKind::Sans, CANVAS.into(), Some(100.0), true);
    assert!(edit.canvas_inline_sprites(&parsed, run, CANVAS).is_empty());
    assert!(edit.metrics().glyph_count > 1);

    let literal = parse_rich_text_with_sprites("A\u{fffc}<sprite=coin>B", &[COIN]);
    let shaped = engine.shape_canvas_rich_text(&literal, run, CANVAS.into());
    assert_eq!(shaped.canvas_inline_sprites(&literal, run, CANVAS)[0].logical_index, 2);
    assert_eq!(shaped.missing_codepoints(), &['\u{fffc}']);
}
