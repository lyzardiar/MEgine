//! Independent CIG-UE-01/02 replay. The parent replay owns CLI registration.

use super::*;
use crate::{controls_ctx::hover_name, headless_canvas::{Verification, author_click, author_key, author_reveal, author_select}, workspace::find_rect};
use me_asset::{AssetMeta, ImporterKind};
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity};
use me_scene::{PrefabAsset, PrefabSourceRef, RectTransform, SceneName, TransactionLog, UiCanvas, capture_scene_document, instantiate_linked_prefab};
use me_ui::{DockNode, DockTab, SplitAxis};
use serde_json::{Value, json};
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::Path};
use winit::keyboard::ModifiersState;

pub(crate) const FLAG: &str = "--verify-canvas-image-gradient-authoring";
const WINDOW: [u32; 2] = [880, 640];
const PREFAB: &str = "assets/GradientAuthoring.prefab.ron";
const SCENE: &str = "assets/GradientAuthoring.mscene.ron";
const IMAGE: &str = "Gradient Image";
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) fn verify(output: &Path, capture: bool) -> Result {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("canvas-image-gradient-authoring".into()).stack_size(8 * 1024 * 1024);
        let result = worker.spawn_scoped(scope, || report(output, capture).map_err(|error| error.to_string()))?.join()
            .map_err(|_| "Canvas Image gradient authoring worker panicked")?;
        result.map_err(Into::into)
    })
}

fn report(output: &Path, capture: bool) -> Result {
    fs::create_dir_all(output)?;
    let mut events = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| replay(output, capture, &mut events))).unwrap_or_else(|error| {
        let message = error.downcast_ref::<String>().map(String::as_str).or_else(|| error.downcast_ref::<&str>().copied()).unwrap_or("Replay assertion failed");
        Err(message.to_owned().into())
    });
    let bytes = serde_json::to_vec_pretty(&json!({
        "cases": ["CIG-05", "CIG-UE-01", "CIG-UE-02"], "window": WINDOW, "events": events, "capture": capture,
        "exit_code": u8::from(result.is_err()), "error": result.as_ref().err().map(ToString::to_string),
    }))?;
    let path = output.join("editor-gradient-authoring-report.json");
    fs::write(&path, &bytes)?;
    println!("Canvas Image gradient authoring BLAKE3={} ({})", blake3::hash(&bytes), path.display());
    result
}

fn fixture(root: &Path) -> Result<Verification> {
    fs::create_dir_all(root.join("assets"))?;
    let mut world = World::new();
    world.spawn((SceneName(IMAGE.into()), LocalTransform::IDENTITY, RectTransform { size_delta: [180.0, 120.0], ..Default::default() },
        UiImage { linear_gradient: Some(Gradient::default()), ..Default::default() }));
    let document = capture_scene_document(&mut world, IMAGE);
    let prefab = PrefabAsset { schema_version: document.schema_version, name: document.name, entities: document.entities };
    let meta = AssetMeta::for_path(PREFAB, ImporterKind::Prefab);
    fs::write(root.join(PREFAB), ron::ser::to_string(&prefab)?)?;
    meta.write(&root.join(PREFAB))?;
    let mut editor = Verification::with_dimensions(root, WINDOW)?;
    editor.state.new_2d_scene(&mut editor.app);
    let world = &mut editor.app.world;
    let canvas = world.spawn((SceneName("Gradient Canvas".into()), LocalTransform::IDENTITY, UiCanvas::default())).id();
    let owner = instantiate_linked_prefab(world, &prefab, PrefabSourceRef { guid: Some(meta.guid), path: PREFAB.into() }, Vec3::ZERO)?[0];
    world.entity_mut(owner).insert(ParentEntity(canvas));
    let path = root.join(SCENE);
    let archive = capture_scene_document(world, "Canvas Image gradient authoring");
    crate::scene_document::save_scene_document(&path, SCENE, &archive)?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    editor.state.game_aspect = crate::state::GameAspect::Free;
    editor.state.scene_is_2d = true;
    editor.state.scene_mask_clip = true;
    editor.state.show_activity_bar = false;
    Ok(editor)
}

