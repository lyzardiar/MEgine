//! Bottom Center Dock (`Console` with Clear/Search/Filter pills | `Profiler` | `Undo History`).

use crate::state::{BottomTab, ConsoleFilter, EditorState, FocusedInput};
use crate::viewport_tabs::top_accent_tab;
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::ExtractedScene;
use me_scene::TransactionLog;
use me_ui::{FlexDir, Theme, UiNodeId, UiStyle, UiTree, WidgetKind};

const HDR_BG: [f32; 4] = [0.058, 0.064, 0.084, 1.0];
const INPUT_BG: [f32; 4] = [0.045, 0.050, 0.068, 1.0];

pub fn build_bottom_console_panel(
    tree: &mut UiTree,
    theme: &Theme,
    app: &mut App,
    state: &EditorState,
    w: f32,
    h: f32,
) -> UiNodeId {
    let panel = tree.spawn(
        "BottomDockPanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            fill_color: theme.bg_panel,
            clip_children: true,
            ..Default::default()
        },
    );

    let tabs = tree.spawn(
        "BottomTabBar",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(w), height: Some(28.0), gap: 1.0, fill_color: HDR_BG, ..Default::default() },
    );
    for (id, lbl, tab, tw) in [
        ("Tab_Console", "Console", BottomTab::Console, 82.0),
        ("Tab_Profiler", "Profiler", BottomTab::Profiler, 76.0),
        ("Tab_History", "Undo History", BottomTab::History, 98.0),
    ] {
        let t = top_accent_tab(tree, id, lbl, tw, 28.0, state.bottom_tab == tab, theme);
        tree.add_child(tabs, t);
    }
    tree.add_child(panel, tabs);

    let body_h = (h - 28.0).max(60.0);
    let body = tree.spawn(
        "BottomDockBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(body_h),
            padding: 6.0,
            gap: 4.0,
            clip_children: true,
            ..Default::default()
        },
    );
    let iw = (w - 12.0).max(200.0);

    match state.bottom_tab {
        BottomTab::Console => build_console_body(tree, theme, state, body, iw, body_h - 12.0),
        BottomTab::Profiler => build_profiler_body(tree, app, state, body, iw),
        BottomTab::History => build_history_body(tree, theme, app, body, iw),
    }
    tree.add_child(panel, body);
    panel
}

fn build_console_body(tree: &mut UiTree, theme: &Theme, state: &EditorState, parent: UiNodeId, iw: f32, avail_h: f32) {
    let (mut n_info, mut n_warn, mut n_err) = (0usize, 0usize, 0usize);
    for e in &state.console_logs {
        match e.level {
            "ERR" => n_err += 1,
            "WARN" => n_warn += 1,
            _ => n_info += 1,
        }
    }

    let bar = tree.spawn(
        "ConsoleToolBar",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(iw), height: Some(24.0), gap: 5.0, ..Default::default() },
    );
    let clear_btn = small_pill(tree, "ConsoleClearBtn", "Clear", 48.0, false, theme);
    let focused = state.focused_input == FocusedInput::ConsoleSearch;
    let search_w = (iw - 258.0).max(110.0);
    let search = tree.spawn(
        "ConsoleSearchInput",
        WidgetKind::TextInput {
            value: state.console_search.clone(),
            placeholder: "Search Console...".into(),
            focused,
            ime_preedit: if focused { state.ime_preedit.clone() } else { String::new() },
        },
        UiStyle {
            width: Some(search_w),
            height: Some(22.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: INPUT_BG,
            border_color: if focused { theme.accent } else { theme.border },
            text_color: theme.text_primary,
            ..Default::default()
        },
    );
    let f_all = small_pill(tree, "ConsoleFilter_All", "All", 36.0, state.console_filter == ConsoleFilter::All, theme);
    let f_warn = filter_count_pill(tree, "ConsoleFilter_Warn", &format!("W {n_warn}"), [0.95, 0.78, 0.30, 1.0], state.console_filter == ConsoleFilter::Warn, theme);
    let f_err = filter_count_pill(tree, "ConsoleFilter_Err", &format!("E {n_err}"), [0.95, 0.38, 0.40, 1.0], state.console_filter == ConsoleFilter::Error, theme);
    let f_info = filter_count_pill(tree, "ConsoleFilter_Info", &format!("i {n_info}"), [0.38, 0.68, 0.98, 1.0], state.console_filter == ConsoleFilter::Info, theme);
    for c in [clear_btn, search, f_all, f_warn, f_err, f_info] {
        tree.add_child(bar, c);
    }
    tree.add_child(parent, bar);

    let q = state.console_search.trim().to_ascii_lowercase();
    let max_rows = (((avail_h - 28.0) / 19.0).floor() as usize).clamp(3, 10);
    let filtered: Vec<_> = state
        .console_logs
        .iter()
        .filter(|e| {
            let lvl_ok = match state.console_filter {
                ConsoleFilter::All => true,
                ConsoleFilter::Info => e.level != "WARN" && e.level != "ERR",
                ConsoleFilter::Warn => e.level == "WARN",
                ConsoleFilter::Error => e.level == "ERR",
            };
            lvl_ok && (q.is_empty() || e.message.to_ascii_lowercase().contains(&q))
        })
        .collect();

    for (i, entry) in filtered.iter().rev().take(max_rows).rev().enumerate() {
        let (badge_col, txt_col) = match entry.level {
            "ERR" => ([0.95, 0.38, 0.40, 1.0], [0.96, 0.64, 0.64, 1.0]),
            "WARN" => ([0.95, 0.78, 0.30, 1.0], [0.96, 0.86, 0.56, 1.0]),
            _ => ([0.34, 0.64, 0.96, 1.0], [0.82, 0.85, 0.90, 1.0]),
        };
        let row = tree.spawn(
            format!("ConsoleRow_{i}"),
            WidgetKind::Panel,
            UiStyle { direction: FlexDir::Row, width: Some(iw), height: Some(18.0), ..Default::default() },
        );
        let dot = tree.spawn(
            format!("ConsoleDot_{i}"),
            WidgetKind::Panel,
            UiStyle { width: Some(6.0), height: Some(6.0), corner_radius: 3.0, fill_color: badge_col, absolute_pos: Some([4.0, 6.0]), ..Default::default() },
        );
        let lbl = tree.spawn(
            format!("ConsoleLog_{i}"),
            WidgetKind::Label { text: format!("     [{}]   {}", entry.time, entry.message), font_size: 11.5 },
            UiStyle { width: Some(iw), height: Some(18.0), text_color: txt_col, ..Default::default() },
        );
        tree.add_child(row, dot);
        tree.add_child(row, lbl);
        tree.add_child(parent, row);
    }
}

