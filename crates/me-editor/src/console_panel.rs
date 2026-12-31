//! Unity-aligned CONSOLE tab:
//! - Toolbar: clear actions, Collapse, Error Pause, Search filter, and independent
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

pub(crate) mod auto_clear;
mod input;
pub(crate) mod io;
pub(crate) use input::{context_menu, reconcile_dock_focus, focused, key, reset_scroll, scroll_list, select_row, view_command};
#[cfg(test)]
mod tests;

const BAR_H: f32 = 26.0;
const LOG_H: f32 = 32.0;

fn flat_toolbar_btn_width(label: &str) -> f32 {
    16.0 + kit::measure(label, 12.0, FontKind::Sans)
}

fn flat_toolbar_btn(
    tree: &mut UiTree, state: &EditorState, id: &str, icon: char, label: Option<&str>, width: f32, active: bool, locked: bool,
) -> UiNodeId {
    let fg = if locked { pk::DIM } else if active { pk::WHITE } else { pk::TEXT };
    let fill = if active { pk::PRESSED } else if !locked && state.hovered == id { pk::HOVER } else { pk::CLEAR };
    let b = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, width: Some(width), height: Some(22.0), corner_radius: 2.0,
        border_width: if active { 1.0 } else { 0.0 }, border_color: if active { pk::LINE } else { pk::CLEAR },
        fill_color: fill, align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default()
    });
    match label {
        Some(text) => {
            let lbl = kit::text(tree, format!("{id}::lbl"), text, 12.0, fg, FontKind::Sans, None);
            tree.set_style(lbl, UiStyle { text_align: TextAlign::Center, ..tree.get(lbl).unwrap().style });
            tree.add_child(b, lbl);
        }
        None => { let ic = kit::icon(tree, format!("{id}::ic"), icon, 14.0, fg); tree.add_child(b, ic); }
    }
    b
}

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

fn same_source(a: &ConsoleEntry, b: &ConsoleEntry) -> bool {
    match (&a.origin, &b.origin) {
        (None, None) => a.player_target == b.player_target,
        (Some(a), Some(b)) => a.script_path == b.script_path && a.entity_bits == b.entity_bits
            && a.entity_stable_id == b.entity_stable_id && a.slot_id == b.slot_id && a.hook == b.hook
            && a.line == b.line && a.col == b.col && a.source_location == b.source_location && a.stack_trace == b.stack_trace,
        _ => false,
    }
}

/// An explicit navigation request may temporarily reveal a record outside the
/// user's filters. Retain the previous position for Back and history eviction.
#[derive(Debug)]
pub(crate) struct Lookup {
    target: Option<usize>,
    previous: Option<usize>,
    scroll: f32,
    detail_scroll: usize,
    label: &'static str,
}

impl Lookup {
    pub(crate) fn evict_first(&mut self) {
        if let Some(index) = self.previous {
            self.previous = index.checked_sub(1);
            if self.previous.is_none() {
                self.detail_scroll = 0;
            }
        }
        if self.target == Some(0) { self.label = "Located message has left Console history"; }
        self.target = self.target.and_then(|index| index.checked_sub(1));
    }
}

fn same_message(a: &ConsoleEntry, b: &ConsoleEntry) -> bool {
    a.level == b.level && a.message == b.message && same_source(a, b)
}

struct Filter {
    query: String,
    regex: Result<Option<regex::Regex>, regex::Error>,
}

impl Filter {
    fn new(state: &EditorState) -> Self {
        let text = state.console_search.trim();
        let enabled = state.console_io.regex && !text.is_empty();
        let regex = if enabled { regex::RegexBuilder::new(text).case_insensitive(true).size_limit(512 * 1024).build().map(Some) } else { Ok(None) };
        Self { query: text.to_lowercase(), regex }
    }