fn layout(editor: &mut Verification, width: f32) {
    let tab = |id: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
    let view = Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.5, first: tab("scene_view"), second: tab("game_view") });
    let left = Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: 0.26, first: tab("hierarchy"), second: view });
    let available = WINDOW[0] as f32 - crate::dock_host::DOCK_SPLIT_PX;
    editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (available - width + 0.5) / available, first: left, second: tab("inspector") };
    editor.state.dock.maximized = None;
    for _ in 0..3 {
        let actual = rect(&editor.tree(), "InspectorBody").width;
        if (actual - width).abs() < 0.6 { return; }
        if let DockNode::Split { ratio, .. } = &mut editor.state.dock.main { *ratio += (actual - width) / available; }
    }
    assert!((rect(&editor.tree(), "InspectorBody").width - width).abs() <= 1.0, "Inspector target {width}");
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("Missing {id}")) }
fn xywh(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }
fn hit(tree: &UiTree, rect: UiRect) -> String { let [x, y] = center(rect); hover_name(tree, x, y) }
fn tap(editor: &mut Verification, code: KeyCode) { author_key(editor, code, ModifiersState::empty()); }
fn shortcut(editor: &mut Verification, code: KeyCode) { author_key(editor, code, ModifiersState::CONTROL); }
fn depth(editor: &Verification) -> [usize; 2] { let log = editor.app.world.resource::<TransactionLog>(); [log.undo_len(), log.redo_len()] }
fn saved(editor: &Verification, owner: Entity) -> Option<Gradient> { editor.app.world.get::<UiImage>(owner).unwrap().linear_gradient }
fn key_set(editor: &Verification, owner: Entity, key: &str) -> bool { editor.app.world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.contains(key) }
fn snapshot(editor: &mut Verification, owner: Entity) -> Result<Option<Gradient>> {
    let id = me_scene::scene_record_id(&editor.app.world, owner).ok_or("Missing fixture stable id")?;
    let document = capture_scene_document(&mut editor.app.world, "Gradient verification");
    Ok(document.entities.iter().find(|record| record.stable_id == id).and_then(|record| record.ui_image.as_ref()).and_then(|image| image.linear_gradient))
}

fn covered_toggle_geometry(tree: &UiTree) -> Value {
    let body = rect(tree, "InspectorBody");
    let label_id = format!("{ENABLE}Row::lbl");
    let marker_id = format!("{ENABLE}Row::ovr_bar");
    let label = tree.iter().find_map(|(_, node)| (node.name == label_id).then_some(node)).unwrap();
    let WidgetKind::Label { text, font_size } = &label.kind else { panic!("Missing gradient toggle label") };
    assert_eq!(text, "Linear Gradient");
    assert_eq!(label.style.font, FontKind::SansSemibold);
    let text_width = kit::measure(text, *font_size, label.style.font);
    let caption = rect(tree, &label_id);
    let marker = rect(tree, &marker_id);
    let toggle = rect(tree, ENABLE);
    assert!(caption.width >= text_width, "Gradient label width {} is below {text_width}", caption.width);
    assert!(marker.width > 0.0 && marker.height > 0.0 && marker.x + marker.width <= caption.x);
    if let Some(controls) = find_rect(tree, &format!("{ENABLE}Row::controls")) {
        let heading = rect(tree, &format!("{ENABLE}Row::title"));
        assert!(caption.y >= heading.y && caption.y + caption.height <= heading.y + heading.height);
        assert!(marker.y >= heading.y && marker.y + marker.height <= heading.y + heading.height);
        assert!(heading.y + heading.height <= controls.y && controls.contains(toggle.x, toggle.y));
        assert!(controls.contains(toggle.x + toggle.width, toggle.y + toggle.height));
    } else {
        assert!(caption.x + caption.width <= toggle.x);
        assert!(caption.y < toggle.y + toggle.height && toggle.y < caption.y + caption.height);
    }
    assert!(toggle.width >= 20.0 && toggle.height >= 20.0);
    let receiver = hit(tree, toggle);
    assert_eq!(receiver, ENABLE);
    for node in [marker, caption, toggle] {
        assert!(node.x >= body.x && node.x + node.width <= body.x + body.width, "Covered gradient row overflows horizontally");
        assert!(node.y >= body.y && node.y + node.height <= body.y + body.height, "Covered gradient row is vertically clipped");
    }
    json!({"label": text, "label_xywh": xywh(caption), "label_text_width": text_width, "marker_xywh": xywh(marker),
        "toggle_xywh": xywh(toggle), "center_receiver": receiver, "body_xywh": xywh(body), "horizontal_overflow": 0})
}

