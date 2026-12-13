//! Pinned clip event track and event-only authoring footer.

use super::*;
use tl::event_receivers::ReceiverStatus;
use me_anim::anim2d::{AnimationEventMarker2D, AnimationEventParam2D, MAX_CLIP_EVENTS_2D, MAX_EVENT_STRING_BYTES};
use me_ui::{Align, TextAlign, icons::lucide as ic};

pub(super) const EVENT_ROW: f32 = 22.0;
const EVENT_BG: [f32; 4] = hex(0x29242B);
const HIT_BG: [f32; 4] = hex(0x142E22);
const WARNING_BG: [f32; 4] = hex(0x332718);
const ERROR_BG: [f32; 4] = hex(0x2E1A1E);
const FUNCTION: &str = "Input_Tl2dEventFunc";
const TICK: &str = "Input_Tl2dEventTick";
const VALUE: &str = "Input_Tl2dEventParamVal";
const STATUS: &str = "Tl2dEventStatus";

pub(super) fn lane(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, clip: &AnimationClip2D,
    y: f32, headers: f32, width: f32, tick: u32, narrow: bool, read_only: bool) {
    let header = event_row(tree, root, "Tl2dEventHeader", y, headers, EVENT_ROW);
    let glyph = kit::icon(tree, "Tl2dEventHeader::tag", ic::TAG, 11.0, pk::IC_LIGHT);
    tree.add_child(header, glyph);
    let label = format!("{} ({})", if narrow { "Ev" } else { "Events" }, clip.events.len());
    growing_text(tree, header, "Tl2dEventHeader::label", &label, pk::IC_LIGHT);
    if !narrow { navigation(tree, state, header, clip); }
    if !read_only {
        let enabled = clip.events.len() < MAX_CLIP_EVENTS_2D;
        control(tree, state, header, "Btn_Tl2dAddEvent", "+Ev", 34.0, pk::IC_LIGHT, enabled);
        if !enabled && state.hovered == "Btn_Tl2dAddEvent" {
            tooltip(tree, root, "Tl2dEventLimit::hint", y + EVENT_ROW, headers + width,
                &format!("Maximum {MAX_CLIP_EVENTS_2D} events per clip reached"), None);
        }
    }
    let lane = block(tree, root, "Tl2dEventLane", [headers, y, width, EVENT_ROW], EVENT_BG);
    let line = block(tree, lane, "Tl2dEventLane::baseline", [0.0, EVENT_ROW - 1.0, width, 1.0], pk::INPUT_BORDER);
    tree.set_style(line, UiStyle { hit_test_transparent: true, ..tree.get(line).unwrap().style });
    cursor(tree, lane, tick_x(clip, tick, width), EVENT_ROW);
    let statuses = tl::event_receivers::statuses(state, app, &clip.events);
    let mut offset = 0;
    for group in clip.events.chunk_by(|a, b| a.tick == b.tick) {
        let end = offset + group.len();
        marker(tree, lane, state, clip, group, &statuses[offset..end], width, tick);
        offset = end;
    }
    if let Some(target) = state.anim2d.event_drag_tick.filter(|_| !read_only) {
        let existing = tl::events::tick_range(clip, target).len();
        let label = match state.anim2d.event_selection {
            Some(selected) if selected.tick == target => format!("Tick {target}"),
            Some(selected) if state.anim2d.event_drag_group => {
                let count = tl::events::tick_range(clip, selected.tick).len();
                format!("Append {count} as #{} @ Tick {target}", existing + 1)
            }
            _ if existing > 0 => format!("Append as #{} @ Tick {target}", existing + 1),
            _ => format!("Move to Tick {target}"),
        };
        let badge_width = (kit::measure(&label, 10.0, FontKind::Sans) + 10.0).min(width);
        let x = tick_x(clip, target, width).min(width - badge_width);
        tag(tree, lane, "Tl2dEventLane::drop", [x, 1.0, badge_width, 20.0], &label, CYAN, hex(0x18353F));
    }
}

