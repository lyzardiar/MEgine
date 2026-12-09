//! RawImage Inspector evidence from the live control tree and its GPU text batches.
use super::*;
use crate::headless_canvas::{authoring_input::inspector_clip, auto_layout::node};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};

pub(super) const CONTROLS: [&str; 10] = [
    "RawImageTexturePick", "RawImageTextureLocate", "RawImageTextureClear", "CanvasEdit_RawUvX", "CanvasEdit_RawUvY",
    "CanvasEdit_RawUvW", "CanvasEdit_RawUvH", "RawImageResetUv", "OpenColor_UiRawImage", "RawImageRaycast",
];

pub(super) fn failed_checks(value: &Value, path: &str, failures: &mut Vec<String>) {
    if value.get("passed").and_then(Value::as_bool) == Some(false) {
        failures.push(match value.get("id").or_else(|| value.get("field")).and_then(Value::as_str) {
            Some(id) => format!("{path} ({id})"),
            None => path.to_owned(),
        });
    }
    match value {
        Value::Object(fields) => fields.iter().for_each(|(key, value)| failed_checks(value, &format!("{path}/{key}"), failures)),
        Value::Array(items) => items.iter().enumerate().for_each(|(index, value)| failed_checks(value, &format!("{path}/{index}"), failures)),
        _ => (),
    }
}

pub(super) fn layout(editor: &mut Verification, output: &Path, width: f32, expected: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let tree = editor.tree();
    let active: Vec<_> = CONTROLS.into_iter().filter(|id| find_named_rect(&tree, id).is_some()).collect();
    let body = bounds(rect(&tree, "InspectorBody"));
    let mut hits = Vec::new();
    for id in &active {
        position_control(editor, id);
        let tree = editor.tree();
        let r = rect(&tree, id);
        let [x, y] = center(r);
        let outside = [[r.x - 1., y], [r.x + r.width + 1., y], [x, r.y - 1.], [x, r.y + r.height + 1.]];
        let samples: Vec<_> = outside.into_iter().map(|[x, y]| json!({"point":[x,y],"hit":hover_name(&tree,x,y)})).collect();
        let overlapping: Vec<_> = active.iter().copied().filter(|other| other != id && overlaps(r, rect(&tree, other))).collect();
        let hit = hover_name(&tree, x, y);
        let visible = fully_visible(&tree, id);
        let passed = visible && hit == *id && overlapping.is_empty() && samples.iter().all(|s| s["hit"] != *id);
        hits.push(json!({"field":id,"bounds":bounds(r),"clip":inspector_clip(&tree,id).map(bounds),"center":[x,y],"center_hit":hit,
            "outside":samples,"overlapping":overlapping,"fully_visible":visible,"passed":passed}));
    }

    let mut labels = vec![
        ("RawImageTextureLabel", Some("Texture")), ("RawImageTexturePick::lbl", Some(expected)),
        ("RawImageUvLabel", Some("UV Rect")), ("RawUvXRow::lbl", Some("X")), ("RawUvYRow::lbl", Some("Y")),
        ("RawUvWRow::lbl", Some("W")), ("RawUvHRow::lbl", Some("H")), ("RawImageResetUv::lbl", Some("Reset UV")),
        ("RawImageRaycast_Row::lbl", Some("Raycast Target")),
    ];
    if active.contains(&"RawImageTextureLocate") { labels.push(("RawImageTextureLocate::lbl", Some("Locate"))); }
    if active.contains(&"RawImageTextureClear") { labels.push(("RawImageTextureClear::lbl", Some("Clear"))); }
    labels.push(("OpenColor_UiRawImageRow::lbl", Some("Tint")));
    let values = raw(editor, editor.state.selected.expect("RawImage selection")).uv_rect.map(|value| value.to_string());
    labels.extend(["CanvasEdit_RawUvX::value", "CanvasEdit_RawUvY::value", "CanvasEdit_RawUvW::value", "CanvasEdit_RawUvH::value"]
        .into_iter().zip(values.iter().map(|value| Some(value.as_str()))));
    let tree = editor.tree();
    let mut ids: Vec<_> = tree.iter().filter(|(_, n)| n.name.starts_with("RawImageTextureReference") || n.name.starts_with("RawImageInvalidUv"))
        .map(|(_, n)| n.name.clone()).collect();
    ids.sort();
    labels.extend(ids.iter().map(|id| (id.as_str(), None)));
    let labels: Vec<_> = labels.into_iter().map(|(id, text)| text_evidence(editor, id, text)).collect();
    position_control(editor, "RawImageTexturePick");
    editor.capture(&output.join(format!("inspector-top-{width}.png")))?;
    position_control(editor, "RawImageRaycast");
    editor.capture(&output.join(format!("inspector-bottom-{width}.png")))?;
    Ok(json!({"width":width,"body":body,"hit_tests":hits,"text":labels}))
}

