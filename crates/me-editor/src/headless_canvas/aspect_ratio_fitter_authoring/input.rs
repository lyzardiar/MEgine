use super::{CHILD, Verification, VerifyResult, WINDOW};
use crate::controls_ctx::hover_name;
use crate::headless_canvas::auto_layout::{center, click, history, key, label, node};
use crate::state::{FocusedInput, OpenMenu};
use me_scene::{AspectRatioFitMode, AspectRatioFitter};
use me_ui::{UiRect, UiTree, WidgetKind, rect_layout::intersect_rect};
use serde_json::{Value, json};
use std::path::Path;
use winit::{dpi::PhysicalPosition, event::MouseScrollDelta, keyboard::{KeyCode, ModifiersState}};

// Inspector authoring contract from task_75bf3361.
const MODE: &str = "CanvasPick_AspectMode";
const RATIO: &str = "CanvasEdit_AspectRatio";
const DRAFT: &str = "AspectRatio";
const RATIO_ERROR: &str = "AspectFitter::RatioError";
const DIAGNOSTIC: &str = "AspectFitter::Issue_0";
const OPTIONS: [&str; 5] = ["None", "Width Controls Height", "Height Controls Width", "Fit In Parent", "Envelope Parent"];
const EDGE: f32 = 4.0;

fn option(index: usize) -> String { format!("AspectModeOption_{index}") }
fn rect(tree: &UiTree, id: &str) -> UiRect { node(tree, id).computed_rect }
fn rect_value(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }
pub(super) fn inspector_rect(tree: &UiTree) -> [f32; 4] { rect_value(rect(tree, "InspectorBody")) }

fn inspect_clip(tree: &UiTree, id: &str) -> Option<UiRect> {
    let mut clip = rect(tree, "InspectorBody");
    let mut parent = node(tree, id).parent;
    while let Some(ancestor) = parent.and_then(|id| tree.get(id)) {
        if ancestor.style.clip_children { clip = intersect_rect(clip, ancestor.computed_rect)?; }
        parent = ancestor.parent;
    }
    Some(clip)
}

fn contains(outer: UiRect, inner: UiRect) -> bool {
    inner.x + 0.01 >= outer.x && inner.y + 0.01 >= outer.y
        && inner.x + inner.width <= outer.x + outer.width + 0.01 && inner.y + inner.height <= outer.y + outer.height + 0.01
}

fn scroll(editor: &mut Verification, distance: f32) {
    let tree = editor.tree();
    editor.move_cursor(center(rect(&tree, "InspectorBody")));
    editor.controls.handle_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -f64::from(distance))), Some(&tree), &mut editor.state, &mut editor.app);
}

pub(super) fn reveal(editor: &mut Verification, id: &str) {
    let mut previous_gap = f32::INFINITY;
    loop {
        let tree = editor.tree();
        let field = rect(&tree, id);
        let clip = inspect_clip(&tree, id).expect("Inspector clip");
        if contains(clip, field) { return; }

        let above = clip.y - field.y;
        let below = field.y + field.height - clip.y - clip.height;
        let gap = above.max(below);
        assert!(gap > 0.0 && gap < previous_gap,
            "{id} not visible after Inspector wheel input: field {field:?}, clip {clip:?}, scroll {}, previous gap {previous_gap}",
            editor.state.insp_scroll);
        previous_gap = gap;

        // Wheel pixels and content pixels have different scales. Read back the presented
        // geometry between gestures so a tall Inspector cannot scroll past the target.
        let step = (clip.height * 0.25).max(1.0);
        let distance = if above > 0.0 { -(above + 2.0 * EDGE) } else { below + 4.0 * EDGE };
        scroll(editor, distance.clamp(-step, step));
    }
}

fn tap(editor: &mut Verification, code: KeyCode) { key(editor, code, ModifiersState::empty()); }
pub(super) fn escape(editor: &mut Verification) { tap(editor, KeyCode::Escape); }

fn menu_open(editor: &Verification) -> bool {
    editor.state.open_menu == OpenMenu::CanvasPicker && editor.state.canvas_picker.as_deref() == Some(MODE)
}

