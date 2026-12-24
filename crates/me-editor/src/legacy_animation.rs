use crate::state::EditorState;
use crate::tool_state::SelectedKeyframe;
use me_anim::{AnimatorController, TimelinePlayer};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_scene::{SceneOp, TransactionBatch, format::{SerializedAnimatorController, SerializedTimelinePlayer}};
use std::io;
use std::path::PathBuf;
use std::time::Instant;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct State {
    drag: Option<Drag>,
    preview: Option<Preview>,
}

enum Drag {
    Timeline { owner: Entity, value: TimelinePlayer, label: &'static str, key: Option<SelectedKeyframe> },
    Animator { owner: Entity, value: AnimatorController },
}

struct Preview {
    owner: Entity,
    time: f32,
    started: Option<Instant>,
}

pub(crate) fn timeline<'a>(state: &'a EditorState, app: &'a App, owner: Entity) -> Option<&'a TimelinePlayer> {
    if let Some(Drag::Timeline { owner: target, value, .. }) = &state.tools.legacy_animation.drag
        && *target == owner { return Some(value); }
    app.world.get::<TimelinePlayer>(owner)
}

pub(crate) fn controller<'a>(state: &'a EditorState, app: &'a App, owner: Entity) -> Option<&'a AnimatorController> {
    if let Some(Drag::Animator { owner: target, value, .. }) = &state.tools.legacy_animation.drag
        && *target == owner { return Some(value); }
    app.world.get::<AnimatorController>(owner)
}

pub(crate) fn default_timeline() -> TimelinePlayer {
    TimelinePlayer { duration: 4.0, looping: true, ..Default::default() }
}

pub(crate) fn timeline_op(owner: Entity, value: Option<&TimelinePlayer>) -> SceneOp {
    SceneOp::SetTimelinePlayer { entity_bits: owner.to_bits(), player: value.map(|value| Box::new(value.into())) }
}

pub(crate) fn set_timeline(state: &mut EditorState, app: &mut App, owner: Entity, value: Option<&TimelinePlayer>, label: &str) -> bool {
    crate::inspector_actions::components::edit_lock(state, owner).is_empty() && state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![timeline_op(owner, value)] }).is_some()
}

pub(crate) fn set_controller(state: &mut EditorState, app: &mut App, owner: Entity, value: Option<&AnimatorController>, label: &str) -> bool {
    let op = SceneOp::SetAnimatorController { entity_bits: owner.to_bits(), controller: value.map(|value| Box::new(value.into())) };
    crate::inspector_actions::components::edit_lock(state, owner).is_empty() && state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] }).is_some()
}

pub(crate) fn edit_timeline<R>(state: &mut EditorState, app: &mut App, label: &str, edit: impl FnOnce(&mut TimelinePlayer) -> R) -> Option<R> {
    if state.is_playing { return None; }
    let owner = state.inspected_entity().filter(|owner| !state.locked_entities.contains(&owner.to_bits()))?;
    if let Some(Drag::Timeline { owner: target, value, label: dragging, .. }) = &mut state.tools.legacy_animation.drag
        && *target == owner && *dragging == label
    { return Some(edit(value)); }
    let mut value = app.world.get::<TimelinePlayer>(owner)?.clone();
    let out = edit(&mut value);
    set_timeline(state, app, owner, Some(&value), label).then_some(out)
}

pub(crate) fn controller_dragging(state: &EditorState) -> bool {
    matches!(&state.tools.legacy_animation.drag, Some(Drag::Animator { owner, .. }) if state.inspected_entity() == Some(*owner))
}

pub(crate) fn edit_controller_drag<R>(state: &mut EditorState, app: &App, edit: impl FnOnce(&mut EditorState, &mut AnimatorController) -> R) -> Option<R> {
    if !controller_dragging(state) { return None; }
    let owner = state.inspected_entity().filter(|owner| !state.locked_entities.contains(&owner.to_bits()))?;
    let before = app.world.get::<AnimatorController>(owner)?;
    let Some(Drag::Animator { mut value, .. }) = state.tools.legacy_animation.drag.take() else { return None };
    value.clone_from(before);
    let result = edit(state, &mut value);
    state.tools.legacy_animation.drag = Some(Drag::Animator { owner, value });
    Some(result)
}

pub(crate) fn begin_timeline_drag(state: &mut EditorState, app: &App, label: &'static str) {
    if state.is_playing { return; }
    let Some(owner) = state.inspected_entity().filter(|owner| !state.locked_entities.contains(&owner.to_bits())) else { return };
    let Some(value) = app.world.get::<TimelinePlayer>(owner).cloned() else { return };
    state.tools.legacy_animation.drag = Some(Drag::Timeline { owner, value, label, key: None });
}

pub(crate) fn begin_controller_drag(state: &mut EditorState, app: &App) {
    if state.is_playing { return; }
    let Some(owner) = state.inspected_entity().filter(|owner| !state.locked_entities.contains(&owner.to_bits())) else { return };
    let Some(value) = app.world.get::<AnimatorController>(owner).cloned() else { return };
    state.tools.legacy_animation.drag = Some(Drag::Animator { owner, value });
}

