//! Shared Canvas Inspector fields. Validate the complete pinned selection before publishing a transaction.
use super::*;
use crate::canvas_layout_actions::{allows_rect_field, driven_parent};
use crate::inspector_actions::{header::common, transforms::MIXED};
use crate::inspector_2d_actions::{ANCHORS, field_edit};
use me_scene::{CanvasComponentEdit as Edit, TransactionBatch};

pub(super) fn rect_value<T: PartialEq>(state: &EditorState, app: &App, read: impl Fn(&RectTransform) -> T) -> Option<T> {
    common(state, app, |app, e| app.world.get::<RectTransform>(e).map(&read)).flatten()
}

pub(crate) fn shared_anchors(state: &EditorState, app: &App) -> Option<[[f32; 2]; 2]> {
    rect_value(state, app, |r| [r.anchor_min, r.anchor_max])
}

pub(super) fn is_field(field: &str) -> bool {
    matches!(field, "RectPosX" | "RectPosY" | "RectWidth" | "RectHeight" | "RectDeltaX" | "RectDeltaY" | "RectLeft" | "RectRight" | "RectTop" | "RectBottom"
        | "AnchorMinX" | "AnchorMinY" | "AnchorMaxX" | "AnchorMaxY" | "PivotX" | "PivotY" | "RectRotZ")
}

fn writable(state: &EditorState, app: &App, e: Entity, id: &str) -> bool {
    if state.locked_entities.contains(&e.to_bits()) { return false; }
    let Some(rect) = app.world.get::<RectTransform>(e) else { return false };
    let field = match id {
        "RectDeltaX" => "RectWidth", "RectDeltaY" => "RectHeight",
        "RectRotResetBtn" | "RectRotStep90Btn" => "RectRotZ",
        _ => id,
    };
    if !allows_rect_field(app, e, field) { return false; }
    if app.world.get::<UiCanvas>(e).is_some() { return matches!(id, "RectWidth" | "RectHeight" | "PivotX" | "PivotY"); }
    let stretch = |axis: usize| rect.anchor_max[axis] > rect.anchor_min[axis];
    let visible = match id {
        "RectWidth" => !stretch(0), "RectHeight" => !stretch(1),
        "RectLeft" | "RectRight" => stretch(0), "RectTop" | "RectBottom" => stretch(1),
        "RectAnchorPresetBtn" => driven_parent(app, e).is_none(),
        _ => true,
    };
    if !visible { return false; }
    if state.inspected_entities().len() > 1 && matches!(id, "RectPosX" | "RectPosY" | "RectLeft" | "RectRight" | "RectTop" | "RectBottom" | "RectAnchorPresetBtn") {
        if crate::timeline_2d_actions::driven(state, &app.world, e, &[me_anim::anim2d::TrackProperty2D::AnchoredPosition]) { return false; }
        if state.anim2d.auto_key && let Some(preview) = state.anim2d.preview && (e == preview.owner ||
            app.world.get::<me_scene::animation_2d::AnimationPlayer2D>(preview.owner).is_some_and(|p| p.bindings().iter().any(|(_, t)| t.target(&app.world) == Some(e)))) { return false; }
    }
    true
}

pub(crate) fn enabled(state: &EditorState, app: &App, field: &str) -> bool {
    !state.inspected_entities().is_empty() && state.inspected_entities().iter().all(|&e| writable(state, app, e, field))
}

pub(super) fn disable_last(tree: &mut UiTree, parent: UiNodeId) {
    let child = *tree.get(parent).unwrap().children.last().unwrap();
    crate::inspector_components::physics_3d::make_readonly(tree, child);
    tree.get_mut(child).unwrap().style.hit_test_transparent = true;
    for id in tree.get(child).unwrap().children.clone() { tree.get_mut(id).unwrap().style.text_color = pk::MUTED; }
}

fn apply(state: &mut EditorState, app: &mut App, field: &str, change: impl Fn(&App, Entity) -> Option<Edit>) -> bool {
    let mut ops = Vec::new();
    for &e in state.inspected_entities() {
        if !writable(state, app, e, field) { return false; }
        let Some(edit) = change(app, e) else { return false };
        let different = match &edit {
            Edit::Rect(Some(rect)) => app.world.get::<RectTransform>(e) != Some(rect),
            _ => return false,
        };
        if different { ops.push(crate::canvas_ops::edit_op(e, edit)); }
    }
    ops.is_empty() || state.commit_tx(app, TransactionBatch { label: "Edit Rect Transforms".into(), ops }).is_some()
}

