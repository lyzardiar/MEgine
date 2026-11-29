//! Unity × PinK workspace shell:
//! - 40px title bar: logo + Unity menu bar (`File Edit Assets GameObject Component Window Help`),
//!   centered Unity `Play | Pause | Step` transport + scene title (`*` dirty marker),
//!   Layout preset picker (`Default / 2 by 3 / Tall / Wide`), and window controls
//! - 44px activity bar + Unity layout engine (`Default`, `Wide`, `Tall`, `2 by 3`)
//! - 24px status bar (errors / warnings / status / Play badge / FPS / GPU backend)
//! - Popover menus anchored to the trigger's laid-out rect (second layout pass).

use crate::agent_panel::build_chat_panel;
use crate::inspector_panel::build_right_panel;
use crate::kit;
use crate::menus::attach_active_popover;
use crate::modal_windows::attach_active_modal;
use crate::panels::build_sidebar;
use crate::project_panel::build_bottom_panel;
use crate::state::{ActiveModal, BottomTab, EditorLayout, EditorState, OpenMenu, RightTab};
use crate::theme_ext::pk;
use crate::viewport_tabs::{build_editor_column, build_viewport_only};
use me_app::App;
use me_render::ExtractedScene;
use me_ui::icons::lucide as ic;
use me_ui::{Align, DockWorkspace, FlexDir, FontKind, TextAlign, Theme, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub const TITLE_H: f32 = 40.0;
pub const STATUS_H: f32 = 24.0;
pub const ACT_W: f32 = 44.0;
pub const SPLIT: f32 = 3.0;

pub fn build_editor_ui_tree(
    _dock: &DockWorkspace,
    _theme: &Theme,
    app: &mut App,
    state: &EditorState,
    width: f32,
    height: f32,
) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn(
        "EditorRoot",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(width),
            height: Some(height),
            gap: 0.0,
            corner_radius: 0.0,
            fill_color: pk::TITLE,
            ..Default::default()
        },
    );

    let title = build_title_bar(&mut tree, state, width);
    tree.add_child(root, title);

    let body_h = (height - TITLE_H - STATUS_H).max(200.0);
    let body = tree.spawn(
        "DockBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(width), height: Some(body_h), gap: 0.0, corner_radius: 0.0, ..Default::default() },
    );

    let act = build_activity_bar(&mut tree, state, body_h);
    tree.add_child(body, act);

    let work_w = (width - ACT_W).max(320.0);
    match state.layout {
        EditorLayout::Wide => build_wide_layout(&mut tree, body, app, state, work_w, body_h),
        EditorLayout::Tall => build_tall_layout(&mut tree, body, app, state, work_w, body_h),
        EditorLayout::TwoByThree => build_two_by_three_layout(&mut tree, body, app, state, work_w, body_h),
        EditorLayout::Default => build_default_layout(&mut tree, body, app, state, work_w, body_h),
    }
    tree.add_child(root, body);

    let status = build_status_bar(&mut tree, state, width);
    tree.add_child(root, status);
    if state.active_modal != ActiveModal::None {
        attach_active_modal(&mut tree, root, app, state, width, height);
    }

    tree.set_root(root);
    tree.compute_layout(width, height);

    crate::insp_widgets::finalize_sliders(&mut tree);
    if let (Some(c), Some(b)) = (find_rect(&tree, "InspectorContent"), find_rect(&tree, "InspectorBody")) {
        crate::panels::set_scroll_max(state, 3, c.height - b.height + 16.0);
    }
    if state.open_menu != OpenMenu::None {
        attach_active_popover(&mut tree, root, app, state, width, height);
    }
    tree.compute_layout(width, height);
    tree
}

fn spawn_right(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    if state.right_tab == RightTab::Chat {
        build_right_panel(tree, app, state, w, h, Some(build_chat_panel))
    } else {
        build_right_panel(tree, app, state, w, h, None)
    }
}

