//! Fixed Canvas content-fit acceptance through the native Editor host.

mod authoring;
pub(crate) use authoring::set_narrow_inspector;
pub(super) use authoring::set_inspector_width;

use super::{DIMENSIONS, Verification, VerifyResult, copy_fixture};
use super::auto_layout::{center, click, drag, history, key, label, node, pick, redo, select, undo};
use crate::game_input::GameViewportMetrics;
use crate::state::{EditorLayout, GameAspect};
use me_ecs::Entity;
use me_render::RenderPipelineAsset;
use me_scene::{RectTransform, SceneActive, ScrollRect, UiText};
use me_ui::{UiRect, UiTree, WidgetKind};
use me_ui_bridge::{CanvasFrame, CanvasRuntime, CanvasWheelDelta, CanvasWheelSample, PointerAction};
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

const PACK: &str = "assets/canvas-content-fit";
const MAIN: &str = "assets/canvas-content-fit/scenes/Main.mscene.ron";
const WIDE: [u32; 2] = [320, 240];
const NARROW: [u32; 2] = [200, 240];
const CONTENT: &str = "Content";
const STORY: &str = "StoryText";
const SCROLL: &str = "Scroll_Root";
const LONG: &str = "Waterfront Moonflowers Riverbanks Windflowers";
const BLACK: [u8; 3] = [0, 0, 0];
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];

pub(crate) fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    copy_fixture(&std::env::current_dir()?.join(PACK), &project.join(PACK))?;
    let mut editor = Verification::new(&project)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;

    type Case = fn(&mut Verification, &Path) -> VerifyResult;
    let cases: [(&str, &str, Case); 11] = [
        ("F1", "Scroll setup, duplicate menu, single Undo and Redo", authoring::setup),
        ("F2", "Axis ownership, exact fitted height, authored value, RectTool markers", authoring::axes),
        ("F3", "1/2/4 measured and drawn lines, exact rectangles, hits and narrow clipping", lines),
        ("F4", "Tail activation and removal, offset zero and original Item_0 rectangle", append),
        ("F5", "110 to 40 in the triggering frame, blue to green pixels and button hit", partial),
        ("F6", "110 to 0 in the triggering frame, top pinned, red and blank clicks", under),
        ("F7", "Parent wins, warning dedup, select parent, fix and Undo", authoring::conflict),
        ("F8", "Stretch cycle fallback 30 px, parent and child navigation, fix and Undo", authoring::cycle),
        ("F9", "Viewport-fixed Overlay against fitted 200x80 World Space root", authoring::roots),
        ("F10", "Disable/remove, fixed and stretched Bake in one Undo, Play/Stop restore", authoring::restore),
        ("F11", "200px Inspector layout and input, save/reopen authored state and GUID", authoring::narrow_reopen),
    ];
    let mut records = Vec::new();
    let mut failed = 0;
    for (id, scope, run) in cases {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            editor.dimensions = DIMENSIONS;
            editor.state.apply_layout(EditorLayout::TwoByThree);
            editor.state.game_aspect = GameAspect::Free;
            editor.state.open_scene_document(Path::new(MAIN), &mut editor.app)?;
            sync(&mut editor, WIDE);
            run(&mut editor, &output)
        }));
        let error = match result {
            Ok(Ok(())) => None,
            Ok(Err(error)) => Some(error.to_string()),
            Err(error) => Some(error.downcast_ref::<String>().map(String::as_str).or_else(|| error.downcast_ref::<&str>().copied()).unwrap_or("assertion failed").to_owned()),
        };
        failed += usize::from(error.is_some());
        records.push(serde_json::json!({ "id": id, "scope": scope, "status": if error.is_some() { "FAIL" } else { "PASS" }, "error": error }));
    }
    let passed = records.len() - failed;
    let receipt = output.join("editor-report.json");
    fs::write(&receipt, serde_json::to_vec_pretty(&serde_json::json!({ "passed": passed, "failed": failed, "cases": records }))?)?;
    println!("Canvas Content Fit Editor: {passed} passed, {failed} failed; {}", receipt.display());
    if failed != 0 { return Err(format!("{failed} cases failed; see {}", receipt.display()).into()); }
    Ok(())
}

fn slot([w, h]: [u32; 2]) -> UiRect { UiRect { x: 0., y: 0., width: w as f32, height: h as f32 } }

pub(super) fn sync(editor: &mut Verification, size: [u32; 2]) {
    editor.state.sync_game_slot(&mut editor.app, slot(size));
    assert_eq!(frame(editor).view().unwrap().viewport.target_size, size);
}

fn runtime(editor: &Verification) -> &CanvasRuntime { editor.app.world.resource() }
pub(super) fn frame(editor: &Verification) -> &CanvasFrame { runtime(editor).frame() }

fn geometry(editor: &mut Verification, name: &str) -> [f32; 4] {
    let entity = editor.entity(name);
    let r = frame(editor).node(entity).unwrap_or_else(|| panic!("missing solved {name}")).target_rect;
    [r.x, r.y, r.width, r.height]
}

