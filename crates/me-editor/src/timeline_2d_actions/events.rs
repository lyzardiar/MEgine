//! Clip-domain event selection, ordering, navigation and marker gestures.
mod fields;

pub(crate) use fields::{field_error, has_field_focus, marker_error, param_kind, param_text, parse_parameter, save_error};
pub(crate) use fields::field_value;
pub(super) use fields::commit_field;
pub(crate) use fields::finish_input;

use super::*;
use crate::menu_engine::{MenuEntry, item, item_ex, submenu};
use me_anim::anim2d::{AnimationEventMarker2D, AnimationEventParam2D, MAX_CLIP_EVENTS_2D};
use me_ui::UiRect;
use std::ops::Range;
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct EventSelection { pub tick: u32, pub sub_index: usize }

// Markers do not have persistent IDs. Keep a sparse list of rejected fields,
// remapping their row indices alongside event edits, even for identical markers.
pub(super) struct EventDraft {
    pub(super) guid: AssetGuid,
    index: usize,
    field: &'static str,
    text: String,
}

pub(crate) fn pending_event(state: &EditorState) -> Option<usize> {
    let guid = state.anim2d.active.as_ref()?.guid;
    state.anim2d.event_drafts.iter().find(|draft| draft.guid == guid).map(|draft| draft.index)
}