fn geometry(editor: &mut Verification, width: f32, output: &Path, capture: bool, events: &mut Vec<Value>) -> Result {
    layout(editor, width);
    let ids = [ENABLE, DIRECTION, REVERSE, START, END, STRIP];
    let mut controls = Vec::new();
    let mut previous_y = f32::NEG_INFINITY;
    for id in ids {
        let tree = author_reveal(editor, id);
        let body = rect(&tree, "InspectorBody");
        let content = rect(&tree, "InspectorContent");
        let control = rect(&tree, id);
        let recipient = hit(&tree, control);
        let overflow = (body.x - control.x).max(control.x + control.width - body.x - body.width).max(0.0);
        let content_y = control.y - content.y;
        assert!(content_y > previous_y, "{id} is out of Inspector order");
        previous_y = content_y;
        assert_eq!(overflow, 0.0, "{id} overflows at {width}px");
        assert!(control.y >= body.y && control.y + control.height <= body.y + body.height, "{id} is vertically clipped");
        if id == STRIP { assert!(control.width >= 120.0 && control.height >= 32.0); }
        else {
            assert!(control.width >= 20.0 && control.height >= 20.0);
            assert_eq!(recipient, id);
        }
        controls.push(json!({"id": id, "xywh": xywh(control), "body_xywh": xywh(body), "content_xywh": xywh(content), "content_y": content_y, "center_receiver": recipient, "overflow": overflow}));
    }
    events.push(json!({"case": "inspector_geometry", "inspector_width": width, "controls": controls}));
    if capture { editor.capture(&output.join(format!("CIG-UE-01-{width:.0}-normal.png")))?; }
    author_click(editor, ENABLE);
    let closed = editor.tree();
    assert!(find_rect(&closed, STRIP).is_none());
    assert!(find_rect(&closed, DIRECTION).is_none());
    tap(editor, KeyCode::Space);
    let opened = editor.tree();
    assert!(find_rect(&opened, DIRECTION).is_some());
    let mut focus = vec![ENABLE.to_owned()];
    for id in [DIRECTION, REVERSE, START, END] {
        tap(editor, KeyCode::Tab);
        let tree = editor.tree();
        let target = crate::inspector_panel::prefab::prefab_ops::keyboard_target(&editor.state).expect("Prefab keyboard target");
        assert_eq!(target, id);
        assert_eq!(hit(&tree, rect(&tree, id)), id);
        focus.push(target);
    }
    author_key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(crate::inspector_panel::prefab::prefab_ops::keyboard_target(&editor.state).as_deref(), Some(START));
    tap(editor, KeyCode::Enter);
    let tree = editor.tree();
    let popup = rect(&tree, "ColorPickerPopover");
    assert!(popup.x >= 0.0 && popup.y >= 0.0 && popup.x + popup.width <= WINDOW[0] as f32 && popup.y + popup.height <= WINDOW[1] as f32);
    let mut picker = Vec::new();
    for (index, id) in CHANNELS.into_iter().chain([CONFIRM, CANCEL]).enumerate() {
        assert_eq!(editor.state.image_gradient_draft.as_ref().unwrap().focus, index);
        let control = rect(&tree, id);
        let recipient = hit(&tree, control);
        assert_eq!(recipient, id);
        assert!(control.width >= 20.0 && control.height >= 20.0);
        picker.push(json!({"id": id, "xywh": xywh(control), "center_receiver": recipient, "focus_step": index}));
        tap(editor, KeyCode::Tab);
    }
    for id in TRACKS {
        let track = rect(&tree, id);
        assert_eq!(hit(&tree, track), id);
        assert!(track.width >= 20.0 && track.height >= 20.0);
        picker.push(json!({"id": id, "xywh": xywh(track), "center_receiver": hit(&tree, track)}));
    }
    if capture { editor.capture(&output.join(format!("CIG-UE-01-{width:.0}-picker.png")))?; }
    tap(editor, KeyCode::Escape);
    assert_eq!(crate::inspector_panel::prefab::prefab_ops::keyboard_target(&editor.state).as_deref(), Some(START));
    author_click(editor, END);
    assert_eq!(editor.state.image_gradient_draft.as_ref().unwrap().endpoint, Endpoint::End);
    author_click(editor, CANCEL);
    author_click(editor, DIRECTION);
    author_click(editor, VERTICAL);
    author_click(editor, REVERSE);
    author_click(editor, MENU);
    let tree = editor.tree();
    let menu: Vec<_> = [RESET, REVERT].into_iter().map(|id| {
        let target = rect(&tree, id);
        assert_eq!(hit(&tree, target), id);
        assert!(target.width >= 20.0 && target.height >= 20.0);
        json!({"id": id, "xywh": xywh(target), "center_receiver": hit(&tree, target)})
    }).collect();
    tap(editor, KeyCode::Escape);
    let tree = author_reveal(editor, STRIP);
    let owner = editor.state.inspected_entity().unwrap();
    let gradient = saved(editor, owner).unwrap();
    assert_eq!(gradient.direction, Direction::Vertical);
    assert!(gradient.reverse && key_set(editor, owner, KEY));
    let covered_toggle = covered_toggle_geometry(&tree);
    if capture { editor.capture_tree(&tree, None, &output.join(format!("CIG-UE-01-{width:.0}-vertical-reversed.png")))?; }
    author_click(editor, START);
    assert!(editor.state.image_gradient_draft.is_some());
    tap(editor, KeyCode::Escape);
    assert!(editor.state.image_gradient_draft.is_none());
    let covered_esc_focus = crate::inspector_panel::prefab::prefab_ops::keyboard_target(&editor.state);
    assert_eq!(covered_esc_focus.as_deref(), Some(START));
    author_click(editor, MENU);
    author_click(editor, REVERT);
    events.push(json!({"case": "inspector_navigation", "requested_width": width, "focus": focus,
        "shift_tab": START, "esc_focus": START, "picker_xywh": xywh(popup), "picker": picker, "menu": menu,
        "covered_toggle": covered_toggle, "covered_esc_focus": covered_esc_focus}));
    Ok(())
}

