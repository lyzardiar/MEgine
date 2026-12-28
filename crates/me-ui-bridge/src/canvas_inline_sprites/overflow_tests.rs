use super::*;
use me_base::FontAssetRef;
use me_scene::{SceneName, UiCanvas, UiTextAlignH, UiTextAlignV, UiTextOverflow as Mode, UiTextLinks};

const FONT: &str = "assets/Fonts/MeTestLatin.ttf";
const CJK: &str = "assets/Fonts/MeTestCjk.ttf";
const SOURCE: &str = "A<link=\"claim\">中<sprite=coin>B</link><link=\"extra\">C</link>";
const VIEW: [u32; 2] = [320, 180];

// Reuse the fixed face's advances and outlines for the BiDi and marker probes.
// Only the scratch font's cmap changes. The Hebrew letters use A's outline and
// the ellipsis uses the period outline, so these checks need no system fonts.
fn with_overflow_cmap(mut font: Vec<u8>) -> Vec<u8> {
    let read = |at| u32::from_be_bytes(font[at..at + 4].try_into().unwrap());
    let count = u16::from_be_bytes(font[4..6].try_into().unwrap()) as usize;
    let entry = (12..12 + 16 * count).step_by(16).find(|&at| &font[at..at + 4] == b"cmap").unwrap();
    let cmap = read(entry + 8) as usize;
    let subtable = cmap + read(cmap + 8) as usize;
    assert_eq!(&font[subtable..subtable + 2], [0, 12]);
    let mut groups: Vec<_> = (0..read(subtable + 12) as usize).map(|i| {
        let at = subtable + 16 + i * 12;
        [read(at), read(at + 4), read(at + 8)]
    }).collect();
    let glyph = |ch| groups.iter().find_map(|&[start, end, glyph]| (start <= ch && ch <= end).then(|| glyph + ch - start)).unwrap();
    let (hebrew, period) = (glyph('A' as u32), glyph('.' as u32));
    groups.extend((0x05d0..=0x05d6).map(|ch| [ch, ch, hebrew]));
    groups.push([0x2026, 0x2026, period]);
    groups.sort_unstable_by_key(|group| group[0]);
    let mut replacement = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12, 0, 0];
    replacement.extend_from_slice(&(16 + 12 * groups.len() as u32).to_be_bytes());
    replacement.extend_from_slice(&[0; 4]);
    replacement.extend_from_slice(&(groups.len() as u32).to_be_bytes());
    replacement.extend(groups.into_iter().flatten().flat_map(u32::to_be_bytes));
    let sum = |data: &[u8]| data.chunks_exact(4).map(|bytes| u32::from_be_bytes(bytes.try_into().unwrap())).fold(0, u32::wrapping_add);
    let head = (12..12 + 16 * count).step_by(16).find(|&at| &font[at..at + 4] == b"head").unwrap();
    let adjustment = read(head + 8) as usize + 8;
    font.resize(font.len().next_multiple_of(4), 0);
    let offset = font.len() as u32;
    font[entry + 4..entry + 8].copy_from_slice(&sum(&replacement).to_be_bytes());
    font[entry + 8..entry + 12].copy_from_slice(&offset.to_be_bytes());
    font[entry + 12..entry + 16].copy_from_slice(&(replacement.len() as u32).to_be_bytes());
    font.extend(replacement);
    font[adjustment..adjustment + 4].fill(0);
    let checksum = 0xb1b0_afbau32.wrapping_sub(sum(&font));
    font[adjustment..adjustment + 4].copy_from_slice(&checksum.to_be_bytes());
    font
}