fn rect(editor: &mut Verification, name: &str, expected: [f32; 4]) { assert_eq!(geometry(editor, name), expected, "{name} (x,y,w,h)"); }

fn scroll(editor: &mut Verification, expected: [f32; 3]) {
    let scroll = editor.entity(SCROLL);
    let status = runtime(editor).scroll_status(&editor.app.world, scroll).unwrap();
    let offset = geometry(editor, "Viewport")[1] - geometry(editor, CONTENT)[1];
    assert_eq!([status.overflow[1], offset, status.normalized_position[1]], expected, "overflow, top scroll, normalized Y");
}

fn play(editor: &mut Verification) {
    click(editor, "PlayButton");
    assert!(editor.state.is_playing);
    sync(editor, WIDE);
}

fn hit(editor: &mut Verification, size: [u32; 2], position: [f32; 2], expected: Option<&str>) {
    let button = expected.map(|name| editor.entity(name));
    let routed = frame(editor).hit_test_detail(position).and_then(|hit| hit.button);
    assert_eq!(routed, button, "same-frame pick at {position:?}: {expected:?}");
    let press = PointerAction::Press(me_platform::MouseButton::Left);
    let release = PointerAction::Release(me_platform::MouseButton::Left);
    editor.state.route_game_pointer(&mut editor.app, slot(size), Some(position), press);
    let result = editor.state.route_game_pointer(&mut editor.app, slot(size), Some(position), release);
    assert_eq!(result.click.map(|click| click.button), button, "dispatched click at {position:?}: {expected:?}");
}

fn wide_hit(editor: &mut Verification, x: f32, y: f32, name: &str) { hit(editor, WIDE, [x, y], Some(name)); }

fn capture(editor: &mut Verification, output: &Path, id: &str, size: [u32; 2], samples: &[(u32, u32, [u8; 3])], lines: Option<usize>) -> VerifyResult {
    let bitmap = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot(size))?;
    assert_eq!([bitmap.width(), bitmap.height()], size);
    for &(x, y, expected) in samples { assert_eq!(&bitmap.get_pixel(x, y).0[..3], &expected, "{id} pixel ({x},{y})"); }
    if let Some(count) = lines {
        let rows = (0..4).map(|band| {
            let y = 60 + band as u32 * 20;
            (y..y + 20).any(|row| (30..size[0] - 30).any(|x| {
                let [r, g, b, _] = bitmap.get_pixel(x, row).0;
                r > 128 && r == g && g == b
            }))
        }).collect::<Vec<_>>();
        assert_eq!(rows, (0..4).map(|band| band < count).collect::<Vec<_>>(), "{id} visible glyph bands");
    }
    bitmap.save(output.join(format!("{id}.png")))?;
    let content = geometry(editor, CONTENT);
    let story = geometry(editor, STORY);
    let offset = geometry(editor, "Viewport")[1] - content[1];
    let scroll_entity = editor.entity(SCROLL);
    let status = runtime(editor).scroll_status(&editor.app.world, scroll_entity).unwrap();
    println!("{id} {}x{} StoryText={story:?} Content={content:?} overflow={} offset={offset} normalized={} checked_pixels={} glyph_bands={lines:?}",
        size[0], size[1], status.overflow[1], status.normalized_position[1], samples.len());
    Ok(())
}

fn text_lines(editor: &mut Verification, size: [u32; 2], expected: usize) {
    let story = editor.entity(STORY);
    editor.state.select_entity(Some(story), &editor.app);
    sync(editor, size);
    let metrics = frame(editor).text_intrinsic(story).unwrap();
    let height = (expected * 20) as f32;
    assert_eq!((metrics.line_count, metrics.line_height, metrics.preferred_height), (expected, 20., height));
    let tree = editor.tree();
    let caption = tree.iter().filter_map(|(_, node)| {
        let WidgetKind::Label { text, .. } = &node.kind else { return None };
        (node.name == "UiTextIntrinsicSummary" || node.name.starts_with("UiTextIntrinsicSummary::line_")).then_some(text.as_str())
    }).collect::<Vec<_>>().join(" ");
    let lines = if expected == 1 { "line" } else { "lines" };
    assert!(caption.contains(&format!("{expected} {lines} × 20 px = Pref H {}", expected * 20)), "{caption}");
}

