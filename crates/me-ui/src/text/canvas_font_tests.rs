use super::*;
use crate::canvas_font::{CanvasFontFace, CanvasFontFaceKey, CanvasFontQuery};
use me_base::AssetGuid;
use me_gpu::GpuDeviceConfig;
use std::collections::BTreeMap;

#[path = "overflow_tests.rs"]
mod overflow_tests;

const CANVAS: CanvasTextLayout = CanvasTextLayout { line_height_scale: 1.25, vertical: TextAlignV::Top, wrap: true, pixel_perfect: false };
const BUILTIN: &[u8] = include_bytes!("../../assets/fonts/engine-builtin-sans.ttf");

fn face_key(id: u8, face_index: u32) -> CanvasFontFaceKey {
    CanvasFontFaceKey { guid: AssetGuid([id; 16]), face_index }
}

fn canvas_fonts(faces: Vec<CanvasFontFace>, project_stack: Vec<CanvasFontFaceKey>) -> TextEngine {
    let mut engine = TextEngine::new();
    engine.canvas_registry = CanvasFontRegistry::new(CanvasFontCatalog {
        faces, project_stack, allow_system_fallback: false,
    }, engine.editor_font_system.db());
    engine
}

fn query(stack: &[CanvasFontFaceKey]) -> CanvasTextStyle<'_> {
    CanvasTextStyle { layout: CANVAS, fonts: CanvasFontQuery { stack, entity_or_context: "input", entity_bits: 41 } }
}

fn run(text: &str, width: f32) -> TextRun<'_> {
    TextRun {
        text, font_size: 20.0, font: FontKind::Sans, color: [1.0; 4], align: TextAlign::Left, ellipsis: false,
        rect: UiRect { x: 0.0, y: 0.0, width, height: 100.0 }, clip: [0.0, 0.0, width, 100.0],
    }
}

fn near(value: f32, expected: f32) {
    assert!((value - expected).abs() < 0.002, "got {value}, expected {expected}");
}

#[test]
fn rich_typography_tracks_logical_pixels_and_isolates_shape_and_raster_cache_keys() {
    let face = face_key(1, 0);
    let mut engine = canvas_fonts(vec![make_face(face, "AB", 500, 500, 800, 200, 400)], vec![face]);
    let shape = |engine: &mut TextEngine, source: &str, width| {
        let parsed = crate::parse_rich_text(source);
        engine.shape_canvas_rich_text(&parsed, run(parsed.text(), width), query(&[]))
    };
    let plain = shape(&mut engine, "AB", 200.0);
    let bold = shape(&mut engine, "<b>AB</b>", 200.0);
    let italic = shape(&mut engine, "<i>AB</i>", 200.0);
    let spaced = shape(&mut engine, "<cspace=2px>AB</cspace>", 200.0);
    near(plain.metrics.width, 20.0);
    near(spaced.metrics.width, 24.0);
    near(shape(&mut engine, "<cspace=2px>A<size=30>B</size></cspace>", 200.0).metrics.width, 29.0);
    near(shape(&mut engine, "<cspace=2>A?</cspace>", 200.0).metrics.width, 24.0);
    assert_eq!(shape(&mut engine, "<cspace=2>AB</cspace>", 21.0).metrics.line_count, 2);
    assert!(Arc::ptr_eq(&spaced, &shape(&mut engine, "<cspace=2>AB</cspace>", 200.0)));
    let key = |layout: &CachedLayout| layout.runs[0].glyphs[0].0;
    assert_eq!(key(&plain).font_weight, cosmic_text::Weight::NORMAL);
    assert_eq!(key(&bold).font_weight, cosmic_text::Weight::BOLD);
    assert_eq!(key(&bold).font_id, key(&plain).font_id);
    assert!(key(&italic).flags.contains(cosmic_text::CacheKeyFlags::FAKE_ITALIC));
    assert!(!key(&plain).flags.contains(cosmic_text::CacheKeyFlags::FAKE_ITALIC));
    let mut swash = cosmic_text::SwashCache::new();
    let mut pixels = |layout: &CachedLayout| {
        let key = key(layout);
        let fonts = &mut engine.canvas_registry.system;
        let img = swash.get_image(fonts, key).as_ref().unwrap();
        super::raster::mask_rgba(fonts, key, img.placement.width, &img.data)
    };
    let regular = pixels(&plain);
    let heavy = pixels(&bold);
    assert!(heavy.0 > regular.0);
    let coverage = |pixels: &[u8]| pixels.chunks_exact(4).map(|rgba| u64::from(rgba[3])).sum::<u64>();
    assert!(coverage(&heavy.1) > coverage(&regular.1));
    assert_ne!(pixels(&italic), regular);
    assert_eq!(pixels(&plain), regular);
}