fn ratio_focused(editor: &Verification) -> bool {
    editor.state.focused_input == FocusedInput::InspectorCanvas && editor.state.numeric_field.as_deref() == Some(DRAFT)
}

fn write_draft(editor: &mut Verification, draft: &str) {
    key(editor, KeyCode::KeyA, ModifiersState::CONTROL);
    editor.controls.handle_ime_commit(draft, &mut editor.state);
    assert_eq!(editor.state.numeric_draft, draft, "IME draft");
}

fn click_at(editor: &mut Verification, checks: &mut Vec<Value>, step: &str, point: [f32; 2], expected: Option<&str>) {
    let tree = editor.tree();
    let hit = hover_name(&tree, point[0], point[1]);
    let raw = tree.hit_test(point[0], point[1]).and_then(|id| tree.get(id)).map(|n| n.name.as_str());
    checks.push(json!({ "step": step, "point": point, "raw_hit": raw, "hit": hit, "expected_hit": expected }));
    match expected {
        Some(id) => assert_eq!(hit, id, "{step} hit at {point:?}"),
        None => assert!(hit != MODE && hit != RATIO && !hit.starts_with("AspectModeOption_"), "{step} hit {hit} at {point:?}"),
    }
    editor.click_position(point);
}

fn rects(editor: &mut Verification, checks: &mut Vec<Value>, step: &str) -> (UiRect, UiRect, UiRect) {
    let tree = editor.tree();
    let mode = rect(&tree, MODE);
    let ratio = rect(&tree, RATIO);
    let mode_clip = inspect_clip(&tree, MODE).expect("mode clip");
    let ratio_clip = inspect_clip(&tree, RATIO).expect("ratio clip");
    let arrow = rect(&tree, &format!("{MODE}::chev"));
    let content = rect(&tree, "InspectorContent");
    let section = node(&tree, "Fold_AspectRatioFitter::body");
    let [left, _, right, _] = section.style.padding_sides();
    let body = section.computed_rect;
    checks.push(json!({ "step": step, "scroll": editor.state.insp_scroll, "content": rect_value(content), "mode": rect_value(mode), "ratio": rect_value(ratio),
        "section": rect_value(body), "side_padding": [left, right], "arrow": rect_value(arrow), "mode_clip": rect_value(mode_clip), "ratio_clip": rect_value(ratio_clip),
        "mode_hit_rect": intersect_rect(mode, mode_clip).map(rect_value), "ratio_hit_rect": intersect_rect(ratio, ratio_clip).map(rect_value) }));
    assert_eq!([left, right], [8.0; 2], "Aspect section side padding");
    for (id, field, clip) in [(MODE, mode, mode_clip), (RATIO, ratio, ratio_clip)] {
        assert!(field.height >= 24.0 && contains(clip, field), "{step} {id} size or clip: {field:?} in {clip:?}");
        assert!((field.x - body.x - left).abs() < 0.5 && (field.width - (body.width - left - right)).abs() < 0.5, "{step} {id} spans the Aspect section content width");
    }
    assert!(mode.y + mode.height <= ratio.y && contains(mode, arrow), "stacked fields / arrow containment");
    (mode, ratio, arrow)
}

fn point_probes(editor: &mut Verification, checks: &mut Vec<Value>, step: &str) {
    let (mode, ratio, arrow) = rects(editor, checks, step);
    for (name, point) in [("mode center", center(mode)), ("mode arrow", center(arrow))] {
        click_at(editor, checks, name, point, Some(MODE));
        assert!(menu_open(editor), "{name} opens picker");
        escape(editor);
        assert!(!menu_open(editor), "Esc closes picker");
    }
    click_at(editor, checks, "ratio center", center(ratio), Some(RATIO));
    assert!(ratio_focused(editor), "ratio center receives edit focus");
    escape(editor);
    for (name, field) in [("outside mode", mode), ("outside ratio", ratio)] {
        click_at(editor, checks, name, [field.x - EDGE, center(field)[1]], None);
        assert!(!menu_open(editor) && !ratio_focused(editor), "{name} opens no field");
    }
}

