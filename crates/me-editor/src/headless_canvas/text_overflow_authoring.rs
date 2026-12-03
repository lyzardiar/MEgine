//! TO-08 through the production Inspector, input router, scene document and Play snapshot.

use super::authoring_input::{bounds, fully_visible, game_frame, inspector_clip, position_field, rect};
use super::auto_layout::{center, click, history, key, label, node, redo, select, undo};
use super::content_fit::set_narrow_inspector;
use super::{Verification, VerifyResult, copy_fixture};
use crate::controls_ctx::hover_name;
use crate::game_input::GameViewportMetrics;
use crate::inspector_2d::text_overflow::{PICK, RAYCAST, READ_ONLY, READ_ONLY_MESSAGE, ROW, WRAP, option, picked};
use crate::scene_document::save_scene_document;
use crate::state::{FocusPanel, GameAspect, OpenMenu};
use crate::theme_ext::pk;
use me_base::FontAssetRef;
use me_render::RenderPipelineAsset;
use me_scene::{InlineSpriteBinding, RectTransform, TextLinkClickBinding, UiText, UiTextLinks, UiTextOverflow as Mode, load_scene_ron};
use me_ui::{UiRect, UiTree, WidgetKind, icons::lucide, rect_layout::{contains_pixel, intersect_rect}};
use serde_json::{Value, json};
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) const FLAG: &str = "--verify-canvas-text-overflow-authoring";
const WINDOW: [u32; 2] = [880, 640];
const PACK: &str = "assets/canvas-text-inline-sprites";
const SCENE: &str = "assets/scenes/InlineLink.mscene.ron";
const FONT: &str = "assets/Fonts/MeTestLatin.ttf";
const TARGET: &str = "ProbeText";
const REPORT: &str = "editor-authoring-report.json";
const RUNTIME_SOURCE: &str = "<link=runtime>Runtime <sprite=coin></link>";
const RUNTIME_ALT: &str = "Runtime only";

pub(super) fn run(args: &[String], index: usize) -> bool {
    let result = (|| -> VerifyResult {
        if !args.iter().any(|arg| arg == "--nographics") { return Err(format!("{FLAG} requires --nographics").into()); }
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected an authoring output directory")?.clone();
        let worker = std::thread::Builder::new().name("canvas-text-overflow-authoring".into()).stack_size(8 * 1024 * 1024);
        worker.spawn(move || verify(Path::new(&output)).map_err(|err| err.to_string()))?.join().map_err(|_| "Overflow authoring worker panicked")??;
        Ok(())
    })();
    if let Err(error) = result { eprintln!("Canvas text overflow authoring: {error}"); std::process::exit(1); }
    true
}

fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let fixture = Path::new(PACK).canonicalize()?;
    if output.starts_with(&fixture) { return Err("authoring output must be outside the fixture".into()); }
    let mut checks = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| replay(&output, &fixture, &mut checks))).unwrap_or_else(|panic| {
        let reason = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("authoring assertion failed");
        Err(reason.to_owned().into())
    });
    let report = json!({ "case": "TO-08", "window": WINDOW, "inspector_target_px": 200, "fixture": SCENE, "checks": checks,
        "exit_code": u8::from(result.is_err()), "error": result.as_ref().err().map(ToString::to_string) });
    let bytes = serde_json::to_vec_pretty(&report)?;
    fs::write(output.join(REPORT), &bytes)?;
    println!("Text Overflow authoring BLAKE3={} ({})", blake3::hash(&bytes), output.join(REPORT).display());
    result
}