fn harness() -> Harness {
    let mut h = Harness::new();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-font-assets");
    let project = &h.project.0;
    fs::create_dir_all(project.join("assets/Fonts")).unwrap();
    for path in ["assets/Fonts/MeTestLatin.ttf.meta", CJK, "assets/Fonts/MeTestCjk.ttf.meta"] {
        fs::copy(fixtures.join(path), project.join(path)).unwrap();
    }
    fs::write(project.join(FONT), with_overflow_cmap(fs::read(fixtures.join(FONT)).unwrap())).unwrap();
    let settings = ProjectFontSettings { default_font: Some(FontAssetRef { path: FONT.into(), ..Default::default() }),
        fallback_fonts: vec![FontAssetRef { path: CJK.into(), ..Default::default() }], ..Default::default() };
    h.fonts = CanvasFontAssets::new(Arc::new(FontAssetIndex::scan(project).unwrap()), settings, &h.gpu, &mut h.glyphs);
    h
}

fn viewport() -> CanvasViewport { CanvasViewport::from_target(VIEW[0], VIEW[1], 1.0) }

fn set_text(world: &mut World, label: Entity, source: &str, size: [f32; 2], mode: Mode) {
    world.entity_mut(label).insert(mode);
    let mut text = world.get_mut::<UiText>(label).unwrap();
    text.text = source.into();
    text.wrap = false;
    world.get_mut::<RectTransform>(label).unwrap().size_delta = size;
}

fn click(runtime: &mut CanvasRuntime, world: &mut World, point: [f32; 2]) -> Option<String> {
    route(runtime, world, PointerAction::Press(Left), point);
    route(runtime, world, PointerAction::Release(Left), point).link_click.map(|click| click.link_id)
}

#[test]
fn text_overflow_to04_rtl_links_and_marker_use_distinct_paint_and_hit_geometry() {
    let mut h = harness();
    let (mut world, mut runtime, ids) = h.load("InlineLink", viewport());
    let label = ids[&21];
    set_text(&mut world, label, "אב<link=\"mixed\">ג1</link>2דהוז", [80.0, 24.0], Mode::Ellipsis);
    world.get_mut::<UiText>(label).unwrap().h_align = UiTextAlignH::Right;
    world.get_mut::<UiTextLinks>(label).unwrap().underline = true;
    world.entity_mut(ids[&20]).insert(CanvasGroup { alpha: 0.75, ..Default::default() });
    runtime.layout_frame(&mut world, viewport());
    let frame = runtime.frame();
    let visible = frame.text_overflow(label).unwrap();
    assert_eq!(visible.text_rect(), rect(0.0, 0.0, 80.0, 24.0));
    assert_eq!(visible.lines()[0].marker, Some(rect(0.0, 0.0, 10.0, 24.0)));
    let boxes: Vec<_> = frame.text_link_segments(label).iter().map(|part| part.rect).collect();
    assert_eq!(boxes, [rect(70.0, 40.0, 10.0, 24.0), rect(90.0, 40.0, 10.0, 24.0)]);
    assert_eq!(labels(&world, &runtime), ["אבג12דהוז"]);
    for (point, expected) in [([75.0, 52.0], Some("mixed")), ([95.0, 52.0], Some("mixed")), ([85.0, 52.0], None), ([45.0, 52.0], None)] {
        assert_eq!(click(&mut runtime, &mut world, point).as_deref(), expected);
    }
    assert_eq!(runtime.click_count(ids[&20]), 0);
    route(&mut runtime, &mut world, PointerAction::Press(Left), [55.0, 52.0]);
    let button = route(&mut runtime, &mut world, PointerAction::Release(Left), [55.0, 52.0]);
    assert_eq!(button.click.map(|click| (click.button, click.count)), Some((ids[&20], 1)));
    assert!(button.link_click.is_none());
    route(&mut runtime, &mut world, PointerAction::Press(Left), [55.0, 52.0]);
    assert!(route(&mut runtime, &mut world, PointerAction::Release(Left), [85.0, 52.0]).click.is_none());
    route(&mut runtime, &mut world, PointerAction::Press(Left), [85.0, 52.0]);
    assert!(route(&mut runtime, &mut world, PointerAction::Release(Left), [55.0, 52.0]).click.is_none());
    route(&mut runtime, &mut world, PointerAction::Press(Left), [75.0, 52.0]);
    let draws = runtime.draw_commands(&world, |_, _, _| None);
    let draw = draws.iter().find(|draw| draw.entity == label).unwrap();
    let mut glyphs = Vec::new();
    runtime.frame().emit_command_text(&h.gpu, &mut h.glyphs, draw, &mut glyphs);
    let marker = glyphs.iter().find(|glyph| glyph.bounds[0] < 50.0).unwrap();
    assert_eq!(marker.color, [1.0, 1.0, 1.0, 0.75]);
    assert!(glyphs.iter().any(|glyph| glyph.bounds[0] >= 70.0 && glyph.bounds[0] < 80.0 && glyph.color != marker.color));
    let image = h.capture(&world, &runtime, VIEW);
    for x in [45, 85] { assert_eq!(pixel(&image, VIEW[0], x, 59), BG); }
    for x in [75, 95] { assert_ne!(pixel(&image, VIEW[0], x, 59), BG); }
}