#[test]
fn rich_typography_keeps_static_face_ligatures_inside_matching_style_boundaries() {
    let primary = face_key(1, 0);
    let font = make_face_with_ligature(primary, "fiF", 500, 500, 750, 250, 400, Some(750));
    let mut engine = canvas_fonts(vec![font], vec![primary]);
    for (source, expected) in [("<b>fi</b>", 1), ("<b>f</b>i", 2), ("f<b>i</b>", 2), ("<i>f</i>i", 2)] {
        let parsed = crate::parse_rich_text(source);
        let layout = engine.shape_canvas_rich_text(&parsed, run(parsed.text(), 100.0), query(&[]));
        assert_eq!(layout.metrics.glyph_count, expected, "{source}");
        assert!(layout.runs[0].glyphs.iter().all(|g| g.0.font_id == engine.canvas_registry.faces[0].id));
    }
}

#[test]
fn rich_typography_emits_distinct_cached_glyph_quads_for_static_faces() {
    let primary = face_key(1, 0);
    let mut engine = canvas_fonts(vec![make_face(primary, "A", 500, 500, 800, 200, 400)], vec![primary]);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut atlas = GlyphAtlas::new(&gpu, 512);
    let mut paint = |source: &str| {
        let parsed = crate::parse_rich_text(source);
        let run = run(parsed.text(), 200.0);
        let style = query(&[]);
        let layout = engine.shape_canvas_rich_text(&parsed, run, style);
        let mut quads = Vec::new();
        engine.emit_shaped_canvas_rich_text(&gpu, &mut atlas, run, style, &layout, &mut quads, |_, color| color);
        assert_eq!(quads.len(), 2);
        quads
    };
    let plain = paint("AA");
    let bold = paint("<b>AA</b>");
    let italic = paint("<i>AA</i>");
    let spaced = paint("<cspace=3px>AA</cspace>");
    assert!(bold[0].bounds[2] > plain[0].bounds[2]);
    assert_ne!(bold[0].uv_rect, plain[0].uv_rect);
    assert_ne!(italic[0].uv_rect, plain[0].uv_rect);
    near(spaced[1].bounds[0] - plain[1].bounds[0], 3.0);
    assert_eq!(paint("AA")[0].uv_rect, plain[0].uv_rect);
}