    fn matches(&self, state: &EditorState, entry: &ConsoleEntry) -> bool {
        let visible = match entry.level { "ERR" => state.console_show_err, "WARN" => state.console_show_warn, _ => state.console_show_info };
        if !visible || state.console_io.source != io::Source::All && state.console_io.source != entry.source() { return false; }
        let Ok(regex) = &self.regex else { return false; };
        if self.query.is_empty() { return true; }
        let matches = |text: &str| regex.as_ref().map_or_else(|| text.to_lowercase().contains(&self.query), |regex| regex.is_match(text));
        matches(&entry.message) || entry.player_target.as_deref().is_some_and(matches) || entry.origin.as_ref().is_some_and(|origin| {
            matches(&origin.script_path) || origin.entity_name.as_deref().is_some_and(matches)
                || origin.source_location.as_ref().is_some_and(|source| matches(&source.script_path))
                || matches(&origin.hook) || matches(&origin.stack_trace)
        })
    }
}

fn display_rows(state: &EditorState) -> Vec<DisplayRow<'_>> {
    let target = state.console_lookup.as_ref().and_then(|lookup| lookup.target);
    let located = target.and_then(|index| state.console_logs.get(index));
    if state.console_lookup.is_some() && located.is_none() { return Vec::new(); }
    let filter = Filter::new(state);
    let mut rows: Vec<DisplayRow<'_>> = Vec::new();
    for (index, entry) in state.console_logs.iter().enumerate() {
        let selected = state.console_selected == Some(index);
        let revealed = located.is_some_and(|found| target == Some(index) || state.console_collapse && same_message(found, entry));
        if !revealed && !filter.matches(state, entry) { continue; }
        if state.console_collapse && let Some(existing) = rows.iter_mut().find(|row| {
            same_message(row.entry, entry)
        }) {
            existing.count += 1;
            if selected || !existing.selected { existing.entry = entry; existing.index = index; existing.selected = selected; }
        } else {
            rows.push(DisplayRow { entry, index, selected, count: 1 });
        }
    }
    rows
}

pub(crate) fn reveal_problem(state: &mut EditorState) {
    let index = state.console_logs.iter().rposition(|entry| entry.level == "ERR")
        .or_else(|| state.console_logs.iter().rposition(|entry| entry.level == "WARN"));
    let label = match index.map(|i| state.console_logs[i].level) {
        Some("ERR") => "Most recent error",
        Some(_) => "Most recent warning",
        None => "No retained errors or warnings",
    };
    locate(state, index, label);
}

pub(crate) fn locate(state: &mut EditorState, index: Option<usize>, label: &'static str) {
    match &mut state.console_lookup {
        Some(lookup) => { lookup.target = index; lookup.label = label; }
        None => state.console_lookup = Some(Lookup { target: index, previous: state.console_selected,
            scroll: state.console_scroll, detail_scroll: state.script_ui.console_detail_scroll, label }),
    }
    state.focused_input = FocusedInput::None;
    state.ime_preedit.clear();
    select_and_scroll(state, index);
}

fn end_lookup(state: &mut EditorState) {
    if let Some(previous) = state.console_lookup.take() {
        state.console_selected = previous.previous;
        state.console_scroll = previous.scroll;
        state.script_ui.console_detail_scroll = previous.detail_scroll;
    }
}

pub(crate) fn reveal_record(state: &mut EditorState, index: Option<usize>) {
    state.console_lookup = None;
    select_and_scroll(state, index);
}

fn select_and_scroll(state: &mut EditorState, index: Option<usize>) {
    state.console_selected = index;
    state.script_ui.console_detail_scroll = 0;
    let rows = display_rows(state);
    state.console_scroll = rows.iter().position(|row| row.selected).map_or(0.0, |position| {
        // The new dock or lookup row may change the page size on the next layout.
        // Rendering clamps this distance against the actual visible row count.
        (rows.len() - 1 - position) as f32
    });
}

fn detail_row<'a, 'b>(rows: &'a [DisplayRow<'b>]) -> Option<&'a DisplayRow<'b>> {
    rows.iter().find(|row| row.selected).or_else(|| rows.last())
}

pub(crate) fn detail_entry(state: &EditorState) -> Option<&ConsoleEntry> {
    detail_row(&display_rows(state)).map(|row| row.entry)
}

// A row index can mean a different log after eviction, filtering or Clear.
// Keep the public control names stable and stamp one existing child of each
// row/detail with the retained log's sequence number.
fn record_id(state: &EditorState, index: usize) -> u64 {
    state.console_checkpoint().saturating_sub((state.console_logs.len() - index) as u64)
}

