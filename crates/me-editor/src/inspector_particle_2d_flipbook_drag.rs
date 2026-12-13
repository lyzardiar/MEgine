//! Project sprite drag targets and feedback in the Flipbook Inspector.

use super::*;

pub(crate) fn keep_fill_target(state: &mut EditorState, tree: &me_ui::UiTree, path: &Path, double_click: bool) {
    if !double_click && state.focus_panel == FocusPanel::Project && selected_multiple(state) == Some(path)
        && crate::workspace::find_rect(tree, DROP).is_some() {
        state.focus_panel = FocusPanel::Inspector;
        state.particle_inspector.focus = Some("Particle2DFlipbookEnabled".into());
    }
}

pub(crate) fn drag_hover(state: &mut EditorState, app: &App, hit: &str, path: &Path, key: Option<SpriteKey>) {
    state.sprite_drop_hint = state.scene_is_2d && hit == "scene_view" && crate::canvas_ops::image_asset(path);
    if state.particle_inspector.flipbook.hover.as_ref().is_some_and(|(target, _)| target == hit) { return; }
    state.particle_inspector.flipbook.hover = drop_feedback(state, app, hit, path, key).map(|feedback| (hit.into(), feedback));
}

fn drop_feedback(state: &EditorState, app: &App, hit: &str, path: &Path, key: Option<SpriteKey>) -> Option<DropFeedback> {
    let slot = indexed(hit, "Particle2DFlipbookFrame");
    if hit != DROP && slot.is_none() { return None; }
    let value = &settings(state, app)?.flipbook;
    if !editable(state, app) || !value.enabled || slot.is_some_and(|i| i >= value.frames.len()) { return None; }
    let Some(meta) = sprite_meta(path) else { return Some(DropFeedback::Invalid); };
    if valid_frame(state, path, key).is_none() { return Some(DropFeedback::Invalid); }
    if key.is_none_or(|key| key.slice_id == 0) && meta.sprite.mode == SpriteMode::Multiple {
        let count = (hit == DROP).then(|| sorted_slices(path, &meta)).flatten().map_or(0, |(ids, _)| ids.len());
        return Some(if count == 0 { DropFeedback::Invalid } else { DropFeedback::Replace(count) });
    }
    Some(if slot.is_some() { DropFeedback::Slot } else if value.frames.len() < LIMIT { DropFeedback::Append } else { DropFeedback::Full })
}

pub(crate) fn drop_sprite(state: &mut EditorState, app: &mut App, hit: &str, path: &Path, key: Option<SpriteKey>) -> bool {
    if hit != DROP && indexed(hit, "Particle2DFlipbookFrame").is_none() { return false; }
    match drop_feedback(state, app, hit, path, key) {
        Some(DropFeedback::Replace(_)) => fill(state, app, path),
        Some(DropFeedback::Append | DropFeedback::Slot) => {
            if let Some(frame) = valid_frame(state, path, key) {
                if hit == DROP { append(state, app, frame, "Add Particle Flipbook Frame"); }
                else if let Some(i) = indexed(hit, "Particle2DFlipbookFrame") { replace_slot(state, app, i, frame); }
            }
        }
        Some(DropFeedback::Full) => state.status_message = "Maximum 64 frames reached".into(),
        _ => {}
    }
    true
}

pub(crate) fn cancel_drag(state: &mut EditorState) {
    state.sprite_drop_hint = false;
    state.particle_inspector.flipbook.hover = None;
}
