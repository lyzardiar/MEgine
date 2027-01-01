//! Unity-aligned centered modal windows rendered on the topmost `popup: true` layer:
//! - `Project Settings` (`Edit > Project Settings...`): Physics gravity, Time fixed_dt/scale, Editor/Grid, Tags & Layers
//! - `Build Settings` (`File > Build Settings...`): Scenes in Build, Platform target, Build options, Build action
//! - `Undo History` (`Edit > Undo History`): live `TransactionLog` undo/redo stacks with action controls.

use crate::insp_widgets::{checkbox_box, checkbox_control, checkbox_row, slider_row};
use crate::kit;
use crate::state::{ActiveModal, BuildTarget, EditorState, SettingsCategory};
use crate::theme_ext::pk;
use me_app::{App, Time};
use me_scene::TransactionLog;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

#[path = "nav_settings_ui.rs"]
pub(crate) mod nav_settings_ui;

mod project_settings_wave8;

pub(crate) fn handle_wave8_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    project_settings_wave8::handle_command(name, state, app)
}

#[cfg(test)]
mod project_settings_tests;

const MODAL_HDR_H: f32 = 38.0;

pub(crate) fn poll(state: &mut EditorState, app: &mut App, window: Option<&std::sync::Arc<winit::window::Window>>) {
    let native = window.map(std::sync::Arc::as_ref);
    crate::player_build::poll(state, native);
    crate::extensions::poll(state, native);
    crate::package_preview::poll(state, window.map(crate::NativeEditorRunner::background_redraw));
    crate::asset_db::transfer::poll(state, app, window.map(crate::NativeEditorRunner::background_redraw));
    crate::menus::creator_import::poll(state);
}

/// Confirmation dialogs own pointer, keyboard and IME input until the user decides.
pub(crate) fn blocks_workspace(state: &EditorState) -> bool {
    matches!(state.active_modal, ActiveModal::AssetDelete | ActiveModal::AssetReferences | ActiveModal::AssetPackages | ActiveModal::AssetTransfer | ActiveModal::QuickSearch | ActiveModal::SceneOpen | ActiveModal::SceneSaveAs | ActiveModal::SceneRecovery | ActiveModal::GameResolution | ActiveModal::GameSafeArea | ActiveModal::LayoutProfiles | ActiveModal::Extensions) || crate::scene_leave::blocking(state)
}

pub(crate) fn confirm_command(id: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) {
    if state.active_modal == ActiveModal::AssetReferences {
        crate::asset_db::project_refs::command(id, state, app);
    } else if state.active_modal == ActiveModal::AssetPackages {
        crate::package_preview::command(id, state);
    } else if state.active_modal == ActiveModal::AssetTransfer {
        crate::asset_db::transfer::command(id, state);
    } else if state.active_modal == ActiveModal::LayoutProfiles {
        crate::state::game_layout::profiles::command(id, state, app);
    } else if state.active_modal == ActiveModal::Extensions {
        crate::extensions::command(id, state, app);
    } else if state.active_modal == ActiveModal::GameResolution {
        crate::game_input::resolution::command(id, state, app);
    } else if state.active_modal == ActiveModal::GameSafeArea {
        crate::game_input::safe_area::modal_command(id, state, app);
    } else if state.active_modal == ActiveModal::QuickSearch {
        crate::quick_search::command(id, state, app, renderer);
    } else if state.active_modal == ActiveModal::SceneOpen {
        crate::scene_document::open_recent::command(id, state, app, renderer);
    } else if state.active_modal == ActiveModal::SceneSaveAs {
        crate::scene_document::save_as::command(id, state, app);
    } else if state.active_modal == ActiveModal::SceneRecovery {
        crate::scene_recovery::command(id, state, app, renderer);
    } else if !crate::asset_db::trash::command(id, state, app) {
        crate::scene_leave::command(id, state, app, renderer);
    }
}