pub(crate) fn finish_drag(state: &mut EditorState, app: &mut App) {
    match state.tools.legacy_animation.drag.take() {
        Some(Drag::Timeline { owner, value, label, key }) if state.inspected_entity() == Some(owner)
            && app.world.get::<TimelinePlayer>(owner).is_some_and(|before| *before != value) => {
            if set_timeline(state, app, owner, Some(&value), label) {
                if let Some(key) = key {
                    state.tools.tl_selected_key = Some(key);
                    scrub(state, app, value.time);
                }
            }
        }
        Some(Drag::Animator { owner, value }) if state.inspected_entity() == Some(owner) && crate::inspector_actions::components::edit_lock(state, owner).is_empty()
            && app.world.get::<AnimatorController>(owner).is_some_and(|before| *before != value) => {
            let op = crate::canvas_ops::edit_op(owner, me_scene::CanvasComponentEdit::Animator(Some(Box::new(value))));
            state.commit_tx(app, TransactionBatch { label: "Edit Animator graph".into(), ops: vec![op] });
        }
        _ => {}
    }
}

pub(crate) fn is_dragging(state: &EditorState) -> bool {
    match &state.tools.legacy_animation.drag {
        Some(Drag::Timeline { owner, .. } | Drag::Animator { owner, .. }) => state.inspected_entity() == Some(*owner),
        None => false,
    }
}

pub(crate) fn cancel_drag(state: &mut EditorState) -> bool {
    state.tools.legacy_animation.drag.take().is_some()
}

pub(crate) fn clear_preview(state: &mut EditorState) -> bool {
    state.tools.legacy_animation.preview.take().is_some()
}

pub(crate) fn reset_selection(state: &mut EditorState) {
    cancel_drag(state);
    clear_preview(state);
    state.tools.tl_selected_key = None;
    if state.animator2d.active.is_none() {
        state.tools.anim_selected = Default::default();
        state.tools.anim_pending_src = None;
    }
}

pub(crate) fn move_key(state: &mut EditorState, app: &App, original: SelectedKeyframe, time: f32) -> usize {
    let SelectedKeyframe { owner, track, index: idx, .. } = original;
    if !time.is_finite() || state.inspected_entity() != Some(owner) || !crate::inspector_actions::components::edit_lock(state, owner).is_empty() { return idx; }
    let Some(Drag::Timeline { owner: target, value, key, .. }) = &mut state.tools.legacy_animation.drag else { return idx };
    let Some(before) = app.world.get::<TimelinePlayer>(owner).filter(|tl| original.matches(Some(*target), tl)) else { return idx };
    value.clone_from(before);
    *key = None;
    let time = time.clamp(0.0, value.duration.max(0.5));
    if time == original.time { return idx; }
    let Some(index) = value.move_key(track, idx, time) else {
        state.status_message = "A key already exists at that frame".into();
        return idx;
    };
    if original.matches(Some(owner), value) { return idx; }
    value.time = time;
    *key = Some(SelectedKeyframe { index, time, ..original });
    index
}

pub(crate) fn selected_key(state: &EditorState) -> Option<SelectedKeyframe> {
    if let Some(Drag::Timeline { key: Some(key), .. }) = state.tools.legacy_animation.drag { return Some(key); }
    state.tools.tl_selected_key
}

pub(crate) fn preview_clock(state: &EditorState, owner: Entity, value: &TimelinePlayer) -> (f32, bool) {
    if state.is_playing { return (value.time, value.playing); }
    if let Some(Drag::Timeline { owner: target, key: Some(_), value, .. }) = &state.tools.legacy_animation.drag
        && *target == owner { return (value.time, false); }
    if let Some(p) = crate::timeline_panel::preview::current(state).filter(|p| p.owner == owner) { return (p.time, p.running); }
    let Some(preview) = state.tools.legacy_animation.preview.as_ref().filter(|preview| preview.owner == owner) else {
        return (value.time, false);
    };
    let duration = value.duration.max(0.5);
    let Some(started) = preview.started else { return (preview.time.clamp(0.0, duration), false); };
    let time = preview.time + started.elapsed().as_secs_f32();
    if value.looping { (time.rem_euclid(duration), true) } else { (time.min(duration), time < duration) }
}

pub(crate) fn record_at(value: &mut TimelinePlayer, time: f32, tr: &LocalTransform) {
    let clock = value.time;
    value.time = time;
    value.record_transform(tr);
    value.time = clock;
}

pub(crate) fn auto_key(state: &EditorState, app: &App, owner: Entity, tr: &LocalTransform) -> TimelinePlayer {
    let mut value = app.world.get::<TimelinePlayer>(owner).cloned().unwrap_or_else(default_timeline);
    let time = preview_clock(state, owner, &value).0;
    record_at(&mut value, time, tr);
    value
}

