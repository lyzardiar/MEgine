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
    assert!(runtime.set_input_focus(&world, Some(field)));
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
    assert!(runtime.set_input_focus(&world, Some(field)));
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