#[test]
fn canvas_font_stack_isolated_combining_and_joined_clusters() {
    let primary = face_key(1, 0);
    let fallback = face_key(2, 0);
    let unrelated = face_key(3, 0);
    let mut engine = canvas_fonts(vec![
        make_face(primary, "A👩 ", 500, 620, 750, 250, 400),
        make_face(fallback, "A\u{301}👩💻\u{1f1e8}\u{1f1f3}", 1000, 500, 980, 330, 700),
        make_face(unrelated, "龘💻", 1000, 500, 800, 200, 400),
    ], Vec::new());
    let primary_id = engine.canvas_registry.faces[0].id;
    let fallback_id = engine.canvas_registry.faces[1].id;
    for cluster in ["A\u{301}", "👩‍💻", "🇨🇳"] {
        let shaped = engine.shape_canvas_text(cluster, 20.0, FontKind::Sans, query(&[primary, fallback]), None, true);
        assert!(!shaped.runs[0].glyphs.is_empty(), "{cluster}");
        assert!(shaped.runs[0].glyphs.iter().all(|(glyph, _, _)| glyph.font_id == fallback_id), "{cluster}");
        assert!(shaped.missing_codepoints().is_empty());
    }
    let tier_two = engine.shape_canvas_text("A\u{301}", 20.0, FontKind::Sans, query(&[primary]), None, false);
    assert_eq!(tier_two.runs[0].glyphs.len(), 1);
    assert_eq!(tier_two.runs[0].glyphs[0].0.font_id, primary_id);
    near(tier_two.metrics.width, 10.0);
    let no_roam = engine.shape_canvas_text("👩‍💻龘\u{200b}\u{feff}", 20.0, FontKind::Sans, query(&[primary]), None, true);
    assert_eq!(no_roam.missing_codepoints(), &['👩', '💻', '龘']);
    assert!(no_roam.runs[0].glyphs.iter().all(|(glyph, _, _)| glyph.glyph_id == 0 && glyph.font_id == primary_id));
    near(no_roam.metrics.width, 37.2);
    let spans = &no_roam.runs[0].edit_line.as_ref().unwrap().spans;
    assert_eq!(spans.iter().map(|span| span.index).collect::<Vec<_>>(), [0, 2, 3]);
    for span in spans { near(span.trailing - span.leading, 12.4); }
    assert_eq!(engine.take_canvas_missing_glyph_diagnostics().len(), 3);
    let again = engine.shape_canvas_text("👩‍💻龘\u{200b}\u{feff}", 20.0, FontKind::Sans, query(&[primary, primary]), None, true);
    assert!(Arc::ptr_eq(&no_roam, &again));
    assert!(engine.take_canvas_missing_glyph_diagnostics().is_empty());
}

#[test]
fn canvas_font_stack_selected_collection_face_and_native_baseline() {
    let key = face_key(1, 1);
    let fallback = face_key(2, 0);
    let first = make_face(face_key(1, 0), "X", 800, 500, 950, 350, 400);
    let second = make_face(key, "A ", 500, 600, 750, 250, 700);
    let bytes = make_collection(&[&first.bytes, &second.bytes]).into();
    let mut engine = canvas_fonts(vec![CanvasFontFace { key, bytes }, make_face(fallback, "中\u{3000}", 1000, 500, 980, 330, 400)], vec![key, fallback]);
    assert_eq!(engine.canvas_registry.system.db().faces().count(), 4);
    let info = engine.canvas_registry.system.db().face(engine.canvas_registry.faces[0].id).unwrap();
    assert_eq!((info.index, info.weight.0), (1, 700));
    let latin = engine.shape_canvas_text("A", 20.0, FontKind::Sans, query(&[]), None, false);
    let mixed = engine.shape_canvas_text("A中\u{3000}X", 20.0, FontKind::Sans, query(&[]), None, false);
    near(mixed.metrics.width, 62.0);
    near(latin.lines().next().unwrap().2, 17.5);
    assert_eq!(latin.lines().next().unwrap().2, mixed.lines().next().unwrap().2);
    assert_eq!(mixed.missing_codepoints(), &['X']);
    assert_eq!(mixed.runs[0].glyphs[2].0.font_id, engine.canvas_registry.faces[0].id);
    assert_eq!(mixed.runs[0].glyphs[2].0.glyph_id, 0);
}