pub fn attach_active_modal(
    tree: &mut UiTree,
    root: UiNodeId,
    app: &App,
    state: &EditorState,
    win_w: f32,
    win_h: f32,
) {
    if state.active_modal == ActiveModal::None {
        return;
    }
    let backdrop = tree.spawn(
        "ModalBackdrop",
        WidgetKind::Panel,
        UiStyle {
            width: Some(win_w),
            height: Some(win_h),
            fill_color: [0.0, 0.0, 0.0, 0.56],
            popup: true,
            absolute_pos: Some([0.0, 0.0]),
            ..Default::default()
        },
    );

    let (title, glyph, mw, mh) = match state.active_modal {
        ActiveModal::ProjectSettings if state.settings_category == SettingsCategory::QualityUrp => ("Project Settings", ic::SETTINGS, 720.0, 600.0),
        ActiveModal::ProjectSettings => ("Project Settings", ic::SETTINGS, if state.settings_category == SettingsCategory::AudioMixer { 763.0 } else { 720.0 }, 470.0f32),
        ActiveModal::BuildSettings => ("Build Settings", ic::PACKAGE, 620.0f32, if cfg!(windows) && state.build_target == BuildTarget::WindowsX64 { 640.0 } else { 540.0 }),
        ActiveModal::UndoHistory => ("Undo History", ic::HISTORY, 460.0f32, 430.0f32),
        ActiveModal::AssetDelete => ("Move to Project Trash?", ic::TRASH_2, 510.0f32, 260.0f32),
        ActiveModal::AssetReferences => ("Asset References · Saved Files", ic::SEARCH, 700.0f32, 470.0f32),
        ActiveModal::SpriteDraftLeave => ("Unsaved Sprite Changes", ic::SETTINGS, 460.0f32, 260.0f32),
        ActiveModal::LayoutProfiles => ("Manage Layouts", ic::COLUMNS_2, 520.0, 276.0),
        ActiveModal::AssetPackages => ("Asset Packages", ic::PACKAGE, 610.0, 430.0),
        ActiveModal::AssetTransfer => (crate::asset_db::transfer::title(state), ic::PACKAGE, 640.0, 458.0),
        ActiveModal::Extensions => ("Extensions", ic::PACKAGE, 460.0, crate::extensions::height(state)),
        ActiveModal::GameResolution => ("Custom Game Resolution", ic::SETTINGS, 372.0, 226.0),
        ActiveModal::GameSafeArea => ("Custom Safe Area", ic::MAXIMIZE_2, 330.0, 220.0),
        ActiveModal::QuickSearch => ("Quick Search", ic::SEARCH, 620.0, 316.0),
        ActiveModal::SceneOpen => ("Open Scene", ic::FOLDER_OPEN, 540.0f32, 278.0f32),
        ActiveModal::SceneSaveAs => ("Save Scene As", ic::SAVE, 510.0f32, if state.scene_document.legacy_scene_source.is_some() { 342.0 } else { 282.0 }),
        ActiveModal::SceneRecovery => ("Recover Unsaved Scene", ic::HISTORY, 520.0, 282.0),
        ActiveModal::SceneLeave => (crate::scene_leave::title(state), ic::SAVE, 460.0f32, if state.scene_document.legacy_scene_source.is_some() { 347.0 } else { 260.0 }),
        ActiveModal::AudioMixerLeave => ("Unsaved Mixer Changes", ic::MUSIC, 460.0f32, 260.0f32),
        ActiveModal::None => return,
    };
    let (mw, mh, mx, my) = if matches!(state.active_modal, ActiveModal::AssetPackages | ActiveModal::AssetTransfer | ActiveModal::Extensions) {
        let mw = mw.min((win_w - 16.0).max(0.0));
        let mh = mh.min((win_h - 16.0).max(0.0));
        (mw, mh, (win_w - mw) * 0.5, (win_h - mh) * 0.5)
    } else {
        let mw = mw.min((win_w - 40.0).max(320.0));
        let project_settings = state.active_modal == ActiveModal::ProjectSettings;
        let mh = mh.min((win_h - 60.0).max(260.0));
        let mh = if project_settings { mh.min(win_h.max(0.0)) } else { mh };
        let my = ((win_h - mh) * 0.5).max(44.0);
        let my = if project_settings { my.min((win_h - mh).max(0.0)) } else { my };
        (mw, mh, ((win_w - mw) * 0.5).max(16.0), my)
    };

    let dlg = tree.spawn(
        "ModalDialog",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(mw),
            height: Some(mh),
            gap: 0.0,
            corner_radius: 8.0,
            border_width: 1.0,
            shadow_blur: 24.0,
            fill_color: pk::SIDE,
            border_color: pk::FLOAT_BORDER,
            clip_children: true,
            absolute_pos: Some([mx, my]),
            ..Default::default()
        },
    );

    // Header
    let hdr = kit::row(tree, "ModalHeader", MODAL_HDR_H, 8.0, [14.0, 10.0]);
    tree.set_style(hdr, UiStyle { fill_color: pk::TITLE, ..tree.get(hdr).unwrap().style });
    let ic_n = kit::icon(tree, "ModalHeader::ic", glyph, 15.0, pk::PINK);
    let t_n = kit::text_grow(tree, "ModalHeader::title", title, 13.0, pk::HI, FontKind::SansSemibold);
    let close = kit::icon_btn(tree, state, "CloseModalBtn", ic::X, 24.0, 14.0, false, pk::TEXT);
    tree.add_child(hdr, ic_n);
    tree.add_child(hdr, t_n);
    if state.active_modal == ActiveModal::BuildSettings && state.player_build.has_log() {
        let copy = kit::text_btn(tree, state, "BuildCopyLogPath", None, "Copy Log Path", false, 24.0, true, false, pk::TEXT);
        tree.add_child(hdr, copy);
    }
    tree.add_child(hdr, close);
    tree.add_child(dlg, hdr);
    let hline = kit::hline(tree, "ModalHeader::line");
    tree.add_child(dlg, hline);

    let body_h = (mh - MODAL_HDR_H - 1.0).max(120.0);
    match state.active_modal {
        ActiveModal::ProjectSettings => build_project_settings(tree, dlg, app, state, mw, body_h),
        ActiveModal::BuildSettings => build_build_settings(tree, dlg, state, mw, body_h),
        ActiveModal::UndoHistory => build_undo_history(tree, dlg, app, state, mw, body_h),
        ActiveModal::AssetDelete => crate::asset_db::trash::build(tree, dlg, state, mw),
        ActiveModal::AssetReferences => crate::asset_db::project_refs::build(tree, dlg, state, mw, body_h),
        ActiveModal::SpriteDraftLeave => crate::sprite_draft_leave::build(tree, dlg, state, mw),
        ActiveModal::LayoutProfiles => crate::state::game_layout::profiles::build(tree, dlg, state, mw),
        ActiveModal::AssetPackages => crate::package_preview::draw(tree, dlg, state, mw, body_h),
        ActiveModal::AssetTransfer => crate::asset_db::transfer::draw(tree, dlg, state, mw, body_h),
        ActiveModal::Extensions => crate::extensions::build(tree, dlg, state, mw, body_h),
        ActiveModal::GameResolution => crate::game_input::resolution::build(tree, dlg, state, app, mw),
        ActiveModal::GameSafeArea => crate::game_input::safe_area::build(tree, dlg, state, app, mw),
        ActiveModal::QuickSearch => crate::quick_search::build(tree, dlg, state, mw),
        ActiveModal::SceneOpen => crate::scene_document::open_recent::build(tree, dlg, state, mw),
        ActiveModal::SceneSaveAs => crate::scene_document::save_as::build(tree, dlg, state, mw),
        ActiveModal::SceneRecovery => crate::scene_recovery::build(tree, dlg, state, mw),
        ActiveModal::SceneLeave => crate::scene_leave::build(tree, dlg, state, mw),
        ActiveModal::AudioMixerLeave => crate::audio_mixer_panel::leave_dialog(tree, dlg, state, mw),
        ActiveModal::None => {}
    }

    tree.add_child(backdrop, dlg);
    tree.add_child(root, backdrop);
}

