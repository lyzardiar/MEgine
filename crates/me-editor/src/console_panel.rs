//! CONSOLE tab body: `Clear`, scoped search, Info / Warn / Error toggles with live counts,
//! zebra-striped rows (level icon, monospace timestamp, message). Sticks to the newest entry
//! unless the user scrolls up (`console_scroll` = rows from the bottom).

use crate::kit;
use crate::state::{ConsoleFilter, EditorState, FocusedInput};
use crate::theme_ext::pk;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 32.0;
const LOG_H: f32 = 24.0;

pub fn level_icon(level: &str) -> (char, [f32; 4]) {
    match level {
        "ERR" => (ic::CIRCLE_X, pk::ERR),
        "WARN" => (ic::TRIANGLE_ALERT, pk::WARN),
        _ => (ic::INFO, pk::INFO),
    }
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

    let bar = kit::row(tree, "ConsoleToolbar", BAR_H, 6.0, [12.0, 10.0]);
    let clear = kit::text_btn(tree, state, "ConsoleClearBtn", None, "Clear", false, 24.0, true, false, pk::TEXT);
    tree.add_child(bar, clear);
    let wrap = tree.spawn(
        "ConsoleSearchWrap",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some((w * 0.35).clamp(160.0, 420.0)), height: Some(24.0), flex_shrink: 0.0, ..Default::default() },
    );
    let focused = state.focused_input == FocusedInput::ConsoleSearch;
    let search = kit::search_box(tree, "ConsoleSearchInput", &state.console_search, "Filter", focused, &state.ime_preedit);
    tree.add_child(wrap, search);
    tree.add_child(bar, wrap);
    let sp = kit::spacer(tree, "ConsoleToolbar::sp");
    tree.add_child(bar, sp);
    for (id, glyph, color, n, filter) in [
        ("ConsoleFilter_Info", ic::INFO, pk::INFO, n_info, ConsoleFilter::Info),
        ("ConsoleFilter_Warn", ic::TRIANGLE_ALERT, pk::WARN, n_warn, ConsoleFilter::Warn),
        ("ConsoleFilter_Err", ic::CIRCLE_X, pk::ERR, n_err, ConsoleFilter::Error),
    ] {
        let on = state.console_filter == ConsoleFilter::All || state.console_filter == filter;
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
                fill_color: if state.console_filter == filter { pk::PRESSED } else if state.hovered == id { pk::HOVER } else { pk::CLEAR },
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let i = kit::icon(tree, format!("{id}::ic"), glyph, 13.0, if on { color } else { pk::DIM });
        tree.add_child(b, i);
        let t = kit::text(tree, format!("{id}::n"), &label, 12.0, if on { pk::TEXT } else { pk::DIM }, FontKind::Sans, None);
        tree.add_child(b, t);
        tree.add_child(bar, b);
    }
    tree.add_child(body, bar);
    let l = kit::hline(tree, "ConsoleToolbar::line");
    tree.add_child(body, l);

    let q = state.console_search.trim().to_ascii_lowercase();
    let rows: Vec<_> = state
        .console_logs
        .iter()
        .filter(|e| match state.console_filter {
            ConsoleFilter::All => true,
            ConsoleFilter::Info => e.level != "WARN" && e.level != "ERR",
            ConsoleFilter::Warn => e.level == "WARN",
            ConsoleFilter::Error => e.level == "ERR",
        })
        .filter(|e| q.is_empty() || e.message.to_ascii_lowercase().contains(&q))
        .collect();
    let list_h = (h - BAR_H - 1.0).max(0.0);
    let visible = (list_h / LOG_H).floor().max(1.0) as usize;
    let from_bottom = (state.console_scroll.max(0.0) as usize).min(rows.len().saturating_sub(visible));
    let end = rows.len() - from_bottom;
    let start = end.saturating_sub(visible);
    let list = kit::grow_col(tree, "ConsoleList", pk::CLEAR);
    for (k, e) in rows[start..end].iter().enumerate() {
        let idx = start + k;
        let r = tree.spawn(
            format!("ConsoleRow_{idx}"),
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Row,
                height: Some(LOG_H),
                gap: 8.0,
                pad: Some([12.0, 0.0, 12.0, 0.0]),
                corner_radius: 0.0,
                fill_color: if idx % 2 == 1 { pk::ZEBRA } else { pk::CLEAR },
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let (g, c) = level_icon(e.level);
        let i = kit::icon(tree, format!("ConsoleRow_{idx}::ic"), g, 13.0, c);
        tree.add_child(r, i);
        let t = kit::text(tree, format!("ConsoleRow_{idx}::t"), &e.time, 11.5, pk::MUTED, FontKind::Mono, None);
        tree.add_child(r, t);
        let m = kit::text_grow(tree, format!("ConsoleRow_{idx}::m"), &e.message, 12.5, pk::TEXT, FontKind::Sans);
        tree.add_child(r, m);
        tree.add_child(list, r);
    }
    if rows.is_empty() {
        let t = kit::text(tree, "ConsoleList::empty", "No messages", 12.5, pk::MUTED, FontKind::Sans, None);
        tree.set_style(t, UiStyle { pad: Some([12.0, 0.0, 0.0, 0.0]), ..tree.get(t).unwrap().style });
        tree.add_child(list, t);
    }
    tree.add_child(body, list);
    body
}