pub(super) fn narrow(editor: &mut Verification, output: &Path, checks: &mut Vec<Value>) -> VerifyResult {
    let initial = editor.tree();
    for id in [MODE, RATIO] {
        let field = rect(&initial, id);
        let clip = inspect_clip(&initial, id).expect("initial Inspector clip");
        let [x, y] = center(field);
        let hit = hover_name(&initial, x, y);
        checks.push(json!({ "step": "before reveal", "control": id, "scroll": editor.state.insp_scroll, "field": rect_value(field),
            "clip": rect_value(clip), "hit_rect": intersect_rect(field, clip).map(rect_value), "center": [x, y], "hit": hit }));
        if y > clip.y + clip.height + EDGE || y < clip.y - EDGE { assert_ne!(hit, id, "{id} center is outside the Inspector clip"); }
    }
    reveal(editor, RATIO);
    point_probes(editor, checks, "visible value domains");
    let before = editor.state.insp_scroll;
    scroll(editor, if before >= 12.0 { -12.0 } else { 12.0 });
    assert!((before - editor.state.insp_scroll).abs() >= 2.0, "Inspector wheel moved the content");
    point_probes(editor, checks, "visible value domains after wheel");
    editor.capture(&output.join("ar-ue-01-inspector.png"))?;

    click(editor, MODE);
    assert!(menu_open(editor), "mode picker opens");
    let tree = editor.tree();
    let window = UiRect { x: 0.0, y: 0.0, width: WINDOW[0] as f32, height: WINDOW[1] as f32 };
    let mut previous_bottom = 0.0;
    for (index, expected) in OPTIONS.into_iter().enumerate() {
        let id = option(index);
        let row = node(&tree, &id);
        let bounds = row.computed_rect;
        let caption = row.children.iter().filter_map(|&child| tree.get(child)).find(|n| n.name.ends_with("::lbl")).expect("mode option caption");
        let WidgetKind::Label { text, font_size } = &caption.kind else { panic!("mode option caption must be a label") };
        let measured = text.lines().map(|line| crate::kit::measure(line, *font_size, caption.style.font)).fold(0.0, f32::max);
        let checked = row.children.iter().filter_map(|&child| tree.get(child)).any(|n| matches!(n.kind, WidgetKind::Icon { glyph: me_ui::icons::lucide::CHECK, .. }));
        let [x, y] = center(bounds);
        let hit = hover_name(&tree, x, y);
        checks.push(json!({ "step": "mode option", "index": index, "text": text, "row": rect_value(bounds), "caption": rect_value(caption.computed_rect),
            "text_width": measured, "checked": checked, "hit": hit }));
        assert_eq!(text.split_whitespace().collect::<Vec<_>>().join(" "), expected, "mode row {index} text");
        assert_eq!(checked, index == 3, "mode row {index} selection checkmark");
        assert!(contains(bounds, caption.computed_rect) && measured <= caption.computed_rect.width + 0.5, "mode row {index} text fits");
        assert!(contains(window, bounds) && bounds.y >= previous_bottom && bounds.height >= 24.0, "mode row {index} fits and follows the previous row");
        assert_eq!(hit, id, "mode option {index} hit");
        previous_bottom = bounds.y + bounds.height;
    }
    editor.capture(&output.join("ar-ue-01-mode-menu.png"))?;
    escape(editor);
    Ok(())
}

fn expect_fit_preview(editor: &mut Verification, depth: usize) {
    let entity = editor.entity(CHILD);
    assert_eq!(editor.app.world.get::<AspectRatioFitter>(entity).unwrap().mode, AspectRatioFitMode::FitInParent, "mode preview leaves author mode unchanged");
    assert_eq!(history(editor).undo_len(), depth, "mode preview leaves Undo depth unchanged");
}