fn marker(tree: &mut UiTree, lane: UiNodeId, state: &EditorState, clip: &AnimationClip2D,
    group: &[AnimationEventMarker2D], statuses: &[Option<ReceiverStatus>], width: f32, cursor_tick: u32) {
    let tick = group[0].tick;
    let count = group.len();
    let selected = state.anim2d.event_selection.filter(|selection| selection.tick == tick);
    let hit = !state.is_playing && state.anim2d.preview.is_some()
        && (tick == cursor_tick || state.anim2d.preview_event_tick == Some(tick));
    let id = format!("Tl2dEventMarker_{tick}");
    let hovered = state.hovered == id;
    let color = if selected.is_some() { CYAN } else { pk::IC_LIGHT };
    let count_width = if count > 1 { 10.0 + (count.ilog10() + 1) as f32 * 6.0 } else { 0.0 };
    let marker_width = (17.0 + count_width).min(width);
    let pin = tick_x(clip, tick, width);
    let left = (pin - 3.0).clamp(0.0, width - marker_width);
    let focus = selected.is_some() && state.focus_panel == crate::state::FocusPanel::Timeline;
    let node = tree.spawn(&id, WidgetKind::Button { label: String::new(), hovered, pressed: false }, UiStyle {
        absolute_pos: Some([left, 1.0]), width: Some(marker_width), height: Some(EVENT_ROW - 2.0), corner_radius: 3.0,
        fill_color: if hit { HIT_BG } else if hovered { pk::HOVER } else { pk::CLEAR },
        border_width: if focus || hit { 1.0 } else { 0.0 }, border_color: if focus { pk::PINK } else { pk::OK },
        ..Default::default()
    });
    tree.add_child(lane, node);
    if hit && focus {
        let ring = block(tree, node, &format!("{id}::hit"), [1.0, 1.0, marker_width - 2.0, EVENT_ROW - 4.0], pk::CLEAR);
        tree.set_style(ring, UiStyle { border_width: 1.0, border_color: pk::OK, corner_radius: 2.0, ..tree.get(ring).unwrap().style });
    }
    let pole_x = (pin - left).clamp(1.0, marker_width - 2.0);
    block(tree, node, &format!("{id}::pole"), [pole_x, 3.0, 1.0, 14.0], color);
    let flag_x = pole_x.min(marker_width - 14.0 - count_width).max(1.0);
    if count > 1 {
        block(tree, node, &format!("{id}::behind"), [flag_x + 3.0, 3.0, 8.0, 7.0], with_alpha(color, 0.55));
        tag(tree, node, &format!("{id}::count"), [flag_x + 12.0, 3.0, count_width, 13.0], &format!("×{count}"), color, pk::TITLE);
    }
    block(tree, node, &format!("{id}::flag"), [flag_x, 6.0, 9.0, 7.0], color);
    let invalid = group.iter().any(|event| event.validate(clip.duration_ticks).is_err());
    let warning = statuses.iter().flatten().map(|status| status.error).max().map(|error| if error { pk::ERR } else { pk::WARN });
    if let Some(color) = if invalid { Some(pk::ERR) } else { warning } {
        block(tree, node, &format!("{id}::diagnostic"), [flag_x + 8.0, 12.0, 3.0, 3.0], color);
    }
    if let Some(selection) = selected.filter(|_| hovered && count > 1 && state.anim2d.event_drag_tick.is_none())
        && let Some(event) = group.get(selection.sub_index) {
        let label = format!("[#{}/{}] Slot {} · {}", selection.sub_index + 1, count, event.slot, call(event));
        let badge_width = (kit::measure(&label, 10.0, FontKind::Sans) + 12.0).min(width);
        tag(tree, lane, &format!("{id}::detail"), [(pin - badge_width * 0.5).clamp(0.0, width - badge_width), -20.0, badge_width, 20.0],
            &label, CYAN, pk::POPOVER);
    }
}

