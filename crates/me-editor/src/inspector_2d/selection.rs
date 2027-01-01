//! Shared Canvas Inspector fields. Validate the complete pinned selection before publishing a transaction.
use super::*;
use crate::canvas_layout_actions::{allows_rect_field, driven_parent};
use crate::inspector_actions::{header::common, transforms::MIXED};
use crate::inspector_2d_actions::{ANCHORS, button, field_edit};
use me_scene::{CanvasComponentEdit as Edit, TransactionBatch};

pub(super) fn rect_value<T: PartialEq>(state: &EditorState, app: &App, read: impl Fn(&RectTransform) -> T) -> Option<T> {
    common(state, app, |app, e| app.world.get::<RectTransform>(e).map(&read)).flatten()
}

pub(crate) fn shared_anchors(state: &EditorState, app: &App) -> Option<[[f32; 2]; 2]> {
    rect_value(state, app, |r| [r.anchor_min, r.anchor_max])
}

pub(super) fn is_field(field: &str) -> bool {
    button::field(field) || matches!(field, "PlaneDistance" | "WorldPpu" | "CanvasSortOrder" | "RefResX" | "RefResY" | "CanvasMatch" | "CanvasFactor"
        | "CanvasFallbackDpi" | "CanvasSpriteDpi" | "CanvasRefPpu"
        | "UiText" | "UiImageRadius" | "UiFontSize" | "UiLineHeight" | "OrderInLayer" | "SpriteSizeX" | "SpriteSizeY"
        | "RectPosX" | "RectPosY" | "RectWidth" | "RectHeight" | "RectDeltaX" | "RectDeltaY" | "RectLeft" | "RectRight" | "RectTop" | "RectBottom"
        | "AnchorMinX" | "AnchorMinY" | "AnchorMaxX" | "AnchorMaxY" | "PivotX" | "PivotY" | "RectRotZ")
}

pub(crate) fn valid(field: &str, draft: &str) -> bool {
    match field {
        "UiText" => true,
        "OrderInLayer" | "ActionOrder" | "CanvasSortOrder" => draft.trim().parse::<i32>().is_ok(),
        "WorldPpu" => draft.trim().parse::<f32>().is_ok_and(|v| v.is_finite() && v > 0.0),
        crate::inspector_canvas_group_actions::ACTION_ALPHA => crate::inspector_canvas_group_actions::alpha_draft(draft).is_some(),
        id if button::field(id) => true,
        "SpriteSizeX" | "SpriteSizeY" => draft.trim().is_empty() || draft.trim().parse::<f32>().is_ok_and(|v| v.is_finite() && v >= 0.0),
        _ => crate::canvas_layout_actions::valid_number(field, draft),
    }
}

pub(crate) fn recording(state: &EditorState, app: &App, e: Entity) -> bool {
    state.anim2d.auto_key && state.anim2d.preview.is_some_and(|preview| e == preview.owner ||
        app.world.get::<me_scene::animation_2d::AnimationPlayer2D>(preview.owner).is_some_and(|p| p.bindings().iter().any(|(_, t)| t.target(&app.world) == Some(e))))
}

pub(crate) fn animated(state: &EditorState, app: &App, properties: &[me_anim::anim2d::TrackProperty2D]) -> bool {
    state.inspected_entities().iter().any(|&e| recording(state, app, e) || crate::timeline_2d_actions::driven(state, &app.world, e, properties))
}

pub(crate) fn asset_editable(state: &EditorState, app: &App, picker: &str) -> bool {
    use me_anim::anim2d::TrackProperty2D::{ImageFrame, SpriteFrame};
    let sprite = picker == "SpriteAssetPickBtn";
    let properties = [if sprite { SpriteFrame } else { ImageFrame }];
    !state.is_playing && !state.is_paused && !animated(state, app, &properties) && state.inspected_entities().iter().all(|&e| {
        if crate::inspector_2d_actions::object_locked(state, &app.world, e) { return false; }
        if sprite { app.world.get::<SpriteRenderer>(e).is_some() && app.world.get::<me_render::SpriteSkin2D>(e).is_none() }
        else { app.world.get::<UiImage>(e).is_some_and(|v| !v.has_render_texture()) }
    })
}