fn replay(output: &Path, capture: bool, events: &mut Vec<Value>) -> Result {
    let root = std::path::absolute(output)?.join(format!("project-{}", std::process::id()));
    let mut editor = fixture(&root)?;
    layout(&mut editor, 320.0);
    let owner = author_select(&mut editor, IMAGE);
    for width in [320.0, 200.0] { geometry(&mut editor, width, output, capture, events)?; }
    transactions(&mut editor, owner, output, capture, events)
}

fn transactions(editor: &mut Verification, owner: Entity, output: &Path, capture: bool, events: &mut Vec<Value>) -> Result {
    let mut image = editor.app.world.get::<UiImage>(owner).unwrap().clone();
    image.color = [0.75, 0.8, 0.9, 1.0];
    crate::canvas_ops::edit_components(&mut editor.state, &mut editor.app, owner, "Fixture Tint", [CanvasComponentEdit::Image(Some(image))]);
    assert!(key_set(editor, owner, "ui_image.color"));
    assert!(!key_set(editor, owner, KEY));
    let base = depth(editor);
    let initial = saved(editor, owner).unwrap();
    assert!(crate::rect_tool::focus(&mut editor.state, &mut editor.app), "Frame the fixture Image in Scene");
    let closed_tree = author_reveal(editor, STRIP);
    let committed_strip = rect(&closed_tree, STRIP);
    let initial_frame = capture.then(|| editor.capture_tree(&closed_tree, None, &output.join("CIG-UE-02-initial.png"))).transpose()?;
    author_click(editor, START);
    let tree = author_reveal(editor, STRIP);
    let track = rect(&tree, TRACKS[3]);
    let strip = rect(&tree, STRIP);
    let popup = rect(&tree, "ColorPickerPopover");
    let view_roi = |id| {
        let view = rect(&tree, id);
        // Use the same viewport pixels with and without the Inspector popup.
        UiRect { width: view.width.min(popup.x - view.x - 2.0), ..view }
    };
    let scene = view_roi("scene_view");
    let game = view_roi("game_view");
    assert!(scene.width > 0.0 && game.width > 0.0);
    let scene_frame = crate::rect_tool::viewport_frame(&mut editor.app, rect(&tree, "scene_view"), &editor.state);
    let node = scene_frame.node(owner).expect("Fixture Image is laid out in Scene");
    let point = crate::rect_tool_projection::node_point(&scene_frame, owner, crate::rect_tool_projection::rect_point(node.local_rect, 0, 0), None)
        .expect("Fixture Image projects into Scene");
    events.push(json!({"step": "draft_sample_regions", "scene": xywh(scene), "game": xywh(game), "scene_image_center": point.to_array()}));
    assert!(point.x >= scene.x && point.x < scene.x + scene.width && point.y >= scene.y && point.y < scene.y + scene.height,
        "Fixture Image center {point:?} is outside the unobscured Scene sample area {scene:?}");
    let before = capture.then(|| editor.capture_tree(&tree, None, &output.join("CIG-UE-02-before.png"))).transpose()?;
    let [x, y] = center(track);
    editor.pointer([x, y], ElementState::Pressed);
    editor.move_cursor([track.x + track.width * 0.25, y]);
    editor.pointer([track.x + track.width * 0.25, y], ElementState::Released);
    let drafted_alpha = preview(&editor.state, owner).unwrap().start_color[3];
    assert!((drafted_alpha - 0.25).abs() < 0.001);
    assert_eq!(saved(editor, owner), Some(initial));
    assert_eq!(snapshot(editor, owner)?, Some(initial));
    assert_eq!(depth(editor), base);
    assert!(!key_set(editor, owner, KEY));
    let draft_frame = capture.then(|| editor.capture(&output.join("CIG-UE-02-draft.png"))).transpose()?;
    let draft_pixels = match (&before, &draft_frame) {
        (Some(before), Some(draft)) => Some([pixel_diff(before, draft, strip), pixel_diff(before, draft, scene), pixel_diff(before, draft, game)]),
        _ => None,
    };
    events.push(json!({"step": "alpha_drag_draft", "value": drafted_alpha, "saved_alpha": initial.start_color[3],
        "history": depth(editor), "gradient_key": key_set(editor, owner, KEY), "strip_scene_game_changed_pixels": draft_pixels}));
    if let Some(counts) = draft_pixels {
        assert!(counts[0] > 0 && counts[1] > 0 && counts[2] == 0, "Draft diff [strip, Scene, Game] {counts:?}");
    }
    author_click(editor, CONFIRM);
    let committed = saved(editor, owner).unwrap();
    assert_eq!(committed.start_color[3], drafted_alpha);
    assert_eq!(depth(editor), [base[0] + 1, 0]);
    assert!(key_set(editor, owner, KEY));
    let committed_capture = if let Some(before) = initial_frame.as_ref() {
        let frame = editor.capture(&output.join("CIG-UE-02-confirmed.png"))?;
        let counts = [pixel_diff(before, &frame, committed_strip), pixel_diff(before, &frame, scene), pixel_diff(before, &frame, game)];
        assert!(counts.into_iter().all(|count| count > 0), "Confirm diff [strip, Scene, Game] {counts:?}");
        Some((frame, counts))
    } else { None };
    events.push(json!({"step":"confirm", "history":depth(editor), "gradient_key":true,
        "strip_scene_game_changed_pixels":committed_capture.as_ref().map(|(_, counts)| counts)}));
    shortcut(editor, KeyCode::KeyZ);
    assert_eq!(saved(editor, owner), Some(initial));
    assert!(!key_set(editor, owner, KEY));
    assert_eq!(depth(editor), [base[0], 1]);
    let undo_pixels = if let Some(before) = initial_frame.as_ref() {
        let frame = editor.capture(&output.join("CIG-UE-02-undo.png"))?;
        let changed = pixel_diff(before, &frame, game);
        assert_eq!(changed, 0, "Undo must restore Game pixels");
        Some(changed)
    } else { None };
    events.push(json!({"step":"undo", "history":depth(editor), "gradient_key":false, "game_changed_pixels_against_initial":undo_pixels}));
    shortcut(editor, KeyCode::KeyY);
    assert_eq!(saved(editor, owner), Some(committed));
    assert!(key_set(editor, owner, KEY));
    assert_eq!(depth(editor), [base[0] + 1, 0]);
    let redo_pixels = if let Some((confirmed, _)) = committed_capture.as_ref() {
        let frame = editor.capture(&output.join("CIG-UE-02-redo.png"))?;
        let changed = pixel_diff(confirmed, &frame, game);
        assert_eq!(changed, 0, "Redo must restore committed Game pixels");
        Some(changed)
    } else { None };
    events.push(json!({"step":"redo", "history":depth(editor), "gradient_key":true, "game_changed_pixels_against_confirmed":redo_pixels}));
    let committed_depth = depth(editor);
    for step in ["same_value", "invalid", "escape", "cancel", "window_blur", "selection_change", "play"] {
        author_click(editor, START);
        if step == "invalid" {
            editor.controls.handle_ime_commit("nan", &mut editor.state);
            assert!(find_rect(&editor.tree(), "UiImageGradientPickerError").is_some());
            assert_eq!(preview(&editor.state, owner), Some(&committed));
            tap(editor, KeyCode::Tab);
            tap(editor, KeyCode::Enter);
            assert!(editor.state.image_gradient_draft.is_some());
            tap(editor, KeyCode::Escape);
        } else if step == "same_value" { author_click(editor, CONFIRM); }
        else {
            editor.controls.handle_ime_commit("0.5", &mut editor.state);
            assert_ne!(preview(&editor.state, owner), Some(&committed));
            match step {
                "escape" => tap(editor, KeyCode::Escape),
                "cancel" => author_click(editor, CANCEL),
                "window_blur" => editor.controls.handle_window_focus_lost(&mut editor.state, &mut editor.app),
                "selection_change" => { author_select(editor, "Gradient Canvas"); author_select(editor, IMAGE); }
                "play" => {
                    shortcut(editor, KeyCode::KeyP);
                    assert!(editor.state.is_playing);
                    let tree = author_reveal(editor, ENABLE);
                    let target = rect(&tree, ENABLE);
                    assert_ne!(hit(&tree, target), ENABLE);
                    editor.click_position(center(target));
                    assert!(find_rect(&editor.tree(), "UiImageGradientReadOnly").is_some());
                    assert_eq!(saved(editor, editor.state.inspected_entity().unwrap()), Some(committed));
                    if capture { editor.capture(&output.join("CIG-UE-02-play-read-only.png"))?; }
                    shortcut(editor, KeyCode::KeyP);
                    assert!(!editor.state.is_playing);
                }
                _ => unreachable!(),
            }
        }
        let owner = editor.state.inspected_entity().unwrap();
        assert!(editor.state.image_gradient_draft.is_none());
        assert_eq!(saved(editor, owner), Some(committed), "{step}");
        assert_eq!(depth(editor), committed_depth, "{step}");
        events.push(json!({"step": step, "history": depth(editor), "gradient_key": key_set(editor, owner, KEY)}));
    }
    let owner = editor.state.inspected_entity().unwrap();
    author_click(editor, MENU);
    author_click(editor, REVERT);
    assert_eq!(saved(editor, owner), Some(initial));
    assert!(!key_set(editor, owner, KEY));
    assert!(key_set(editor, owner, "ui_image.color"));
    events.push(json!({"step":"revert", "history":depth(editor), "gradient_key":false, "independent_tint_key":true}));
    let mut invalid = initial;
    invalid.direction = Direction::Unknown;
    invalid.start_color[3] = 1.4;
    editor.app.world.get_mut::<UiImage>(owner).unwrap().linear_gradient = Some(invalid);
    assert!(find_rect(&editor.tree(), "UiImageGradientError").is_some());
    let invalid_pixels = if capture {
        let frame = editor.capture(&output.join("CIG-UE-02-invalid.png"))?;
        editor.app.world.get_mut::<UiImage>(owner).unwrap().linear_gradient = None;
        let disabled = editor.capture(&output.join("CIG-UE-02-invalid-reference.png"))?;
        editor.app.world.get_mut::<UiImage>(owner).unwrap().linear_gradient = Some(invalid);
        let changed = pixel_diff(&frame, &disabled, game);
        assert_eq!(changed, 0, "Game must bypass the invalid gradient");
        Some(changed)
    } else { None };
    events.push(json!({"step":"invalid_stored", "history":depth(editor), "game_changed_pixels_against_disabled":invalid_pixels}));
    let old_depth = depth(editor);
    author_click(editor, MENU);
    author_click(editor, RESET);
    assert_eq!(saved(editor, owner), Some(Gradient::default()));
    assert_eq!(depth(editor), [old_depth[0] + 1, 0]);
    assert!(find_rect(&editor.tree(), "UiImageGradientError").is_none());
    events.push(json!({"step":"reset_invalid", "history":depth(editor), "gradient_key":key_set(editor, owner, KEY)}));
    shortcut(editor, KeyCode::KeyZ);
    assert_eq!(saved(editor, owner), Some(invalid));
    assert!(find_rect(&editor.tree(), "UiImageGradientError").is_some());
    events.push(json!({"step":"undo_reset", "history":depth(editor), "gradient_key":key_set(editor, owner, KEY), "error_restored":true}));
    Ok(())
}

fn pixel_diff(before: &image::RgbaImage, after: &image::RgbaImage, rect: UiRect) -> usize {
    let x = rect.x.ceil().max(0.0) as u32..(rect.x + rect.width).floor().min(before.width() as f32) as u32;
    let y = rect.y.ceil().max(0.0) as u32..(rect.y + rect.height).floor().min(before.height() as f32) as u32;
    y.map(|y| x.clone().filter(|x| before.get_pixel(*x, y) != after.get_pixel(*x, y)).count()).sum()
}

#[cfg(test)]
#[test]
fn canvas_image_gradient_authoring_offscreen() {
    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_641bd2c9").join(me_project::unique_id().unwrap());
    verify(&output, true).unwrap();
}