#[test]
fn text_overflow_to05_to07_sprite_hole_capture_and_semantic_fallback() {
    let mut h = harness();
    let (mut world, mut runtime, ids) = h.load("InlineLink", viewport());
    let label = ids[&21];
    set_text(&mut world, label, SOURCE, [48.0, 24.0], Mode::Ellipsis);
    runtime.layout_frame(&mut world, viewport());
    assert_eq!(runtime.frame().text_link_segments(label).iter().map(|part| part.rect).collect::<Vec<_>>(), [rect(50.0, 40.0, 20.0, 24.0)]);
    assert_eq!(runtime.frame().inline_sprite_probes(&world, label).count(), 0);
    assert_eq!(labels(&world, &runtime), ["A中金币BC"]);
    assert_eq!(click(&mut runtime, &mut world, [55.0, 52.0]).as_deref(), Some("claim"));
    assert!(click(&mut runtime, &mut world, [75.0, 52.0]).is_none());

    world.get_mut::<RectTransform>(label).unwrap().size_delta[0] = 56.0;
    runtime.layout_frame(&mut world, viewport());
    assert_eq!(runtime.frame().inline_sprite_probes(&world, label).next().unwrap().placement.rect, rect(70.0, 46.0, 16.0, 12.0));
    let image = h.capture(&world, &runtime, VIEW);
    assert_eq!(pixel(&image, VIEW[0], 71, 47), CYAN);
    assert_eq!(pixel(&image, VIEW[0], 77, 52), BG);
    let hole = [77.0, 52.0];
    assert_eq!(click(&mut runtime, &mut world, hole).as_deref(), Some("claim"));

    route(&mut runtime, &mut world, PointerAction::Press(Left), hole);
    world.get_mut::<RectTransform>(label).unwrap().size_delta[0] = 18.0;
    runtime.layout_frame(&mut world, viewport());
    assert!(runtime.frame().text_link_segments(label).is_empty());
    assert!(runtime.frame().text_overflow(label).unwrap().lines()[0].atoms.is_empty());
    assert_eq!(labels(&world, &runtime), ["A中金币BC"]);
    let cancels = runtime.take_pointer_cancels();
    assert_eq!(cancels.iter().filter_map(|event| event.link_cancel.as_ref()).map(|cancel| cancel.reason).collect::<Vec<_>>(), [CanvasLinkCancelReason::ClippedOrMovedOut]);
    runtime.layout_frame(&mut world, viewport());
    assert!(runtime.take_pointer_cancels().is_empty());
    world.get_mut::<RectTransform>(label).unwrap().size_delta[0] = 66.0;
    runtime.layout_frame(&mut world, viewport());
    assert!(runtime.frame().text_overflow(label).unwrap().lines()[0].marker.is_none());
    assert_eq!(runtime.frame().inline_sprite_probes(&world, label).count(), 1);
    let old_release = route(&mut runtime, &mut world, PointerAction::Release(Left), hole);
    assert!(old_release.link_click.is_none() && old_release.click.is_none());
    assert_eq!(click(&mut runtime, &mut world, [101.0, 52.0]).as_deref(), Some("extra"));
    assert!(route(&mut runtime, &mut world, PointerAction::Release(Left), [101.0, 52.0]).link_click.is_none());
    assert_eq!(runtime.click_count(ids[&20]), 0);

    world.get_mut::<RectTransform>(label).unwrap().size_delta[1] = 23.0;
    runtime.layout_frame(&mut world, viewport());
    assert!(runtime.frame().text_overflow(label).unwrap().lines().is_empty());
    assert_eq!(labels(&world, &runtime), ["ProbeButton"]);
}