pub(super) fn confirm_envelope(editor: &mut Verification, checks: &mut Vec<Value>, depth: usize) {
    assert!(!menu_open(editor));
    scroll(editor, -2048.0);
    let before = focus_frame(editor, checks, "Tab from clipped mode to ratio");
    assert!(!before, "Tab reveal must start with the ratio outside the clip");
    tap(editor, KeyCode::Tab);
    assert!(ratio_focused(editor), "Tab moves from mode to ratio");
    assert!(focus_frame(editor, checks, "Tab revealed ratio"), "Tab reveals the entire ratio field");
    tap(editor, KeyCode::Tab);
    assert!(!ratio_focused(editor), "Tab moves beyond the ratio field without focusing the readouts");
    focus_frame(editor, checks, "Tab next control");
    let next = editor.state.canvas_controls.focus.as_deref().or(editor.state.physics_ui.keyboard_target.as_deref());
    let menu = crate::inspector_image_fill::gradient::MENU;
    assert_eq!(next, Some(menu), "Tab must skip the Aspect readouts and focus the Image menu");
    tap(editor, KeyCode::Tab);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some("UiImgSpritePickBtn"), "Tab reaches the Image sprite picker");
    let tree = editor.tree();
    assert!(contains(inspect_clip(&tree, "UiImgSpritePickBtn").expect("sprite picker clip"), rect(&tree, "UiImgSpritePickBtn")), "Tab reveals the sprite picker");
    focus_frame(editor, checks, "Tab reached sprite picker");
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some("CompMenu_UiImage"), "Shift+Tab returns to the Image component menu");
    focus_frame(editor, checks, "Shift+Tab Image menu");
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert!(ratio_focused(editor), "Shift+Tab returns from the Image menu to ratio");
    focus_frame(editor, checks, "Shift+Tab ratio");
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    focus_frame(editor, checks, "Shift+Tab mode");
    tap(editor, KeyCode::Enter);
    assert!(menu_open(editor), "Shift+Tab returns to mode; Enter opens it");
    tap(editor, KeyCode::ArrowDown);
    expect_fit_preview(editor, depth);
    escape(editor);
    assert!(!menu_open(editor));
    expect_fit_preview(editor, depth);
    focus_frame(editor, checks, "Esc returns mode focus");
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(MODE));
    checks.push(json!({ "step": "keyboard mode preview / Esc", "undo_depth": depth }));

    tap(editor, KeyCode::Enter);
    assert!(menu_open(editor), "Esc returns keyboard focus to mode picker");
    tap(editor, KeyCode::ArrowDown);
    click_at(editor, checks, "lose mode focus", [10.0, WINDOW[1] as f32 - 10.0], None);
    assert!(!menu_open(editor));
    expect_fit_preview(editor, depth);

    click(editor, MODE);
    escape(editor);
    tap(editor, KeyCode::Enter);
    assert!(menu_open(editor), "Enter starts navigation at the saved mode");
    tap(editor, KeyCode::ArrowDown);
    expect_fit_preview(editor, depth);
    tap(editor, KeyCode::Enter);
    assert!(!menu_open(editor), "Enter commits and closes the mode picker");
    checks.push(json!({ "step": "keyboard mode confirmed", "undo_depth": history(editor).undo_len() }));
}

fn focus_frame(editor: &mut Verification, checks: &mut Vec<Value>, step: &str) -> bool {
    let tree = editor.tree();
    let ratio = rect(&tree, RATIO);
    let clip = inspect_clip(&tree, RATIO).unwrap();
    let visible = contains(clip, ratio);
    let order = editor.state.canvas_tab_order.borrow();
    let order: Vec<_> = order.1.iter().map(|(id, _)| id.as_str()).collect();
    assert!(order.windows(2).any(|ids| ids == [MODE, DRAFT]), "mode and ratio are consecutive Tab targets");
    assert!(order.iter().all(|name| !name.starts_with("AspectFitter::")), "readouts are not Tab targets");
    checks.push(json!({ "step": step, "control_focus": editor.state.canvas_controls.focus, "keyboard_target": editor.state.physics_ui.keyboard_target,
        "numeric_field": editor.state.numeric_field, "focus": format!("{:?}", editor.state.focused_input), "order": order,
        "scroll": editor.state.insp_scroll, "ratio_rect": rect_value(ratio), "clip": rect_value(clip), "ratio_fully_visible": visible }));
    visible
}

