//! Headless bridge regression for shared Canvas font geometry and publication.

use crate::*;
use me_asset::{AssetMeta, FontAssetIndex, FontAssetIssue, ImporterKind};
use me_base::FontAssetRef;
use me_ecs::ParentEntity;
use me_gpu::{GlyphAtlas, GpuDevice, GpuDeviceConfig};
use me_platform::{KeyCode, Modifiers, MemoryMount, Vfs};
use me_project::ProjectFontSettings;
use me_scene::{CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, DropdownOption, InputContentType,
    RectTransform, RuntimeCanvasEntityBinding, ScrollRect, UiCanvas, UiDropdown, UiInputField, UiText};
use me_ui::{CachedLayout, TextEngine};
use std::sync::Arc;

fn fixture_index(fonts: &[(&str, u16)]) -> Arc<FontAssetIndex> {
    let mount = Arc::new(MemoryMount::new());
    for &(path, advance) in fonts {
        // Use the shipped CC0 face, with deterministic advances in font units.
        let mut bytes = std::include_bytes!("../../me-ui/assets/fonts/engine-builtin-sans.ttf").to_vec();
        let tables = u16::from_be_bytes(bytes[4..6].try_into().unwrap()) as usize;
        let hmtx = bytes[12..12 + 16 * tables].chunks_exact(16).find(|row| &row[..4] == b"hmtx").unwrap();
        let offset = u32::from_be_bytes(hmtx[8..12].try_into().unwrap()) as usize;
        let length = u32::from_be_bytes(hmtx[12..16].try_into().unwrap()) as usize;
        for metric in bytes[offset..offset + length].chunks_exact_mut(4) { metric[..2].copy_from_slice(&advance.to_be_bytes()); }
        mount.insert(path, bytes).unwrap();
        let sidecar = ron::to_string(&AssetMeta::for_path(path, ImporterKind::Font)).unwrap();
        mount.insert(&format!("{path}.meta"), sidecar.into_bytes()).unwrap();
    }
    let mut vfs = Vfs::default();
    vfs.mount(0, mount);
    Arc::new(FontAssetIndex::from_vfs(&vfs, fonts.iter().map(|&(path, _)| path)).unwrap())
}

const PRIMARY: &str = "Assets/Primary.ttf";
const LOCAL: &str = "Assets/Local.ttf";

fn font(path: &str) -> FontAssetRef {
    FontAssetRef { guid: Some(AssetMeta::for_path(path, ImporterKind::Font).guid), path: path.into() }
}

fn canvas(world: &mut World) -> Entity {
    world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, scale_factor: 2.0, ..Default::default() })).id()
}

fn top_left(x: f32, y: f32, width: f32, height: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], anchored_position: [x, -y], size_delta: [width, height], ..Default::default() }
}

fn label(text: &str) -> UiText {
    UiText { text: text.into(), font_size: 20.0, line_height_scale: 1.25, v_align: me_scene::UiTextAlignV::Top, ..Default::default() }
}

fn viewport() -> CanvasViewport { CanvasViewport::from_target(640, 480, 1.0) }

fn input(world: &mut World, parent: Entity, value: &str, content_type: InputContentType, body: UiText, placeholder: UiText) -> (Entity, Entity, Entity) {
    let owner = world.spawn((ParentEntity(parent), top_left(110.0, 100.0, 174.0, 40.0), UiInputField { text: value.into(), content_type, ..Default::default() })).id();
    let text_entity = world.spawn((ParentEntity(owner), top_left(0.0, 0.0, 170.0, 37.0), body)).id();
    let placeholder_entity = world.spawn((ParentEntity(owner), top_left(0.0, 0.0, 170.0, 37.0), placeholder)).id();
    let mut field = world.get_mut::<UiInputField>(owner).unwrap();
    field.text_entity = RuntimeCanvasEntityBinding::bind(text_entity);
    field.placeholder_entity = RuntimeCanvasEntityBinding::bind(placeholder_entity);
    (owner, text_entity, placeholder_entity)
}