fn replay(output: &Path, fixture: &Path, checks: &mut Vec<Value>) -> VerifyResult {
    let project = output.join("project");
    if project.canonicalize().is_ok_and(|path| path.starts_with(fixture)) { return Err("authoring project must be outside the fixture".into()); }
    copy_fixture(fixture, &project)?;
    fs::create_dir_all(project.join("assets/Fonts"))?;
    for path in [FONT, "assets/Fonts/MeTestLatin.ttf.meta"] { fs::copy(Path::new("assets/canvas-font-assets").join(path), project.join(path))?; }
    let path = project.join(SCENE);
    let mut scene = load_scene_ron(&path)?;
    let fixture_text = scene.entities.iter_mut().find(|record| record.name == TARGET).unwrap();
    let text = fixture_text.ui_text.as_mut().unwrap();
    text.font = Some(FontAssetRef { path: FONT.into(), ..Default::default() });
    // Additional author rows provide enough scroll travel to place the value on the clip edge.
    for key in ["extra_one", "extra_two", "extra_three"] {
        text.inline_sprite_bindings.push(InlineSpriteBinding { key: key.into(), ..Default::default() });
    }
    fixture_text.ui_text_links.as_mut().unwrap().on_link_click = TextLinkClickBinding::ScriptCallback { fn_name: "on_reward".into() };
    save_scene_document(&path, SCENE, &scene)?;
    let mut editor = Verification::with_dimensions(&project, WINDOW)?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    editor.state.game_aspect = GameAspect::Free;
    editor.state.game_maximize_on_play = false;
    let target = select(&mut editor, TARGET);
    let author = editor.app.world.get::<UiText>(target).unwrap().clone();
    let links = editor.app.world.get::<UiTextLinks>(target).unwrap().clone();
    let authored_rect = *editor.app.world.get::<RectTransform>(target).unwrap();
    set_narrow_inspector(&mut editor);
    assert_eq!(editor.app.world.get::<Mode>(target), None, "fixture loads without an Overflow component");
    let initial = history(&editor).undo_len();
    assert_mode(&mut editor, checks, "legacy default", Mode::Legacy, "Legacy", initial);
    probe_controls(&mut editor, output, checks, initial)?;

    click(&mut editor, PICK);
    click(&mut editor, &option(1));
    assert_mode(&mut editor, checks, "pointer Clip", Mode::Clip, "Clip", initial + 1);
    tap(&mut editor, KeyCode::Enter);
    click(&mut editor, &option(1));
    assert_mode(&mut editor, checks, "same Clip", Mode::Clip, "Clip", initial + 1);
    tap(&mut editor, KeyCode::Enter);
    tap(&mut editor, KeyCode::ArrowDown);
    assert_mode(&mut editor, checks, "keyboard preview", Mode::Clip, "Clip", initial + 1);
    tap(&mut editor, KeyCode::Enter);
    assert_mode(&mut editor, checks, "keyboard Ellipsis", Mode::Ellipsis, "Ellipsis", initial + 2);
    undo(&mut editor);
    assert_mode(&mut editor, checks, "Undo", Mode::Clip, "Clip", initial + 1);
    click(&mut editor, PICK);
    click(&mut editor, &option(1));
    assert_eq!(history(&editor).redo_labels().len(), 1, "same-value selection preserves pending Redo");
    redo(&mut editor);
    assert_mode(&mut editor, checks, "Redo", Mode::Ellipsis, "Ellipsis", initial + 2);

    key(&mut editor, KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty, "Ctrl+S saves the active scene document");
    let saved = load_scene_ron(&path)?;
    let saved_text = saved.entities.iter().find(|record| record.name == TARGET).unwrap();
    assert_eq!(saved_text.ui_text_overflow, Some(Mode::Ellipsis));
    assert_eq!(saved_text.ui_text.as_ref(), Some(&author));
    assert_eq!(saved_text.ui_text_links.as_ref(), Some(&links));
    let saved_frame = blake3::hash(game_frame(&mut editor, &output.join("to-08-saved-game.png"))?.as_raw());
    editor.state.open_scene_document(&path, &mut editor.app)?;
    select(&mut editor, TARGET);
    assert_mode(&mut editor, checks, "save and reopen", Mode::Ellipsis, "Ellipsis", 0);
    check_author(&mut editor, &author, &links, authored_rect);
    checks.push(json!({ "step": "reopened author data", "source": author.text, "font": author.font,
        "inline_bindings": author.inline_sprite_bindings, "link_binding": links.on_link_click, "rect": authored_rect }));
    let reopened_frame = blake3::hash(game_frame(&mut editor, &output.join("to-08-reopened-game.png"))?.as_raw());
    assert_eq!(saved_frame, reopened_frame, "Game frame fingerprint after reopen");
    checks.push(json!({ "step": "saved and reopened Game frame", "rgba_blake3": reopened_frame.to_hex().as_str(), "size": [320, 180] }));
    reveal(&mut editor);
    editor.capture(&output.join("to-08-reopen.png"))?;

    // Keep an author edit in history while the Play snapshot uses different runtime values.
    click(&mut editor, PICK);
    click(&mut editor, &option(1));
    assert_mode(&mut editor, checks, "before Play", Mode::Clip, "Clip", 1);
    let author_history = (history(&editor).undo_labels(), history(&editor).redo_labels());
    click(&mut editor, "PlayButton");
    assert!(editor.state.is_playing);
    let depth = history(&editor).undo_len();
    let target = editor.entity(TARGET);
    editor.app.world.entity_mut(target).insert(Mode::Ellipsis);
    editor.app.world.get_mut::<RectTransform>(target).unwrap().size_delta[0] = 18.0;
    {
        let mut runtime = editor.app.world.get_mut::<UiText>(target).unwrap();
        runtime.text = RUNTIME_SOURCE.into();
        runtime.inline_sprite_bindings[0].alt = RUNTIME_ALT.into();
    }
    editor.app.world.get_mut::<UiTextLinks>(target).unwrap().on_link_click = TextLinkClickBinding::None;
    read_only(&mut editor, output, checks, "play", depth)?;
    click(&mut editor, "PauseButton");
    assert!(editor.state.is_playing && editor.state.is_paused);
    read_only(&mut editor, output, checks, "pause", depth)?;
    click(&mut editor, "PlayButton");
    assert!(!editor.state.is_playing && !editor.state.is_paused);
    assert_mode(&mut editor, checks, "Stop restored author", Mode::Clip, "Clip", 1);
    check_author(&mut editor, &author, &links, authored_rect);
    assert_eq!((history(&editor).undo_labels(), history(&editor).redo_labels()), author_history);
    reveal(&mut editor);
    assert!(editor.tree().iter().any(|(_, n)| n.name == format!("{PICK}::chev")));
    editor.capture(&output.join("to-08-stop.png"))?;
    click(&mut editor, PICK);
    assert!(picked(&editor.state), "Stop restores pointer editing");
    tap(&mut editor, KeyCode::Escape);
    assert_eq!(history(&editor).undo_len(), 1);
    checks.push(json!({ "step": "Stop picker reopened by pointer", "undo_depth": 1 }));
    Ok(())
}