pub(crate) fn begin(state: &mut EditorState, app: &App, field: &str) -> bool {
    if state.inspected_entities().len() < 2 || !is_field(field) { return false; }
    if !enabled(state, app, field) || state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field) { return true; }
    let value = common(state, app, |app, e| field_edit(&app.world, e, field, None).map(|v| v.0)).flatten();
    state.focused_input = FocusedInput::InspectorCanvas;
    state.focus_panel = crate::state::FocusPanel::Inspector;
    state.numeric_field = Some(field.into());
    state.numeric_draft = value.unwrap_or_else(|| MIXED.into());
    state.canvas_replace_draft = true;
    true
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, field: &str, replace: bool) -> bool {
    if state.inspected_entities().len() < 2 || !is_field(field) { return false; }
    let draft = state.numeric_draft.clone();
    if replace && (draft == MIXED || state.inspected_entities().iter().all(|&e| field_edit(&app.world, e, field, None).is_some_and(|(v, _)| v == draft))) { return true; }
    if !crate::canvas_layout_actions::valid_number(field, &draft) {
        state.numeric_field = Some(field.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        return true;
    }
    apply(state, app, field, |app, e| field_edit(&app.world, e, field, Some(&draft)).map(|v| v.1));
    true
}

pub(crate) fn rotate(state: &mut EditorState, app: &mut App, name: &str) {
    apply(state, app, name, |app, e| {
        let mut rect = *app.world.get::<RectTransform>(e)?;
        rect.rotation_degrees = if name == "RectRotResetBtn" { 0.0 } else { rect.rotation_degrees + 90.0 };
        rect.rotation_degrees.is_finite().then_some(Edit::Rect(Some(rect)))
    });
}

pub(crate) fn preset(state: &mut EditorState, app: &mut App, index: usize) {
    let Some(&(_, min, max)) = ANCHORS.get(index) else { return };
    let [pivot, align] = state.canvas_pick_modifiers;
    apply(state, app, "RectAnchorPresetBtn", |app, e| {
        let mut rect = *app.world.get::<RectTransform>(e)?;
        rect.anchor_min = min;
        rect.anchor_max = max;
        if pivot { rect.pivot = std::array::from_fn(|i| (min[i] + max[i]) * 0.5); }
        if align {
            for (axis, field) in ["RectWidth", "RectHeight"].into_iter().enumerate() {
                if allows_rect_field(app, e, ["RectPosX", "RectPosY"][axis]) { rect.anchored_position[axis] = 0.0; }
                if min[axis] != max[axis] && allows_rect_field(app, e, field) { rect.size_delta[axis] = 0.0; }
            }
        }
        Some(Edit::Rect(Some(rect)))
    });
}

pub(super) fn pair(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, ids: [&str; 2], title: &str, read: fn(&RectTransform) -> [f32; 2]) {
    let values = [0, 1].map(|axis| rect_value(state, app, |r| read(r)[axis]));
    compact_pair(tree, state, body, ids, title, values, ids.map(|id| enabled(state, app, id)));
}

pub(crate) fn build_rect(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId) {
    let targets = state.inspected_entities();
    if !targets.iter().all(|&e| app.world.get::<RectTransform>(e).is_some()) { return; }
    let Some(body) = section(tree, state, parent, FOLDS[0], "Rect Transform", ic::LAYOUT_GRID, pk::IC_CANVAS) else { return; };
    if targets.iter().any(|&e| crate::canvas_layout_actions::content_fit::screen_root(&app.world, e)) {
        crate::insp_widgets::property_message(tree, body, "RectDriven", "Size and position are driven by the screen Canvas.", pk::MUTED);
        return;
    }
    if targets.iter().any(|&e| app.world.get::<UiCanvas>(e).is_some()) {
        if enabled(state, app, "RectWidth") || enabled(state, app, "RectHeight") {
            pair(tree, app, state, body, ["RectWidth", "RectHeight"], "Size", |r| r.size_delta);
        }
        pair(tree, app, state, body, ["PivotX", "PivotY"], "Pivot", |r| r.pivot);
        return;
    }
    if !targets.iter().any(|e| state.locked_entities.contains(&e.to_bits()))
        && ["RectPosX", "RectPosY", "RectAnchorPresetBtn", "RectDeltaX", "RectDeltaY"].iter().any(|id| !enabled(state, app, id)) {
        crate::insp_widgets::property_message(tree, body, "RectDrivenBanner", "Layout or animation controls some fields.", pk::MUTED);
    }
    build_authored_rect(tree, app, state, body, app.world.get::<RectTransform>(targets[0]).unwrap());
    let value = rect_value(state, app, |r| r.rotation_degrees).map(|v| v.to_string());
    let row = field(tree, state, body, "RectRotZ", "Rotation Z", value.as_deref().unwrap_or(MIXED), 24.0);
    let editable = enabled(state, app, "RectRotZ");
    if !editable { disable_last(tree, row); }
    for (name, label) in [("RectRotResetBtn", "0°"), ("RectRotStep90Btn", "+90°")] {
        action(tree, state, row, name, label);
        if !editable { disable_last(tree, row); }
    }
}