pub(crate) fn scrub(state: &mut EditorState, app: &App, time: f32) {
    if state.is_playing { return; }
    let Some(owner) = state.inspected_entity() else { return };
    let Some(value) = app.world.get::<TimelinePlayer>(owner) else { return };
    state.tools.tl_preview = None;
    state.tools.legacy_animation.preview = Some(Preview { owner, time: time.clamp(0.0, value.duration.max(0.5)), started: None });
}

pub(crate) fn toggle_preview(state: &mut EditorState, app: &mut App) {
    let Some(owner) = state.inspected_entity() else { return };
    if state.is_playing {
        if let Some(mut value) = app.world.get_mut::<TimelinePlayer>(owner) { value.playing = !value.playing; }
        return;
    }
    let Some(value) = app.world.get::<TimelinePlayer>(owner) else { return };
    let (time, playing) = preview_clock(state, owner, value);
    state.tools.tl_preview = None;
    if state.focus_panel != crate::state::FocusPanel::Inspector { state.focus_panel = crate::state::FocusPanel::Timeline; }
    let time = if !playing && time >= value.duration.max(0.5) { 0.0 } else { time };
    state.tools.legacy_animation.preview = Some(Preview { owner, time, started: (!playing).then(Instant::now) });
}

fn preview_pose(state: &EditorState, app: &App) -> Option<(Entity, LocalTransform, LocalTransform)> {
    use crate::state::FocusPanel;
    if state.is_playing || !matches!(state.focus_panel, FocusPanel::Timeline | FocusPanel::Inspector)
        || crate::timeline_2d_actions::uses_panel(state, app) { return None; }
    let owner = state.inspected_entity()?;
    let dragging_key = matches!(&state.tools.legacy_animation.drag, Some(Drag::Timeline { owner: target, key: Some(_), .. }) if *target == owner);
    if !dragging_key && !state.tools.legacy_animation.preview.as_ref().is_some_and(|preview| preview.owner == owner) { return None; }
    let local = *app.world.get::<LocalTransform>(owner)?;
    let value = timeline(state, app, owner)?;
    let (time, _) = preview_clock(state, owner, value);
    let mut pose = local;
    if let Some(p) = value.evaluate_translation_at(time) { pose.translation = p.to_array(); }
    if let Some(r) = value.evaluate_rotation_at(time) { pose.rotation = r.to_array(); }
    if let Some(s) = value.evaluate_scale_at(time) { pose.scale = s.to_array(); }
    (local != pose).then_some((owner, local, pose))
}

pub(crate) fn has_sampled_pose(state: &EditorState, app: &App) -> bool {
    preview_pose(state, app).is_some()
}

pub(crate) fn with_preview_pose<R>(state: &EditorState, app: &mut App, extract: impl FnOnce(&mut App) -> R) -> R {
    let Some((owner, authored, pose)) = preview_pose(state, app) else { return extract(app); };
    // Build the viewport packets from the sampled pose, then restore authoring state before returning.
    *app.world.get_mut::<LocalTransform>(owner).unwrap() = pose;
    app.tick_edit_only();
    let result = extract(app);
    *app.world.get_mut::<LocalTransform>(owner).unwrap() = authored;
    app.tick_edit_only();
    result
}

pub(crate) fn export_timeline(state: &mut EditorState, app: &App) {
    if state.is_playing { return; }
    let Some(owner) = state.inspected_entity() else { return };
    let Some(value) = app.world.get::<TimelinePlayer>(owner) else { return };
    let name = app.world.get::<me_scene::SceneName>(owner).map_or("Timeline", |name| name.0.as_str());
    let asset = SerializedTimelinePlayer::from(value).resolve();
    export(state, name, "timeline.ron", me_asset::ImporterKind::Raw, &asset);
}

pub(crate) fn export_controller(state: &mut EditorState, app: &App) {
    if state.is_playing { return; }
    let Some(owner) = state.inspected_entity() else { return };
    let Some(value) = app.world.get::<AnimatorController>(owner) else { return };
    let asset = SerializedAnimatorController::from(value).resolve();
    export(state, &value.controller_name, "controller.ron", me_asset::ImporterKind::AnimatorController, &asset);
}

fn export(state: &mut EditorState, name: &str, extension: &str, importer: me_asset::ImporterKind, value: &impl serde::Serialize) {
    let name: String = name.trim().chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(80).collect();
    let name = name.trim_matches(['.', ' ']);
    let stem = if name.is_empty() { "Animation" } else { name };
    let result = (|| -> io::Result<PathBuf> {
        use crate::asset_db::creation;
        let dir = creation::export_folder(state, "Animations")?;
        let text = ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default()).map_err(io::Error::other)?;
        let path = creation::available(&dir, stem, extension)?;
        creation::create(state, &path, text.as_bytes(), importer)?;
        Ok(path)
    })();
    match result {
        Ok(path) => {
            state.refresh_assets();
            state.log("INFO", format!("Exported '{}'. Use Save Scene to keep edits on this GameObject.", state.asset_rel(&path)));
        }
        Err(error) => state.log("ERR", format!("Export Animation Copy failed: {error}")),
    }
}