fn tap(editor: &mut Verification, code: KeyCode) { key(editor, code, ModifiersState::empty()); }

fn clip(tree: &UiTree) -> Option<UiRect> { inspector_clip(tree, PICK) }
fn visible(tree: &UiTree) -> bool { fully_visible(tree, PICK) }

fn reveal(editor: &mut Verification) {
    let tree = editor.tree();
    let field = rect(&tree, PICK);
    let body = clip(&tree).unwrap();
    let above = field.y - body.y;
    let below = body.y + body.height - field.y - field.height;
    if above < 26.0 { position_field(editor, PICK, 26.0); }
    else if below < 8.0 { position_field(editor, PICK, body.height - field.height - 8.0); }
    assert!(visible(&editor.tree()), "wheel reveals the entire Overflow value");
}

fn clip_value_top(editor: &mut Verification) {
    let tree = editor.tree();
    position_field(editor, PICK, 6.0 - rect(&tree, PICK).height);
}

fn point(editor: &mut Verification, checks: &mut Vec<Value>, step: &str, position: [f32; 2], expected: Option<&str>) {
    let tree = editor.tree();
    let [x, y] = position;
    let hit = hover_name(&tree, x, y);
    checks.push(json!({ "step": step, "point": position, "hit": hit, "expect": expected, "scroll": editor.state.insp_scroll }));
    if let Some(id) = expected { assert_eq!(hit, id, "{step}"); } else { assert_ne!(hit, PICK, "{step}"); }
    editor.click_position(position);
}