pub(super) fn footer(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, clip: &AnimationClip2D,
    width: f32, y: f32, narrow: bool, read_only: bool) -> bool {
    let Some(selection) = state.anim2d.event_selection else { return false };
    let Some(event) = tl::events::tick_range(clip, selection.tick).nth(selection.sub_index).and_then(|index| clip.events.get(index)) else { return false };
    let count = tl::events::tick_range(clip, selection.tick).len();
    let tight = width < 900.0;
    let top = event_row(tree, root, "Tl2dEventFooter", y, width, if narrow { 50.0 } else { 26.0 });
    let actions = if narrow { event_row(tree, top, "Tl2dEventFooter::Actions", 0.0, width, 24.0) } else { top };
    if narrow { navigation(tree, state, actions, clip); }
    let order = if tight { format!("#{}/{count} @ T{} ▾", selection.sub_index + 1, selection.tick) }
        else { format!("Order #{}/{count} @ T{} ▾", selection.sub_index + 1, selection.tick) };
    control(tree, state, actions, "Btn_Tl2dEventClusterBtn", &order, if tight { 82.0 } else { 122.0 }, CYAN, true);
    for (id, label, enabled) in [
        ("Btn_Tl2dEventSubPrev", "‹", count > 1), ("Btn_Tl2dEventSubNext", "›", count > 1),
        ("Btn_Tl2dEventMoveUp", "↑", selection.sub_index > 0), ("Btn_Tl2dEventMoveDown", "↓", selection.sub_index + 1 < count),
    ] {
        if !read_only || id.starts_with("Btn_Tl2dEventSub") { control(tree, state, actions, id, label, 18.0, pk::TEXT, enabled); }
    }
    if !read_only {
        control(tree, state, actions, "Btn_Tl2dEventAddSameTick", "+Same", 40.0, pk::IC_LIGHT, clip.events.len() < MAX_CLIP_EVENTS_2D);
    }

    let issue = [FUNCTION, VALUE, TICK].into_iter().find_map(|id| tl::events::field_error(state, id));
    let receiver = tl::event_receivers::status(state, app, event);
    let message = issue.as_deref().or_else(|| receiver.as_ref().map(|item| item.message.as_str()));
    if let Some(message) = message {
        let error = issue.is_some() || receiver.as_ref().is_some_and(|item| item.error);
        let color = if error { pk::ERR } else { pk::WARN };
        let status = control(tree, state, actions, STATUS, if !narrow { message } else { "!" },
            if narrow { 20.0 } else { 148.0 }, color, true);
        tree.set_style(status, UiStyle { fill_color: if error { ERROR_BG } else { WARNING_BG }, ..tree.get(status).unwrap().style });
        let error_field_focused = issue.is_some() && state.numeric_field.as_deref().is_some_and(|id| matches!(id, FUNCTION | VALUE | TICK));
        if state.hovered == STATUS || error_field_focused {
            tooltip(tree, root, "Tl2dEventStatus::tooltip", (y - 50.0).max(0.0), width, message, Some(&event.function));
        }
    }
    if !read_only {
        if issue.is_none() && let Some((id, label)) = receiver.as_ref().and_then(|item| item.action) {
            let label = if tight { match id {
                "Btn_Tl2dEventBindSlot" => "Bind", "Btn_Tl2dCopyHandlerStub" => "Stub",
                "Btn_Tl2dSelectSlotTarget" => "Go", "Btn_Tl2dInspectTargetScripts" => "Inspect",
                _ => "Fix",
            } } else { label };
            control(tree, state, actions, id, label, if tight { 38.0 } else { 112.0 }, pk::WARN, true);
        }
        let delete = kit::icon_btn(tree, state, "Btn_Tl2dEventDelete", ic::TRASH_2, 20.0, 12.0, false, pk::ERR);
        tree.add_child(actions, delete);
    }
    let fields = if narrow { event_row(tree, top, "Tl2dEventFields", 25.0, width, 24.0) } else { top };
    if read_only {
        growing_text(tree, fields, "Tl2dEventFooter::readOnly", &format!("Slot {} · {}", event.slot, call(event)), pk::MUTED);
    } else {
        event_fields(tree, fields, app, state, event, width, tight);
    }
    true
}

