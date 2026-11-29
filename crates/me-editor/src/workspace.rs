//! PinK workspace shell:
//! - 40px title bar: logo + `File Edit View Window Help`, centered title + Play/Stop, window controls
//! - 44px activity bar | GAME SIDEBAR (Hierarchy + Assets) | editor column (scene + PROJECT/CONSOLE)
//!   | right panel (INSPECTOR / CHAT)
//! - 24px status bar (errors / warnings / status / GPU backend)
//! - Popover menus anchored to the trigger's laid-out rect (second layout pass).

use crate::agent_panel::build_chat_panel;
use crate::inspector_panel::build_right_panel;
use crate::kit::{self, item, MenuEntry};
use crate::panels::build_sidebar;
use crate::state::{BottomTab, EditorState, OpenMenu, RightTab};
use crate::theme_ext::pk;
use crate::viewport_tabs::build_editor_column;
use me_app::App;
use me_render::{DebugViewMode, ExtractedScene, MeshRenderer};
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

    let left_w = if state.show_sidebar { state.left_w.clamp(200.0, 520.0) } else { 0.0 };
    let right_w = if state.show_right { state.insp_w.clamp(260.0, 560.0) } else { 0.0 };
    let splits = (state.show_sidebar as u8 + state.show_right as u8) as f32 * SPLIT;
    let center_w = (width - ACT_W - left_w - right_w - splits).max(320.0);

    if state.show_sidebar {
        let side = build_sidebar(&mut tree, app, state, left_w, body_h);
        tree.add_child(body, side);
        let sp = v_splitter(&mut tree, "Splitter_Left", body_h);
        tree.add_child(body, sp);
    }

    let scene_ref = app.world.resource::<ExtractedScene>();
    let center = build_editor_column(&mut tree, scene_ref, state, center_w, body_h);
    tree.add_child(body, center);

    if state.show_right {
        let sp = v_splitter(&mut tree, "Splitter_Insp", body_h);
        tree.add_child(body, sp);
        let right = if state.right_tab == RightTab::Chat {
            build_right_panel(&mut tree, app, state, right_w, body_h, Some(build_chat_panel))
        } else {
            build_right_panel(&mut tree, app, state, right_w, body_h, None)
        };
        tree.add_child(body, right);
    }
    tree.add_child(root, body);

    let status = build_status_bar(&mut tree, state, width);
    tree.add_child(root, status);

    tree.set_root(root);
    tree.compute_layout(width, height);

    // Second pass: slider fills (need laid-out widths), inspector scroll range, popovers anchored
    // to the real rect of their trigger.
    crate::inspector_panel::finalize_sliders(&mut tree);
    if let (Some(c), Some(b)) = (find_rect(&tree, "InspectorContent"), find_rect(&tree, "InspectorBody")) {
        crate::panels::set_scroll_max(state, 3, c.height - b.height + 16.0);
    }
    if state.open_menu != OpenMenu::None {
        attach_active_popover(&mut tree, root, app, state, width, height);
    }
    tree.compute_layout(width, height);
    tree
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
    let bar = tree.spawn(
        "TitleBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(TITLE_H),
            gap: 2.0,
            pad: Some([10.0, 0.0, 0.0, 0.0]),
            corner_radius: 0.0,
            fill_color: pk::TITLE,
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
    for (id, label, menu) in [
        ("Menu_File", "File", OpenMenu::File),
        ("Menu_Edit", "Edit", OpenMenu::Edit),
        ("Menu_View", "View", OpenMenu::View),
        ("Menu_Window", "Window", OpenMenu::Window),
        ("Menu_Help", "Help", OpenMenu::Help),
    ] {
        let b = kit::text_btn(tree, state, id, None, label, false, 26.0, false, state.open_menu == menu, pk::TEXT);
        tree.add_child(bar, b);
    }
    let drag = tree.spawn("TitleDragArea", WidgetKind::Panel, UiStyle { flex_grow: 1.0, height: Some(TITLE_H), ..Default::default() });
    tree.add_child(bar, drag);

    // Centered command title + run controls (absolute so it is centered on the window).
    let scene = state.active_scene_name.trim_end_matches(".ron").trim_end_matches(".mscene");
    let title_w = 420.0f32;
    let group_w = title_w + 8.0 + 26.0 * 2.0 + 4.0;
    let group = tree.spawn(
        "TitleCenterGroup",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(group_w),
            height: Some(26.0),
            gap: 4.0,
            absolute_pos: Some([((w - group_w) * 0.5).max(360.0), 7.0]),
            align_items: Some(Align::Center),
            ..Default::default()
        },
    );
    let title = tree.spawn(
        "TitleDragArea",
        WidgetKind::Label { text: format!("{scene} — MEngine"), font_size: 12.5 },
        UiStyle {
            width: Some(title_w),
            height: Some(26.0),
            corner_radius: 6.0,
            border_width: 1.0,
            fill_color: pk::TITLE_BOX,
            border_color: pk::INPUT_BORDER,
            text_color: pk::TEXT,
            text_align: TextAlign::Center,
            ellipsis: true,
            ..Default::default()
        },
    );
    tree.add_child(group, title);
    let g = kit::fixed(tree, "TitleRunGap", 4.0, 1.0);
    tree.add_child(group, g);
    let play = kit::icon_btn(
        tree,
        state,
        "PlayButton",
        ic::PLAY,
        26.0,
        15.0,
        state.is_playing,
        if state.is_playing { pk::PINK } else { pk::TEXT },
    );
    tree.add_child(group, play);
    let stop = kit::icon_btn(tree, state, "StopButton", ic::SQUARE, 26.0, 13.0, false, if state.is_playing { pk::TEXT } else { pk::DIM });
    tree.add_child(group, stop);
    tree.add_child(bar, group);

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
    // bottom hairline
    let line = tree.spawn(
        "TitleBar::line",
        WidgetKind::Panel,
        UiStyle { width: Some(w), height: Some(1.0), fill_color: pk::LINE, corner_radius: 0.0, absolute_pos: Some([0.0, TITLE_H - 1.0]), ..Default::default() },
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
        ("Act_Sidebar", ic::GAMEPAD_2, state.show_sidebar),
        ("Act_Search", ic::SEARCH, state.focused_input == crate::state::FocusedInput::HierarchySearch),
        ("Act_Project", ic::FILES, state.show_bottom && state.bottom_tab == BottomTab::Project),
        ("Act_Console", ic::TERMINAL, state.show_bottom && state.bottom_tab == BottomTab::Console),
        ("Act_Chat", ic::SPARKLES, state.show_right && state.right_tab == RightTab::Chat),
    ] {
        let hov = state.hovered == id;
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                width: Some(ACT_W),
                height: Some(44.0),
                corner_radius: 0.0,
                align_items: Some(Align::Center),
                justify: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let color = if active { pk::PINK } else if hov { pk::HI } else { pk::ACTIVITY_ICON };
        let i = kit::icon(tree, format!("{id}::ic"), glyph, 20.0, color);
        tree.add_child(b, i);
        if active {
            let stripe = tree.spawn(
                format!("{id}::bar"),
                WidgetKind::Panel,
                UiStyle { width: Some(2.0), height: Some(24.0), fill_color: pk::PINK, corner_radius: 0.0, absolute_pos: Some([0.0, 10.0]), ..Default::default() },
            );
            tree.add_child(b, stripe);
        }
        tree.add_child(bar, b);
    }
    // right hairline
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
            fill_color: pk::TITLE,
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
    for (part, node) in [
        ("e_ic", kit::icon(tree, "StatusProblemsBtn::e_ic", ic::CIRCLE_X, 13.0, c_err)),
        ("e_n", kit::text(tree, "StatusProblemsBtn::e_n", &n_err.to_string(), 12.0, pk::TEXT, FontKind::Sans, None)),
        ("w_ic", kit::icon(tree, "StatusProblemsBtn::w_ic", ic::TRIANGLE_ALERT, 13.0, c_warn)),
        ("w_n", kit::text(tree, "StatusProblemsBtn::w_n", &n_warn.to_string(), 12.0, pk::TEXT, FontKind::Sans, None)),
    ] {
        let _ = part;
        tree.add_child(probs, node);
    }
    tree.add_child(bar, probs);
    let msg = kit::text_grow(tree, "StatusMessage", &state.status_message, 12.0, pk::MUTED, FontKind::Sans);
    tree.add_child(bar, msg);
    if state.is_playing {
        let p = kit::text(tree, "StatusPlaying", "Playing", 12.0, pk::PINK, FontKind::SansSemibold, None);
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

fn attach_active_popover(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, win_w: f32, win_h: f32) {
    let has_sel = state.selected.is_some();
    let debug = app.world.resource::<ExtractedScene>().debug_mode;
    let mesh = state.selected.and_then(|e| app.world.get::<MeshRenderer>(e)).copied();
    let (anchor, entries): (&str, Vec<MenuEntry<'_>>) = match state.open_menu {
        OpenMenu::None => return,
        OpenMenu::File => (
            "Menu_File",
            vec![
                item("ResetDefaultSceneBtn", Some(ic::FILE), "New Scene", ""),
                item("LoadSunTempleBtn", Some(ic::FOLDER_OPEN), "Open Sample: Sun Temple", ""),
                MenuEntry::Separator,
                item("SaveSceneBtn", Some(ic::SAVE), "Save Scene", "Ctrl+S"),
                MenuEntry::Separator,
                item("WinCloseBtn", None, "Exit", "Alt+F4"),
            ],
        ),
        OpenMenu::Edit => (
            "Menu_Edit",
            vec![
                item("UndoButton", Some(ic::UNDO_2), "Undo", "Ctrl+Z"),
                item("RedoButton", Some(ic::REDO_2), "Redo", "Ctrl+Y"),
                MenuEntry::Separator,
                MenuEntry::Item { id: "HierDupBtn", icon: Some(ic::COPY), label: "Duplicate", shortcut: "Ctrl+D", enabled: has_sel, checked: false },
                MenuEntry::Item { id: "HierDelBtn", icon: Some(ic::TRASH_2), label: "Delete", shortcut: "Del", enabled: has_sel, checked: false },
                MenuEntry::Separator,
                MenuEntry::Item { id: "InspFocusBtn", icon: Some(ic::CROSSHAIR), label: "Frame Selected", shortcut: "F", enabled: has_sel, checked: false },
            ],
        ),
        OpenMenu::View => (
            "Menu_View",
            vec![
                MenuEntry::Item { id: "ViewMode_Lit", icon: None, label: "Shading: Lit", shortcut: "1", enabled: true, checked: debug == DebugViewMode::Lit },
                MenuEntry::Item { id: "ViewMode_Normal", icon: None, label: "Shading: Normal", shortcut: "2", enabled: true, checked: debug == DebugViewMode::Normal },
                MenuEntry::Item { id: "ViewMode_Albedo", icon: None, label: "Shading: Albedo", shortcut: "3", enabled: true, checked: debug == DebugViewMode::Albedo },
                MenuEntry::Separator,
                MenuEntry::Item { id: "ToggleGridBtn", icon: Some(ic::GRID_3X3), label: "Grid", shortcut: "", enabled: true, checked: state.show_grid },
                MenuEntry::Separator,
                MenuEntry::Item { id: "ToggleSidebarBtn", icon: None, label: "Sidebar", shortcut: "Ctrl+B", enabled: true, checked: state.show_sidebar },
                MenuEntry::Item { id: "ToggleBottomBtn", icon: None, label: "Bottom Panel", shortcut: "Ctrl+J", enabled: true, checked: state.show_bottom },
                MenuEntry::Item { id: "ToggleRightBtn", icon: None, label: "Right Panel", shortcut: "", enabled: true, checked: state.show_right },
            ],
        ),
        OpenMenu::Window => (
            "Menu_Window",
            vec![
                item("Win_Project", Some(ic::FILES), "Project", ""),
                item("Win_Console", Some(ic::TERMINAL), "Console", ""),
                MenuEntry::Separator,
                item("Win_Inspector", Some(ic::LIST), "Inspector", ""),
                item("Win_Chat", Some(ic::SPARKLES), "Chat", ""),
            ],
        ),
        OpenMenu::Help => ("Menu_Help", vec![item("HelpAboutBtn", Some(ic::INFO), "About MEngine", "")]),
        OpenMenu::Create => (
            "Hier_Create",
            vec![
                item("CreateCubeBtn", Some(ic::BOX), "Cube", ""),
                item("CreateSphereBtn", Some(ic::CIRCLE), "Sphere", ""),
                item("CreatePlaneBtn", Some(ic::SQUARE), "Plane", ""),
                MenuEntry::Separator,
                item("CreateLightBtn", Some(ic::LIGHTBULB), "Point Light", ""),
            ],
        ),
        OpenMenu::AddComponent => (
            "OpenAddCompBtn",
            vec![item("AddComp_Mesh", Some(ic::HEXAGON), "MeshRenderer", ""), item("AddComp_Light", Some(ic::LIGHTBULB), "PointLight", "")],
        ),
        OpenMenu::MeshPick => {
            let cur = mesh.map(|m| m.mesh_id).unwrap_or(u32::MAX);
            (
                "InspMeshField",
                vec![
                    MenuEntry::Item { id: "MatMesh_0", icon: Some(ic::BOX), label: "Cube", shortcut: "", enabled: true, checked: cur == 0 },
                    MenuEntry::Item { id: "MatMesh_1", icon: Some(ic::CIRCLE), label: "Sphere", shortcut: "", enabled: true, checked: cur == 1 },
                    MenuEntry::Item { id: "MatMesh_2", icon: Some(ic::SQUARE), label: "Plane", shortcut: "", enabled: true, checked: cur == 2 },
                ],
            )
        }
        OpenMenu::ShaderPick => {
            let cur = mesh.map(|m| m.shading_model).unwrap_or(u32::MAX);
            (
                "CycleShaderBtn",
                vec![
                    MenuEntry::Item { id: "Shader_0", icon: None, label: "Standard PBR", shortcut: "", enabled: true, checked: cur == 0 },
                    MenuEntry::Item { id: "Shader_1", icon: None, label: "Toon", shortcut: "", enabled: true, checked: cur == 1 },
                    MenuEntry::Item { id: "Shader_2", icon: None, label: "Unlit", shortcut: "", enabled: true, checked: cur == 2 },
                ],
            )
        }
        OpenMenu::Shading => (
            "ShadingBtn",
            vec![
                MenuEntry::Item { id: "ViewMode_Lit", icon: None, label: "Lit", shortcut: "1", enabled: true, checked: debug == DebugViewMode::Lit },
                MenuEntry::Item { id: "ViewMode_Normal", icon: None, label: "Normal", shortcut: "2", enabled: true, checked: debug == DebugViewMode::Normal },
                MenuEntry::Item { id: "ViewMode_Albedo", icon: None, label: "Albedo", shortcut: "3", enabled: true, checked: debug == DebugViewMode::Albedo },
            ],
        ),
    };
    let r = find_rect(tree, anchor).unwrap_or(UiRect { x: 100.0, y: TITLE_H, width: 0.0, height: 0.0 });
    kit::menu_popover(tree, state, root, [r.x, r.y, r.width, r.height], [win_w, win_h], &entries);
}