fn probe_controls(editor: &mut Verification, output: &Path, checks: &mut Vec<Value>, depth: usize) -> VerifyResult {
    let tree = editor.tree();
    let inspector = rect(&tree, "InspectorBody");
    assert!((inspector.width - 200.0).abs() < 0.5);
    checks.push(json!({ "step": "before wheel", "value": bounds(rect(&tree, PICK)), "inspector": bounds(inspector), "scroll": editor.state.insp_scroll }));
    clip_value_top(editor);
    let tree = editor.tree();
    let clipped = rect(&tree, PICK);
    let actual_clip = clip(&tree).unwrap();
    checks.push(json!({ "step": "top clip after wheel", "value": bounds(clipped), "clip": bounds(actual_clip), "scroll": editor.state.insp_scroll }));
    assert!(intersect_rect(clipped, actual_clip).is_some() && !contains_pixel(actual_clip, center(clipped)), "partial Overflow clip: {clipped:?}, {actual_clip:?}");
    let [x, y] = center(clipped);
    let outside = [x, clipped.x + 8.0, clipped.x + clipped.width - 8.0].into_iter()
        .find(|&x| hover_name(&tree, x, y).is_empty()).unwrap_or(x);
    point(editor, checks, "value beyond the Inspector clip", [outside, y], None);
    assert!(!picked(&editor.state));
    if !editor.tree().iter().any(|(_, node)| node.name == PICK) { set_narrow_inspector(editor); }

    reveal(editor);
    let tree = editor.tree();
    let field = rect(&tree, PICK);
    let section = node(&tree, "Fold_UiTextBody");
    let body = section.computed_rect;
    let [left, _, right, _] = section.style.padding_sides();
    let caption = rect(&tree, &format!("{ROW}::lbl"));
    let arrow = rect(&tree, &format!("{PICK}::chev"));
    let actual_clip = clip(&tree).unwrap();
    checks.push(json!({ "step": "actual geometry", "inspector": bounds(inspector), "body": bounds(body), "caption": bounds(caption),
        "value": bounds(field), "arrow": bounds(arrow), "clipped_value": bounds(clipped), "clip": bounds(actual_clip), "hit_rect": intersect_rect(field, actual_clip).map(bounds) }));
    assert_eq!([left, right], [8.0; 2]);
    assert!(field.height >= 24.0 && (field.x - body.x - left).abs() < 0.5 && (field.width - (body.width - left - right)).abs() < 0.5);
    assert!(rect(&tree, WRAP).y < caption.y && caption.y + caption.height <= field.y + 0.01 && field.y + field.height <= rect(&tree, RAYCAST).y + 0.01);
    assert_eq!(intersect_rect(caption, actual_clip), Some(caption), "stacked Overflow label is entirely visible");
    editor.capture(&output.join("to-08-inspector.png"))?;
    for (step, xy) in [("Overflow label", center(caption)), ("value beyond left edge", [field.x - 2.0, center(field)[1]])] {
        point(editor, checks, step, xy, None);
        assert!(!picked(&editor.state));
    }
    for (step, xy) in [("value center", center(field)), ("arrow center", center(arrow))] {
        point(editor, checks, step, xy, Some(PICK));
        assert!(picked(&editor.state));
        tap(editor, KeyCode::Escape);
        assert!(!picked(&editor.state));
        assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(PICK));
    }
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(WRAP));
    clip_value_top(editor);
    assert!(!visible(&editor.tree()), "Tab starts with the Overflow field clipped");
    tap(editor, KeyCode::Tab);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(PICK));
    assert!(visible(&editor.tree()), "Tab reveals Overflow");
    tap(editor, KeyCode::Tab);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(RAYCAST));
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(PICK));
    let tree = editor.tree();
    let fields = editor.state.canvas_tab_order.borrow();
    assert!(fields.1.windows(3).any(|ids| [ids[0].0.as_str(), ids[1].0.as_str(), ids[2].0.as_str()] == [WRAP, PICK, RAYCAST]));
    drop(fields);
    checks.push(json!({ "step": "Tab and Shift+Tab", "order": [WRAP, PICK, RAYCAST], "value": bounds(rect(&tree, PICK)) }));
    reveal(editor);
    tap(editor, KeyCode::Enter);
    assert!(picked(&editor.state));
    let tree = editor.tree();
    let mut last_bottom = 0.0;
    for (i, expected) in ["Legacy", "Clip", "Ellipsis"].into_iter().enumerate() {
        let id = option(i);
        let item = node(&tree, &id);
        let r = item.computed_rect;
        let check = item.children.iter().filter_map(|&id| tree.get(id)).any(|n| matches!(n.kind, WidgetKind::Icon { glyph: lucide::CHECK, .. }));
        let caption = item.children.iter().filter_map(|&id| tree.get(id)).find(|n| n.name.ends_with("::lbl")).unwrap();
        let WidgetKind::Label { font_size, .. } = &caption.kind else { panic!("Overflow option label") };
        let hit = hover_name(&tree, center(r)[0], center(r)[1]);
        assert_eq!((label(&tree, &caption.name).as_str(), check, hit.as_str()), (expected, i == 0, id.as_str()));
        assert!(crate::kit::measure(expected, *font_size, caption.style.font) <= caption.computed_rect.width + 0.01);
        assert!(r.x >= 0.0 && r.y >= last_bottom && r.height >= 24.0 && r.x + r.width <= WINDOW[0] as f32 && r.y + r.height <= WINDOW[1] as f32);
        last_bottom = r.y + r.height;
        checks.push(json!({ "step": "menu item", "text": expected, "checked": check, "rect": bounds(r), "hit": hit }));
    }
    editor.capture(&output.join("to-08-menu.png"))?;
    tap(editor, KeyCode::ArrowDown);
    tap(editor, KeyCode::Escape);
    assert!(!picked(&editor.state));
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(PICK));
    assert_mode(editor, checks, "Esc cancels preview", Mode::Legacy, "Legacy", depth);
    tap(editor, KeyCode::Enter);
    tap(editor, KeyCode::ArrowDown);
    let value = rect(&editor.tree(), PICK);
    let outside = [value.x - 2.0, center(value)[1]];
    assert!(!hover_name(&editor.tree(), outside[0], outside[1]).starts_with("UiTextOverflowOption_"));
    point(editor, checks, "click outside menu", outside, None);
    assert!(!picked(&editor.state));
    assert_mode(editor, checks, "outside click cancels preview", Mode::Legacy, "Legacy", depth);
    assert_eq!(editor.app.world.get::<Mode>(editor.state.selected.unwrap()), None);
    Ok(())
}