fn event_fields(tree: &mut UiTree, row: UiNodeId, app: &App, state: &EditorState, event: &AnimationEventMarker2D, width: f32, tight: bool) {
    let labels = if tight { [("T", 9.0), ("S", 9.0), ("Fn", 15.0), ("P", 9.0)] }
        else { [("Tick", 25.0), ("Slot", 25.0), ("Fn", 15.0), ("Param", 37.0)] };
    let has_value = !matches!(&event.param, AnimationEventParam2D::None);
    let slot_width = if tight { 56.0 } else { 89.0 };
    let value_width = if tight { 46.0 } else { 70.0 };
    let count_width = if tight { 45.0 } else { 59.0 };
    let count = if let AnimationEventParam2D::String(value) = &event.param {
        Some(if state.numeric_field.as_deref() == Some(VALUE) { state.numeric_draft.len() } else { value.len() })
    } else { None };
    let sizes = [labels[0].1, 33.0, labels[1].1, slot_width, labels[2].1, 18.0, labels[3].1, 45.0];
    let remaining = space_left(tree, row, width) - sizes.into_iter().map(|w| w + 2.0).sum::<f32>()
        - if has_value { value_width + 2.0 } else { 0.0 } - if count.is_some() { count_width + 2.0 } else { 0.0 };
    let function_width = (remaining - 4.0).max(32.0);

    text(tree, row, "Tl2dEventFooter::tick", labels[0].0, pk::MUTED, Some(labels[0].1));
    input(tree, state, row, TICK, 33.0, &event.tick.to_string());
    text(tree, row, "Tl2dEventFooter::slot", labels[1].0, pk::MUTED, Some(labels[1].1));
    let slot = if event.slot == 0 { "0:Self".to_owned() } else {
        let name = state.anim2d.owner.and_then(|owner| tl::slot_target(&app.world, owner, event.slot))
            .map_or("Unbound", |target| tl::entity_name(&app.world, target));
        format!("{}:{name}", event.slot)
    };
    control(tree, state, row, "Pick_Tl2dEventSlot", &format!("{slot} ▾"), slot_width, pk::TEXT, true);
    text(tree, row, "Tl2dEventFooter::fn", labels[2].0, pk::MUTED, Some(labels[2].1));
    input(tree, state, row, FUNCTION, function_width, &event.function);
    control(tree, state, row, "Btn_Tl2dPickEventFunc", "▾", 18.0, pk::TEXT, true);
    text(tree, row, "Tl2dEventFooter::param", labels[3].0, pk::MUTED, Some(labels[3].1));
    control(tree, state, row, "Pick_Tl2dEventParamKind", &format!("{} ▾", tl::events::param_kind(&event.param)), 45.0, pk::TEXT, true);
    if has_value { input(tree, state, row, VALUE, value_width, &tl::events::param_text(&event.param)); }
    if let Some(count) = count {
        text(tree, row, "Tl2dEventFooter::bytes", &format!("{count}/{MAX_EVENT_STRING_BYTES} B"),
            if count > MAX_EVENT_STRING_BYTES { pk::ERR } else { pk::MUTED }, Some(count_width));
    }
}

pub(super) fn key_nav(tree: &mut UiTree, root: UiNodeId, state: &EditorState, clip: &AnimationClip2D) {
    let Some(row) = tree.get(root).and_then(|root| root.children.iter().copied()
        .find(|id| tree.get(*id).is_some_and(|node| node.name == "Tl2dKeyFooter"))) else { return };
    if let Some(caption) = tree.get(row).and_then(|row| row.children.iter().copied()
        .find(|id| tree.get(*id).is_some_and(|node| node.name == "Tl2dKeyFooter::track"))) {
        tree.set_style(caption, UiStyle { width: Some(0.0), flex_grow: 1.0, ..tree.get(caption).unwrap().style });
    } else {
        let spacer = kit::spacer(tree, "Tl2dKeyFooter::eventSpace");
        tree.add_child(row, spacer);
    }
    navigation(tree, state, row, clip);
}