pub(crate) const SETTINGS_NAV: [(&str, char, &str, SettingsCategory); 12] = [
    ("SettingsCat_Player", ic::MONITOR_UP, "Player", SettingsCategory::Player),
    ("SettingsCat_Quality", ic::SPARKLES, "Quality (URP)", SettingsCategory::QualityUrp),
    ("SettingsCat_Physics", ic::PACKAGE, "Physics", SettingsCategory::Physics),
    ("SettingsCat_Navigation", ic::LAYERS, "Navigation", SettingsCategory::Navigation),
    ("SettingsCat_TextFonts", '\u{e197}', "Text & Fonts", SettingsCategory::TextFonts),
    ("SettingsCat_Localization", ic::GLOBE, "Localization", SettingsCategory::Localization),
    ("SettingsCat_Input", ic::GAMEPAD_2, "Input Actions", SettingsCategory::InputActions),
    ("SettingsCat_AudioMixer", ic::MUSIC, "Audio Mixer", SettingsCategory::AudioMixer),
    ("SettingsCat_Time", ic::HISTORY, "Time", SettingsCategory::Time),
    ("SettingsCat_Editor", ic::GRID_3X3, "Editor & Grid", SettingsCategory::Editor),
    ("SettingsCat_Scenes", ic::FLAME, "Scenes", SettingsCategory::Scenes),
    ("SettingsCat_Tags", ic::TAG, "Tags & Layers", SettingsCategory::TagsLayers),
];