fn build_profiler_body(tree: &mut UiTree, app: &mut App, state: &EditorState, parent: UiNodeId, iw: f32) {
    let draws = app.world.resource::<ExtractedScene>().draws.len();
    let entities = app.world.query_filtered::<Entity, me_ecs::With<LocalTransform>>().iter(&app.world).count();
    let stats = tree.spawn(
        "ProfStats",
        WidgetKind::Label {
            text: format!("Display: {:.0} FPS  |  CPU Render: {:.2} ms  |  Entities: {entities}  |  Draws: {draws}", state.fps_ewma, state.render_cpu_ms),
            font_size: 11.5,
        },
        UiStyle { width: Some(iw), height: Some(20.0), text_color: [0.55, 0.84, 0.98, 1.0], ..Default::default() },
    );
    tree.add_child(parent, stats);

    let chart = tree.spawn(
        "ProfSparkline",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(iw), height: Some(82.0), gap: 2.0, padding: 4.0, corner_radius: 4.0, fill_color: INPUT_BG, ..Default::default() },
    );
    let bw = ((iw - 88.0) / 40.0).max(4.0);
    for (i, &ms) in state.frame_ms_history.iter().enumerate() {
        let h = ((ms / 16.6).clamp(0.08, 1.0)) * 72.0;
        let col = if ms <= 4.0 { [0.20, 0.82, 0.50, 1.0] } else if ms <= 12.0 { [0.94, 0.72, 0.24, 1.0] } else { [0.94, 0.30, 0.32, 1.0] };
        let bar = tree.spawn(format!("ProfBar_{i}"), WidgetKind::Panel, UiStyle { width: Some(bw), height: Some(h), corner_radius: 2.0, fill_color: col, ..Default::default() });
        tree.add_child(chart, bar);
    }
    tree.add_child(parent, chart);
}

fn build_history_body(tree: &mut UiTree, theme: &Theme, app: &App, parent: UiNodeId, iw: f32) {
    let (undo_len, redo_len) = app
        .world
        .get_resource::<TransactionLog>()
        .map(|l| (l.undo_len(), l.redo_len()))
        .unwrap_or((0, 0));
    let info = tree.spawn(
        "HistSummary",
        WidgetKind::Label {
            text: format!("Unified TransactionLog (Editor + AI Agent): {undo_len} undoable tx · {redo_len} redoable tx"),
            font_size: 12.0,
        },
        UiStyle { width: Some(iw), height: Some(24.0), text_color: theme.text_primary, ..Default::default() },
    );
    tree.add_child(parent, info);
}

fn small_pill(tree: &mut UiTree, id: &str, label: &str, w: f32, active: bool, theme: &Theme) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(w),
            height: Some(22.0),
            corner_radius: 3.0,
            border_width: if active { 0.0 } else { 1.0 },
            fill_color: if active { theme.accent } else { theme.bg_surface },
            border_color: theme.border,
            text_color: if active { [1.0, 1.0, 1.0, 1.0] } else { theme.text_primary },
            ..Default::default()
        },
    )
}

fn filter_count_pill(tree: &mut UiTree, id: &str, label: &str, col: [f32; 4], active: bool, theme: &Theme) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(46.0),
            height: Some(22.0),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: if active { theme.bg_surface } else { [0.0; 4] },
            border_color: if active { col } else { theme.border },
            text_color: col,
            ..Default::default()
        },
    )
}