pub(crate) fn current_pointer_target(tree: &UiTree, mut hit: UiNodeId, id: &str, state: &EditorState) -> bool {
    let row = id.strip_prefix("ConsoleRow_").and_then(|s| s.parse::<usize>().ok());
    if row.is_none() && !id.starts_with("ConsoleStackRow_")
        && !matches!(id, "ConsoleOpenIdeBtn" | "ConsoleSelectOriginBtn" | "ConsoleLocateScriptBtn"
            | "ConsoleCopyStackBtn" | "ConsoleDetailCopyBtn") {
        return true;
    }
    let parent = if row.is_some() { id } else { "ConsoleDetailPane" };
    while let Some(node) = tree.get(hit) {
        if node.name == parent {
            let rows = display_rows(state);
            let record = match row {
                Some(index) => rows.get(index),
                None => detail_row(&rows),
            };
            let Some(record) = record else { return false };
            let sequence = record_id(state, record.index);
            let marker = if row.is_some() { format!("{id}::ic_{sequence}") } else { format!("ConsoleDetail::hdr_{sequence}") };
            return node.children.iter().any(|&c| tree.get(c).is_some_and(|child| child.name == marker));
        }
        let Some(next) = node.parent else { break };
        hit = next;
    }
    // The context menu also offers Copy Stack and has its own target.
    id == "ConsoleCopyStackBtn"
}

fn source_label(origin: &me_script::ScriptLogOrigin) -> String {
    let (path, line, col) = match &origin.source_location {
        Some(source) => (&source.script_path, Some(source.line), Some(source.col)),
        None => (&origin.script_path, origin.line, origin.col),
    };
    match (line, col) {
        (Some(line), Some(col)) if col > 0 => format!("{path}:{line}:{col}"),
        (Some(line), _) => format!("{path}:{line}"),
        _ => path.clone(),
    }
}

pub(crate) fn detail_text(entry: &ConsoleEntry) -> String {
    let Some(origin) = &entry.origin else { return entry.message.clone() };
    format!("{}\n{} · {}\n{}", entry.message, source_label(origin), origin.hook, origin.stack_trace)
}