fn overlaps(a: UiRect, b: UiRect) -> bool {
    me_ui::rect_layout::intersect_rect(a, b).is_some_and(|i| i.width > 0.01 && i.height > 0.01)
}

pub(super) fn text_evidence(editor: &mut Verification, id: &str, expected: Option<&str>) -> Value {
    if find_named_rect(&editor.tree(), id).is_none() { return json!({"id":id,"expected":expected,"passed":false}); }
    position_field(editor, id, 0.5);
    let tree = editor.tree();
    painted_text(editor, &tree, id, expected)
}

pub(super) fn painted_text(editor: &mut Verification, tree: &UiTree, id: &str, expected: Option<&str>) -> Value {
    let n = node(tree, id);
    let WidgetKind::Label {text, font_size} = &n.kind else { return json!({"id":id,"expected":expected,"passed":false}); };
    let r = n.computed_rect;
    let [left, _, right, _] = n.style.padding_sides();
    let available = r.width - left - right;
    let available_height = r.height;
    let wrap = !n.style.ellipsis;
    let required = editor.compositor.text_engine.measure_with(text, *font_size, n.style.font, if wrap { available } else { 4096. });
    let clip = if n.style.popup {
        Some(UiRect { x: 0., y: 0., width: editor.dimensions[0] as f32, height: editor.dimensions[1] as f32 })
    } else { inspector_clip(tree, id) };
    let visible = clip.and_then(|clip| me_ui::rect_layout::intersect_rect(r, clip))
        .is_some_and(|hit| (hit.width - r.width).abs() < 0.01 && (hit.height - r.height).abs() < 0.01);
    let paint = editor.compositor.collect_ui_paint(tree);
    let text_quads = if n.style.popup { &paint.popup_text_quads } else { &paint.text_quads };
    let glyphs: Vec<_> = text_quads.iter().filter(|quad| {
        let [x, y, w, h] = quad.bounds;
        let [cx, cy, cw, ch] = quad.clip_rect;
        quad.color == n.style.text_color && r.contains(x + w * 0.5, y + h * 0.5)
            && (cw <= 0. || ch <= 0. || (x >= cx - 0.5 && y >= cy - 0.5 && x+w <= cx+cw+0.5 && y+h <= cy+ch+0.5))
    }).map(|quad| quad.bounds).collect();
    let count = text.chars().filter(|c| !c.is_whitespace()).count();
    let fits = required.width <= available + 0.5 && (!wrap || required.height <= available_height + 0.5);
    let passed = expected.is_none_or(|s| s == text) && visible && fits && glyphs.len() >= count;
    json!({"id":id,"text":text,"expected":expected,"bounds":bounds(r),"clip":clip.map(bounds),
        "required_width":required.width,"available_width":available,"required_height":required.height,"available_height":available_height,
        "glyphs":glyphs,"expected_glyphs":count,"passed":passed})
}

fn focused(editor: &Verification) -> String {
    editor.state.numeric_field.as_ref().map(|field| format!("CanvasEdit_{field}"))
        .or_else(|| editor.state.canvas_controls.focus.clone())
        .or_else(|| editor.state.physics_ui.keyboard_target.clone()).unwrap_or_default()
}

fn tab(editor: &mut Verification, reverse: bool) -> String {
    editor.tree();
    key(editor, KeyCode::Tab, if reverse { ModifiersState::SHIFT } else { ModifiersState::empty() });
    editor.tree();
    focused(editor)
}

pub(super) fn long_reference(editor: &mut Verification, output: &Path, relative: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let picker = CONTROLS[0];
    position_control(editor, picker);
    let tree = editor.tree();
    let [x,y] = center(rect(&tree, picker));
    editor.controls.handle_cursor_moved(x,y,Some(&tree),&mut editor.state,&mut editor.app);
    editor.state.hovered = hover_name(&tree, x, y);
    let hover_tree = editor.tree();
    let hovered = editor.state.hovered.clone();
    let hover = reference(editor, &hover_tree, relative);
    let hover_tip = tooltip(editor, &hover_tree, relative);
    editor.capture_tree(&hover_tree, None, &output.join("hover.png"))?;

    editor.state.hovered.clear();
    position_control(editor, CONTROLS[3]);
    click(editor, CONTROLS[3]);
    let traversal: Vec<_> = (0..3).map(|_| tab(editor, true)).collect();
    let focus_tree = editor.tree();
    let focus = reference(editor, &focus_tree, relative);
    let focus_tip = tooltip(editor, &focus_tree, relative);
    editor.capture_tree(&focus_tree, None, &output.join("focus.png"))?;
    let passed = hovered == picker && traversal.last().is_some_and(|id| id == picker)
        && [&hover, &focus, &hover_tip, &focus_tip].into_iter().all(|evidence| evidence["passed"] == true);
    Ok(json!({"reference":relative,"hover_target":hovered,"focus_traversal":traversal,"hover":hover,"focus":focus,
        "hover_tooltip":hover_tip,"focus_tooltip":focus_tip,"passed":passed}))
}

