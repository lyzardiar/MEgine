use super::*;
use crate::{CanvasTextLayout, CharSpan, FontKind, RichTextDiagnosticCode::*, RichTextStyle, TextAlign, TextAlignV, TextEditLine, TextEngine, TextRun, parse_rich_text, escape_rich_text};

#[test]
fn rich_typography_restores_nested_styles_and_exposes_only_paired_wrappers() {
    let source = "<B>A<link=id><i><cspace=1.5px>中\n<cspace=0>X</cspace>Y</cspace></i></link>Z</B>!";
    let parsed = parse_rich_text(source);
    assert_eq!(parsed.text(), "A中\nXYZ!");
    assert!(parsed.diagnostics().is_empty());
    assert_eq!(parsed.links()[0].char_range, 1..5);
    let runs = parsed.styles();
    assert_eq!(runs.len(), 5);
    assert!(runs.iter().all(|run| run.style.bold));
    assert!(!runs[0].style.italic && !runs[4].style.italic);
    assert_eq!(&parsed.text()[runs[1].byte_range.clone()], "中\n");
    assert_eq!(runs[1].style, RichTextStyle { bold: true, italic: true, spacing_px: Some(1.5), ..Default::default() });
    assert_eq!(runs[2].style.spacing_px, Some(0.0));
    assert_eq!(runs[3].style, runs[1].style);
    let pairs = crate::rich_text_wrappers(source);
    assert_eq!(pairs.len(), 4);
    assert_eq!(&source[pairs[0].0.clone()], "<cspace=0>");
    assert_eq!(&source[pairs[3].1.clone()], "</B>");
    let adjacent = "<b>A</b><b>B</b>";
    assert_eq!(crate::rich_text_wrappers(adjacent), vec![(0..3, 4..8), (8..11, 12..16)]);
    assert!(crate::rich_text_wrappers(r#"\<b\>literal\</b\><link="x<i>">a</link>"#).is_empty());
    assert_eq!(parse_rich_text(&escape_rich_text(source)).text(), source);
    assert_eq!(crate::parse_inline_sprites(source, &[]).text(), source);
    let unknown = "<underline>A</underline><bold>unhandled</bold>";
    assert_eq!(parse_rich_text(unknown).text(), unknown);
    for value in ["-1", "129px", "NaN", "inf", "1em", "2%", "px", ""] {
        let input = format!("<cspace={value}>X</cspace>");
        let parsed = parse_rich_text(&input);
        assert_eq!(parsed.text(), input);
        assert_eq!(parsed.diagnostics()[0].code, InvalidSpacing);
        assert!(crate::rich_text_wrappers(&input).is_empty());
    }
    for input in ["<b=2>x</b>", "<i>x", "<b><i>x</b></i>"] {
        let parsed = parse_rich_text(input);
        assert_eq!(parsed.text(), input);
        assert!(!parsed.diagnostics().is_empty());
        assert!(crate::rich_text_wrappers(input).is_empty());
    }
}

#[test]
fn rich_decoration_parses_nested_wrappers_and_restores_flags() {
    let source = "A<U>中<s>B</s><u>C</u>D</U><s>E</s>F";
    let parsed = parse_rich_text(source);
    assert_eq!(parsed.text(), "A中BCDEF");
    assert!(parsed.diagnostics().is_empty());
    assert_eq!(parsed.styles().iter().map(|run| (&parsed.text()[run.byte_range.clone()], run.style.underline, run.style.strikethrough))
        .collect::<Vec<_>>(), [("中", true, false), ("B", true, true), ("CD", true, false), ("E", false, true)]);
    let pairs = crate::rich_text_wrappers(source);
    assert_eq!(pairs.iter().map(|(open, close)| (&source[open.clone()], &source[close.clone()])).collect::<Vec<_>>(),
        [("<s>", "</s>"), ("<u>", "</u>"), ("<U>", "</U>"), ("<s>", "</s>")]);
    assert_eq!(crate::parse_inline_sprites(source, &[]).text(), source);
    assert_eq!(parse_rich_text(&escape_rich_text(source)).text(), source);
    for input in ["<u=1>x</u>", "<s>x", "<u><s>x</u></s>", "</u>"] {
        let invalid = parse_rich_text(input);
        assert_eq!(invalid.text(), input);
        assert!(!invalid.diagnostics().is_empty() && invalid.styles().is_empty());
    }
}

#[test]
fn rich_decoration_preserves_shaping_and_visible_cache_boundaries() {
    let mut engine = TextEngine::new();
    let plain = parse_rich_text("<b>fi</b> AB");
    let decorated = parse_rich_text("<b><u>f</u>i</b> <s>A</s>B");
    let run = TextRun { text: plain.text(), font_size: 20.0, font: FontKind::Sans, color: [1.0; 4],
        rect: UiRect { x: 0.0, y: 0.0, width: 38.0, height: 30.0 }, clip: [0.0, 0.0, 38.0, 30.0], align: TextAlign::Left, ellipsis: false };
    let layout = CanvasTextLayout { line_height_scale: 1.25, vertical: TextAlignV::Top, wrap: false, pixel_perfect: false };
    let shaped = engine.shape_canvas_rich_text(&plain, run, layout.into());
    assert!(std::sync::Arc::ptr_eq(&shaped, &engine.shape_canvas_rich_text(&decorated, run, layout.into())));
    let overflow = crate::CanvasVisibleOverflow::Ellipsis;
    let visible = engine.shape_canvas_visible_text(Some(&plain), run, layout.into(), overflow);
    let decorated = engine.shape_canvas_visible_text(Some(&decorated), run, layout.into(), overflow);
    assert!(std::sync::Arc::ptr_eq(&visible.shared_layout(), &decorated.shared_layout()));
}

#[test]
fn canvas_text_links_parser_p01_to_p12() {
    let long = format!("<link=\"{}\">超长</link>", "a".repeat(257));
    let cases: &[(&str, &str, &[(u32, &str, std::ops::Range<usize>)], &[_])] = &[
        ("前往<link=town_01>晨歌镇</link>补给", "前往晨歌镇补给", &[(0, "town_01", 2..5)], &[]),
        (r#"<LINK="item:42/sword">霜刃</LINK>"#, "霜刃", &[(0, "item:42/sword", 0..2)], &[]),
        (r#"<link="a">甲</link><link="a">乙</link>"#, "甲乙", &[(0, "a", 0..1), (1, "a", 1..2)], &[]),
        (r#"<link="s"><color=#FF3355><size=30>暴击</size></color></link>"#, "暴击", &[(0, "s", 0..2)], &[]),
        (r#"\<link="esc"\>字面\</link\> <link="ok">真链</link>"#, r#"<link="esc">字面</link> 真链"#, &[(0, "ok", 22..24)], &[]),
        (r#"<link="">空标识</link>"#, r#"<link="">空标识</link>"#, &[], &[EmptyLinkId]),
        (&long, &long, &[], &[LinkIdTooLong]),
        ("<link=bad space>含空格未加引号</link>", "<link=bad space>含空格未加引号</link>", &[], &[InvalidLinkId]),
        (r#"<link="out">外<link="in">内</link>尾</link>"#, r#"外<link="in">内</link>尾"#, &[(0, "out", 0..21)], &[NestedLinkNotAllowed]),
        (r#"<link="a"><color=#FF0000>错位</link></color>"#, r#"<link="a"><color=#FF0000>错位</link></color>"#, &[], &[MismatchedCloseTag]),
        (r#"悬空闭合</link>与未闭合<link="u">尾部"#, r#"悬空闭合</link>与未闭合<link="u">尾部"#, &[], &[OrphanCloseTag, UnclosedTag]),
        (r#"<link="empty"></link>后续"#, "后续", &[], &[]),
    ];
    for (index, (source, visible, spans, codes)) in cases.iter().enumerate() {
        let parsed = parse_rich_text(source);
        assert_eq!(parsed.text(), *visible, "P-{:02}", index + 1);
        let spans_actual = parsed.links().iter().map(|span| (span.span_index, span.link_id.as_str(), span.char_range.clone())).collect::<Vec<_>>();
        assert_eq!(spans_actual, *spans, "P-{:02}", index + 1);
        assert_eq!(parsed.diagnostics().iter().map(|diag| diag.code).collect::<Vec<_>>(), *codes, "P-{:02}", index + 1);
    }
}

#[test]
fn canvas_text_links_utf8_positions_and_style_stack() {
    let source = "甲\r\n🦀<link=>空</link>乙";
    let parsed = parse_rich_text(source);
    let diag = &parsed.diagnostics()[0];
    assert_eq!(diag.code, EmptyLinkId);
    assert_eq!(&source[diag.byte_range.clone()], "<link=>");
    assert_eq!(diag.line_column(source), Some((2, 2)));
    assert_eq!(parse_rich_text("甲\r</link>").diagnostics()[0].line_column("甲\r</link>"), Some((2, 1)));
    let boundary = format!("{}x", "字".repeat(85));
    // Keep the combining mark as one scalar even when it shares a shaped cluster.
    let source = format!("🦀<link='{boundary}'>e\u{0301}字</link><link=\"{boundary}x\">溢出</link>");
    let parsed = parse_rich_text(&source);
    assert_eq!(parsed.links()[0].link_id.len(), 256);
    assert_eq!(parsed.links()[0].char_range, 1..4);
    assert_eq!(&parsed.text()[parsed.byte_range(1..4).unwrap()], "e\u{0301}字");
    assert_eq!(parsed.diagnostics()[0].code, LinkIdTooLong);
    for (count, valid) in [(128, true), (129, false)] {
        let parsed = parse_rich_text(&format!("<link={}>X</link>", "a".repeat(count)));
        assert_eq!(!parsed.links().is_empty(), valid);
    }
    let parsed = parse_rich_text(r#"<LINK='Quest_\'A\\B'>甲</LINK>"#);
    assert_eq!(parsed.links()[0].link_id, "Quest_'A\\B");
    let mixed = r#"字面 <link="Bad">连结</link> \ >"#;
    let parsed = parse_rich_text(&escape_rich_text(mixed));
    assert_eq!(parsed.text(), mixed);
    assert!(parsed.links().is_empty() && parsed.diagnostics().is_empty());

    let parsed = parse_rich_text("<color=#F00>甲<size=30><link=x>乙</link></size>丙</color>丁");
    assert_eq!(parsed.text(), "甲乙丙丁");
    for (run, bytes, size) in [(&parsed.styles()[0], 0..3, None), (&parsed.styles()[1], 3..6, Some(30.0)), (&parsed.styles()[2], 6..9, None)] {
        assert_eq!(run.byte_range, bytes);
        assert_eq!(run.style, RichTextStyle { color: Some([255, 0, 0, 255]), size, ..Default::default() });
    }
    for input in [r#"<link="a<b>">原文</link>"#, r#"<link="a>b">原文</link>"#, "<color=#错误>原文</color>", "<size=NaN>原文</size>"] {
        let parsed = parse_rich_text(input);
        assert_eq!(parsed.text(), input);
        assert_eq!(parsed.diagnostics().len(), 1);
    }
}

fn synthetic_line(start: usize, end: usize, top: f32) -> TextEditLine {
    let spans = (start..end).enumerate().map(|(i, index)| CharSpan { index, leading: i as f32 * 10.0, trailing: (i + 1) as f32 * 10.0 }).collect();
    TextEditLine { x: 0.0, top, height: 20.0, baseline: top + 18.0, start, end, spans }
}

#[test]
fn canvas_text_links_geometry_trims_wrap_spaces_preserves_internal_spaces_and_is_half_open() {
    let parsed = parse_rich_text("<link=a>A B \tC D</link><link=b>尾</link>外");
    let geometry = TextEditLayout::new(vec![synthetic_line(0, 5, 10.0), synthetic_line(5, 10, 30.0)], parsed.text());
    let segments = link_hit_segments(&parsed, &geometry, 2.0);
    assert_eq!(segments.iter().map(|s| (s.span_index, s.line_index, s.rect.width)).collect::<Vec<_>>(), [(0, 0, 30.0), (0, 1, 30.0), (1, 1, 10.0)]);
    assert_eq!(segments[0].underline_y, 28.0);
    assert!(hit_link(&segments, [15.0, 10.0]).is_some());
    assert!(hit_link(&segments, [30.0, 15.0]).is_none());
    assert!(hit_link(&segments, [45.0, 15.0]).is_none());
    assert_eq!(hit_link(&segments, [0.0, 30.0]).unwrap().line_index, 1);
    assert_eq!(hit_link(&segments, [30.0, 30.0]).unwrap().span_index, 1);
    for point in [[40.0, 35.0], [0.0, 9.0], [0.0, 50.0]] { assert!(hit_link(&segments, point).is_none()); }
}

#[test]
fn canvas_text_links_real_shape_reuses_wrapping_and_alignment_with_styles() {
    let mut engine = TextEngine::new();
    let parsed = parse_rich_text("<link=a>甲</link><link=b><color=#123456><size=32>乙</size></color></link>");
    let mut run = TextRun { text: parsed.text(), font_size: 16.0, font: FontKind::Sans, color: [1.0; 4],
        rect: UiRect { x: 15.0, y: 10.0, width: 200.0, height: 100.0 }, clip: [0.0, 0.0, 400.0, 400.0], align: TextAlign::Center, ellipsis: false };
    let canvas = CanvasTextLayout { line_height_scale: 1.25, vertical: TextAlignV::Bottom, wrap: true, pixel_perfect: false };
    let shape = engine.shape_canvas_rich_text(&parsed, run, canvas.into());
    assert!(shape.metrics().height >= 32.0);
    let geometry = shape.canvas_geometry(run, canvas);
    let segments = link_hit_segments(&parsed, &geometry, 1.0);
    assert_eq!(segments.len(), 2);
    assert!(segments[0].rect.x > run.rect.x);
    assert!((segments[0].rect.y + segments[0].rect.height - (run.rect.y + run.rect.height)).abs() < 0.01);
    assert_eq!(hit_link(&segments, [segments[1].rect.x, segments[1].rect.y]).unwrap().span_index, 1);
    assert_eq!(segments[0].rect.x + segments[0].rect.width, segments[1].rect.x);
    assert!(std::sync::Arc::ptr_eq(&shape, &engine.shape_canvas_rich_text(&parsed, run, canvas.into())));

    let parsed = parse_rich_text("<link=wrap>Open Map Then Travel</link>");
    run.text = parsed.text();
    run.rect.width = 65.0;
    run.align = TextAlign::Right;
    let shape = engine.shape_canvas_rich_text(&parsed, run, canvas.into());
    let geometry = shape.canvas_geometry(run, canvas);
    let segments = link_hit_segments(&parsed, &geometry, 1.0);
    assert!(segments.len() > 1);
    assert_eq!(segments.len(), shape.metrics().line_count);
    assert!(segments.windows(2).all(|rows| rows[0].rect.y + rows[0].rect.height <= rows[1].rect.y));
}