fn build_project_settings(tree: &mut UiTree, dlg: UiNodeId, app: &App, state: &EditorState, mw: f32, h: f32) {
    let input_wide = state.settings_category == SettingsCategory::InputActions && mw >= 560.0;
    let columns = if mw >= 680.0 { 6 } else { 4 };
    let rows = SETTINGS_NAV.len().div_ceil(columns) as f32;
    let nav_h = if input_wide { 4.0 + rows * 31.0 } else { h };
    let split = tree.spawn(
        "SettingsSplit",
        WidgetKind::Panel,
        UiStyle { direction: if input_wide { FlexDir::Column } else { FlexDir::Row }, width: Some(mw), height: Some(h), gap: 0.0, flex_shrink: 0.0, ..Default::default() },
    );
    let nav_w = if matches!(state.settings_category, SettingsCategory::Player | SettingsCategory::Physics) { (mw - 236.0).clamp(84.0, 166.0) } else { 166.0 };
    let nav = tree.spawn(
        "SettingsNav",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(if input_wide { mw } else { nav_w }), height: Some(nav_h), gap: 3.0, pad: Some(if input_wide { [8.0, 4.0, 8.0, 3.0] } else { [8.0, 10.0, 8.0, 10.0] }), fill_color: pk::TITLE, flex_shrink: 0.0, ..Default::default() },
    );
    let nav_count = SETTINGS_NAV.len() as f32;
    let nav_item_h = if input_wide { 28.0 } else { ((nav_h - 20.0 - (nav_count - 1.0) * 3.0) / nav_count).min(28.0) };
    let mut nav_row = nav;
    for (index, (id, glyph, lbl, cat)) in SETTINGS_NAV.into_iter().enumerate() {
        if input_wide && index % columns == 0 {
            nav_row = kit::row(tree, format!("SettingsNav::row_{}", index / columns), 28.0, 3.0, [0.0, 0.0]);
            tree.add_child(nav, nav_row);
        }
        let active = state.settings_category == cat;
        let focused = state.settings_category == SettingsCategory::InputActions && state.input_actions.settings_nav == Some(index);
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                width: input_wide.then_some((mw - 16.0 - (columns - 1) as f32 * 3.0) / columns as f32),
                height: Some(nav_item_h),
                gap: if input_wide { 4.0 } else { 8.0 },
                pad: Some(if input_wide { [6.0, 0.0, 4.0, 0.0] } else { [10.0, 0.0, 8.0, 0.0] }),
                corner_radius: 5.0,
                border_width: if active || focused { 1.0 } else { 0.0 },
                border_color: if focused { pk::PINK } else { pk::SEL_BORDER },
                fill_color: if active { pk::SEL } else if state.hovered == id { pk::HOVER } else { pk::CLEAR },
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let i = kit::icon(tree, format!("{id}::ic"), glyph, 13.5, if active { pk::PINK } else { pk::MUTED });
        let t = kit::text_grow(tree, format!("{id}::lbl"), lbl, 12.0, if active { pk::WHITE } else { pk::TEXT }, FontKind::Sans);
        tree.add_child(b, i);
        tree.add_child(b, t);
        tree.add_child(nav_row, b);
    }
    tree.add_child(split, nav);

    let sep = tree.spawn("SettingsSplit::line", WidgetKind::Panel, UiStyle { width: Some(if input_wide { mw } else { 1.0 }), height: Some(if input_wide { 1.0 } else { h }), fill_color: pk::LINE, flex_shrink: 0.0, corner_radius: 0.0, ..Default::default() });
    tree.add_child(split, sep);

    let pane = tree.spawn(
        "SettingsPane",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(if input_wide { mw } else { (mw - nav_w - 1.0).max(180.0) }),
            height: Some(if input_wide { h - nav_h - 1.0 } else { h }),
            gap: if matches!(state.settings_category, SettingsCategory::Editor | SettingsCategory::Player) && h < 300.0 { 4.0 }
                else if state.settings_category == SettingsCategory::Player { 6.0 }
                else { 10.0 },
            pad: Some(if input_wide { [0.0, 0.0, 0.0, 0.0] } else { [18.0, 14.0, 18.0, 14.0] }),
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    match state.settings_category {
        SettingsCategory::Player => {
            crate::state::player_settings::build(tree, pane, state, mw - nav_w - 37.0, h - 28.0);
            project_settings_wave8::build_player_extras(tree, pane, state, h - 28.0);
        }
        SettingsCategory::InputActions => {
            use crate::state::input_actions_editor::{Surface, build};
            let (width, height) = if input_wide { (mw, h - nav_h - 1.0) } else { ((mw - nav_w - 37.0).max(144.0), h - 28.0) };
            let body = build(tree, app, state, Surface::Settings, width, height.max(0.0));
            tree.add_child(pane, body);
        }
        SettingsCategory::AudioMixer => {
            state.mixer.focus_order.borrow_mut().clear();
            let mixer = crate::audio_mixer_panel::build(tree, app, state, (mw - nav_w - 37.0).max(200.0), (h - 100.0).max(120.0));
            tree.add_child(pane, mixer);
        }
        SettingsCategory::TextFonts => crate::font_settings_ui::build(tree, pane, app, state, (mw - nav_w - 37.0).max(144.0)),
        SettingsCategory::Localization => crate::localization_settings_ui::build(tree, pane, app, state),
        SettingsCategory::QualityUrp => {
            let width = (mw - nav_w - 37.0).max(144.0);
            let content = tree.spawn("SettingsQualityContent", WidgetKind::Panel, UiStyle {
                absolute_pos: Some([18.0, 12.0 - state.preview_lighting.quality_scroll.get()]), width: Some(width),
                direction: FlexDir::Column, gap: 6.0, ..Default::default()
            });
            tree.add_child(pane, content);
            crate::urp_settings::build_urp_project_settings(tree, content, app, state);
            project_settings_wave8::build_quality_extras(tree, content, app, state);
        }
        SettingsCategory::Physics => {
            let width = (mw - nav_w - 37.0).max(144.0);
            let content = tree.spawn("SettingsPhysicsContent", WidgetKind::Panel, UiStyle {
                absolute_pos: Some([18.0, 12.0 - state.physics_ui.settings_scroll]), width: Some(width),
                direction: FlexDir::Column, gap: 8.0, ..Default::default()
            });
            tree.add_child(pane, content);
            crate::inspector_components::physics_3d::build_settings(tree, content, app, state, width);
            let line = kit::hline(tree, "SettingsPhysics2D::separator");
            tree.add_child(content, line);
            crate::physics_2d::build_settings(tree, content, app, state, width);
            crate::inspector_components::physics_3d::layers::build(tree, content, state, width);
        }
        SettingsCategory::Navigation => nav_settings_ui::build(tree, pane, state, (mw - nav_w - 37.0).max(144.0)),
        SettingsCategory::Time => {
            let hdr = kit::text(tree, "SetTime::hdr", "Simulation Time & Fixed Timestep", 13.0, pk::HI, FontKind::SansSemibold, None);
            tree.add_child(pane, hdr);
            let fixed_dt = app.world.get_resource::<Time>().map(|t| t.fixed_dt).unwrap_or(1.0 / 60.0);
            let cur_hz = (1.0 / fixed_dt.max(1e-4)).round() as i32;
            let frow = kit::row(tree, "SetTime::hz", 26.0, 6.0, [0.0, 0.0]);
            let flbl = kit::text(tree, "SetTime::hzl", "Fixed Tick", 12.0, pk::TEXT, FontKind::Sans, Some(96.0));
            tree.add_child(frow, flbl);
            for (id, lbl, hz) in [("FixedHz_30", "30 Hz", 30), ("FixedHz_60", "60 Hz", 60), ("FixedHz_120", "120 Hz", 120)] {
                let active = (cur_hz - hz).abs() <= 2;
                let b = kit::text_btn(tree, state, id, None, lbl, false, 24.0, true, active, if active { pk::PINK } else { pk::TEXT });
                tree.add_child(frow, b);
            }
            tree.add_child(pane, frow);
            slider_row(tree, pane, "Slider_TimeScale", "Time Scale", state.time_scale, 0.0, 2.0);
            let rrow = kit::row(tree, "SetTime::rst", 26.0, 8.0, [0.0, 0.0]);
            let rb = kit::text_btn(tree, state, "ResetTimeScaleBtn", Some(ic::REFRESH_CW), "Reset Scale (1.0x)", false, 24.0, true, false, pk::TEXT);
            tree.add_child(rrow, rb);
            tree.add_child(pane, rrow);
        }
        SettingsCategory::Editor => {
            let hdr = kit::text(tree, "SetEd::hdr", "Editor Camera & Grid Snapping", 13.0, pk::HI, FontKind::SansSemibold, None);
            tree.add_child(pane, hdr);
            slider_row(tree, pane, "Slider_SceneFov", "Scene FOV", state.scene_cam_fov, 30.0, 100.0);
            crate::state::snap_step::draw_settings(tree, pane, state);
            if mw - nav_w - 37.0 >= 280.0 {
                let srow = kit::row(tree, "SetEd::snap", 26.0, 6.0, [0.0; 2]);
                let slbl = kit::text(tree, "SetEd::slbl", "Presets", 12.0, pk::TEXT, FontKind::Sans, Some(76.0));
                tree.add_child(srow, slbl);
                for (id, lbl, val) in [("SnapPreset_025", "0.25 m", 0.25f32), ("SnapPreset_05", "0.50 m", 0.5), ("SnapPreset_10", "1.00 m", 1.0)] {
                    let active = state.snap_increment == val;
                    let b = kit::text_btn(tree, state, id, None, lbl, false, 24.0, true, active, if active { pk::PINK } else { pk::TEXT });
                    tree.add_child(srow, b);
                }
                tree.add_child(pane, srow);
            }
            checkbox_row(tree, pane, "SnapToggleBtn", "Enable Grid Snap", state.snap_enabled);
            checkbox_row(tree, pane, crate::state::snap_step::TOGGLE_VERTICES, "Snap to 2D Vertices", state.snap_vertices);
            checkbox_row(tree, pane, "ToggleGridBtn", "Show World Grid", state.show_grid);
            checkbox_row(tree, pane, "ToggleGizmosBtn", "Show Scene Gizmos", state.show_gizmos);
        }
        SettingsCategory::Scenes => crate::build_scenes::draw(tree, pane, state),
        SettingsCategory::TagsLayers => crate::state::tag_layers::build(tree, pane, state),
    }

    tree.add_child(split, pane);
    tree.add_child(dlg, split);
}