#[test]
fn canvas_font_stack_crlf_edit_and_sentinel_advance() {
    let key = face_key(1, 0);
    let mut engine = canvas_fonts(vec![make_face(key, "A", 500, 0, 800, 200, 400)], vec![key]);
    let text = "A龘B\r\nX\n\n";
    let style = query(&[]);
    let layout = engine.shape_canvas_text(text, 20.0, FontKind::Sans, style, Some(150.0), true);
    assert_eq!((layout.metrics.line_count, layout.metrics.height), (4, 100.0));
    let geometry = engine.layout_canvas_edit_text_with_fonts(run(text, 150.0), style);
    assert_eq!(geometry.lines.iter().map(|l| (l.start, l.end)).collect::<Vec<_>>(), [(0, 3), (5, 6), (7, 7), (8, 8)]);
    let sentinel = engine.canvas_registry.faces[engine.canvas_registry.sentinel].id;
    assert_eq!(layout.runs[0].glyphs[1].0.font_id, sentinel);
    let mut swash = cosmic_text::SwashCache::new();
    let raster = swash.get_image(&mut engine.canvas_registry.system, layout.runs[0].glyphs[1].0).as_ref().unwrap();
    let (w, h) = (raster.placement.width as usize, raster.placement.height as usize);
    assert_eq!((w, h), (8, 16));
    assert_eq!(raster.data[(h / 2) * w + w / 2], 0);
    assert!(raster.data.contains(&255));
    near(geometry.selection_rects(1..2)[0].width, 10.0);
    assert_eq!(geometry.hit_test([11.0, 10.0]), Some(1));
    assert_eq!(geometry.hit_test([19.0, 10.0]), Some(2));
    assert!(Arc::ptr_eq(&layout, &engine.shape_canvas_text(text, 20.0, FontKind::Sans, style, Some(150.0), true)));
    let diagnostics = engine.take_canvas_missing_glyph_diagnostics();
    assert_eq!(diagnostics.iter().map(|d| d.char_repr).collect::<Vec<_>>(), ['龘', 'B', 'X']);
    assert_eq!((&*diagnostics[0].tried_fonts, diagnostics[0].entity_bits), (&[key][..], 41));
    let empty = engine.shape_canvas_text("", 20.0, FontKind::Sans, style, None, true);
    assert_eq!((empty.metrics.line_count, empty.metrics.height), (1, 25.0));
    assert_eq!(engine.shape_canvas_text("", 20.0, FontKind::Sans, style, None, false).metrics.height, 0.0);
    assert!(!engine.supports_canvas_password_bullet(FontKind::Sans, style.fonts));
    assert!(engine.take_canvas_missing_glyph_diagnostics().is_empty());
    let mut no_project = canvas_fonts(Vec::new(), Vec::new());
    let builtin = no_project.shape_canvas_text("A\u{3000}\t龘", 20.0, FontKind::Sans, style, None, false);
    assert_eq!(builtin.missing_codepoints(), &['龘']);
    near(builtin.metrics.width, 50.0);
}