fn writable(state: &EditorState, app: &App, e: Entity, id: &str) -> bool {
    if crate::inspector_2d_actions::object_locked(state, &app.world, e) { return false; }
    let editing = !state.is_playing && !state.is_paused;
    if let Some(visible) = crate::canvas_binding_ui::selection::visible(&app.world, e, id) { return editing && visible; }
    match id {
        id if button::field(id) => return editing && field_edit(&app.world, e, id, None).is_some(),
        "UiText" => return editing && app.world.get::<UiText>(e).is_some_and(|text| !inline_sprites::source_read_only(state, text))
            && !app.world.get::<me_scene::LocalizedTextBinding>(e).is_some_and(|v| v.enabled),
        "UiFontSize" | "UiLineHeight" => return editing && app.world.get::<UiText>(e).is_some(),
        "UiImageRadius" => return editing && app.world.get::<UiImage>(e).is_some(),
        "OrderInLayer" => return editing && app.world.get::<SpriteRenderer>(e).is_some(),
        "SpriteSizeX" | "SpriteSizeY" => return editing && app.world.get::<SpriteRenderer>(e).is_some_and(|v| matches!(v.draw_mode, SpriteDrawMode::Sliced | SpriteDrawMode::Tiled)),
        _ => {}
    }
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
        if recording(state, app, e) { return false; }
    }
    true
}

pub(crate) fn enabled(state: &EditorState, app: &App, field: &str) -> bool {
    if button::field(field) && button::shared(state, app).is_none() { return false; }
    !state.inspected_entities().is_empty() && state.inspected_entities().iter().all(|&e| writable(state, app, e, field))
}

pub(crate) fn disable_last(tree: &mut UiTree, parent: UiNodeId) {
    let child = *tree.get(parent).unwrap().children.last().unwrap();
    crate::inspector_components::physics_3d::make_readonly(tree, child);
    tree.get_mut(child).unwrap().style.hit_test_transparent = true;
    for id in tree.get(child).unwrap().children.clone() { tree.get_mut(id).unwrap().style.text_color = pk::MUTED; }
}

pub(crate) fn apply(state: &mut EditorState, app: &mut App, field: &str, change: impl Fn(&App, Entity) -> Option<Edit>) -> bool {
    let mut ops = Vec::new();
    for &e in state.inspected_entities() {
        if !writable(state, app, e, field) { return false; }
        let Some(edit) = change(app, e) else { return false };
        let different = match &edit {
            Edit::Rect(Some(rect)) => app.world.get::<RectTransform>(e) != Some(rect),
            Edit::Canvas(Some(canvas)) => app.world.get::<UiCanvas>(e) != Some(canvas),
            Edit::Scaler(Some(scaler)) => app.world.get::<CanvasScaler>(e) != Some(scaler),
            Edit::Text(Some(text)) => app.world.get::<UiText>(e) != Some(text),
            Edit::Image(Some(image)) => app.world.get::<UiImage>(e) != Some(image),
            Edit::Sprite(Some(sprite)) => app.world.get::<SpriteRenderer>(e) != Some(sprite),
            Edit::Button(Some(button)) => app.world.get::<UiButton>(e) != Some(button),
            _ => return false,
        };
        if different { ops.push(crate::canvas_ops::edit_op(e, edit)); }
    }
    ops.is_empty() || state.commit_tx(app, TransactionBatch { label: format!("Edit {field}"), ops }).is_some()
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
    if button::field(field) && button::shared(state, app).is_none() { return true; }
    let draft = state.numeric_draft.clone();
    if replace && (draft == MIXED || state.inspected_entities().iter().all(|&e| field_edit(&app.world, e, field, None).is_some_and(|(v, _)| v == draft))) { return true; }
    if !valid(field, &draft) {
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
        let original = *app.world.get::<RectTransform>(e)?;
        let mut rect = RectTransform { anchor_min: min, anchor_max: max, ..original };
        if pivot { rect.pivot = std::array::from_fn(|i| (min[i] + max[i]) * 0.5); }
        if align {
            for (axis, field) in ["RectWidth", "RectHeight"].into_iter().enumerate() {
                if allows_rect_field(app, e, ["RectPosX", "RectPosY"][axis]) { rect.anchored_position[axis] = 0.0; }
                if min[axis] != max[axis] && allows_rect_field(app, e, field) { rect.size_delta[axis] = 0.0; }
            }
        } else if rect != original {
            rect = crate::inspector_2d_actions::rebase_anchor_preset(app, e, original, rect)?;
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
