use crate::state::EditorState;
use crate::timeline_curves::TangentTarget;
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
    pub(crate) curve_number: Option<(SelectedKeyframe, u8)>,
}

enum Drag {
    Timeline { owner: Entity, value: TimelinePlayer, label: &'static str, key: Option<SelectedKeyframe>, curve_range: Option<(f64, f64)>, tangent: Option<TangentEdit> },
    Animator { owner: Entity, value: AnimatorController },
    Keys(GroupDrag),
    Marquee(crate::timeline_panel::selection::Marquee),
}

struct GroupDrag {
    owner: Entity,
    source: TimelinePlayer,
    value: TimelinePlayer,
    selected: Vec<SelectedKeyframe>,
    moved: Option<Vec<SelectedKeyframe>>,
}

struct TangentEdit {
    target: TangentTarget,
    slope: Option<f32>,
}

struct Preview {
    owner: Entity,
    time: f32,
    started: Option<Instant>,
}

pub(crate) fn timeline<'a>(state: &'a EditorState, app: &'a App, owner: Entity) -> Option<&'a TimelinePlayer> {
    match &state.tools.legacy_animation.drag {
        Some(Drag::Timeline { owner: target, value, .. } | Drag::Keys(GroupDrag { owner: target, value, .. })) if *target == owner => Some(value),
        _ => app.world.get::<TimelinePlayer>(owner),
    }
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
    state.tools.legacy_animation.drag = Some(Drag::Timeline { owner, value, label, key: None, curve_range: None, tangent: None });
}

pub(crate) fn begin_tangent_drag(state: &mut EditorState, app: &App, target: TangentTarget, range: (f64, f64)) -> bool {
    if state.tools.legacy_animation.drag.is_some() { return false; }
    begin_timeline_drag(state, app, "Edit Timeline tangent");
    let Some(Drag::Timeline { curve_range, tangent, .. }) = &mut state.tools.legacy_animation.drag else { return false };
    *curve_range = Some(range);
    *tangent = Some(TangentEdit { target, slope: None });
    true
}

pub(crate) fn edit_tangent_drag(state: &mut EditorState, app: &App, target: TangentTarget, slope: Option<f32>) {
    let Some(before) = state.inspected_entity().and_then(|owner| app.world.get::<TimelinePlayer>(owner)) else { return };
    if !target.editable(state, app, before) { cancel_drag(state); return; }
    let Some(Drag::Timeline { value, tangent: Some(edit), .. }) = &mut state.tools.legacy_animation.drag else { return };
    if edit.target != target { return; }
    value.clone_from(before);
    edit.slope = slope.filter(|slope| target.set(value, Some(*slope)));
}

pub(crate) fn set_curve_range(state: &mut EditorState, range: (f64, f64)) {
    if let Some(Drag::Timeline { curve_range, .. }) = &mut state.tools.legacy_animation.drag { *curve_range = Some(range); }
}

pub(crate) fn curve_range(state: &EditorState, owner: Option<Entity>) -> Option<(f64, f64)> {
    match &state.tools.legacy_animation.drag {
        Some(Drag::Timeline { owner: target, curve_range, .. }) if Some(*target) == owner => *curve_range,
        _ => None,
    }
}

pub(crate) fn begin_controller_drag(state: &mut EditorState, app: &App) {
    if state.is_playing { return; }
    let Some(owner) = state.inspected_entity().filter(|owner| !state.locked_entities.contains(&owner.to_bits())) else { return };
    let Some(value) = app.world.get::<AnimatorController>(owner).cloned() else { return };
    state.tools.legacy_animation.drag = Some(Drag::Animator { owner, value });
}

pub(crate) fn start_group_drag(state: &mut EditorState, app: &App) -> bool {
    let Some(owner) = editable_owner(state, app) else { return false };
    let Some(source) = app.world.get::<TimelinePlayer>(owner).filter(|tl| {
        state.tools.tl_selected_keys.len() > 1 && state.tools.tl_selected_keys.iter().all(|key| key.matches(Some(owner), tl))
    }) else { return false };
    state.tools.legacy_animation.drag = Some(Drag::Keys(GroupDrag {
        owner, source: source.clone(), value: source.clone(), selected: state.tools.tl_selected_keys.clone(), moved: None,
    }));
    true
}

fn editable_owner(state: &EditorState, app: &App) -> Option<Entity> {
    let owner = state.inspected_entity()?;
    (!state.is_playing && state.dock.is_tab_active("timeline") && !crate::timeline_panel::preview::group_active(state)
        && !crate::timeline_2d_actions::uses_panel(state, app) && crate::inspector_actions::components::edit_lock(state, owner).is_empty()).then_some(owner)
}

pub(crate) fn edit_group_drag(state: &mut EditorState, app: &App, delta: f64) {
    let owner = editable_owner(state, app);
    let Some(Drag::Keys(edit)) = &mut state.tools.legacy_animation.drag else { return };
    if owner != Some(edit.owner) || app.world.get::<TimelinePlayer>(edit.owner) != Some(&edit.source) || state.tools.tl_selected_keys != edit.selected {
        cancel_drag(state);
        return;
    }
    edit.value.clone_from(&edit.source);
    edit.moved = None;
    if delta == 0.0 { return; }
    state.tools.tl_preview = None;
    let selection: Vec<_> = edit.selected.iter().map(|key| (key.track, key.index, key.time)).collect();
    let Some(result) = edit.value.offset_keys(&selection, delta) else {
        state.status_message = "A key already exists at that frame".into();
        return;
    };
    if edit.value != edit.source {
        edit.moved = Some(edit.selected.iter().zip(result).map(|(key, (index, time))| SelectedKeyframe { index, time, ..*key }).collect());
    }
}

pub(crate) fn delete_selection(state: &mut EditorState, app: &mut App) {
    let Some(owner) = editable_owner(state, app) else { return };
    let Some(tl) = app.world.get::<TimelinePlayer>(owner) else { return };
    let mut keys = state.tools.tl_selected_keys.clone();
    if keys.is_empty() || !keys.iter().all(|key| key.matches(Some(owner), tl) && crate::timeline_curves::key_visible(key.time, tl.duration)) { return; }
    keys.sort_unstable_by_key(|key| (key.track, std::cmp::Reverse(key.index)));
    let mut value = tl.clone();
    let label = if keys.len() == 1 { "Delete Timeline key" } else { "Delete Timeline keys" };
    for key in keys { value.delete_key(key.track, key.index); }
    if set_timeline(state, app, owner, Some(&value), label) { state.tools.clear_timeline_selection(); }
}

pub(crate) fn start_marquee(state: &mut EditorState, marquee: crate::timeline_panel::selection::Marquee) {
    state.focus_panel = crate::state::FocusPanel::Timeline;
    state.tools.legacy_animation.drag = Some(Drag::Marquee(marquee));
}

pub(crate) fn marquee(state: &EditorState) -> Option<&crate::timeline_panel::selection::Marquee> {
    match &state.tools.legacy_animation.drag { Some(Drag::Marquee(marquee)) => Some(marquee), _ => None }
}

pub(crate) fn move_marquee(state: &mut EditorState, point: [f32; 2]) {
    if let Some(Drag::Marquee(marquee)) = &mut state.tools.legacy_animation.drag { marquee.point = point; }
}

pub(crate) fn finish_marquee(state: &mut EditorState, app: &App, tree: &me_ui::UiTree, point: [f32; 2]) {
    if !matches!(state.tools.legacy_animation.drag, Some(Drag::Marquee(_))) { return; }
    let Some(Drag::Marquee(mut marquee)) = state.tools.legacy_animation.drag.take() else { return };
    marquee.point = point;
    marquee.finish(state, app, tree);
}

pub(crate) fn finish_drag(state: &mut EditorState, app: &mut App) {
    match state.tools.legacy_animation.drag.take() {
        Some(Drag::Timeline { owner, label, tangent: Some(edit), .. }) => {
            let Some(slope) = edit.slope else { return };
            let Some(before) = app.world.get::<TimelinePlayer>(owner).filter(|tl| edit.target.editable(state, app, tl)) else { return };
            let mut value = before.clone();
            if edit.target.set(&mut value, Some(slope)) { set_timeline(state, app, owner, Some(&value), label); }
        }
        Some(Drag::Timeline { owner, value, label, key, .. }) if state.inspected_entity() == Some(owner)
            && app.world.get::<TimelinePlayer>(owner).is_some_and(|before| *before != value) => {
            let axis = state.tools.tl_curve_axis;
            if set_timeline(state, app, owner, Some(&value), label) {
                if let Some(key) = key {
                    state.tools.select_timeline_keys(vec![key], axis);
                    scrub(state, app, value.time);
                }
            }
        }
        Some(Drag::Keys(GroupDrag { owner, source, value, selected, moved: Some(moved) })) => {
            if editable_owner(state, app) != Some(owner) || state.tools.tl_selected_keys != selected
                || app.world.get::<TimelinePlayer>(owner) != Some(&source) { return; }
            if set_timeline(state, app, owner, Some(&value), "Move Timeline keys") {
                let time = moved.last().unwrap().time;
                state.tools.select_timeline_keys(moved, None);
                scrub(state, app, time);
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
        Some(Drag::Timeline { owner, .. } | Drag::Animator { owner, .. } | Drag::Keys(GroupDrag { owner, .. })) => state.inspected_entity() == Some(*owner),
        Some(Drag::Marquee(marquee)) => state.inspected_entity() == Some(marquee.owner),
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
    state.tools.clear_timeline_selection();
    state.tools.legacy_animation.curve_number = None;
    if state.animator2d.active.is_none() {
        state.tools.anim_selected = Default::default();
        state.tools.anim_pending_src = None;
    }
}

pub(crate) fn edit_key_drag(state: &mut EditorState, app: &App, original: SelectedKeyframe, time: f32, channel: Option<(u8, f32)>) -> usize {
    let SelectedKeyframe { owner, track, index: idx, .. } = original;
    if !time.is_finite() || state.inspected_entity() != Some(owner) || !crate::inspector_actions::components::edit_lock(state, owner).is_empty() { return idx; }
    let Some(Drag::Timeline { owner: target, value, key, .. }) = &mut state.tools.legacy_animation.drag else { return idx };
    let Some(before) = app.world.get::<TimelinePlayer>(owner).filter(|tl| original.matches(Some(*target), tl)) else { return idx };
    value.clone_from(before);
    *key = None;
    let time = time.clamp(0.0, value.duration.max(0.0));
    let index = if time == original.time { idx } else {
        let Some(index) = value.move_key(track, idx, time) else {
            state.status_message = "A key already exists at that frame".into();
            return idx;
        };
        index
    };
    let selection = SelectedKeyframe { index, time, ..original };
    let changed = channel.is_some_and(|(axis, number)| crate::timeline_curves::set_channel(value, selection, axis, number));
    if !changed && time == original.time { return idx; }
    value.time = time;
    *key = Some(selection);
    index
}

#[cfg(test)]
fn move_key(state: &mut EditorState, app: &App, original: SelectedKeyframe, time: f32) -> usize {
    edit_key_drag(state, app, original, time, None)
}

pub(crate) fn selected_keys(state: &EditorState) -> &[SelectedKeyframe] {
    match &state.tools.legacy_animation.drag {
        Some(Drag::Timeline { key: Some(key), .. }) => std::slice::from_ref(key),
        Some(Drag::Keys(GroupDrag { moved: Some(keys), .. })) => keys,
        _ => &state.tools.tl_selected_keys,
    }
}

pub(crate) fn preview_clock(state: &EditorState, owner: Entity, value: &TimelinePlayer) -> (f32, bool) {
    if state.is_playing { return (value.time, value.playing); }
    if let Some(Drag::Timeline { owner: target, key: Some(_), value, .. }) = &state.tools.legacy_animation.drag
        && *target == owner { return (value.time, false); }
    if let Some(Drag::Keys(GroupDrag { owner: target, moved: Some(keys), .. })) = &state.tools.legacy_animation.drag
        && *target == owner && let Some(primary) = keys.last() { return (primary.time, false); }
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
    let dragging_key = matches!(&state.tools.legacy_animation.drag, Some(Drag::Timeline { owner: target, key: Some(_), .. } | Drag::Keys(GroupDrag { owner: target, moved: Some(_), .. })) if *target == owner);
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