fn build_build_settings(tree: &mut UiTree, dlg: UiNodeId, state: &EditorState, mw: f32, h: f32) {
    let pane = tree.spawn(
        "BuildSettingsPane",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(mw),
            height: Some(h),
            gap: 10.0,
            pad: Some([16.0, 14.0, 16.0, 14.0]),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let hint = state.player_build.hint();
    let published = crate::player_build::published_player(state)
        .map(|player| format!("Built Player: {}", me_project::cache_paths::display(player)));
    if let Some(hint) = hint {
        let feedback = tree.spawn("BuildFailure", WidgetKind::Panel, UiStyle {
            direction: FlexDir::Column, gap: 2.0, flex_shrink: 0.0, ..Default::default()
        });
        let width = mw - 32.0;
        for (id, text, color, font) in [
            ("BuildFailure::summary", state.player_build.status.as_str(), pk::WARN, FontKind::SansSemibold),
            ("BuildFailure::hint", hint, pk::TEXT, FontKind::Sans),
        ] {
            let font_size = 11.5;
            let height = kit::wrapped_text_height(text, font_size, font, width).ceil() + 2.0;
            let label = tree.spawn(id, WidgetKind::Label { text: text.to_owned(), font_size }, UiStyle {
                width: Some(width), height: Some(height), text_color: color, font, flex_shrink: 0.0,
                ..Default::default()
            });
            tree.add_child(feedback, label);
        }
        tree.add_child(pane, feedback);
    }
    if let Some(message) = &published {
        let result = tree.spawn("BuildPublished", WidgetKind::Panel, UiStyle {
            direction: FlexDir::Column, gap: 4.0, flex_shrink: 0.0, ..Default::default()
        });
        let summary = kit::text(tree, "BuildPublished::summary", message, 11.5, pk::HI, FontKind::SansSemibold, Some(mw - 32.0));
        tree.add_child(result, summary);
        let actions = kit::row(tree, "BuildPublished::actions", 24.0, 6.0, [0.0, 0.0]);
        let (reveal_text, reveal_label) = match state.build_target {
            BuildTarget::WindowsX64 => ("Show in Explorer", "Show built Player in Explorer"),
            BuildTarget::MacOs => ("Show in Finder", "Show built Player in Finder"),
            _ => ("Show in Files", "Show built Player in the file manager"),
        };
        let reveal = kit::text_btn(tree, state, "BuildRevealPlayer", Some(ic::FOLDER_OPEN), reveal_text, false, 24.0, true, false, pk::TEXT);
        let copy = kit::text_btn(tree, state, "BuildCopyPlayerPath", None, "Copy Player Path", false, 24.0, true, false, pk::TEXT);
        tree.get_mut(reveal).unwrap().accessible_label = Some(reveal_label.into());
        tree.get_mut(copy).unwrap().accessible_label = Some("Copy built Player path".into());
        if matches!(state.build_target, BuildTarget::Linux | BuildTarget::MacOs) {
            let launch = kit::text_btn(tree, state, "BuildLaunchPlayer", None, "Launch", false, 24.0, true, false, pk::TEXT);
            tree.get_mut(launch).unwrap().accessible_label = Some("Launch built Player".into());
            tree.add_child(actions, launch);
        }
        tree.add_child(actions, reveal);
        tree.add_child(actions, copy);
        tree.add_child(result, actions);
        tree.add_child(pane, result);
    }
    crate::build_scenes::draw(tree, pane, state);

    let ph = kit::text(tree, "Build::ph", "PLATFORM TARGET", 10.5, pk::MUTED, FontKind::SansSemibold, None);
    tree.add_child(pane, ph);
    let plat_row = kit::row(tree, "BuildPlatRow", 66.0, 8.0, [0.0, 0.0]);
    let desktop = BuildTarget::default();
    for (id, glyph, target) in [
        (desktop.desktop_card(), ic::MONITOR_UP, desktop),
        ("BuildTarget_Wasm", ic::GLOBE, BuildTarget::WebWasm),
        ("BuildTarget_Android", ic::GAMEPAD_2, BuildTarget::AndroidApk),
    ] {
        let active = state.build_target == target;
        let card = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Column,
                flex_grow: 1.0,
                width: Some(0.0),
                height: Some(64.0),
                gap: 5.0,
                pad: Some([8.0, 8.0, 8.0, 8.0]),
                corner_radius: 6.0,
                border_width: 1.0,
                border_color: if active { pk::PINK } else { pk::INPUT_BORDER },
                fill_color: if active { pk::SEL } else if state.hovered == id { pk::HOVER } else { pk::INPUT },
                align_items: Some(Align::Center),
                justify: Some(Align::Center),
                ..Default::default()
            },
        );
        let gi = kit::icon(tree, format!("{id}::ic"), glyph, 18.0, if active { pk::PINK } else { pk::TEXT });
        let gl = tree.spawn(
            format!("{id}::lbl"),
            WidgetKind::Label { text: target.label().into(), font_size: 11.5 },
            UiStyle { width: Some(170.0), height: Some(16.0), text_color: if active { pk::WHITE } else { pk::TEXT }, text_align: TextAlign::Center, ellipsis: true, ..Default::default() },
        );
        tree.add_child(card, gi);
        tree.add_child(card, gl);
        tree.add_child(plat_row, card);
    }
    tree.add_child(pane, plat_row);

    let dev_row = kit::row(tree, "BuildDevRow", 24.0, 8.0, [0.0, 0.0]);
    let profile = match state.build_target {
        BuildTarget::WindowsX64 => "Windows uses the selected Player binary (fixed profile)",
        BuildTarget::Linux | BuildTarget::MacOs => "Uses the installed Player binary (fixed profile)",
        BuildTarget::WebWasm => "Development Build (debug WebAssembly)",
        BuildTarget::AndroidApk => "Development Build (debug signing). Release requires a configured keystore.",
    };
    if state.build_target.supports_profile() {
        let dev_cb = checkbox_box(tree, "BuildDevToggle", state.build_dev);
        tree.add_child(dev_row, dev_cb);
    }
    let dev_lbl = kit::text_grow(tree, "BuildDevRow::lbl", profile, 12.0, pk::HI, FontKind::Sans);
    tree.add_child(dev_row, dev_lbl);
    if state.build_target == BuildTarget::WebWasm {
        let enabled = !state.player_build.running();
        let toggle = checkbox_control(tree, "BuildWebSingleJsToggle", state.player_build.web_single_js(), enabled);
        tree.get_mut(toggle).unwrap().accessible_label = Some("Export as one game.js module".into());
        let label = kit::text(tree, "BuildWebSingleJsToggle::lbl", "Single JS", 12.0, if enabled { pk::HI } else { pk::MUTED }, FontKind::Sans, Some(56.0));
        tree.add_child(dev_row, toggle);
        tree.add_child(dev_row, label);
    }
    tree.add_child(pane, dev_row);
    if state.build_target == BuildTarget::WebWasm {
        let enabled = !state.player_build.running();
        let preset_row = kit::row(tree, "BuildWebPresetRow", 26.0, 8.0, [0.0, 0.0]);
        let preset_lbl = kit::text(tree, "BuildWebPresetRow::lbl", "Engine Features", 12.0, if enabled { pk::HI } else { pk::MUTED }, FontKind::Sans, Some(104.0));
        let preset_btn = if enabled {
            kit::text_btn(tree, state, "BuildWebPresetButton", None, state.player_build.web_preset().label(), false, 24.0, true, false, pk::HI)
        } else {
            let locked = kit::text(tree, "BuildWebPresetButton", state.player_build.web_preset().label(), 12.0, pk::MUTED, FontKind::Sans, Some(168.0));
            tree.get_mut(locked).unwrap().style.hit_test_transparent = true;
            locked
        };
        tree.get_mut(preset_btn).unwrap().accessible_label = Some("Cycle Web engine pruning preset".into());
        tree.add_child(preset_row, preset_lbl);
        tree.add_child(preset_row, preset_btn);
        tree.add_child(pane, preset_row);
    }

    crate::player_build::windows::draw(tree, pane, state);
    let output_row = kit::row(tree, "BuildOutputRow", 26.0, 6.0, [0.0, 0.0]);
    let parent = state.player_build.output_parent(&state.project_root);
    let out = format!("New build folder in {}", parent.map_or_else(|| "(choose a folder)".into(), |p| me_project::cache_paths::display(p)));
    let out_lbl = kit::text_grow(tree, "Build::out", &out, 11.5, pk::MUTED, FontKind::Mono);
    tree.add_child(output_row, out_lbl);
    if state.player_build.can_choose_output() {
        let browse = kit::text_btn(tree, state, "BuildOutputBrowse", None, "Choose Folder", false, 24.0, true, false, pk::TEXT);
        tree.add_child(output_row, browse);
    }
    tree.add_child(pane, output_row);
    let blocked = crate::player_build::blocked(state);
    if let Some(status) = blocked.or_else(|| {
        let status = state.player_build.status.as_str();
        (hint.is_none() && published.as_deref() != Some(status)).then_some(status)
    }) {
        let message = kit::text(tree, "Build::status", status, 11.5, pk::TEXT, FontKind::Sans, Some(mw - 36.0));
        tree.add_child(pane, message);
    }

    let sp = kit::spacer(tree, "Build::sp");
    tree.add_child(pane, sp);
    let foot = kit::row(tree, "BuildFoot", 32.0, 8.0, [0.0, 0.0]);
    let fsp = kit::spacer(tree, "BuildFoot::sp");
    tree.add_child(foot, fsp);
    let cancel = kit::text_btn(tree, state, "CloseModalBtn", None, "Close", false, 28.0, true, false, pk::TEXT);
    let build_label = if state.player_build.running() { "Building…" } else { "Build Player" };
    let build = if blocked.is_some() { kit::text(tree, "RunBuildBtn", build_label, 12.0, pk::MUTED, FontKind::Sans, Some(124.0)) } else { tree.spawn(
        "RunBuildBtn",
        WidgetKind::Button { label: "Build Player".into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(124.0),
            height: Some(28.0),
            corner_radius: 5.0,
            fill_color: pk::PINK,
            text_color: pk::WHITE,
            font: FontKind::SansSemibold,
            font_size: 12.0,
            text_align: TextAlign::Center,
            flex_shrink: 0.0,
            ..Default::default()
        },
    ) };
    tree.add_child(foot, cancel);
    if blocked.is_some() && let Some(node) = tree.get_mut(build) { node.style.hit_test_transparent = true; }
    tree.add_child(foot, build);
    tree.add_child(pane, foot);
    tree.add_child(dlg, pane);
}