#[test]
fn text_overflow_to06_multiline_and_fractional_clip_consistent_in_paint_input_and_a11y() {
    let mut h = harness();
    let (mut world, mut runtime, ids) = h.load("InlineLink", viewport());
    let label = ids[&21];
    set_text(&mut world, label, "A中\nB\nC", [40.0, 48.0], Mode::Ellipsis);
    for (height, count, marker) in [(48.0, 2, Some(rect(10.0, 24.0, 10.0, 24.0))), (47.0, 1, Some(rect(30.0, 0.0, 10.0, 24.0))), (23.0, 0, None)] {
        world.get_mut::<RectTransform>(label).unwrap().size_delta[1] = height;
        runtime.layout_frame(&mut world, viewport());
        let frame = runtime.frame();
        let lines = frame.text_overflow(label).unwrap().lines();
        assert_eq!(lines.len(), count);
        assert_eq!(lines.last().and_then(|line| line.marker), marker);
        assert_eq!(frame.text_intrinsic(label).unwrap().line_count, 3);
    }
    set_text(&mut world, label, "A中\n<link=b>B</link>\nC", [40.0, 30.0], Mode::Clip);
    runtime.layout_frame(&mut world, viewport());
    assert_eq!(click(&mut runtime, &mut world, [45.0, 69.0]).as_deref(), Some("b"));
    assert!(click(&mut runtime, &mut world, [45.0, 70.0]).is_none());
    let image = h.capture(&world, &runtime, VIEW);
    assert_ne!(pixel(&image, VIEW[0], 45, 69), BG);
    assert_eq!(pixel(&image, VIEW[0], 45, 70), BG);

    world.get_mut::<UiCanvas>(ids[&10]).unwrap().pixel_perfect = false;
    world.get_mut::<SceneName>(ids[&20]).unwrap().0 = "Fallback".into();
    {
        let mut text = world.get_mut::<UiText>(label).unwrap();
        text.h_align = UiTextAlignH::Center;
        text.v_align = UiTextAlignV::Middle;
    }
    for (source, size, inside, outside, name) in [
        ("<link=a>A</link>", [0.75, 24.0], [40.5, 52.5], [40.75, 52.5], "A"),
        ("<link=a><sprite=coin></link>", [16.0, 0.75], [41.5, 40.5], [41.5, 40.75], "金币"),
    ] {
        set_text(&mut world, label, source, size, Mode::Clip);
        runtime.layout_frame(&mut world, viewport());
        assert_eq!(click(&mut runtime, &mut world, inside).as_deref(), Some("a"));
        assert!(click(&mut runtime, &mut world, outside).is_none());
        assert_eq!(labels(&world, &runtime), [name]);
        let image = h.capture(&world, &runtime, VIEW);
        let (ink, adjacent) = if size[0] < 1.0 {
            ((40..64).any(|y| pixel(&image, VIEW[0], 40, y) != BG), (40..64).all(|y| pixel(&image, VIEW[0], 41, y) == BG))
        } else {
            ((40..56).any(|x| pixel(&image, VIEW[0], x, 40) != BG), (40..56).all(|x| pixel(&image, VIEW[0], x, 41) == BG))
        };
        let draws = runtime.draw_commands(&world, |_, _, _| None);
        let draw = draws.iter().find(|draw| draw.entity == label).unwrap();
        let mut quads = Vec::new();
        runtime.frame().emit_command_text_quads(&world, &h.gpu, &mut h.glyphs, draw, &mut Vec::new(), |quad| quads.push(quad.canvas_coverage_bounds()));
        assert!(ink && adjacent, "{size:?} ink={ink} adjacent={adjacent} clip={:?} quads={quads:?}", draw.clip);
    }
    world.get_mut::<RectTransform>(label).unwrap().size_delta[1] = 0.0;
    runtime.layout_frame(&mut world, viewport());
    assert!(runtime.frame().text_overflow(label).unwrap().lines().is_empty());
    assert_eq!(labels(&world, &runtime), ["Fallback"]);
}