pub(super) fn wrapped_conflict_focus(editor: &mut Verification, output: &Path, checks: &mut Vec<Value>) -> VerifyResult {
    let id = "AspectFitter::Issue_1";
    reveal(editor, id);
    let tree = editor.tree();
    let last = tree.iter().filter(|(_, row)| row.name.starts_with("AspectFitter::Issue_1::line_")).max_by(|(_, a), (_, b)| a.computed_rect.y.total_cmp(&b.computed_rect.y))
        .expect("long driver name must wrap in the 200px Inspector").1.name.clone();
    reveal(editor, &last);
    let tree = editor.tree();
    let clip = inspect_clip(&tree, id).expect("height dependency diagnostic clip");
    let rows: Vec<_> = tree.iter().filter(|(_, row)| row.name == id || row.name.starts_with("AspectFitter::Issue_1::line_"))
        .map(|(_, row)| row.computed_rect).collect();
    assert!(rows.len() > 2, "long driver name must wrap in the 200px Inspector");
    assert!(rows.iter().all(|row| contains(clip, *row)), "wrapped diagnostic is fully visible");
    assert!(rows.windows(2).all(|pair| pair[0].y + pair[0].height <= pair[1].y + 0.01));
    let png = "ar-ue-01-long-conflict.png";
    checks.push(json!({"step":"wrapped height dependency", "png":png, "rows":rows.into_iter().map(rect_value).collect::<Vec<_>>(), "clip":rect_value(clip)}));
    editor.capture_tree(&tree, None, &output.join(png))?;
    click_at(editor, checks, "wrapped dependency stays display-only", center(rect(&tree, id)), None);
    assert!(!ratio_focused(editor) && !menu_open(editor));
    focus_frame(editor, checks, "wrapped dependency pointer focus");
    Ok(())
}

pub(super) fn edit_number(editor: &mut Verification, field: &str, text: &str) {
    click(editor, field);
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas, "{field} editor focus");
    write_draft(editor, text);
    tap(editor, KeyCode::Enter);
}

pub(super) fn enter_ratio(editor: &mut Verification, text: &str) {
    edit_number(editor, RATIO, text);
    assert!(!ratio_focused(editor), "valid ratio releases edit focus");
}

pub(super) fn pick_mode(editor: &mut Verification, index: usize) {
    click(editor, MODE);
    assert!(menu_open(editor));
    click(editor, &option(index));
    assert!(!menu_open(editor));
}

pub(super) fn reject_ratio(editor: &mut Verification, checks: &mut Vec<Value>, draft: &str) {
    edit_number(editor, RATIO, draft);
    let tree = editor.tree();
    let error = label(&tree, RATIO_ERROR);
    checks.push(json!({ "step": "ratio draft rejected", "draft": editor.state.numeric_draft, "has_focus": ratio_focused(editor), "error": error }));
    assert!(ratio_focused(editor), "invalid draft retains ratio focus");
    assert_eq!(editor.state.numeric_draft, draft);
    assert_eq!(error, "Enter a finite ratio greater than 0.", "invalid ratio feedback");
}

pub(super) fn cancel_ratio(editor: &mut Verification, checks: &mut Vec<Value>) {
    for by_escape in [true, false] {
        click(editor, RATIO);
        write_draft(editor, "3");
        if by_escape { escape(editor); } else { click_at(editor, checks, "lose ratio focus", [10.0, WINDOW[1] as f32 - 10.0], None); }
        assert!(!ratio_focused(editor), "ratio edit closed after cancel");
        click(editor, RATIO);
        assert_eq!(editor.state.numeric_draft.parse::<f32>().unwrap().to_bits(), super::RATIO.to_bits(), "fresh ratio draft restores saved ratio");
        escape(editor);
        checks.push(json!({ "step": "ratio draft cancelled", "by_escape": by_escape }));
    }
}