fn draw<'a>(runtime: &'a CanvasRuntime, world: &'a World, entity: Entity) -> CanvasDrawCommand<'a> {
    runtime.draw_commands(world, |_, _, _| None).into_iter().find(|command| {
        command.entity == entity && matches!(command.primitive, CanvasPrimitive::Text { .. })
    }).expect("visible Canvas text command")
}

fn shape(runtime: &CanvasRuntime, world: &World, entity: Entity) -> Arc<CachedLayout> {
    runtime.frame().shape_command_text(&draw(runtime, world, entity)).unwrap()
}

#[test]
fn canvas_font_publication_updates_fit_scroll_and_focused_caret_in_the_same_frame() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut atlas = GlyphAtlas::new(&gpu, 512);
    let project = ProjectFontSettings { default_font: Some(font(PRIMARY)), ..Default::default() };
    let index = fixture_index(&[(PRIMARY, 1200), (LOCAL, 400)]);
    let mut world = World::new();
    world.insert_resource(CanvasFontAssets::new(index.clone(), project.clone(), &gpu, &mut atlas));
    let root = canvas(&mut world);
    let viewport_entity = world.spawn((ParentEntity(root), top_left(0.0, 0.0, 80.0, 55.0))).id();
    let text = "AAAA AAAA AAAA";
    let content = world.spawn((ParentEntity(viewport_entity), top_left(0.0, 0.0, 80.0, 25.0), label(text), ContentSizeFitter {
        enabled: true, vertical_fit: ContentFitMode::PreferredSize, horizontal_fit: ContentFitMode::Unconstrained,
    })).id();
    world.entity_mut(viewport_entity).insert(ScrollRect {
        content: RuntimeCanvasEntityBinding::bind(content), normalized_position: [0.0, 0.0], ..Default::default()
    });
    let sibling = world.spawn((ParentEntity(root), top_left(0.0, 155.0, 80.0, 55.0), label(text))).id();
    let (field, body, _) = input(&mut world, root, "AAAAAA", InputContentType::Standard, label("wrong authored value"), label("hint"));
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, viewport());
    assert!(runtime.set_input_focus(&mut world, Some(field)));
    let initial_input = runtime.input_state(&world, field).unwrap();
    assert_eq!(initial_input.committed_text.as_deref(), Some("AAAAAA"));
    let wide_caret = initial_input.caret.unwrap();
    let wide_scroll = runtime.scroll_status(&world, viewport_entity).unwrap();
    assert!(wide_scroll.fitted && wide_scroll.overflow[1] > 0.0 && wide_scroll.offset[1] > 0.0);
    let wide = shape(&runtime, &world, content);
    assert_eq!(runtime.frame().text_intrinsic(content).unwrap().preferred_height, wide.metrics().height);
    assert!(Arc::ptr_eq(&wide, &shape(&runtime, &world, sibling)));

    let epoch = runtime.frame().font_epoch();
    let generation = atlas.cache_stamp();
    assert!(!world.resource_mut::<CanvasFontAssets>().publish(index, project.clone(), &gpu, &mut atlas));
    assert_eq!(atlas.cache_stamp(), generation);
    assert!(world.resource_mut::<CanvasFontAssets>().publish(fixture_index(&[(PRIMARY, 400), (LOCAL, 1200)]), project, &gpu, &mut atlas));
    assert_eq!(runtime.frame().font_epoch(), epoch);
    assert!(Arc::ptr_eq(&wide, &shape(&runtime, &world, content)));
    runtime.layout_frame(&mut world, viewport());
    assert_eq!(runtime.frame().font_epoch(), epoch + 1);
    assert_eq!(atlas.cache_stamp().1, generation.1 + 1);
    let narrow = shape(&runtime, &world, content);
    assert!(narrow.metrics().height < wide.metrics().height);
    let scroll = runtime.scroll_status(&world, viewport_entity).unwrap();
    assert_eq!((scroll.overflow[1], scroll.offset[1]), (0.0, 0.0));
    assert!(runtime.input_state(&world, field).unwrap().caret.unwrap().x < wide_caret.x);
    let body_draw = draw(&runtime, &world, body);
    let CanvasPrimitive::Text { text, layout, .. } = body_draw.primitive else { unreachable!() };
    assert_eq!(text, "AAAAAA");
    let focused = runtime.frame().shape_font_text(body, text, 20.0, layout, Some(170.0), true);
    assert!(Arc::ptr_eq(&focused, &runtime.frame().shape_command_text(&body_draw).unwrap()));

    world.get_mut::<UiText>(sibling).unwrap().font = Some(font(LOCAL));
    runtime.layout_frame(&mut world, viewport());
    assert_eq!(runtime.frame().font_epoch(), epoch + 1);
    assert_eq!(atlas.cache_stamp().1, generation.1 + 1);
    assert!(Arc::ptr_eq(&narrow, &shape(&runtime, &world, content)));
    assert!(!Arc::ptr_eq(&narrow, &shape(&runtime, &world, sibling)));
}