#[test]
fn text_overflow_to06_projected_clip_and_image_mask_use_the_same_geometry() {
    use me_app::{App, CorePlugin};
    use me_base::Quat;
    use me_ecs::LocalTransform;
    use me_render::RenderPlugin;
    use me_scene::{CanvasRenderMode, RuntimeCanvasCameraBinding, restore_scene_snapshot};
    use me_scene_importer::load_scene_ron;

    let mut h = harness();
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-text-inline-sprites/assets/scenes/InlineLink.mscene.ron");
    let ids = restore_scene_snapshot(&mut app.world, &load_scene_ron(&fixture).unwrap());
    let (camera, root, mask, label) = (ids[&1], ids[&10], ids[&19], ids[&21]);
    app.world.insert_resource(h.fonts.clone());
    app.world.get_mut::<LocalTransform>(camera).unwrap().rotation = Quat::from_rotation_z(0.10).to_array();
    app.world.entity_mut(mask).insert((UiImage { sprite_path: SPRITE.into(), sprite_slice_id: 1, raycast_target: false, ..Default::default() },
        UiMask { enabled: true, show_mask_graphic: false, ..Default::default() }));
    set_text(&mut app.world, label, "A中\n<link=b>B</link>\nC", [40.0, 30.0], Mode::Clip);
    app.world.get_mut::<RectTransform>(label).unwrap().rotation_degrees = 6.0;
    h.sync(&mut app.world);
    assert!(CanvasMaskAssets::sync(&mut app.world, &mut h.renderer, &mut h.assets, &h.project.0));

    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut app.world);
    for mode in [CanvasRenderMode::ScreenSpaceCamera, CanvasRenderMode::WorldSpace] {
        let mut canvas = app.world.get_mut::<UiCanvas>(root).unwrap();
        canvas.render_mode = mode;
        canvas.camera_binding = RuntimeCanvasCameraBinding::bind(camera);
        canvas.world_pixels_per_unit = 18.0;
        canvas.pixel_perfect = false;
        app.world.get_mut::<RectTransform>(root).unwrap().size_delta = [320.0, 180.0];
        app.tick(0.0);
        let view = crate::CanvasView::from_extracted(1, viewport(), app.world.resource::<ExtractedScene>(), 4096);
        runtime.layout_frame(&mut app.world, view);
        let frame = runtime.frame();
        let node = frame.node(label).unwrap_or_else(|| panic!("{mode:?}: {:?}", frame.diagnostics()));
        assert_eq!(frame.root(root).unwrap().mode, mode);
        assert!(node.stencil_depth() > 0);
        assert_eq!(frame.text_link_segments(label).len(), 1);
        let inside = frame.project_local(label, [5.5, -29.0]).unwrap();
        let outside = frame.project_local(label, [5.5, -33.0]).unwrap();
        assert_eq!(frame.hit_test_text_link(inside).unwrap().1.link_id, "b");
        assert!(frame.hit_test_text_link(outside).is_none());
        let image = h.capture(&app.world, &runtime, VIEW);
        assert_ne!(pixel(&image, VIEW[0], inside[0] as u32, inside[1] as u32), BG, "{mode:?} {inside:?}");
        assert_eq!(pixel(&image, VIEW[0], outside[0] as u32, outside[1] as u32), BG, "{mode:?} {outside:?}");
    }
}
