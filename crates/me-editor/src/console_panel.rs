//! Unity-aligned CONSOLE tab:
//! - Toolbar: `Clear`, `Collapse`, `Clear on Play`, `Error Pause`, Search filter, and independent
//!   Info / Warn / Error toggles with live counts
//! - Selectable zebra-striped rows with collapse repeat badges (`xN`)
//! - Bottom detail pane displaying full timestamp, level, and message for the selected log entry.

use crate::{kit, script_debug_ui, script_ui};
use me_app::App;
use crate::state::{ConsoleEntry, EditorState, FocusedInput};
use crate::theme_ext::pk;
use me_script::{ScriptReloadStage, ScriptReloadState};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 32.0;
const LOG_H: f32 = 24.0;

pub fn level_icon(level: &str) -> (char, [f32; 4]) {
    match level {
        "ERR" => (ic::CIRCLE_X, pk::ERR),
        "WARN" => (ic::TRIANGLE_ALERT, pk::WARN),
        _ => (ic::INFO, pk::INFO),
    }
}

struct DisplayRow<'a> {
    entry: &'a ConsoleEntry,
    index: usize,
    selected: bool,
    count: usize,
}

fn display_rows(state: &EditorState) -> Vec<DisplayRow<'_>> {
    let query = state.console_search.trim().to_ascii_lowercase();
    let mut rows: Vec<DisplayRow<'_>> = Vec::new();
    for (index, entry) in state.console_logs.iter().enumerate() {
        let visible = match entry.level { "ERR" => state.console_show_err, "WARN" => state.console_show_warn, _ => state.console_show_info };
        let matches = |text: &str| text.to_ascii_lowercase().contains(&query);
        if !visible || !query.is_empty() && !matches(&entry.message) && !entry.origin.as_ref().is_some_and(|origin| matches(&origin.script_path) || origin.entity_name.as_deref().is_some_and(matches)) { continue; }
        let selected = state.console_selected == Some(index);
        if state.console_collapse && let Some(existing) = rows.iter_mut().find(|row| {
            let origin_key = |entry: &ConsoleEntry| entry.origin.as_ref().map(|origin| (origin.script_path.clone(), origin.slot_id));
            row.entry.level == entry.level && row.entry.message == entry.message && origin_key(row.entry) == origin_key(entry)
        }) {
            existing.count += 1;
            if selected || !existing.selected { existing.entry = entry; existing.index = index; existing.selected = selected; }
        } else {
            rows.push(DisplayRow { entry, index, selected, count: 1 });
        }
    }
    rows
}

pub(crate) fn display_record(state: &EditorState, row: usize) -> Option<usize> { display_rows(state).get(row).map(|row| row.index) }

pub(crate) fn reveal_record(state: &mut EditorState, index: Option<usize>) {
    state.console_selected = index;
    let rows = display_rows(state);
    state.console_scroll = rows.iter().position(|row| row.selected).map_or(0.0, |position| (rows.len() - 1 - position) as f32);
}

pub(crate) fn detail_entry(state: &EditorState) -> Option<&ConsoleEntry> {
    let rows = display_rows(state);
    rows.iter().find(|row| row.selected).or_else(|| rows.last()).map(|row| row.entry)
}

pub(crate) fn detail_text(entry: &ConsoleEntry) -> String {
    let Some(origin) = &entry.origin else { return entry.message.clone() };
    let path = origin.source_location.as_ref().map_or(origin.script_path.as_str(), |location| location.script_path.as_str());
    let location = origin.line.zip(origin.col).map_or_else(|| path.to_owned(), |(line, col)| format!("{path}:{line}:{col}"));
    format!("{}\n{} · {}\n{}", entry.message, location, origin.hook, origin.stack_trace)
}

pub(crate) fn scroll_detail(state: &mut EditorState, lines: f32) {
    let count = detail_entry(state).map_or(0, |entry| script_debug_ui::stack_count(entry).unwrap_or_else(|| detail_text(entry).lines().count()));
    state.script_ui.console_detail_scroll = state.script_ui.console_detail_scroll.saturating_add_signed((-lines).signum() as isize).min(count.saturating_sub(1));
}