fn assert_mode(editor: &mut Verification, checks: &mut Vec<Value>, step: &str, mode: Mode, caption: &str, depth: usize) {
    let target = editor.entity(TARGET);
    assert_eq!(editor.app.world.get::<Mode>(target).copied().unwrap_or(Mode::Legacy), mode, "{step}");
    assert_eq!(label(&editor.tree(), &format!("{PICK}::lbl")), caption, "{step}");
    assert_eq!(history(editor).undo_len(), depth, "{step}");
    checks.push(json!({ "step": step, "mode": caption, "undo_depth": depth, "redo_depth": history(editor).redo_labels().len() }));
}

fn check_author(editor: &mut Verification, author: &UiText, links: &UiTextLinks, rect: RectTransform) {
    let target = editor.entity(TARGET);
    assert_eq!(editor.app.world.get::<UiText>(target), Some(author), "source, font and inline bindings");
    assert_eq!(editor.app.world.get::<UiTextLinks>(target), Some(links), "link binding");
    assert_eq!(editor.app.world.get::<RectTransform>(target), Some(&rect), "author rectangle");
}

fn read_only(editor: &mut Verification, output: &Path, checks: &mut Vec<Value>, step: &str, depth: usize) -> VerifyResult {
    reveal(editor);
    let tree = editor.tree();
    assert!(matches!(node(&tree, PICK).kind, WidgetKind::Panel));
    assert!(!tree.iter().any(|(_, n)| n.name == format!("{PICK}::chev")));
    let order = editor.state.canvas_tab_order.borrow();
    assert!(!order.1.iter().any(|(id, _)| id == PICK));
    assert!(order.1.windows(2).any(|ids| ids[0].0 == WRAP && ids[1].0 == RAYCAST));
    drop(order);
    point(editor, checks, step, center(rect(&tree, PICK)), None);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert_mode(editor, checks, step, Mode::Ellipsis, "Ellipsis", depth);
    let target = editor.entity(TARGET);
    let runtime = editor.app.world.get::<UiText>(target).unwrap();
    assert_eq!(runtime.text, RUNTIME_SOURCE);
    assert_eq!(runtime.inline_sprite_bindings[0].alt, RUNTIME_ALT);
    assert_eq!(editor.app.world.get::<UiTextLinks>(target).unwrap().on_link_click, TextLinkClickBinding::None);
    assert_eq!(editor.app.world.get::<RectTransform>(target).unwrap().size_delta[0], 18.0);
    let capture = format!("to-08-{step}.png");
    let tree = editor.tree();
    let image = editor.capture_tree(&tree, None, &output.join(&capture))?;
    assert_eq!(image.dimensions(), (WINDOW[0], WINDOW[1]));
    assert_eq!(rect(&tree, "InspectorBody").width, 200.0);
    checks.push(json!({ "step": step, "playing": editor.state.is_playing, "paused": editor.state.is_paused, "capture": capture, "scroll": editor.state.insp_scroll }));
    check_read_only_visibility(&tree, checks, step)?;

    let scroll = editor.state.insp_scroll;
    let (focus_panel, focus) = (editor.state.focus_panel, editor.state.canvas_controls.focus.clone());
    if editor.state.is_paused {
        position_field(editor, PICK, 1.0);
        let clipped = editor.tree();
        assert!(visible(&clipped), "negative control keeps the value visible");
        let error = check_read_only_visibility(&clipped, checks, "clipped notice negative control").expect_err("the gate must reject a clipped notice");
        assert!(error.to_string().contains(READ_ONLY));
    }
    editor.state.focus_panel = FocusPanel::Inspector;
    editor.state.canvas_controls.focus = Some(WRAP.into());
    tap(editor, KeyCode::Tab);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(RAYCAST));
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(WRAP));
    checks.push(json!({ "step": step, "tab_order": [WRAP, RAYCAST], "shift_tab": WRAP, "clicked_menu": false }));
    editor.state.insp_scroll = scroll;
    editor.state.focus_panel = focus_panel;
    editor.state.canvas_controls.focus = focus;
    Ok(())
}