pub(crate) const UNDO_HISTORY_PAGE_SIZE: usize = 12;

pub(crate) fn history_fingerprint(undo: &[(u64, String)], redo: &[(u64, String)]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for (stack, rows) in [(0u8, undo), (1u8, redo)] {
        hash ^= stack as u64;
        hash = hash.wrapping_mul(0x100000001b3);
        for (id, _) in rows {
            for byte in id.to_le_bytes() {
                hash ^= byte as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
        hash ^= rows.len() as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn build_undo_history(tree: &mut UiTree, dlg: UiNodeId, app: &App, state: &EditorState, mw: f32, h: f32) {
    let pane = tree.spawn(
        "UndoHistoryPane",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(mw), height: Some(h), gap: 8.0, pad: Some([14.0, 12.0, 14.0, 12.0]), flex_shrink: 0.0, ..Default::default() },
    );
    let (undo_labels, redo_labels) = app
        .world
        .get_resource::<TransactionLog>()
        .map(|l| (l.undo_labels(), l.redo_labels()))
        .unwrap_or_default();
    let locked = state.is_playing || state.code.debugger.paused.is_some() || app.world.get_resource::<TransactionLog>().is_none();
    let fingerprint = history_fingerprint(&undo_labels, &redo_labels);
    let total = undo_labels.len() + redo_labels.len();
    let pages = total.max(1).div_ceil(UNDO_HISTORY_PAGE_SIZE);
    let page = state.undo_history_page.min(pages.saturating_sub(1));

    let bar = kit::row(tree, "UndoHistBar", 28.0, 6.0, [0.0, 0.0]);
    let cnt = kit::text_grow(tree, "UndoHistBar::cnt", &format!("{} undo  ·  {} redo", undo_labels.len(), redo_labels.len()), 12.0, pk::MUTED, FontKind::Mono);
    let ub = kit::text_btn(tree, state, "UndoButton", Some(ic::UNDO_2), "Undo", false, 24.0, !locked && !undo_labels.is_empty(), false, if locked || undo_labels.is_empty() { pk::DIM } else { pk::HI });
    let rb = kit::text_btn(tree, state, "RedoButton", Some(ic::REDO_2), "Redo", false, 24.0, !locked && !redo_labels.is_empty(), false, if locked || redo_labels.is_empty() { pk::DIM } else { pk::HI });
    tree.add_child(bar, cnt);
    tree.add_child(bar, ub);
    tree.add_child(bar, rb);
    tree.add_child(pane, bar);

    let persist_bar = kit::row(tree, "UndoHistPersistBar", 24.0, 8.0, [0.0, 0.0]);
    let persist_btn = kit::text_btn(
        tree,
        state,
        "UndoHistPersistToggle",
        None,
        if state.persist_editor_history { "Persist History: ON" } else { "Persist History: OFF" },
        false,
        20.0,
        true,
        state.persist_editor_history,
        if state.persist_editor_history { pk::PINK } else { pk::TEXT },
    );
    let scene_key = crate::unified_history::scene_history_key(state.active_scene_path.as_deref(), &state.active_scene_name);
    let saved_count = crate::unified_history::saved_entry_count(app, &state.project_root, &scene_key);
    let saved_badge = kit::text_grow(
        tree,
        "UndoHistSavedBadge",
        &format!("Saved: {saved_count} / {}", crate::unified_history::MAX_PERSISTED_ENTRIES),
        11.0,
        pk::MUTED,
        FontKind::Mono,
    );
    tree.add_child(persist_bar, persist_btn);
    tree.add_child(persist_bar, saved_badge);
    tree.add_child(pane, persist_bar);

    let list = tree.spawn(
        "UndoHistList",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            flex_grow: 1.0,
            gap: 2.0,
            pad: Some([8.0, 6.0, 8.0, 6.0]),
            corner_radius: 5.0,
            border_width: 1.0,
            border_color: pk::LINE,
            fill_color: pk::TITLE,
            clip_children: true,
            ..Default::default()
        },
    );
    if undo_labels.is_empty() && redo_labels.is_empty() {
        let empty = kit::text(tree, "UndoHist::empty", "No transactions recorded yet — edit transforms or spawn objects to see Undo steps.", 12.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(list, empty);
    } else {
        let start = page * UNDO_HISTORY_PAGE_SIZE;
        // Newest first so the page opened after editing shows the current state.
        let undo_rows = undo_labels.iter().enumerate().rev().map(|(i, (id, label))| (false, i, *id, label.as_str()));
        let redo_rows = redo_labels.iter().enumerate().map(|(i, (id, label))| (true, i, *id, label.as_str()));
        for (redo, stack_index, tx_id, label) in redo_rows.chain(undo_rows).skip(start).take(UNDO_HISTORY_PAGE_SIZE) {
            let command = format!("UndoHistJump_{}_{}_{fingerprint:016x}", if redo { "redo" } else { "undo" }, tx_id);
            let can_jump = !locked;
            let current = !redo && stack_index + 1 == undo_labels.len();
            let direction = if current { "CURRENT" } else if redo { "REDO" } else { "UNDO" };
            let tag = app
                .world
                .get_resource::<TransactionLog>()
                .map_or("[Scene]", |log| crate::unified_history::entry_category_tag(log, redo, stack_index));
            let label = format!("{direction}  {tag}  #{tx_id}  {label}");
            let row = tree.spawn(command.clone(), WidgetKind::Button { label, hovered: state.hovered == command, pressed: false }, UiStyle {
                height: Some(24.0), flex_grow: 1.0, corner_radius: 4.0,
                fill_color: if current { pk::SEL } else if state.hovered == command { pk::HOVER } else { pk::CLEAR },
                text_color: if can_jump { pk::HI } else { pk::DIM }, text_align: TextAlign::Left,
                pad: Some([0.0, 8.0, 0.0, 8.0]), font: FontKind::Sans, font_size: 12.0,
                ..Default::default()
            });
            tree.add_child(list, row);
        }
    }
    tree.add_child(pane, list);
    let nav = kit::row(tree, "UndoHistPaging", 28.0, 6.0, [0.0, 0.0]);
    let prev = kit::text_btn(tree, state, "UndoHistPagePrev", None, "Previous", false, 24.0, page > 0, false, if page > 0 { pk::HI } else { pk::DIM });
    let status = kit::text_grow(tree, "UndoHistPageStatus", &format!("Page {} / {}", page + 1, pages), 11.0, pk::MUTED, FontKind::Mono);
    let next = kit::text_btn(tree, state, "UndoHistPageNext", None, "Next", false, 24.0, page + 1 < pages, false, if page + 1 < pages { pk::HI } else { pk::DIM });
    tree.add_child(nav, prev);
    tree.add_child(nav, status);
    tree.add_child(nav, next);
    tree.add_child(pane, nav);
    tree.add_child(dlg, pane);
}

#[cfg(test)]
#[path = "modal_windows/undo_history_tests.rs"]
mod undo_history_tests;