#[test]
fn canvas_font_controls_use_the_body_placeholder_and_caption_stacks() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut atlas = GlyphAtlas::new(&gpu, 512);
    let mut world = World::new();
    let index = fixture_index(&[(PRIMARY, 400), (LOCAL, 1200)]);
    world.insert_resource(CanvasFontAssets::new(index, ProjectFontSettings::default(), &gpu, &mut atlas));
    let root = canvas(&mut world);
    let light = || UiText { font: Some(font(PRIMARY)), ..label("A") };
    let heavy = || UiText { font: Some(font(LOCAL)), ..label("A") };
    let (field, body, hint) = input(&mut world, root, "", InputContentType::Password, light(), heavy());
    let dropdown = world.spawn((ParentEntity(root), top_left(110.0, 15.0, 160.0, 35.0), UiDropdown {
        options: vec![DropdownOption { text: "AA".into(), ..Default::default() }, DropdownOption { text: "Ω".into(), ..Default::default() }],
        ..Default::default()
    })).id();
    let caption = world.spawn((ParentEntity(dropdown), top_left(0.0, 0.0, 130.0, 32.0), heavy())).id();
    world.get_mut::<UiDropdown>(dropdown).unwrap().caption_text = RuntimeCanvasEntityBinding::bind(caption);
    let missing = world.spawn((ParentEntity(root), top_left(5.0, 60.0, 80.0, 30.0), UiText {
        font: Some(font("Assets/Missing.ttf")), ..label("A")
    })).id();

    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, viewport());
    assert_eq!(shape(&runtime, &world, hint).metrics().width, 24.0);
    assert_eq!(shape(&runtime, &world, caption).metrics().width, 48.0);
    assert_eq!(runtime.frame().text_intrinsic(caption).unwrap().preferred_width, 48.0);
    assert!(runtime.frame().missing_font_assets().iter().any(|issue| issue.scope == CanvasFontScope::Text(missing) && issue.issue == FontAssetIssue::FileMissing));
    assert!(runtime.set_input_focus(&mut world, Some(field)));
    assert!(runtime.route_text(&mut world, "ЖA", 1).value_changed);
    let body_draw = draw(&runtime, &world, body);
    assert!(matches!(body_draw.primitive, CanvasPrimitive::Text { text: "**", .. }));
    let mut mask_glyphs = Vec::new();
    runtime.frame().emit_command_text(&gpu, &mut atlas, &body_draw, &mut mask_glyphs);
    assert_eq!(mask_glyphs.len(), 2);
    assert_eq!(mask_glyphs[1].bounds[0] - mask_glyphs[0].bounds[0], 16.0);
    let state = runtime.input_state(&world, field).unwrap();
    assert_eq!((state.text_entity, state.placeholder_entity, state.mask), (body, Some(hint), Some('*')));
    assert!(state.committed_text.is_none());
    assert!(!runtime.frame().missing_glyphs().iter().any(|issue| issue.codepoint == 'Ж' as u32));
    let end = state.caret.unwrap();
    assert!(runtime.route_key(&mut world, CanvasKeySample { key: KeyCode::ArrowLeft, modifiers: Modifiers { shift: true, ..Default::default() }, time: 2 }, None).consumed);
    let selection = runtime.input_state(&world, field).unwrap();
    assert_eq!(selection.selection, Some(1..2));
    assert_eq!(selection.selection_rects.len(), 1);
    assert_eq!(selection.selection_rects[0].width, 16.0);
    assert_eq!(selection.selection_rects[0].x + selection.selection_rects[0].width, end.x);

    runtime.route_ime(&mut world, CanvasImeEvent::Preedit("Ω", None), 3);
    assert!(runtime.input_state(&world, field).unwrap().composing);
    assert_eq!(runtime.input_state(&world, field).unwrap().preedit_underlines.len(), 1);
    let preedit = draw(&runtime, &world, body);
    assert_eq!(preedit.font_entity(), Some(body));
    assert!(matches!(preedit.primitive, CanvasPrimitive::Text { text: "*Ω", .. }));
    runtime.frame().shape_command_text(&preedit).unwrap();
    assert!(runtime.frame().missing_glyphs().iter().any(|issue| issue.codepoint == 'Ω' as u32 && issue.entity_bits == body.to_bits()));

    assert!(runtime.open_dropdown_control(&mut world, dropdown));
    let mut commands = Vec::new();
    // Same calling convention as Player: the host already holds the frame's engine.
    runtime.frame().with_layout_text(|engine: &mut TextEngine| runtime.append_primitives(&world, &gpu, &mut atlas, engine, |_, _, _| None, &mut commands));
    assert!(!commands.is_empty());
    let glyph_issues = runtime.frame().missing_glyphs();
    assert!(glyph_issues.iter().any(|issue| issue.codepoint == 'Ω' as u32 && issue.entity_bits == caption.to_bits()));
    assert!(!glyph_issues.iter().any(|issue| issue.codepoint == 'Ω' as u32 && issue.entity_bits == dropdown.to_bits()));
    assert_eq!(runtime.frame().missing_glyphs(), glyph_issues);

    let restored = fixture_index(&[(PRIMARY, 400), (LOCAL, 1200), ("Assets/Missing.ttf", 800)]);
    assert!(world.resource_mut::<CanvasFontAssets>().publish(restored, ProjectFontSettings::default(), &gpu, &mut atlas));
    runtime.layout_frame(&mut world, viewport());
    assert!(runtime.frame().missing_font_assets().is_empty());
    assert_eq!(shape(&runtime, &world, missing).metrics().width, 16.0);
}