fn tooltip(editor: &mut Verification, tree: &UiTree, relative: &str) -> Value {
    let id = "CanvasControls::Tooltip";
    if find_named_rect(tree, id).is_none() { return json!({"id":id,"expected":relative,"passed":false}); }
    painted_text(editor, tree, id, Some(relative))
}

fn reference(editor: &mut Verification, tree: &UiTree, relative: &str) -> Value {
    let lines: Vec<_> = std::iter::once("RawImageTextureReference".to_owned())
        .chain((1..).map(|i| format!("RawImageTextureReference::line_{i}")))
        .take_while(|id| find_named_rect(tree,id).is_some())
        .map(|id| painted_text(editor,tree,&id,None)).collect();
    let painted: String = lines.iter().filter_map(|line| line["text"].as_str()).collect();
    let passed = painted == relative && lines.iter().all(|line| line["passed"] == true);
    json!({"lines":lines,"joined":painted,"passed":passed})
}

pub(super) fn keyboard(editor: &mut Verification, output: &Path, width: f32) -> Result<Value, Box<dyn std::error::Error>> {
    let entity = select(editor, "Raw");
    let before = raw(editor, entity).clone();
    let depth = history_depth(editor);
    let path = output.join(format!("scene-{width}-before.png"));
    let scene_before = super::frames::selection(editor, &path)?;
    let game_before = super::frames::game(editor, output, &format!("uv-{width}-before"))?;

    let mut uv_tab = Vec::new();
    let values = ["0.25", "0.125", "0.5", "0.75"];
    edit(editor, "RawUvX", values[0]);
    for (index, field) in CONTROLS[3..7].iter().enumerate().skip(1) {
        let actual = tab(editor, false);
        uv_tab.push(actual.clone());
        if actual != *field { edit(editor, field.trim_start_matches("CanvasEdit_"), values[index]); }
        else {
            key(editor, KeyCode::KeyA, ModifiersState::CONTROL);
            editor.controls.handle_ime_commit(values[index], &mut editor.state);
        }
        assert_eq!(history_depth(editor), depth, "UV draft committed inside the group");
        assert_eq!(raw(editor, entity), &before);
    }
    key(editor, KeyCode::Enter, ModifiersState::empty());
    let expected = UiRawImage {uv_rect:[0.25,0.125,0.5,0.75], ..before.clone()};
    assert_eq!(raw(editor, entity), &expected);
    assert_eq!(history_depth(editor), (depth.0+1,0));
    let scene_after = super::frames::selection(editor, &output.join(format!("scene-{width}-after.png")))?;
    let selection_stable = scene_before["handles"] == scene_after["handles"];
    let game_after = super::frames::game(editor, output, &format!("uv-{width}-after"))?;
    let uv_diff = super::frames::changed(&game_before, &game_after, super::frames::RAW_REGION);

    position_control(editor, CONTROLS[3]);
    click(editor, CONTROLS[3]);
    let prefix: Vec<_> = (0..3).map(|_| tab(editor, true)).collect();
    let forward: Vec<_> = std::iter::once(focused(editor)).chain((1..CONTROLS.len()).map(|_| tab(editor, false))).collect();
    let reverse: Vec<_> = std::iter::once(focused(editor)).chain((1..CONTROLS.len()).map(|_| tab(editor, true))).collect();
    key(editor, KeyCode::Escape, ModifiersState::empty());
    position_control(editor, crate::inspector_raw_image::FOLD);
    click(editor, crate::inspector_raw_image::FOLD);
    let folded = editor.tree();
    let hidden = CONTROLS.iter().all(|id| find_named_rect(&folded, id).is_none());
    let folded_forward = tab(editor, false);
    let folded_reverse = tab(editor, true);
    let folded_passed = hidden && !folded_forward.is_empty() && !folded_reverse.is_empty()
        && !CONTROLS.contains(&folded_forward.as_str()) && !CONTROLS.contains(&folded_reverse.as_str());
    position_control(editor, crate::inspector_raw_image::FOLD);
    click(editor, crate::inspector_raw_image::FOLD);
    undo(editor);
    assert_eq!(raw(editor, entity), &before);
    let reverse_expected: Vec<_> = CONTROLS.into_iter().rev().collect();
    Ok(json!({"width":width,"uv":expected.uv_rect,"uv_tab":uv_tab,"scene_before":scene_before,"scene_after":scene_after,
        "uv_game":{"changed_pixels":uv_diff,"passed":uv_diff > 0},"selection_stable":{"passed":selection_stable},
        "prefix_reverse":prefix,"expected":CONTROLS,"forward":forward,"reverse":reverse,"folded":{"hidden":hidden,"forward":folded_forward,"reverse":folded_reverse},
        "passed":uv_tab == CONTROLS[4..7] && forward == CONTROLS && reverse == reverse_expected && folded_passed}))
}
