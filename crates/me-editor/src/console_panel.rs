//! Unity-aligned CONSOLE tab:
//! - Toolbar: `Clear`, `Collapse`, `Clear on Play`, `Error Pause`, Search filter, and independent
//!   Info / Warn / Error toggles with live counts
//! - Selectable zebra-striped rows with collapse repeat badges (`xN`)
//! - Bottom detail pane displaying full timestamp, level, and message for the selected log entry.

use crate::kit;
use crate::state::{ConsoleEntry, EditorState, FocusedInput};
use crate::theme_ext::pk;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 32.0;
const LOG_H: f32 = 24.0;
const DETAIL_H: f32 = 62.0;

pub fn level_icon(level: &str) -> (char, [f32; 4]) {
    match level {
        "ERR" => (ic::CIRCLE_X, pk::ERR),
        "WARN" => (ic::TRIANGLE_ALERT, pk::WARN),
        _ => (ic::INFO, pk::INFO),
    }
}

struct DisplayRow<'a> {
    entry: &'a ConsoleEntry,
    count: usize,
}

pub fn build_console_body(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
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

    // Unity Console toolbar
    let bar = kit::row(tree, "ConsoleToolbar", BAR_H, 5.0, [10.0, 10.0]);
    let clear = kit::text_btn(tree, state, "ConsoleClearBtn", None, "Clear", false, 22.0, true, false, pk::TEXT);
    tree.add_child(bar, clear);
    for (id, label, active) in [
        ("ConsoleCollapseBtn", "Collapse", state.console_collapse),
        ("ConsoleClearOnPlayBtn", "Clear on Play", state.console_clear_on_play),
        ("ConsoleErrorPauseBtn", "Error Pause", state.console_error_pause),
    ] {
        let b = kit::text_btn(tree, state, id, None, label, false, 22.0, true, active, if active { pk::PINK } else { pk::TEXT });
        tree.add_child(bar, b);
    }

    let wrap = tree.spawn(
        "ConsoleSearchWrap",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some((w * 0.24).clamp(110.0, 260.0)), height: Some(22.0), flex_shrink: 0.0, ..Default::default() },
    );
    let focused = state.focused_input == FocusedInput::ConsoleSearch;
    let search = kit::search_box(tree, "ConsoleSearchInput", &state.console_search, "Filter", focused, &state.ime_preedit);
    tree.add_child(wrap, search);
    tree.add_child(bar, wrap);

    let sp = kit::spacer(tree, "ConsoleToolbar::sp");
    tree.add_child(bar, sp);

    // Independent Info / Warn / Error toggle pills (Unity behaviour)
    for (id, glyph, color, n, on) in [
        ("ConsoleFilter_Info", ic::INFO, pk::INFO, n_info, state.console_show_info),
        ("ConsoleFilter_Warn", ic::TRIANGLE_ALERT, pk::WARN, n_warn, state.console_show_warn),
        ("ConsoleFilter_Err", ic::CIRCLE_X, pk::ERR, n_err, state.console_show_err),
    ] {
        let label = n.to_string();
        let bw = 30.0 + kit::measure(&label, 12.0, FontKind::Sans);
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                width: Some(bw),
                height: Some(22.0),
                gap: 4.0,
                pad: Some([6.0, 0.0, 6.0, 0.0]),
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
        tree.add_child(bar, b);
    }
    tree.add_child(body, bar);
    let l = kit::hline(tree, "ConsoleToolbar::line");
    tree.add_child(body, l);

    // Filter + optional Collapse deduplication
    let q = state.console_search.trim().to_ascii_lowercase();
    let mut rows: Vec<DisplayRow<'_>> = Vec::new();
    for e in &state.console_logs {
        let level_ok = match e.level {
            "ERR" => state.console_show_err,
            "WARN" => state.console_show_warn,
            _ => state.console_show_info,
        };
        if !level_ok || (!q.is_empty() && !e.message.to_ascii_lowercase().contains(&q)) {
            continue;
        }
        if state.console_collapse
            && let Some(existing) = rows.iter_mut().find(|r| r.entry.level == e.level && r.entry.message == e.message)
        {
            existing.count += 1;
            existing.entry = e;
            continue;
        }
        rows.push(DisplayRow { entry: e, count: 1 });
    }

    let show_detail = h > 140.0;
    let det_h = if show_detail { DETAIL_H + 1.0 } else { 0.0 };
    let list_h = (h - BAR_H - 1.0 - det_h).max(24.0);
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
        let selected = state.console_selected == Some(idx);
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
                height: Some(DETAIL_H),
                gap: 4.0,
                pad: Some([12.0, 6.0, 12.0, 6.0]),
                fill_color: pk::TITLE,
                clip_children: true,
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let sel_row = state
            .console_selected
            .and_then(|i| rows.get(i))
            .or_else(|| rows.last());
        if let Some(dr) = sel_row {
            let (g, c) = level_icon(dr.entry.level);
            let hrow = kit::row(tree, "ConsoleDetail::hdr", 18.0, 6.0, [0.0, 0.0]);
            let hi = kit::icon(tree, "ConsoleDetail::ic", g, 12.5, c);
            let ht = kit::text(tree, "ConsoleDetail::meta", &format!("[{}] {}", dr.entry.time, dr.entry.level), 11.0, pk::MUTED, FontKind::Mono, None);
            tree.add_child(hrow, hi);
            tree.add_child(hrow, ht);
            tree.add_child(det, hrow);
            let msg = tree.spawn(
                "ConsoleDetail::msg",
                WidgetKind::Label { text: dr.entry.message.clone(), font_size: 12.0 },
                UiStyle { height: Some(28.0), text_color: pk::HI, text_align: TextAlign::Left, font: FontKind::Mono, ..Default::default() },
            );
            tree.add_child(det, msg);
        } else {
            let empty = kit::text(tree, "ConsoleDetail::empty", "Select a console message to inspect details", 11.5, pk::MUTED, FontKind::Sans, None);
            tree.add_child(det, empty);
        }
        tree.add_child(body, det);
    }
    body
}