#[test]
fn production_fa_first_layout_uses_one_vfs_font_publication() {
    const SCENE: &str = "assets/scenes/Main.mscene.ron";
    const SETTINGS: &str = me_project::PROJECT_FONT_SETTINGS_REL_PATH;
    const LATIN: &str = "assets/Fonts/MeTestLatin.ttf";
    const CJK: &str = "assets/Fonts/MeTestCjk.ttf";
    const COLLECTION: &str = "assets/Fonts/MeTestCollection.ttc";
    const EXTRA: &str = "assets/Fonts/MeTestExtra.ttf";
    macro_rules! fixture {
        ($path:literal) => { include_bytes!(concat!("../../../assets/canvas-font-assets/", $path)).as_slice() };
    }
    let entries = [
        (SCENE, fixture!("assets/scenes/Main.mscene.ron")),
        (SETTINGS, fixture!("ProjectSettings/FontSettings.ron")),
        (LATIN, fixture!("assets/Fonts/MeTestLatin.ttf")),
        (CJK, fixture!("assets/Fonts/MeTestCjk.ttf")),
        (COLLECTION, fixture!("assets/Fonts/MeTestCollection.ttc")),
        (EXTRA, fixture!("assets/Fonts/MeTestExtra.ttf")),
        ("assets/Fonts/MeTestLatin.ttf.meta", fixture!("assets/Fonts/MeTestLatin.ttf.meta")),
        ("assets/Fonts/MeTestCjk.ttf.meta", fixture!("assets/Fonts/MeTestCjk.ttf.meta")),
        ("assets/Fonts/MeTestCollection.ttc.meta", fixture!("assets/Fonts/MeTestCollection.ttc.meta")),
        ("assets/Fonts/MeTestExtra.ttf.meta", fixture!("assets/Fonts/MeTestExtra.ttf.meta")),
    ];
    let mount = Arc::new(MemoryMount::new());
    for (path, bytes) in entries { mount.insert(path, bytes.to_vec()).unwrap(); }
    let cooked_scene = me_scene::format::encode_scene_bin(
        &me_scene_importer::decode_scene_ron(std::str::from_utf8(entries[0].1).unwrap()).unwrap(),
    ).unwrap();
    let scene_bin = "assets/scenes/Main.mscene.bin";
    mount.insert(scene_bin, cooked_scene).unwrap();
    let mut vfs = Vfs::default();
    vfs.mount(0, mount);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut atlas = GlyphAtlas::new(&gpu, 512);
    let fonts = CanvasFontAssets::from_vfs(&vfs, entries.map(|(path, _)| path), &gpu, &mut atlas).unwrap();
    let latin = "4cf7b9cc-372c-478e-8065-63210577aab0".parse::<me_base::AssetGuid>().unwrap();
    let cjk = "87472ece-858e-4ebb-a9c5-0906c2fd58f0".parse::<me_base::AssetGuid>().unwrap();
    let collection = "4d3a8322-f69b-418f-8259-d7090164f9fc".parse::<me_base::AssetGuid>().unwrap();
    let extra = "65433d87-7004-45b2-bdcc-615adbd38881".parse::<me_base::AssetGuid>().unwrap();
    let face = |guid, face_index| me_ui::CanvasFontFaceKey { guid, face_index };
    for (width, height) in [(1280, 720), (1024, 768)] {
        let mut world = World::new();
        let ids = me_scene::restore_scene_from_vfs(&mut world, &vfs, scene_bin).unwrap();
        world.insert_resource(fonts.clone());
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        runtime.layout_frame(&mut world, CanvasViewport::from_target(width, height, 1.0));
        let frame = runtime.frame();
        let draws = runtime.draw_commands(&world, |_, _, _| None);
        let metrics = |id| frame.text_command_metrics(draws.iter().find(|draw| {
            draw.entity == ids[&id] && matches!(draw.primitive, CanvasPrimitive::Text { .. })
        }).unwrap()).unwrap();

        let wrap = metrics(301);
        assert_eq!(wrap.font_epoch, fonts.epoch());
        assert_eq!(wrap.lines.iter().map(|line| line.width.round() as i32).collect::<Vec<_>>(), [85, 65]);
        assert_eq!(wrap.lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["Play 按钮", "测试 OK"]);
        assert!(wrap.lines[0].project_faces.contains(&face(latin, 0)));
        assert!(wrap.lines[0].project_faces.contains(&face(cjk, 0)));
        let preferred = wrap.preferred.unwrap();
        assert_eq!((preferred.preferred_width.round(), preferred.preferred_height.round()), (150., 50.));
        assert_eq!((wrap.target_rect.x, wrap.target_rect.y, wrap.target_rect.width, wrap.target_rect.height), (40., 140., 85., 50.));
        assert_eq!(metrics(201).lines[0].project_faces, [face(collection, 1), face(cjk, 0)]);
        let shared = metrics(401);
        assert_eq!(&*shared.stack, &[face(latin, 0), face(cjk, 0), face(extra, 0)]);
        assert_eq!(shared.lines[0].project_faces, [face(latin, 0), face(cjk, 0)]);
        assert_eq!(metrics(501).node_missing_codepoints, [0x9f98]);
        assert!(frame.missing_font_assets().is_empty());
        assert!(frame.missing_glyphs().iter().any(|diagnostic| diagnostic.codepoint == 0x9f98));
        println!("{width}x{height}: font epoch {}, FA-02 TTC#1/CJK#0, FA-03 lines 85/65 preferred 150x50 rect (40,140,85,50), FA-04 CJK#0, FA-05 U+9F98", wrap.font_epoch);
    }

    let missing = Vfs::default();
    assert!(matches!(CanvasFontAssets::from_vfs(&missing, [SETTINGS], &gpu, &mut atlas), Err(CanvasFontVfsError::Read(_))));
}