fn check_read_only_visibility(tree: &UiTree, checks: &mut Vec<Value>, step: &str) -> VerifyResult {
    let continuation = format!("{READ_ONLY}::line_");
    let mut lines: Vec<_> = tree.iter().map(|(_, node)| node).filter(|node| node.name == READ_ONLY || node.name.starts_with(&continuation)).collect();
    lines.sort_by(|a, b| a.computed_rect.y.total_cmp(&b.computed_rect.y));
    let text = lines.iter().map(|n| label(tree, &n.name)).collect::<Vec<_>>().join(" ");
    assert_eq!(text, READ_ONLY_MESSAGE);

    let value_label = format!("{PICK}::lbl");
    for name in std::iter::once(PICK).chain(std::iter::once(value_label.as_str())).chain(lines.iter().map(|n| n.name.as_str())) {
        let node = node(tree, name);
        let value = node.computed_rect;
        let clip = inspector_clip(tree, name);
        let visible = fully_visible(tree, name);
        checks.push(json!({ "step": step, "node": name, "rect": bounds(value), "clip": clip.map(bounds), "visible": visible }));
        if !visible { return Err(format!("{step}: {name} is clipped in the Inspector").into()); }
        if let WidgetKind::Label { text, font_size } = &node.kind {
            assert_eq!(node.style.text_color, pk::MUTED, "{step}: {name}");
            assert!(crate::kit::measure(text, *font_size, node.style.font) <= value.width, "{step}: {name} text fits without ellipsis");
        }
    }
    Ok(())
}