/// Unity `Default`: Left Hierarchy | Center (Scene/Game + Bottom Project/Console) | Right Inspector.
fn build_default_layout(tree: &mut UiTree, body: UiNodeId, app: &mut App, state: &EditorState, work_w: f32, body_h: f32) {
    let left_w = if state.show_sidebar { state.left_w.clamp(200.0, 520.0) } else { 0.0 };
    let right_w = if state.show_right { state.insp_w.clamp(260.0, 560.0) } else { 0.0 };
    let splits = (state.show_sidebar as u8 + state.show_right as u8) as f32 * SPLIT;
    let center_w = (work_w - left_w - right_w - splits).max(320.0);

    if state.show_sidebar {
        let side = build_sidebar(tree, app, state, left_w, body_h);
        tree.add_child(body, side);
        let sp = v_splitter(tree, "Splitter_Left", body_h);
        tree.add_child(body, sp);
    }

    let center = build_editor_column(tree, app, state, center_w, body_h);
    tree.add_child(body, center);

    if state.show_right {
        let sp = v_splitter(tree, "Splitter_Insp", body_h);
        tree.add_child(body, sp);
        let right = spawn_right(tree, app, state, right_w, body_h);
        tree.add_child(body, right);
    }
}

/// Unity `Wide`: Top row (Hierarchy | Scene/Game | Inspector) + Full-width Bottom (Project/Console).
fn build_wide_layout(tree: &mut UiTree, body: UiNodeId, app: &mut App, state: &EditorState, work_w: f32, body_h: f32) {
    let col = tree.spawn(
        "WideRootCol",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(work_w), height: Some(body_h), gap: 0.0, corner_radius: 0.0, ..Default::default() },
    );
    let bottom_h = if state.show_bottom { state.bottom_h.clamp(120.0, (body_h - 220.0).max(120.0)) } else { 0.0 };
    let top_h = (body_h - bottom_h - if state.show_bottom { SPLIT } else { 0.0 }).max(180.0);
    let top = tree.spawn(
        "WideTopRow",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(work_w), height: Some(top_h), gap: 0.0, corner_radius: 0.0, ..Default::default() },
    );
    let left_w = if state.show_sidebar { state.left_w.clamp(200.0, 480.0) } else { 0.0 };
    let right_w = if state.show_right { state.insp_w.clamp(260.0, 520.0) } else { 0.0 };
    let splits = (state.show_sidebar as u8 + state.show_right as u8) as f32 * SPLIT;
    let vp_w = (work_w - left_w - right_w - splits).max(320.0);

    if state.show_sidebar {
        let side = build_sidebar(tree, app, state, left_w, top_h);
        tree.add_child(top, side);
        let sp = v_splitter(tree, "Splitter_Left", top_h);
        tree.add_child(top, sp);
    }
    let scene_ref = app.world.resource::<ExtractedScene>();
    let vp = build_viewport_only(tree, scene_ref, state, vp_w, top_h);
    tree.add_child(top, vp);
    if state.show_right {
        let sp = v_splitter(tree, "Splitter_Insp", top_h);
        tree.add_child(top, sp);
        let right = spawn_right(tree, app, state, right_w, top_h);
        tree.add_child(top, right);
    }
    tree.add_child(col, top);

    if state.show_bottom {
        let sp = h_splitter(tree, "Splitter_Bottom", pk::EDITOR);
        tree.add_child(col, sp);
        let bottom = build_bottom_panel(tree, app, state, work_w, bottom_h);
        tree.add_child(col, bottom);
    }
    tree.add_child(body, col);
}