pub(crate) fn scroll_detail(state: &mut EditorState, lines: f32) {
    if lines == 0.0 { return; }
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
    let can_retry = rejected.is_some_and(script_ui::retryable_reload) && script_ui::reload_retry_available(state);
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
        ("ConsoleClearBtn", "Clear", ic::TRASH_2, false),
        ("ConsoleCollapseBtn", "Collapse", ic::COPY_MINUS, state.console_collapse),
        (auto_clear::PLAY, "Clear on Play", ic::PLAY, state.console_auto_clear.play),
        (auto_clear::BUILD, "Clear on Build", ic::PACKAGE, state.console_auto_clear.build),
        (auto_clear::RELOAD, auto_clear::RELOAD_LABEL, ic::REFRESH_CW, state.console_auto_clear.reload),
        ("ConsoleErrorPauseBtn", "Error Pause", ic::PAUSE, state.console_error_pause),
    ];
    let filters = [
        ("ConsoleFilter_Info", ic::INFO, pk::INFO, n_info, state.console_show_info),
        ("ConsoleFilter_Warn", ic::TRIANGLE_ALERT, pk::WARN, n_warn, state.console_show_warn),
        ("ConsoleFilter_Err", ic::CIRCLE_X, pk::ERR, n_err, state.console_show_err),
    ];
    let filter_width = |label: &str| (if compact { 27.0 } else { 35.0 }) + kit::measure(label, 12.0, FontKind::Sans);
    let actions_w: f32 = actions.iter().map(|(_, label, _, _)| flat_toolbar_btn_width(label)).sum();
    let action_gaps = (actions.len() - 1) as f32;
    let sep_w = if compact { 0.0 } else { 3.0 * (1.0 + gap) };
    let icon_actions = actions_w + sep_w + action_gaps * gap + 2.0 * pad > w;
    let action_icon_w = ((w - action_gaps * gap - 2.0 * pad) / actions.len() as f32).clamp(16.0, 24.0);
    let actions_w = if icon_actions { actions.len() as f32 * action_icon_w } else { actions_w + sep_w };
    let filters_w: f32 = filters.iter().map(|(_, _, _, count, _)| filter_width(&count.to_string())).sum();
    let icon_filters = filters_w + 72.0 + 4.0 * gap + 2.0 * pad > w;
    let filters_w = if icon_filters { 3.0 * 22.0 } else { filters_w };
    let search_w = if compact { 100.0 } else { (w * 0.22).clamp(100.0, 260.0) };
    let stacked = icon_actions || actions_w + search_w + filters_w + (action_gaps + 5.0) * gap + 2.0 * pad > w;
    let mut bar_h = if stacked { 2.0 * BAR_H } else { BAR_H };
    let toolbar = tree.spawn("ConsoleToolbar", WidgetKind::Panel, UiStyle { direction: FlexDir::Column,
        height: Some(bar_h), fill_color: pk::SUB_BAR, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() });
    let actions_row = kit::row(tree, "ConsoleToolbar::actions", BAR_H, gap, [pad; 2]);
    tree.add_child(toolbar, actions_row);
    for (idx, (id, label, icon, active)) in actions.into_iter().enumerate() {
        let locked = state.code.debugger.paused.is_some() && id != "ConsoleCollapseBtn";
        let button = if icon_actions {
            flat_toolbar_btn(tree, state, id, icon, None, action_icon_w, active, locked)
        } else {
            flat_toolbar_btn(tree, state, id, icon, Some(label), flat_toolbar_btn_width(label), active, locked)
        };
        tree.get_mut(button).unwrap().accessible_label = Some(if id == auto_clear::RELOAD {
            format!("{label} ({})", auto_clear::RELOAD_SCOPE)
        } else { label.into() });
        tree.add_child(actions_row, button);
        if !compact && !icon_actions && matches!(idx, 0 | 1 | 4) {
            let sep = kit::vsep(tree, format!("ConsoleToolbar::sep{idx}"), 16.0);
            tree.add_child(actions_row, sep);
        }
    }

    let filters_row = if stacked {
        let row = kit::row(tree, "ConsoleToolbar::filters", BAR_H, gap, [pad; 2]);
        tree.add_child(toolbar, row);
        row
    } else { actions_row };
    let search_w = search_w.min((w - filters_w - 4.0 * gap - 2.0 * pad).max(20.0));
    let wrap = tree.spawn(
        "ConsoleSearchWrap",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(search_w), height: Some(22.0), align_items: Some(Align::Center), flex_shrink: 0.0, ..Default::default() },
    );
    let search = kit::search_box(tree, "ConsoleSearchInput", &state.console_search, "Filter", state.focused_input == FocusedInput::ConsoleSearch, &state.ime_preedit);
    tree.get_mut(search).unwrap().accessible_label = Some("Filter messages, entities and script stacks (Ctrl+F)".into());
    tree.add_child(wrap, search);
    if !state.console_search.is_empty() && search_w >= 60.0 {
        let clear = kit::icon_btn(tree, state, "ConsoleClearSearchBtn", ic::X, 22.0, 14.0, false, pk::TEXT);
        tree.get_mut(clear).unwrap().accessible_label = Some("Clear Console filter (Esc)".into());
        tree.add_child(wrap, clear);
    }
    tree.add_child(filters_row, wrap);
    let spacer = kit::spacer(tree, "ConsoleToolbar::sp");
    tree.add_child(filters_row, spacer);

    for (id, glyph, color, n, on) in filters {
        let label = n.to_string();
        let bw = if icon_filters { 22.0 } else { filter_width(&label) };
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                width: Some(bw),
                height: Some(22.0),
                gap: 4.0,
                pad: Some(if icon_filters { [0.0, 0.0, 0.0, 0.0] } else if compact { [2.0, 0.0, 2.0, 0.0] } else { [6.0, 0.0, 6.0, 0.0] }),
                corner_radius: 2.0,
                border_width: if on { 1.0 } else { 0.0 },
                border_color: if on { pk::LINE } else { pk::CLEAR },
                fill_color: if on { pk::PRESSED } else if state.hovered == id { pk::HOVER } else { pk::CLEAR },
                align_items: Some(Align::Center),
                justify: icon_filters.then_some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let level = id.strip_prefix("ConsoleFilter_").unwrap_or(id);
        tree.get_mut(b).unwrap().accessible_label = Some(format!("{level} ({n})"));
        let i = kit::icon(tree, format!("{id}::ic"), glyph, 13.0, if on { color } else { pk::DIM });
        tree.add_child(b, i);
        if !icon_filters {
            let t = kit::text(tree, format!("{id}::n"), &label, 12.0, if on { pk::HI } else { pk::DIM }, FontKind::Sans, None);
            tree.add_child(b, t);
        }
        tree.add_child(filters_row, b);
    }
    bar_h += io::toolbar(tree, state, toolbar, w);
    tree.set_style(toolbar, UiStyle { height: Some(bar_h), ..tree.get(toolbar).unwrap().style });
    tree.add_child(body, toolbar);
    let l = kit::hline(tree, "ConsoleToolbar::line");
    tree.add_child(body, l);
    let mut reload_h = reload_status(tree, state, body, w);
    if let Some(lookup) = &state.console_lookup {
        let row = kit::row(tree, "ConsoleLocation", 24.0, 4.0, [6.0; 2]);
        let text = kit::text_grow(tree, "ConsoleLocation::target", lookup.label, 11.0, pk::TEXT, FontKind::Sans);
        let back = kit::text_btn(tree, state, "ConsoleBackBtn", None, "Back", false, 20.0, true, false, pk::TEXT);
        tree.get_mut(back).unwrap().accessible_label = Some("Back to previous Console view (Esc)".into());
        tree.add_child(row, text);
        tree.add_child(row, back);
        tree.add_child(body, row);
        reload_h += 24.0;
    }

    let rows = display_rows(state);

    let available = h - bar_h - reload_h - 2.0 - LOG_H;
    let show_detail = h > 140.0 && available >= 62.0;
    let detail_h = if h > 180.0 && available >= 96.0 { 96.0 } else if show_detail { 62.0 } else { 0.0 };
    let list_h = (h - bar_h - reload_h - 1.0 - detail_h - if show_detail { 1.0 } else { 0.0 }).max(24.0);
    let visible = (list_h / LOG_H).floor().max(1.0) as usize;
    state.console_page_rows.set(visible);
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
            if focused(state) { pk::SEL } else { pk::SEL_UNFOCUSED }
        } else if state.hovered == id {
            pk::HOVER
        } else if idx % 2 == 1 {
            pk::ZEBRA
        } else {
            pk::CLEAR
        };
        let r = tree.spawn(id.clone(), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            direction: FlexDir::Row, height: Some(LOG_H), gap: 8.0, pad: Some([10.0, 0.0, 10.0, 0.0]),
            corner_radius: 0.0, border_width: 0.0, fill_color: fill, align_items: Some(Align::Center), flex_shrink: 0.0, ..Default::default()
        });
        let (g, c) = level_icon(dr.entry.level);
        let ic_color = if selected && dr.entry.level != "ERR" && dr.entry.level != "WARN" { pk::WHITE } else { c };
        let i = kit::icon(tree, format!("{id}::ic_{}", record_id(state, dr.index)), g, 16.0, ic_color);
        tree.add_child(r, i);
        let text_col = tree.spawn(format!("{id}::text"), WidgetKind::Panel, UiStyle {
            direction: FlexDir::Column, flex_grow: 1.0, width: Some(0.0), height: Some(LOG_H),
            gap: 0.0, justify: Some(Align::Center), clip_children: true, ..Default::default()
        });
        let first_line = dr.entry.message.lines().next().unwrap_or_default();
        let m = tree.spawn(format!("{id}::m"), WidgetKind::Label { text: first_line.to_owned(), font_size: 12.0 }, UiStyle {
            height: Some(16.0), text_color: if selected { pk::WHITE } else { pk::HI }, text_align: TextAlign::Left,
            font: FontKind::Sans, ellipsis: true, flex_shrink: 0.0, ..Default::default()
        });
        tree.add_child(text_col, m);
        let secondary = dr.entry.message.lines().nth(1).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
            .or_else(|| dr.entry.origin.as_ref().map(source_label))
            .or_else(|| dr.entry.player_target.as_ref().map(|target| format!("Player · {target}")));
        if state.console_show_timestamp || secondary.is_some() {
            let sub_color = if selected && focused(state) { crate::theme_ext::hex(0xCFE4F8) } else if selected { pk::TEXT } else { pk::MUTED };
            let sub = tree.spawn(format!("{id}::sub"), WidgetKind::Panel, UiStyle {
                direction: FlexDir::Row, height: Some(13.0), gap: 6.0, align_items: Some(Align::Center),
                clip_children: true, flex_shrink: 0.0, ..Default::default()
            });
            if state.console_show_timestamp {
                let t = kit::text(tree, format!("{id}::t"), &dr.entry.time, 10.5, sub_color, FontKind::Mono, None);
                tree.set_style(t, UiStyle { height: Some(13.0), ..tree.get(t).unwrap().style });
                tree.add_child(sub, t);
            }
            if let Some(sec) = secondary {
                let s = tree.spawn(format!("{id}::sec"), WidgetKind::Label { text: sec, font_size: 10.5 }, UiStyle {
                    flex_grow: 1.0, width: Some(0.0), height: Some(13.0), text_color: sub_color,
                    text_align: TextAlign::Left, font: FontKind::Sans, ellipsis: true, ..Default::default()
                });
                tree.add_child(sub, s);
            }
            tree.add_child(text_col, sub);
        }
        tree.add_child(r, text_col);
        if state.console_collapse && dr.count > 1 {
            let cnt = dr.count.to_string();
            let cw = (kit::measure(&cnt, 10.5, FontKind::SansSemibold) + 10.0).max(20.0);
            let pill = tree.spawn(format!("{id}::cnt"), WidgetKind::Label { text: cnt, font_size: 10.5 }, UiStyle {
                width: Some(cw), height: Some(16.0), corner_radius: 8.0,
                fill_color: if selected && focused(state) { crate::theme_ext::hex(0x3D75A8) } else if selected { pk::POPOVER } else { pk::TOOLBAR_BTN },
                text_color: pk::WHITE, font: FontKind::SansSemibold, text_align: TextAlign::Center, flex_shrink: 0.0, ..Default::default()
            });
            tree.add_child(r, pill);
        }
        tree.add_child(list, r);
    }
    if rows.is_empty() && state.console_lookup.is_none() {
        let error = Filter::new(state).regex.err();
        let hint = error.as_ref().map_or_else(|| if state.console_logs.is_empty() { "No messages".into() } else { "No matching messages".into() }, |error| format!("Invalid regular expression · {}", error.to_string().lines().last().unwrap_or_default()));
        let t = kit::text(tree, "ConsoleList::empty", &hint, 12.5, if error.is_some() { pk::ERR } else { pk::MUTED }, FontKind::Sans, None);
        tree.set_style(t, UiStyle { pad: Some([12.0, 6.0, 0.0, 0.0]), ..tree.get(t).unwrap().style });
        tree.add_child(list, t);
    }
    tree.add_child(body, list);

    // Unity bottom selected log detail / stack trace pane
    if show_detail {
        let dl = kit::hline(tree, "ConsoleDetail::line");
        tree.set_style(dl, UiStyle { fill_color: pk::TITLE, ..tree.get(dl).unwrap().style });
        tree.add_child(body, dl);
        let det = tree.spawn(
            "ConsoleDetailPane",
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Column,
                height: Some(detail_h),
                gap: if detail_h > 62.0 { 4.0 } else { 2.0 },
                pad: Some(if detail_h > 62.0 { [12.0, 6.0, 12.0, 6.0] } else { [12.0, 2.0, 12.0, 2.0] }),
                fill_color: pk::CANVAS,
                clip_children: true,
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let sel_row = detail_row(&rows);
        if let Some(dr) = sel_row {
            let (g, c) = level_icon(dr.entry.level);
            let hrow = kit::row(tree, format!("ConsoleDetail::hdr_{}", record_id(state, dr.index)), 22.0, 4.0, [0.0; 2]);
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
                    let msg = kit::text(tree, format!("ConsoleDetail::msg{index}"), line, 11.0, pk::TEXT, FontKind::Mono, Some((w - 24.0).max(20.0)));
                    if detail_h <= 62.0 {
                        tree.set_style(msg, UiStyle { height: Some(15.0), ..tree.get(msg).unwrap().style });
                    }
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