fn remap_drafts(state: &mut EditorState, map: impl Fn(usize) -> Option<usize>) {
    let Some(guid) = state.anim2d.active.as_ref().map(|active| active.guid) else { return };
    state.anim2d.event_drafts.retain_mut(|draft| {
        if draft.guid != guid { return true; }
        let Some(index) = map(draft.index) else { return false };
        draft.index = index;
        true
    });
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MarkerDrag {
    guid: AssetGuid,
    source: EventSelection,
    lane: UiRect,
    start: f32,
    group: bool,
    cycle_on_release: bool,
}

pub(crate) use super::clip_disk::load_notice;

pub(crate) fn tick_range(clip: &AnimationClip2D, tick: u32) -> Range<usize> {
    clip.events.partition_point(|event| event.tick < tick)..clip.events.partition_point(|event| event.tick <= tick)
}

pub(crate) fn selected(state: &EditorState) -> Option<(usize, &AnimationEventMarker2D)> {
    let clip = clip(state)?;
    let selection = state.anim2d.event_selection?;
    let index = tick_range(clip, selection.tick).nth(selection.sub_index)?;
    Some((index, &clip.events[index]))
}

fn select(state: &mut EditorState, selection: EventSelection) {
    state.anim2d.selection = None;
    state.anim2d.event_selection = Some(selection);
    state.anim2d.seek(selection.tick);
}

fn select_index(state: &mut EditorState, index: usize) {
    if let Some(clip) = clip(state) && let Some(event) = clip.events.get(index) {
        let selection = EventSelection { tick: event.tick, sub_index: index - tick_range(clip, event.tick).start };
        select(state, selection);
    }
}

pub(super) fn navigate(state: &mut EditorState, forward: bool, same_tick: bool) {
    let Some(clip) = clip(state) else { return; };
    let selection = selected(state);
    let next = if same_tick {
        selection.map(|(index, event)| {
            let range = tick_range(clip, event.tick);
            let relative = index - range.start;
            range.start + if forward { (relative + 1) % range.len() } else { (relative + range.len() - 1) % range.len() }
        })
    } else if let Some((index, _)) = selection {
        index.checked_add_signed(if forward { 1 } else { -1 })
    } else {
        let range = tick_range(clip, state.anim2d.cursor);
        if forward { Some(range.start) } else { range.end.checked_sub(1) }
    };
    if let Some(index) = next { select_index(state, index); }
}

pub(super) fn add(state: &mut EditorState, tick: u32) {
    if state.anim2d.read_only || state.is_playing { return; }
    let Some(clip) = clip(state) else { return; };
    if clip.events.len() >= MAX_CLIP_EVENTS_2D {
        state.log("WARN", format!("Maximum {MAX_CLIP_EVENTS_2D} events per clip reached"));
        return;
    }
    let tick = tick.min(clip.duration_ticks);
    let index = tick_range(clip, tick).end;
    state.anim2d.edit(|clip| clip.events.insert(index, AnimationEventMarker2D { tick, slot: 0, function: "onAnimEvent".into(), param: Default::default() }));
    remap_drafts(state, |row| Some(if row >= index { row + 1 } else { row }));
    select_index(state, index);
    super::commands::focus_field(state, fields::FUNCTION, "onAnimEvent".into());
}

fn delete(state: &mut EditorState) {
    let Some((index, event)) = selected(state) else { return; };
    let tick = event.tick;
    state.anim2d.edit(|clip| { clip.events.remove(index); });
    remap_drafts(state, |row| match row.cmp(&index) {
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Less => Some(row),
        std::cmp::Ordering::Greater => Some(row - 1),
    });
    let range = tick_range(clip(state).unwrap(), tick);
    if range.is_empty() { state.anim2d.event_selection = None; }
    else { select_index(state, index.min(range.end - 1)); }
}

fn reorder(state: &mut EditorState, direction: isize) {
    let Some((index, event)) = selected(state) else { return; };
    let Some(next) = index.checked_add_signed(direction).filter(|index| tick_range(clip(state).unwrap(), event.tick).contains(index)) else { return; };
    state.anim2d.edit(|clip| clip.events.swap(index, next));
    remap_drafts(state, |row| Some(if row == index { next } else if row == next { index } else { row }));
    select_index(state, next);
}

pub(super) fn move_to(state: &mut EditorState, tick: u32, group: bool) {
    let Some((index, event)) = selected(state) else { return; };
    let clip = clip(state).unwrap();
    let tick = tick.min(clip.duration_ticks);
    if tick == event.tick { return; }
    let source = if group { tick_range(clip, event.tick) } else { index..index + 1 };
    let target = tick_range(clip, tick);
    let sub_index = target.len() + index - source.start;
    let destination = if tick > event.tick { target.end - source.len() } else { target.end };
    state.anim2d.edit(|clip| {
        let moved: Vec<_> = clip.events.drain(source.clone()).map(|event| AnimationEventMarker2D { tick, ..event }).collect();
        clip.events.splice(destination..destination, moved);
    });
    remap_drafts(state, |row| {
        if source.contains(&row) { return Some(destination + row - source.start); }
        let after_drain = if row >= source.end { row - source.len() } else { row };
        Some(if after_drain >= destination { after_drain + source.len() } else { after_drain })
    });
    select(state, EventSelection { tick, sub_index });
}

pub(super) fn clamp_duration(state: &mut EditorState, duration: u32) {
    let index = selected(state).map(|(index, _)| index);
    state.anim2d.edit(|clip| {
        for track in &mut clip.tracks {
            for tick in track.kind.key_ticks().into_iter().filter(|&tick| tick > duration) { track.move_key(tick, duration); }
        }
        for event in &mut clip.events { event.tick = event.tick.min(duration); }
        clip.duration_ticks = duration;
    });
    if let Some(index) = index { select_index(state, index); }
    else { state.anim2d.seek(state.anim2d.cursor.min(duration)); }
    if let Some(sel) = &mut state.anim2d.selection && let Some(t) = &mut sel.tick { *t = (*t).min(duration); }
}

pub(super) fn key(code: KeyCode, control: bool, state: &mut EditorState) -> bool {
    match (code, control) {
        (KeyCode::KeyE, false) => add(state, state.anim2d.cursor),
        (KeyCode::BracketLeft, false) => navigate(state, false, false),
        (KeyCode::BracketRight, false) => navigate(state, true, false),
        (KeyCode::Delete | KeyCode::Backspace, _) if state.anim2d.event_selection.is_some() => delete(state),
        _ => return false,
    }
    true
}

fn active_revision(state: &EditorState) -> Option<u64> {
    Some(state.anim2d.documents.get(&state.anim2d.active.as_ref()?.guid)?.revision)
}

fn cluster_index(state: &EditorState, row: &str) -> Option<usize> {
    let (index, revision) = row.split_once('@')?;
    if revision.parse::<u64>().ok()? != active_revision(state)? { return None; }
    let index = index.parse().ok()?;
    let (_, event) = selected(state)?;
    tick_range(clip(state)?, event.tick).contains(&index).then_some(index)
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.anim2d.read_only {
        if name == "Btn_Tl2dPrevEvent" || name == "Btn_Tl2dNextEvent" { navigate(state, name == "Btn_Tl2dNextEvent", false); return true; }
        if name == "Btn_Tl2dEventSubPrev" || name == "Btn_Tl2dEventSubNext" { navigate(state, name == "Btn_Tl2dEventSubNext", true); return true; }
        return false;
    }
    match name {
        "Btn_Tl2dReviewEvent" => if let Some(index) = pending_event(state) {
            select_index(state, index);
            if let Some(draft) = fields::selected_draft(state, None) {
                let (field, text) = (draft.field, draft.text.clone());
                super::commands::focus_field(state, field, text);
            }
        },
        "Btn_Tl2dPrevEvent" => navigate(state, false, false),
        "Btn_Tl2dNextEvent" => navigate(state, true, false),
        "Btn_Tl2dEventSubPrev" => navigate(state, false, true),
        "Btn_Tl2dEventSubNext" => navigate(state, true, true),
        "Btn_Tl2dAddEvent" => add(state, state.anim2d.cursor),
        "Btn_Tl2dEventAddSameTick" => if let Some(selection) = state.anim2d.event_selection { add(state, selection.tick); },
        "Btn_Tl2dEventDelete" => delete(state),
        "Btn_Tl2dEventMoveUp" => reorder(state, -1),
        "Btn_Tl2dEventMoveDown" => reorder(state, 1),
        _ if name.starts_with("Btn_Tl2dDismissLoadDiag") || name.starts_with("Btn_Tl2dCancelCleanup") =>
            super::clip_disk::cleanup_command(state, name),
        "Btn_Tl2dEventClusterBtn" | "Btn_Tl2dPickEventFunc" | "Pick_Tl2dEventSlot" | "Pick_Tl2dEventParamKind" =>
            super::commands::open_picker(state, name, state.anim2d.owner),
        "Anim2dEventNewSlot" => if let Some(slot) = state.anim2d.owner.and_then(|_| (1..).find(|slot| !super::commands::slots(state, &app.world).contains(slot))) {
            change_slot(state, slot);
            if let Some(owner) = state.anim2d.owner { crate::inspector_anim2d::events::open_binding_picker(state, app, owner, slot, name); }
        },
        _ if let Some(row) = name.strip_prefix("Anim2dEventCluster_") => {
            if let Some(index) = cluster_index(state, row) { select_index(state, index); }
        }
        _ if let Some((action, row)) = name.strip_prefix("Anim2dEventOrder_").and_then(|value| value.split_once('_')) => {
            let Some(index) = cluster_index(state, row) else { return true };
            select_index(state, index);
            match action { "Up" => reorder(state, -1), "Down" => reorder(state, 1), "Delete" => delete(state), _ => {} }
        }
        _ if let Some(slot) = name.strip_prefix("Anim2dEventSlot_").and_then(|value| value.parse().ok()) => change_slot(state, slot),
        _ if let Some(kind) = name.strip_prefix("Anim2dEventParam_") => fields::change_param(state, kind),
        _ if let Some(function) = name.strip_prefix("Anim2dEventFunction_") => fields::change_function(state, function),
        _ => {
            let Some((_, event)) = selected(state) else { return false; };
            return super::event_receivers::command(name, state, app, &event.clone());
        }
    }
    true
}

fn change_slot(state: &mut EditorState, slot: u32) {
    if let Some((index, _)) = selected(state) { state.anim2d.edit(|clip| clip.events[index].slot = slot); }
}

pub(super) fn pick_entries(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<MenuEntry>> {
    let (_, event) = selected(state)?;
    let entries = match anchor {
        "Btn_Tl2dEventClusterBtn" => {
            let clip = clip(state)?;
            let range = tick_range(clip, event.tick);
            let revision = active_revision(state)?;
            let mut entries = Vec::new();
            for index in range.clone() {
                let marker = &clip.events[index];
                let param = param_text(&marker.param);
                let label = format!("#{} · Slot {} · {}({})", index - range.start + 1, marker.slot, marker.function, param);
                let label = crate::inspector_anim2d::short(&label, 35);
                entries.push(submenu(format!("Anim2dEventRow_{index}"), None, label, vec![
                    item(format!("Anim2dEventCluster_{index}@{revision}"), None, "Select", ""),
                    item_ex(format!("Anim2dEventOrder_Up_{index}@{revision}"), None, "Move up", "", index > range.start, false),
                    item_ex(format!("Anim2dEventOrder_Down_{index}@{revision}"), None, "Move down", "", index + 1 < range.end, false),
                    item(format!("Anim2dEventOrder_Delete_{index}@{revision}"), None, "Delete", ""),
                ]));
            }
            entries
        }
        "Btn_Tl2dPickEventFunc" => super::event_receivers::method_entries(state, app, event),
        "Pick_Tl2dEventSlot" => {
            let mut slots: Vec<_> = super::commands::slots(state, &app.world).into_iter().map(|slot| {
                let name = if slot == 0 { "Self" } else { state.anim2d.owner.and_then(|owner| slot_target(&app.world, owner, slot)).map_or("Unbound", |target| entity_name(&app.world, target)) };
                item_ex(format!("Anim2dEventSlot_{slot}"), None, format!("{slot}: {name}"), "", true, slot == event.slot)
            }).collect();
            if state.anim2d.owner.is_some() { slots.insert(1, item("Anim2dEventNewSlot", None, "+ New Slot…", "")); }
            slots
        }
        "Pick_Tl2dEventParamKind" => ["None", "Int", "Float", "Bool", "String"].into_iter()
            .map(|kind| item_ex(format!("Anim2dEventParam_{kind}"), None, kind, "", true, param_kind(&event.param) == kind)).collect(),
        _ => return None,
    };
    if entries.is_empty() { return Some(vec![item_ex("Anim2dEventNoMethods", None, "No public event methods", "", false, false)]); }
    Some(super::commands::paginate(state, entries))
}

pub(super) fn begin_marker(state: &mut EditorState, tick: u32, lane: UiRect, x: f32) -> Option<MarkerDrag> {
    let guid = state.anim2d.active.as_ref()?.guid;
    let count = tick_range(clip(state)?, tick).len();
    if count == 0 { return None; }
    let selected = state.anim2d.event_selection.filter(|selection| selection.tick == tick && selection.sub_index < count);
    let source = selected.unwrap_or(EventSelection { tick, sub_index: 0 });
    select(state, source);
    state.anim2d.event_drag_group = state.canvas_pick_modifiers[0];
    state.anim2d.event_drag_from = Some(source.tick);
    Some(MarkerDrag { guid, source, lane, start: x, group: state.anim2d.event_drag_group, cycle_on_release: selected.is_some() })
}

pub(super) fn move_marker(state: &mut EditorState, drag: MarkerDrag, x: f32) {
    if !drag_alive(state, drag) || state.anim2d.read_only || (x - drag.start).abs() < 3.0 && state.anim2d.event_drag_tick.is_none() { return; }
    let duration = clip(state).unwrap().duration_ticks;
    let delta = (x - drag.start) / drag.lane.width.max(1.0) * duration as f32;
    let tick = (drag.source.tick as f32 + delta).round().clamp(0.0, duration as f32) as u32;
    state.anim2d.event_drag_tick = Some(tick);
    state.anim2d.seek(tick);
}

pub(super) fn finish_marker(state: &mut EditorState, drag: MarkerDrag) {
    if !drag_alive(state, drag) { return; }
    state.anim2d.event_drag_from = None;
    state.anim2d.event_drag_group = false;
    if let Some(tick) = state.anim2d.event_drag_tick.take() { move_to(state, tick, drag.group); }
    else if drag.cycle_on_release { navigate(state, true, true); }
}

fn drag_alive(state: &EditorState, drag: MarkerDrag) -> bool {
    !state.is_playing && state.anim2d.event_drag_from == Some(drag.source.tick) && state.anim2d.event_selection == Some(drag.source)
        && state.anim2d.active.as_ref().is_some_and(|clip| clip.guid == drag.guid) && clip(state).is_some()
}

pub(crate) fn cancel_drag(state: &mut EditorState) -> bool {
    let tick = state.anim2d.event_drag_from.take();
    state.anim2d.event_drag_tick = None;
    state.anim2d.event_drag_group = false;
    if let Some(tick) = tick { state.anim2d.seek(tick); }
    tick.is_some()
}

pub(crate) fn escape(state: &mut EditorState) -> bool { cancel_drag(state) || fields::cancel(state) }

pub(crate) fn right_click(name: &str, state: &mut EditorState) -> bool {
    if state.is_playing || state.anim2d.read_only { return false; }
    let Some(tick) = name.strip_prefix("Tl2dEventMarker_").and_then(|value| value.parse().ok()) else { return false; };
    finish_input(state);
    if clip(state).is_none_or(|clip| tick_range(clip, tick).is_empty()) { return false; }
    let selection = state.anim2d.event_selection.filter(|selection| selection.tick == tick).unwrap_or(EventSelection { tick, sub_index: 0 });
    select(state, selection);
    state.focus_panel = FocusPanel::Timeline;
    super::commands::open_picker(state, "Btn_Tl2dEventClusterBtn", state.anim2d.owner);
    true
}