pub(super) fn save_button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, label: &str) {
    let blocked = tl::events::save_error(state).is_some()
        || tl::events::load_notice(state).is_some_and(|warning| !warning.confirmed && state.anim2d.dirty());
    let button = button(tree, state, parent, "Btn_Tl2dSave", label, if blocked { pk::MUTED } else { pk::TEXT });
    if blocked { tree.set_style(button, UiStyle { fill_color: pk::TITLE, hit_test_transparent: true, ..tree.get(button).unwrap().style }); }
}

pub(super) fn pending_event(tree: &mut UiTree, state: &EditorState, root: UiNodeId, width: f32, y: f32) -> bool {
    let Some(index) = tl::events::pending_event(state) else { return false };
    let notice = event_row(tree, root, "Tl2dPendingEvent", y, width, 26.0);
    tree.set_style(notice, UiStyle { fill_color: ERROR_BG, ..tree.get(notice).unwrap().style });
    let hint = if state.anim2d.read_only { "Open with a player to fix the pending event" }
        else { "Fix the field or press Esc to cancel it" };
    growing_text(tree, notice, "Tl2dPendingEvent::summary", &format!("Event #{} · {hint}", index + 1), pk::ERR);
    if !state.anim2d.read_only {
        control(tree, state, notice, "Btn_Tl2dReviewEvent", "Review event", 90.0, pk::TEXT, true);
    }
    true
}

pub(super) fn load_notice(tree: &mut UiTree, state: &EditorState, root: UiNodeId, width: f32, y: f32) -> bool {
    let Some(warning) = tl::events::load_notice(state) else { return false };
    let notice = event_row(tree, root, "Tl2dClipLoadDiagBanner", y, width, 26.0);
    tree.set_style(notice, UiStyle { fill_color: WARNING_BG, ..tree.get(notice).unwrap().style });
    let label = if warning.confirmed { format!("Save will delete skipped data · {}", warning.summary) }
        else { warning.summary.clone() };
    growing_text(tree, notice, "Tl2dClipLoadDiagBanner::summary", &label, pk::WARN);
    if !state.anim2d.read_only {
        let action = if warning.confirmed { "Cancel deletion" } else { "Delete skipped on save" };
        control(tree, state, notice, &warning.action(), action, 132.0, pk::WARN, true);
    }
    true
}

pub(super) fn preview_badge(tree: &mut UiTree, banner: UiNodeId, state: &EditorState, clip: &AnimationClip2D, width: f32) {
    let Some(tick) = state.anim2d.preview_event_tick.or_else(|| state.anim2d.preview.map(|preview| preview.tick)) else { return };
    let range = tl::events::tick_range(clip, tick);
    if range.is_empty() { return; }
    let detail = clip.events[range.clone()].iter().take(3).map(call).collect::<Vec<_>>().join(", ");
    let more = if range.len() > 3 { ", …" } else { "" };
    let label = if width >= 250.0 { format!("T{tick}: {detail}{more} [Muted]") } else { format!("T{tick} [Muted]") };
    let badge = kit::text(tree, "Anim2dPreviewBanner::eventHit", &label, 10.0, pk::OK, FontKind::Sans,
        Some(if width >= 250.0 { (width * 0.48).min(165.0) } else { 67.0 }));
    tree.set_style(badge, UiStyle { fill_color: HIT_BG, corner_radius: 2.0, ..tree.get(badge).unwrap().style });
    tree.add_child(banner, badge);
}

fn call(event: &AnimationEventMarker2D) -> String {
    let value = if let AnimationEventParam2D::String(value) = &event.param { format!("{value:?}") } else { tl::events::param_text(&event.param) };
    format!("{}({value})", event.function)
}

fn navigation(tree: &mut UiTree, state: &EditorState, row: UiNodeId, clip: &AnimationClip2D) {
    let enabled = !clip.events.is_empty() && !state.is_playing;
    control(tree, state, row, "Btn_Tl2dPrevEvent", "◂Ev", 32.0, pk::TEXT, enabled);
    control(tree, state, row, "Btn_Tl2dNextEvent", "Ev▸", 32.0, pk::TEXT, enabled);
}