fn reload_status(tree: &mut UiTree, state: &EditorState, body: UiNodeId, w: f32) -> f32 {
    if !state.is_playing { return 0.0; }
    let receipts = &state.script_ui.reload;
    let pending = receipts.iter().rev().find(|receipt| matches!(receipt.state, ScriptReloadState::Pending(_)));
    let rejected = receipts.iter().rev().find(|receipt| matches!(receipt.state, ScriptReloadState::Rejected(_)));
    let applied = receipts.iter().rev().find(|receipt| matches!(receipt.state, ScriptReloadState::Applied { .. }));
    let queued = script_ui::dap_reload_pending(state);
    let label = if queued { script_ui::DAP_RELOAD_PENDING.into() }
        else if let Some(receipt) = pending.or(rejected).or(applied) {
            let label = script_ui::reload_label(receipt);
            if matches!(receipt.state, ScriptReloadState::Applied { .. }) { format!("{label} · {} slots", receipt.slots.len()) } else { label }
        }
        else { return 0.0; };
    let color = if pending.is_some() || queued { pk::WARN }
        else if let Some(receipt) = rejected {
            if matches!(&receipt.state, ScriptReloadState::Rejected(failure) if failure.stage == ScriptReloadStage::SharedGlobal) { pk::WARN } else { pk::ERR }
        } else { pk::OK };
    let can_retry = script_ui::reload_retry_available(state);
    let height = 24.0;
    let row = kit::row(tree, "ConsoleScriptReload", height, 4.0, [6.0; 2]);
    let status = kit::text_grow(tree, "ConsoleScriptReload::state", &label, 11.0, color, FontKind::SansSemibold);
    tree.add_child(row, status);
    if can_retry {
        let label = if w < 300.0 { "Retry" } else { "Retry Hot Reload" };
        let button = kit::text_btn(tree, state, script_ui::RELOAD_RETRY, None, label, false, 20.0, true, false, pk::TEXT);
        tree.add_child(row, button);
    }
    tree.add_child(body, row);
    height
}