#[test]
fn canvas_font_snapshot_changes_wrap_and_keeps_shell_cache() {
    let primary = face_key(1, 0);
    let cjk = face_key(2, 0);
    let narrow = make_face(primary, "PlayOK ", 500, 500, 800, 200, 400);
    let wide = make_face(primary, "PlayOK ", 750, 500, 800, 200, 400);
    let cjk_face = make_face(cjk, "按钮测试", 1000, 500, 990, 200, 400);
    let catalog = |latin| CanvasFontCatalog { faces: vec![latin, cjk_face.clone()], project_stack: vec![primary, cjk], allow_system_fallback: false };
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut atlas = GlyphAtlas::new(&gpu, 512);
    let mut editor_atlas = GlyphAtlas::new(&gpu, 512);
    let mut engine = TextEngine::new();
    let shell = engine.shape_cached("Shell", 20.0, FontKind::Sans, 100.0, 100.0, LayoutMode::Widget);
    let mut shell_quads = Vec::new();
    engine.emit_text(&gpu, &mut editor_atlas, run("Shell", 100.0), &mut shell_quads);
    assert!(engine.set_canvas_font_catalog(catalog(narrow.clone()), &gpu, &mut atlas));
    let before = atlas.cache_stamp();
    assert!(!engine.set_canvas_font_catalog(catalog(narrow), &gpu, &mut atlas));
    let _ = engine.shape_canvas_text("龘", 20.0, FontKind::Sans, query(&[]), None, false);
    assert_eq!(engine.take_canvas_missing_glyph_diagnostics().len(), 1);
    let text = "Play 按钮测试 OK";
    let style = query(&[]);
    let before_layout = engine.shape_canvas_text(text, 20.0, FontKind::Sans, style, Some(85.0), false);
    let lines: Vec<_> = before_layout.lines().map(|(bytes, width, _)| (&text[bytes], width)).collect();
    assert_eq!(lines, [("Play 按钮", 85.0), ("测试 OK", 65.0)]);
    let mut quads = Vec::new();
    engine.emit_canvas_text_with_fonts(&gpu, &mut atlas, run(text, 85.0), style, false, &mut quads);
    assert_eq!(quads.len(), 10);
    assert!(Arc::ptr_eq(&before_layout, &engine.shape_canvas_text(text, 20.0, FontKind::Sans, style, Some(85.0), false)));
    assert!(engine.set_canvas_font_catalog(catalog(wide), &gpu, &mut atlas));
    assert_eq!(engine.canvas_font_epoch(), 2);
    assert_ne!(before, atlas.cache_stamp());
    let _ = engine.shape_canvas_text("龘", 20.0, FontKind::Sans, query(&[]), None, false);
    assert_eq!(engine.take_canvas_missing_glyph_diagnostics().len(), 1);
    let after_layout = engine.shape_canvas_text(text, 20.0, FontKind::Sans, style, Some(85.0), false);
    assert!(!Arc::ptr_eq(&before_layout, &after_layout));
    let lines: Vec<_> = after_layout.lines().map(|(bytes, width, _)| (&text[bytes], width)).collect();
    assert_eq!(lines, [("Play 按", 85.0), ("钮测试", 60.0), ("OK", 30.0)]);
    assert!(Arc::ptr_eq(&shell, &engine.shape_cached("Shell", 20.0, FontKind::Sans, 100.0, 100.0, LayoutMode::Widget)));
    let mut again = Vec::new();
    engine.emit_text(&gpu, &mut editor_atlas, run("Shell", 100.0), &mut again);
    assert_eq!(shell_quads.iter().map(|q| q.uv_rect).collect::<Vec<_>>(), again.iter().map(|q| q.uv_rect).collect::<Vec<_>>());
}

// Make isolated, deliberately tiny cmaps and different face metrics using the
// engine-owned outlines. Tests stay independent of installed operating-system fonts.
fn make_face(key: CanvasFontFaceKey, chars: &str, advance: u16, notdef: u16, ascent: i16, descent: i16, weight: u16) -> CanvasFontFace {
    make_face_with_ligature(key, chars, advance, notdef, ascent, descent, weight, None)
}