fn event_row(tree: &mut UiTree, parent: UiNodeId, id: &str, y: f32, width: f32, height: f32) -> UiNodeId {
    let row = kit::row(tree, id, height, 2.0, [4.0, 4.0]);
    tree.set_style(row, UiStyle { absolute_pos: Some([0.0, y]), width: Some(width), fill_color: pk::SIDE, ..tree.get(row).unwrap().style });
    tree.add_child(parent, row);
    row
}

fn control(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, width: f32, color: [f32; 4], enabled: bool) -> UiNodeId {
    let hovered = enabled && state.hovered == id;
    let node = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered, pressed: false }, UiStyle {
        width: Some(width), height: Some(20.0), flex_shrink: 0.0, corner_radius: 3.0,
        fill_color: if hovered { pk::HOVER } else if enabled { pk::CLEAR } else { pk::TITLE },
        border_width: 1.0, border_color: pk::INPUT_BORDER, align_items: Some(Align::Center), justify: Some(Align::Center), ..Default::default()
    });
    let caption = kit::text(tree, format!("{id}::lbl"), label, 10.0, if enabled { color } else { pk::MUTED }, FontKind::Sans, Some(width - 4.0));
    tree.set_style(caption, UiStyle { text_align: TextAlign::Center, ..tree.get(caption).unwrap().style });
    tree.add_child(node, caption);
    tree.add_child(parent, node);
    node
}

fn input(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, width: f32, value: &str) {
    let draft = tl::events::field_value(state, id);
    field(tree, state, row, id, width, draft.as_deref().unwrap_or(value));
    let node = *tree.get(row).unwrap().children.last().unwrap();
    let style = tree.get(node).unwrap().style;
    let error = tl::events::field_error(state, id).is_some();
    tree.set_style(node, UiStyle { clip_children: true, flex_shrink: 0.0, border_color: if error { pk::ERR } else { style.border_color }, ..style });
}

fn growing_text(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, color: [f32; 4]) {
    let node = kit::text_grow(tree, id, label, 11.0, color, FontKind::Sans);
    tree.add_child(parent, node);
}

fn space_left(tree: &UiTree, row: UiNodeId, width: f32) -> f32 {
    width - 8.0 - tree.get(row).unwrap().children.iter().map(|id| {
        tree.get(*id).and_then(|node| node.style.width).unwrap_or(0.0) + 2.0
    }).sum::<f32>()
}

fn tag(tree: &mut UiTree, parent: UiNodeId, id: &str, [x, y, width, height]: [f32; 4], label: &str, color: [f32; 4], background: [f32; 4]) {
    let node = kit::text(tree, id, label, 10.0, color, FontKind::Sans, Some(width));
    tree.set_style(node, UiStyle { absolute_pos: Some([x, y]), width: Some(width), height: Some(height), fill_color: background,
        corner_radius: 3.0, text_align: TextAlign::Center, hit_test_transparent: true, ..tree.get(node).unwrap().style });
    tree.add_child(parent, node);
}

fn tooltip(tree: &mut UiTree, root: UiNodeId, id: &str, y: f32, width: f32, detail: &str, function: Option<&str>) {
    let inner = (width - 24.0).clamp(1.0, 404.0);
    let max = (inner / 6.0).max(1.0) as usize;
    let mut lines = Vec::new();
    for value in std::iter::once(detail).chain(function) {
        let chars: Vec<_> = value.chars().collect();
        lines.extend(chars.chunks(max).map(|chunk| chunk.iter().collect::<String>()));
    }
    let tip = block(tree, root, id, [4.0, y, inner + 12.0, lines.len() as f32 * 16.0 + 8.0], pk::POPOVER);
    tree.set_style(tip, UiStyle { hit_test_transparent: true, popup: true, corner_radius: 3.0, padding: 4.0,
        gap: 0.0, border_width: 1.0, border_color: pk::FLOAT_BORDER, ..tree.get(tip).unwrap().style });
    for (i, line) in lines.iter().enumerate() {
        text(tree, tip, &format!("{id}::line{i}"), line, pk::HI, Some(inner));
    }
}