/// Unity `Tall`: Left full-height Viewport | Middle Hierarchy + Project/Console | Right Inspector.
fn build_tall_layout(tree: &mut UiTree, body: UiNodeId, app: &mut App, state: &EditorState, work_w: f32, body_h: f32) {
    let mid_w = if state.show_sidebar { state.left_w.clamp(220.0, 460.0) } else { 0.0 };
    let right_w = if state.show_right { state.insp_w.clamp(260.0, 520.0) } else { 0.0 };
    let splits = (state.show_sidebar as u8 + state.show_right as u8) as f32 * SPLIT;
    let vp_w = (work_w - mid_w - right_w - splits).max(320.0);

    let scene_ref = app.world.resource::<ExtractedScene>();
    let vp = build_viewport_only(tree, scene_ref, state, vp_w, body_h);
    tree.add_child(body, vp);

    if state.show_sidebar {
        let sp = v_splitter(tree, "Splitter_Left", body_h);
        tree.add_child(body, sp);
        let mid = build_sidebar(tree, app, state, mid_w, body_h);
        tree.add_child(body, mid);
    }
    if state.show_right {
        let sp = v_splitter(tree, "Splitter_Insp", body_h);
        tree.add_child(body, sp);
        let right = spawn_right(tree, app, state, right_w, body_h);
        tree.add_child(body, right);
    }
}

/// Unity `2 by 3`: Left Viewport+Bottom | Middle Hierarchy+Assets | Right Inspector.
fn build_two_by_three_layout(tree: &mut UiTree, body: UiNodeId, app: &mut App, state: &EditorState, work_w: f32, body_h: f32) {
    let mid_w = if state.show_sidebar { state.left_w.clamp(220.0, 440.0) } else { 0.0 };
    let right_w = if state.show_right { state.insp_w.clamp(260.0, 520.0) } else { 0.0 };
    let splits = (state.show_sidebar as u8 + state.show_right as u8) as f32 * SPLIT;
    let vp_w = (work_w - mid_w - right_w - splits).max(320.0);

    let left_col = build_editor_column(tree, app, state, vp_w, body_h);
    tree.add_child(body, left_col);

    if state.show_sidebar {
        let sp = v_splitter(tree, "Splitter_Left", body_h);
        tree.add_child(body, sp);
        let mid = build_sidebar(tree, app, state, mid_w, body_h);
        tree.add_child(body, mid);
    }
    if state.show_right {
        let sp = v_splitter(tree, "Splitter_Insp", body_h);
        tree.add_child(body, sp);
        let right = spawn_right(tree, app, state, right_w, body_h);
        tree.add_child(body, right);
    }
}

pub fn find_rect(tree: &UiTree, name: &str) -> Option<UiRect> {
    tree.iter().find(|(_, n)| n.name == name).map(|(_, n)| n.computed_rect)
}

fn v_splitter(tree: &mut UiTree, id: &str, h: f32) -> UiNodeId {
    let s = tree.spawn(
        id,
        WidgetKind::Panel,
        UiStyle { width: Some(SPLIT), height: Some(h), fill_color: pk::TITLE, corner_radius: 0.0, flex_shrink: 0.0, align_items: Some(Align::Center), ..Default::default() },
    );
    let line = tree.spawn(
        format!("{id}::line"),
        WidgetKind::Panel,
        UiStyle { width: Some(1.0), height: Some(h), fill_color: pk::LINE, corner_radius: 0.0, ..Default::default() },
    );
    tree.add_child(s, line);
    s
}

pub fn h_splitter(tree: &mut UiTree, id: &str, fill: [f32; 4]) -> UiNodeId {
    let s = tree.spawn(
        id,
        WidgetKind::Panel,
        UiStyle { height: Some(SPLIT), fill_color: fill, corner_radius: 0.0, flex_shrink: 0.0, justify: Some(Align::Center), ..Default::default() },
    );
    let line = tree.spawn(
        format!("{id}::line"),
        WidgetKind::Panel,
        UiStyle { height: Some(1.0), fill_color: pk::LINE, corner_radius: 0.0, ..Default::default() },
    );
    tree.add_child(s, line);
    s
}