pub fn build_console_body(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let body = tree.spawn(
        "ConsoleBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let (mut n_info, mut n_warn, mut n_err) = (0usize, 0usize, 0usize);
    for e in &state.console_logs {
        match e.level {
            "ERR" => n_err += 1,
            "WARN" => n_warn += 1,
            _ => n_info += 1,
        }
    }

    let compact = w < 520.0;
    let gap = if compact { 2.0 } else { 5.0 };
    let pad = if compact { 4.0 } else { 10.0 };
    let actions = [
        ("ConsoleClearBtn", "Clear", false),
        ("ConsoleCollapseBtn", if compact { "Col" } else { "Collapse" }, state.console_collapse),
        ("ConsoleClearOnPlayBtn", if compact { "ClrPlay" } else { "Clear on Play" }, state.console_clear_on_play),
        ("ConsoleErrorPauseBtn", if compact { "ErrPause" } else { "Error Pause" }, state.console_error_pause),
    ];
    let filters = [
        ("ConsoleFilter_Info", ic::INFO, pk::INFO, n_info, state.console_show_info),
        ("ConsoleFilter_Warn", ic::TRIANGLE_ALERT, pk::WARN, n_warn, state.console_show_warn),
        ("ConsoleFilter_Err", ic::CIRCLE_X, pk::ERR, n_err, state.console_show_err),
    ];
    let filter_width = |label: &str| (if compact { 22.0 } else { 30.0 }) + kit::measure(label, 12.0, FontKind::Sans);
    let actions_w: f32 = actions.iter().map(|(_, label, _)| 18.0 + kit::measure(label, 12.0, FontKind::Sans)).sum();
    let filters_w: f32 = filters.iter().map(|(_, _, _, count, _)| filter_width(&count.to_string())).sum();
    let search_w = if compact { 100.0 } else { (w * 0.22).clamp(100.0, 260.0) };
    let stacked = actions_w + search_w + filters_w + 8.0 * gap + 2.0 * pad > w;
    let bar_h = if stacked { 2.0 * BAR_H } else { BAR_H };
    let toolbar = tree.spawn("ConsoleToolbar", WidgetKind::Panel, UiStyle { direction: FlexDir::Column,
        height: Some(bar_h), flex_shrink: 0.0, ..Default::default() });
    let actions_row = kit::row(tree, "ConsoleToolbar::actions", BAR_H, gap, [pad; 2]);
    tree.add_child(toolbar, actions_row);
    for (id, label, active) in actions {
        let button = kit::text_btn(tree, state, id, None, label, false, 22.0, true, active, if active { pk::PINK } else { pk::TEXT });
        tree.add_child(actions_row, button);
    }

    let filters_row = if stacked {
        let row = kit::row(tree, "ConsoleToolbar::filters", BAR_H, gap, [pad; 2]);
        tree.add_child(toolbar, row);
        row
    } else { actions_row };
    let wrap = tree.spawn(
        "ConsoleSearchWrap",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(search_w.min((w - filters_w - 4.0 * gap - 2.0 * pad).max(20.0))),
            height: Some(22.0), flex_shrink: 0.0, ..Default::default() },
    );
    let search = kit::search_box(tree, "ConsoleSearchInput", &state.console_search, "Filter", state.focused_input == FocusedInput::ConsoleSearch, &state.ime_preedit);
    tree.add_child(wrap, search);
    tree.add_child(filters_row, wrap);
    let spacer = kit::spacer(tree, "ConsoleToolbar::sp");
    tree.add_child(filters_row, spacer);

    for (id, glyph, color, n, on) in filters {
        let label = n.to_string();
        let bw = filter_width(&label);
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                width: Some(bw),
                height: Some(22.0),
                gap: 4.0,
                pad: Some(if compact { [2.0, 0.0, 2.0, 0.0] } else { [6.0, 0.0, 6.0, 0.0] }),
                corner_radius: 4.0,
                border_width: if on { 1.0 } else { 0.0 },
                border_color: if on { pk::INPUT_BORDER } else { pk::CLEAR },
                fill_color: if on { pk::PRESSED } else if state.hovered == id { pk::HOVER } else { pk::CLEAR },
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let i = kit::icon(tree, format!("{id}::ic"), glyph, 13.0, if on { color } else { pk::DIM });
        tree.add_child(b, i);
        let t = kit::text(tree, format!("{id}::n"), &label, 12.0, if on { pk::HI } else { pk::DIM }, FontKind::Sans, None);
        tree.add_child(b, t);
        tree.add_child(filters_row, b);
    }
    tree.add_child(body, toolbar);
    let l = kit::hline(tree, "ConsoleToolbar::line");
    tree.add_child(body, l);
    let reload_h = reload_status(tree, state, body, w);

    let rows = display_rows(state);

    let show_detail = h > 140.0;
    let detail_h = if h > 180.0 { 96.0 } else if show_detail { 62.0 } else { 0.0 };
    let list_h = (h - bar_h - reload_h - 1.0 - detail_h - if show_detail { 1.0 } else { 0.0 }).max(24.0);
    let visible = (list_h / LOG_H).floor().max(1.0) as usize;
    let from_bottom = (state.console_scroll.max(0.0) as usize).min(rows.len().saturating_sub(visible));
    let end = rows.len() - from_bottom;
    let start = end.saturating_sub(visible);

    let list = tree.spawn(
        "ConsoleList",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, height: Some(list_h), gap: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    for (k, dr) in rows[start..end].iter().enumerate() {
        let idx = start + k;
        let selected = dr.selected;
        let id = format!("ConsoleRow_{idx}");
        let fill = if selected {
            pk::SEL
        } else if state.hovered == id {
            pk::HOVER
        } else if idx % 2 == 1 {
            pk::ZEBRA
        } else {
            pk::CLEAR
        };
        let r = tree.spawn(
            id.clone(),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                height: Some(LOG_H),
                gap: 8.0,
                pad: Some([12.0, 0.0, 12.0, 0.0]),
                corner_radius: 0.0,
                border_width: if selected { 1.0 } else { 0.0 },
                border_color: pk::SEL_BORDER,
                fill_color: fill,
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let (g, c) = level_icon(dr.entry.level);
        let i = kit::icon(tree, format!("{id}::ic"), g, 13.0, c);
        tree.add_child(r, i);
        let t = kit::text(tree, format!("{id}::t"), &dr.entry.time, 11.5, pk::MUTED, FontKind::Mono, None);
        tree.add_child(r, t);
        let m = kit::text_grow(tree, format!("{id}::m"), &dr.entry.message, 12.5, if selected { pk::WHITE } else { pk::TEXT }, FontKind::Sans);
        tree.add_child(r, m);
        if state.console_collapse && dr.count > 1 {
            let cnt = format!("x{}", dr.count);
            let cw = kit::measure(&cnt, 10.5, FontKind::SansSemibold) + 12.0;
            let pill = tree.spawn(
                format!("{id}::cnt"),
                WidgetKind::Label { text: cnt, font_size: 10.5 },
                UiStyle {
                    width: Some(cw),
                    height: Some(16.0),
                    corner_radius: 8.0,
                    fill_color: pk::PRESSED,
                    text_color: pk::HI,
                    font: FontKind::SansSemibold,
                    text_align: TextAlign::Center,
                    flex_shrink: 0.0,
                    ..Default::default()
                },
            );
            tree.add_child(r, pill);
        }
        tree.add_child(list, r);
    }
    if rows.is_empty() {
        let t = kit::text(tree, "ConsoleList::empty", "No messages", 12.5, pk::MUTED, FontKind::Sans, None);
        tree.set_style(t, UiStyle { pad: Some([12.0, 6.0, 0.0, 0.0]), ..tree.get(t).unwrap().style });
        tree.add_child(list, t);
    }
    tree.add_child(body, list);

    // Unity bottom selected log detail / stack trace pane
    if show_detail {
        let dl = kit::hline(tree, "ConsoleDetail::line");
        tree.add_child(body, dl);
        let det = tree.spawn(
            "ConsoleDetailPane",
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Column,
                height: Some(detail_h),
                gap: if detail_h > 62.0 { 4.0 } else { 2.0 },
                pad: Some(if detail_h > 62.0 { [12.0, 6.0, 12.0, 6.0] } else { [12.0, 2.0, 12.0, 2.0] }),
                fill_color: pk::TITLE,
                clip_children: true,
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let sel_row = rows.iter().find(|row| row.selected).or_else(|| rows.last());
        if let Some(dr) = sel_row {
            let (g, c) = level_icon(dr.entry.level);
            let hrow = kit::row(tree, "ConsoleDetail::hdr", 22.0, 4.0, [0.0; 2]);
            let hi = kit::icon(tree, "ConsoleDetail::ic", g, 12.5, c);
            let ht = kit::text_grow(tree, "ConsoleDetail::meta", &format!("[{}] {}", dr.entry.time, dr.entry.level), 11.0, pk::MUTED, FontKind::Mono);
            tree.add_child(hrow, hi);
            tree.add_child(hrow, ht);
            script_debug_ui::detail_actions(tree, app, state, hrow, dr.entry, w);
            tree.add_child(det, hrow);
            if !script_debug_ui::build_stack_rows(tree, state, det, dr.entry, w, detail_h) {
                let text = detail_text(dr.entry);
                let scroll = state.script_ui.console_detail_scroll.min(text.lines().count().saturating_sub(1));
                for (index, line) in text.lines().skip(scroll).take(if detail_h > 62.0 { 4 } else { 2 }).enumerate() {
                    let msg = kit::text(tree, format!("ConsoleDetail::msg{index}"), line, 10.0, pk::HI, FontKind::Mono, Some((w - 24.0).max(20.0)));
                    tree.add_child(det, msg);
                }
            }
        } else {
            let empty = kit::text(tree, "ConsoleDetail::empty", "Select a console message to inspect details", 11.5, pk::MUTED, FontKind::Sans, None);
            tree.add_child(det, empty);
        }
        tree.add_child(body, det);
    }
    body
}