fn make_face_with_ligature(key: CanvasFontFaceKey, chars: &str, advance: u16, notdef: u16, ascent: i16, descent: i16, weight: u16, ligature_advance: Option<u16>) -> CanvasFontFace {
    let table_count = u16::from_be_bytes(BUILTIN[4..6].try_into().unwrap()) as usize;
    let mut tables: BTreeMap<[u8; 4], Vec<u8>> = BUILTIN[12..12 + 16 * table_count].chunks_exact(16).map(|entry| {
        let offset = read_u32(&entry[8..12]);
        let len = read_u32(&entry[12..16]);
        (entry[..4].try_into().unwrap(), BUILTIN[offset..offset + len].to_vec())
    }).collect();
    let write_metric = |table: &mut [u8], offset, value: i16| table[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
    let mut codepoints: Vec<_> = chars.chars().collect();
    codepoints.sort_unstable();
    codepoints.dedup();
    let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12, 0, 0];
    cmap.extend_from_slice(&(16 + 12 * codepoints.len() as u32).to_be_bytes());
    cmap.extend_from_slice(&[0; 4]);
    cmap.extend_from_slice(&(codepoints.len() as u32).to_be_bytes());
    for ch in codepoints {
        let id = if ch.is_ascii_graphic() || ch == ' ' { ch as u32 - 31 } else { 34 };
        cmap.extend_from_slice(&(ch as u32).to_be_bytes());
        cmap.extend_from_slice(&(ch as u32).to_be_bytes());
        cmap.extend_from_slice(&id.to_be_bytes());
    }
    tables.insert(*b"cmap", cmap);
    for (id, metric) in tables.get_mut(b"hmtx").unwrap().chunks_exact_mut(4).enumerate() {
        let width = match id { 0 => notdef, 1 => 250, _ => advance };
        metric[..2].copy_from_slice(&width.to_be_bytes());
    }
    if let Some(advance) = ligature_advance {
        // DFLT/liga, one type-4 lookup mapping f+i to the existing F glyph.
        let glyph = |byte: u8| u16::from(byte) - 31;
        let gsub = [
            1, 0, 10, 30, 44,
            1, 0x4446, 0x4c54, 8, 4, 0, 0, 0xffff, 1, 0,
            1, 0x6c69, 0x6761, 8, 0, 1, 0,
            1, 4, 4, 0, 1, 8, 1, 18, 1, 8, 1, 4, glyph(b'F'), 2, glyph(b'i'), 1, 1, glyph(b'f'),
        ].into_iter().flat_map(u16::to_be_bytes).collect();
        tables.insert(*b"GSUB", gsub);
        let offset = usize::from(glyph(b'F')) * 4;
        tables.get_mut(b"hmtx").unwrap()[offset..offset + 2].copy_from_slice(&advance.to_be_bytes());
    }
    write_metric(tables.get_mut(b"hhea").unwrap(), 4, ascent);
    write_metric(tables.get_mut(b"hhea").unwrap(), 6, -descent);
    let os2 = tables.get_mut(b"OS/2").unwrap();
    write_metric(os2, 4, weight as i16);
    write_metric(os2, 68, ascent);
    write_metric(os2, 70, -descent);
    let mut output = BUILTIN[..12].to_vec();
    let table_count = tables.len();
    output[4..6].copy_from_slice(&(table_count as u16).to_be_bytes());
    let mut body = Vec::new();
    for (tag, table) in tables {
        output.extend_from_slice(&tag);
        output.extend_from_slice(&[0; 4]); // OpenType shaping does not require checksums for these in-memory test faces.
        output.extend_from_slice(&((12 + 16 * table_count + body.len()) as u32).to_be_bytes());
        output.extend_from_slice(&(table.len() as u32).to_be_bytes());
        body.extend_from_slice(&table);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    output.extend_from_slice(&body);
    CanvasFontFace { key, bytes: output.into() }
}

fn make_collection(faces: &[&[u8]]) -> Vec<u8> {
    let mut collection = b"ttcf\0\x01\0\0".to_vec();
    collection.extend_from_slice(&(faces.len() as u32).to_be_bytes());
    collection.resize(12 + faces.len() * 4, 0);
    for (index, face) in faces.iter().enumerate() {
        let base = collection.len();
        collection[12 + index * 4..16 + index * 4].copy_from_slice(&(base as u32).to_be_bytes());
        collection.extend_from_slice(face);
        let count = u16::from_be_bytes(face[4..6].try_into().unwrap()) as usize;
        for entry in collection[base + 12..base + 12 + count * 16].chunks_exact_mut(16) {
            let offset = read_u32(&entry[8..12]) + base;
            entry[8..12].copy_from_slice(&(offset as u32).to_be_bytes());
        }
    }
    collection
}

fn read_u32(bytes: &[u8]) -> usize { u32::from_be_bytes(bytes.try_into().unwrap()) as usize }