fn build_title_bar(tree: &mut UiTree, state: &EditorState, w: f32) -> UiNodeId {
    let bg = if state.is_playing { pk::TITLE_PLAY } else { pk::TITLE };
    let bar = tree.spawn(
        "TitleBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(TITLE_H),
            gap: 1.0,
            pad: Some([10.0, 0.0, 0.0, 0.0]),
            corner_radius: 0.0,
            fill_color: bg,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let logo = tree.spawn(
        "BrandLogo",
        WidgetKind::Button { label: "M".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(20.0),
            height: Some(20.0),
            corner_radius: 5.0,
            fill_color: pk::PINK,
            text_color: pk::WHITE,
            font: FontKind::SansSemibold,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    tree.add_child(bar, logo);
    let gap = kit::fixed(tree, "BrandGap", 6.0, 1.0);
    tree.add_child(bar, gap);

    // Full Unity menu bar: File | Edit | Assets | GameObject | Component | Window | Help
    for (id, label, menu) in [
        ("Menu_File", "File", OpenMenu::File),
        ("Menu_Edit", "Edit", OpenMenu::Edit),
        ("Menu_Assets", "Assets", OpenMenu::Assets),
        ("Menu_GameObject", "GameObject", OpenMenu::GameObject),
        ("Menu_Component", "Component", OpenMenu::Component),
        ("Menu_Window", "Window", OpenMenu::Window),
        ("Menu_Help", "Help", OpenMenu::Help),
    ] {
        let b = kit::text_btn(tree, state, id, None, label, false, 26.0, false, state.open_menu == menu, pk::TEXT);
        tree.add_child(bar, b);
    }

    let drag = tree.spawn("TitleDragArea", WidgetKind::Panel, UiStyle { flex_grow: 1.0, height: Some(TITLE_H), ..Default::default() });
    tree.add_child(bar, drag);

    // Centered Unity Play | Pause | Step transport + scene title capsule
    let scene = state.active_scene_name.trim_end_matches(".ron").trim_end_matches(".mscene");
    let dirty = if state.scene_dirty { "*" } else { "" };
    let title_w = 240.0f32;
    let transport_w = 90.0f32;
    let group_w = title_w + 10.0 + transport_w;
    let group_x = ((w - group_w) * 0.5).max(460.0).min((w - group_w - 245.0).max(460.0));
    let group = tree.spawn(
        "TitleCenterGroup",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(group_w),
            height: Some(26.0),
            gap: 10.0,
            absolute_pos: Some([group_x, 7.0]),
            align_items: Some(Align::Center),
            ..Default::default()
        },
    );
    let title = tree.spawn(
        "TitleDragArea",
        WidgetKind::Label { text: format!("{scene}{dirty} — MEngine"), font_size: 12.0 },
        UiStyle {
            width: Some(title_w),
            height: Some(26.0),
            corner_radius: 6.0,
            border_width: 1.0,
            fill_color: pk::TITLE_BOX,
            border_color: if state.is_playing { pk::SEL_BORDER } else { pk::INPUT_BORDER },
            text_color: pk::TEXT,
            text_align: TextAlign::Center,
            ellipsis: true,
            ..Default::default()
        },
    );
    tree.add_child(group, title);

    // Unity Play / Pause / Step segmented pill
    let pill = tree.spawn(
        "PlayTransportPill",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(transport_w),
            height: Some(26.0),
            gap: 2.0,
            pad: Some([3.0, 0.0, 3.0, 0.0]),
            corner_radius: 6.0,
            border_width: 1.0,
            fill_color: pk::TITLE_BOX,
            border_color: if state.is_playing { pk::PINK } else { pk::INPUT_BORDER },
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            ..Default::default()
        },
    );
    let play = kit::icon_btn(
        tree,
        state,
        "PlayButton",
        if state.is_playing { ic::SQUARE } else { ic::PLAY },
        26.0,
        13.0,
        state.is_playing,
        if state.is_playing { pk::PINK } else { pk::TEXT },
    );
    tree.set_style(play, UiStyle { height: Some(22.0), ..tree.get(play).unwrap().style });
    tree.add_child(pill, play);
    let pause = kit::icon_btn(
        tree,
        state,
        "PauseButton",
        ic::PAUSE,
        26.0,
        13.0,
        state.is_paused,
        if state.is_paused { pk::PINK } else { pk::TEXT },
    );
    tree.set_style(pause, UiStyle { height: Some(22.0), ..tree.get(pause).unwrap().style });
    tree.add_child(pill, pause);
    let step = kit::icon_btn(
        tree,
        state,
        "StepButton",
        ic::ARROW_RIGHT,
        26.0,
        13.0,
        false,
        if state.is_playing { pk::HI } else { pk::TEXT },
    );
    tree.set_style(step, UiStyle { height: Some(22.0), ..tree.get(step).unwrap().style });
    tree.add_child(pill, step);
    tree.add_child(group, pill);
    tree.add_child(bar, group);

    // Right side: Unity Layout preset dropdown + window chrome
    let layout_btn = kit::text_btn(
        tree,
        state,
        "LayoutMenuBtn",
        Some(ic::COLUMNS_2),
        state.layout.label(),
        true,
        24.0,
        true,
        state.open_menu == OpenMenu::Layout,
        pk::TEXT,
    );
    tree.add_child(bar, layout_btn);
    let rgap = kit::fixed(tree, "TitleRightGap", 8.0, 1.0);
    tree.add_child(bar, rgap);

    for (id, glyph) in [("WinMinBtn", ic::MINUS), ("WinMaxBtn", ic::SQUARE), ("WinCloseBtn", ic::X)] {
        let hov = state.hovered == id;
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                width: Some(46.0),
                height: Some(TITLE_H),
                corner_radius: 0.0,
                fill_color: if hov { if id == "WinCloseBtn" { pk::CLOSE_HOVER } else { pk::HOVER } } else { pk::CLEAR },
                align_items: Some(Align::Center),
                justify: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let i = kit::icon(tree, format!("{id}::ic"), glyph, if glyph == ic::SQUARE { 12.0 } else { 15.0 }, pk::TEXT);
        tree.add_child(b, i);
        tree.add_child(bar, b);
    }
    let line = tree.spawn(
        "TitleBar::line",
        WidgetKind::Panel,
        UiStyle {
            width: Some(w),
            height: Some(1.0),
            fill_color: if state.is_playing { pk::PINK } else { pk::LINE },
            corner_radius: 0.0,
            absolute_pos: Some([0.0, TITLE_H - 1.0]),
            ..Default::default()
        },
    );
    tree.add_child(bar, line);
    bar
}

fn build_activity_bar(tree: &mut UiTree, state: &EditorState, h: f32) -> UiNodeId {
    let bar = tree.spawn(
        "ActivityBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(ACT_W),
            height: Some(h),
            gap: 2.0,
            pad: Some([0.0, 4.0, 0.0, 0.0]),
            corner_radius: 0.0,
            fill_color: pk::TITLE,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    for (id, glyph, active) in [
        ("Act_Sidebar", ic::LIST, state.show_sidebar),
        ("Act_Project", ic::FILES, state.show_bottom && state.bottom_tab == BottomTab::Project),
        ("Act_Console", ic::TERMINAL, state.show_bottom && state.bottom_tab == BottomTab::Console),
        ("Act_Profiler", ic::ACTIVITY, state.show_bottom && state.bottom_tab == BottomTab::Profiler),
        ("Act_Lighting", ic::SUN, state.show_right && state.right_tab == RightTab::Lighting),
        ("Act_Chat", ic::SPARKLES, state.show_right && state.right_tab == RightTab::Chat),
    ] {
        let hov = state.hovered == id;
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                width: Some(ACT_W),
                height: Some(42.0),
                corner_radius: 0.0,
                align_items: Some(Align::Center),
                justify: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let color = if active { pk::PINK } else if hov { pk::HI } else { pk::ACTIVITY_ICON };
        let i = kit::icon(tree, format!("{id}::ic"), glyph, 19.0, color);
        tree.add_child(b, i);
        if active {
            let stripe = tree.spawn(
                format!("{id}::bar"),
                WidgetKind::Panel,
                UiStyle { width: Some(2.0), height: Some(22.0), fill_color: pk::PINK, corner_radius: 0.0, absolute_pos: Some([0.0, 10.0]), ..Default::default() },
            );
            tree.add_child(b, stripe);
        }
        tree.add_child(bar, b);
    }
    let line = tree.spawn(
        "ActivityBar::line",
        WidgetKind::Panel,
        UiStyle { width: Some(1.0), height: Some(h), fill_color: pk::LINE, corner_radius: 0.0, absolute_pos: Some([ACT_W - 1.0, 0.0]), ..Default::default() },
    );
    tree.add_child(bar, line);
    bar
}

fn build_status_bar(tree: &mut UiTree, state: &EditorState, w: f32) -> UiNodeId {
    let bar = tree.spawn(
        "StatusBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(STATUS_H),
            gap: 6.0,
            pad: Some([10.0, 0.0, 12.0, 0.0]),
            corner_radius: 0.0,
            fill_color: if state.is_playing { pk::TITLE_PLAY } else { pk::TITLE },
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let line = tree.spawn(
        "StatusBar::line",
        WidgetKind::Panel,
        UiStyle { width: Some(w), height: Some(1.0), fill_color: pk::LINE, corner_radius: 0.0, absolute_pos: Some([0.0, 0.0]), ..Default::default() },
    );
    tree.add_child(bar, line);

    let (mut n_warn, mut n_err) = (0usize, 0usize);
    for e in &state.console_logs {
        match e.level {
            "ERR" => n_err += 1,
            "WARN" => n_warn += 1,
            _ => {}
        }
    }
    let probs = tree.spawn(
        "StatusProblemsBtn",
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            width: Some(80.0),
            height: Some(20.0),
            gap: 4.0,
            pad: Some([4.0, 0.0, 4.0, 0.0]),
            corner_radius: 3.0,
            fill_color: if state.hovered == "StatusProblemsBtn" { pk::HOVER } else { pk::CLEAR },
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let c_err = if n_err > 0 { pk::ERR } else { pk::TEXT };
    let c_warn = if n_warn > 0 { pk::WARN } else { pk::TEXT };
    for node in [
        kit::icon(tree, "StatusProblemsBtn::e_ic", ic::CIRCLE_X, 13.0, c_err),
        kit::text(tree, "StatusProblemsBtn::e_n", &n_err.to_string(), 12.0, pk::TEXT, FontKind::Sans, None),
        kit::icon(tree, "StatusProblemsBtn::w_ic", ic::TRIANGLE_ALERT, 13.0, c_warn),
        kit::text(tree, "StatusProblemsBtn::w_n", &n_warn.to_string(), 12.0, pk::TEXT, FontKind::Sans, None),
    ] {
        tree.add_child(probs, node);
    }
    tree.add_child(bar, probs);
    let msg = kit::text_grow(tree, "StatusMessage", &state.status_message, 12.0, pk::MUTED, FontKind::Sans);
    tree.add_child(bar, msg);
    if state.is_playing {
        let lbl = if state.is_paused { "PLAY · PAUSED" } else { "PLAYING" };
        let p = kit::text(tree, "StatusPlaying", lbl, 11.5, pk::PINK, FontKind::SansSemibold, None);
        tree.add_child(bar, p);
    }
    if state.fps_ewma > 1.0 {
        let fps = kit::text(tree, "StatusFps", &format!("{:.0} FPS  {:.2} ms", state.fps_ewma, state.render_cpu_ms), 12.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(bar, fps);
    }
    if !state.gpu_label.is_empty() {
        let g = kit::text(tree, "StatusGpu", &state.gpu_label, 12.0, pk::TEXT, FontKind::Sans, None);
        tree.add_child(bar, g);
    }
    bar
}