pub(super) fn effective(editor: &mut Verification, checks: &mut Vec<Value>, step: &str, size: [f32; 2], writable: [bool; 2]) {
    effective_size(editor, checks, step, size);
    let tree = editor.tree();
    for (index, axis) in ["Width", "Height"].into_iter().enumerate() {
        let rect_field = node(&tree, &format!("CanvasEdit_Rect{axis}"));
        let is_writable = matches!(rect_field.kind, WidgetKind::Button { .. });
        checks.push(json!({ "step": step, "axis": axis, "author_writable": is_writable, "expected_writable": writable[index] }));
        assert_eq!(is_writable, writable[index], "{step} Inspector {axis} permission");
    }
}

pub(super) fn effective_size(editor: &mut Verification, checks: &mut Vec<Value>, step: &str, size: [f32; 2]) -> [f32; 2] {
    let tree = editor.tree();
    [0, 1].map(|index| {
        let axis = ["Width", "Height"][index];
        let shown = label(&tree, &format!("AspectFitter::{axis}"));
        let expected = size[index];
        let actual = shown.split_whitespace().nth(1).and_then(|value| value.parse::<f32>().ok());
        checks.push(json!({ "step": step, "effective_label": shown, "expected": expected }));
        assert!(actual.is_some_and(|value| (value - expected).abs() <= 0.001), "{step} Inspector {shown}, expected {expected}");
        actual.unwrap()
    })
}

pub(super) fn expect_reason(editor: &mut Verification, checks: &mut Vec<Value>, step: &str, expected: Option<&str>) {
    let tree = editor.tree();
    let reason = tree.iter().any(|(_, row)| row.name == DIAGNOSTIC).then(|| label(&tree, DIAGNOSTIC));
    let detail = tree.iter().any(|(_, row)| row.name == "AspectFitter::Issue_1").then(|| label(&tree, "AspectFitter::Issue_1"));
    checks.push(json!({ "step": step, "reason": reason, "detail": detail, "expected_detail": expected }));
    assert_eq!(reason.as_deref(), expected.map(|_| "Aspect inactive"), "{step} Aspect status");
    assert_eq!(detail.as_deref(), expected, "{step} Aspect reason");
}

pub(super) fn bad_archive(editor: &mut Verification, checks: &mut Vec<Value>, ratio: f32, probe: bool) {
    reveal(editor, DIAGNOSTIC);
    let tree = editor.tree();
    let clip = inspect_clip(&tree, DIAGNOSTIC).expect("diagnostic clip");
    let rows: Vec<_> = tree.iter().filter(|(_, row)| row.name == DIAGNOSTIC || row.name.starts_with("AspectFitter::Issue_0::line_")).map(|(_, row)| row.computed_rect).collect();
    let text = label(&tree, DIAGNOSTIC);
    checks.push(json!({ "step": "bad archive Inspector", "diagnostic": DIAGNOSTIC, "text": text,
        "rows": rows.iter().copied().map(rect_value).collect::<Vec<_>>(), "clip": rect_value(clip), "ratio_editable": matches!(node(&tree, RATIO).kind, WidgetKind::Button { .. }) }));
    assert_eq!(text, "Aspect inactive · Ratio must be finite and greater than 0.", "archived invalid ratio feedback");
    assert!(rows.iter().all(|row| row.x >= clip.x && row.x + row.width <= clip.x + clip.width + 0.01), "diagnostic does not overflow horizontally");
    assert!(rows.windows(2).all(|pair| pair[0].y + pair[0].height <= pair[1].y + 0.01), "diagnostic rows do not overlap");
    if probe {
        assert!(rows.len() >= 2, "invalid-ratio diagnostic wraps in the narrow Inspector");
        click_at(editor, checks, "diagnostic line", center(rows[0]), None);
        assert!(!menu_open(editor) && !ratio_focused(editor), "diagnostic does not take editor focus");
    }
    click(editor, RATIO);
    assert!(ratio_focused(editor), "archived bad value remains editable");
    let shown = &editor.state.numeric_draft;
    checks.push(json!({ "step": "bad archive ratio field", "shown": shown, "expected": ratio.to_string() }));
    assert_eq!(shown.as_str(), ratio.to_string(), "stored bad ratio shown verbatim");
    escape(editor);
    reveal(editor, DIAGNOSTIC);
}