fn lines(editor: &mut Verification, output: &Path) -> VerifyResult {
    play(editor);
    let authored = authoring::authored(editor, CONTENT);
    for (id, size, line_count, height, expected_scroll, item_top, item1_top, point, sample) in [
        ("F3-short", WIDE, 1, 250., 90., 90., 160., [160., 120.], GREEN),
        ("F3-long", WIDE, 2, 270., 110., 110., 180., [160., 140.], GREEN),
        ("F3-narrow", NARROW, 4, 310., 150., 150., 220., [100., 180.], RED),
    ] {
        if line_count == 2 { wide_hit(editor, 40., 23., "Btn_ToggleText"); }
        if line_count == 4 { sync(editor, size); }
        let w = size[0] as f32;
        rect(editor, "Viewport", [20., 50., w - 40., 160.]);
        rect(editor, CONTENT, [20., 50., w - 40., height]);
        rect(editor, STORY, [30., 60., w - 60., (line_count * 20) as f32]);
        rect(editor, "Item_0", [30., item_top, w - 60., 60.]);
        rect(editor, "Item_1", [30., item1_top, w - 60., 60.]);
        scroll(editor, [expected_scroll, 0., 1.]);
        text_lines(editor, size, line_count);
        hit(editor, size, point, Some("Item_0"));
        if size == NARROW { hit(editor, size, [100., 220.], None); }
        let x = size[0] / 2;
        capture(editor, output, id, size, &[(x, point[1] as u32, RED), (x, 209, sample), (x, 210, BLACK)], Some(line_count))?;
        assert_eq!(authoring::authored(editor, CONTENT), authored);
        assert!(!editor.state.scene_dirty);
        assert_eq!(history(editor).undo_len(), 0);
    }
    Ok(())
}

fn append(editor: &mut Verification, _: &Path) -> VerifyResult {
    play(editor);
    wide_hit(editor, 40., 23., "Btn_ToggleText");
    let first = geometry(editor, "Item_0");
    scroll(editor, [110., 0., 1.]);
    let item3 = editor.entity("Item_3");
    for (height, active) in [(340., true), (270., false)] {
        wide_hit(editor, 120., 23., "Btn_ToggleItem3");
        assert_eq!(editor.app.world.get::<SceneActive>(item3), Some(&SceneActive(active)));
        rect(editor, CONTENT, [20., 50., 280., height]);
        rect(editor, "Item_0", first);
        scroll(editor, [height - 160., 0., 1.]);
    }
    Ok(())
}

fn bottom_scroll(editor: &mut Verification) {
    let sample = CanvasWheelSample { position: [160., 145.], delta: CanvasWheelDelta::Lines([0., -20.]), shift: false, pointer_id: 0, time: 100 };
    let wheel = editor.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| runtime.route_wheel(world, sample));
    assert!(wheel.consumed && wheel.layout_changed);
    scroll(editor, [110., 110., 0.]);
    rect(editor, "Item_2", [30., 140., 260., 60.]);
}

fn bottom(editor: &mut Verification, output: &Path, id: &str) -> VerifyResult {
    wide_hit(editor, 40., 23., "Btn_ToggleText");
    bottom_scroll(editor);
    wide_hit(editor, 160., 170., "Item_2");
    capture(editor, output, id, WIDE, &[(160, 170, BLUE), (160, 199, BLUE), (160, 200, BLACK), (160, 210, BLACK)], None)
}

fn partial(editor: &mut Verification, output: &Path) -> VerifyResult {
    play(editor);
    bottom(editor, output, "F5-bottom")?;
    wide_hit(editor, 200., 23., "Btn_ShortenPartial");
    scroll(editor, [40., 40., 0.]);
    rect(editor, CONTENT, [20., 10., 280., 200.]);
    rect(editor, "Item_1", [30., 140., 260., 60.]);
    wide_hit(editor, 160., 170., "Item_1");
    hit(editor, WIDE, [160., 210.], None);
    capture(editor, output, "F5-partial", WIDE, &[(160, 170, GREEN), (160, 199, GREEN), (160, 200, BLACK), (160, 209, BLACK), (160, 210, BLACK)], None)
}

fn under(editor: &mut Verification, output: &Path) -> VerifyResult {
    play(editor);
    bottom(editor, output, "F6-bottom")?;
    wide_hit(editor, 280., 23., "Btn_ShortenUnder");
    scroll(editor, [0., 0., 1.]);
    rect(editor, CONTENT, [20., 50., 280., 110.]);
    rect(editor, STORY, [30., 60., 260., 20.]);
    rect(editor, "Item_0", [30., 90., 260., 60.]);
    wide_hit(editor, 160., 120., "Item_0");
    hit(editor, WIDE, [160., 170.], None);
    let scroll_entity = editor.entity(SCROLL);
    editor.state.select_entity(Some(scroll_entity), &editor.app);
    sync(editor, WIDE);
    let tree = editor.tree();
    let field = text_of(node(&tree, "Input_ScrollNormY::Value"));
    assert!(field.contains("Top Pinned"), "{field}");
    capture(editor, output, "F6-under", WIDE, &[(160, 120, RED), (160, 149, RED), (160, 150, BLACK), (160, 170, BLACK), (160, 210, BLACK)], Some(1))
}

fn text_of(node: &me_ui::UiNode) -> &str {
    match &node.kind {
        WidgetKind::Label { text, .. } => text,
        WidgetKind::TextInput { value, .. } => value,
        WidgetKind::Button { label, .. } => label,
        _ => panic!("{} has no text", node.name),
    }
}
