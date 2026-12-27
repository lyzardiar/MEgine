//! Unity × PinK workspace shell:
//! - `40px` title bar: logo + Unity 7-menu bar (`File Edit Assets GameObject Component Window Help`),
//!   centered `Play | Pause | Step` transport + scene title (`*` dirty marker), Layout picker, window chrome
//! - True recursive `DockWorkspace` body (`dock_host`) + optional Activity Strip (`Window > Panels > Activity Strip`)
//! - Floating Dock Windows + live 5-way Dock Drop preview + Topmost cascading menus & modal dialogs
//! - `24px` status bar (errors / warnings / status / Play badge / FPS / GPU backend).

pub(crate) mod final_controls;
#[cfg(test)]
mod toolbar_tests;

use crate::dock_host::{attach_dock_drag_overlay, attach_floating_windows, build_dock_area};
use crate::kit;
use crate::menus::attach_active_popover;
use crate::modal_windows::attach_active_modal;
use crate::state::{ActiveModal, EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, Theme, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

const MENU_BAR_H: f32 = 26.0;
const TOOLBAR_H: f32 = 32.0;
pub const TITLE_H: f32 = MENU_BAR_H + TOOLBAR_H;
pub const STATUS_H: f32 = 22.0;
pub const ACT_W: f32 = 42.0;
pub const SPLIT: f32 = 3.0;

pub fn build_editor_ui_tree(
    _theme: &Theme,
    app: &mut App,
    state: &EditorState,
    width: f32,
    height: f32,
) -> UiTree {
    build_workspace(app, state, width, height, false, true)
}

pub(crate) fn build_live_editor_ui_tree(app: &mut App, state: &EditorState, width: f32, height: f32) -> UiTree {
    build_workspace(app, state, width, height, true, true)
}

pub(crate) fn layout_inspector_focus(app: &mut App, state: &mut EditorState, mut build: impl FnMut(&mut App, &EditorState) -> UiTree) -> UiTree {
    if state.external_projects.routed() { return build(app, state); }
    state.reconcile_entity_selection(app);
    crate::inspector_2d::inspector_sprite_shape_2d::actions::cancel_if_stale(state, app);
    crate::inspector_virtual_camera_2d::sync_preview_focus(app, state);
    let tree = build(app, state);
    let canvas_focus = crate::canvas_binding_ui::reconcile_focus(state);
    let stop_focus = std::mem::take(&mut state.skin2d.stop_focus_first)
        && state.focus_panel == crate::state::FocusPanel::Inspector && state.canvas_controls.focus.is_none()
        && crate::inspector_2d_actions::tab_field(state, app, false);
    let mixer_focus = crate::audio_mixer_input::reveal_focus(&tree, state);
    if canvas_focus || mixer_focus || crate::inspector_virtual_camera_2d::reveal_focus(&tree, state) || stop_focus
        || crate::inspector_skin2d::scroll_to_issue(&tree, state) { build(app, state) } else { tree }
}

/// Lay out view-only input against the current publication without advancing the Edit preview.
pub(crate) fn layout_published_workspace(app: &mut App, state: &EditorState, width: f32, height: f32) -> UiTree {
    build_workspace(app, state, width, height, false, false)
}

#[cfg(test)]
thread_local! {
    // Includes secondary layout passes in the finalization bucket.
    pub(crate) static WORKSPACE_TIMES: std::cell::Cell<([std::time::Duration; 3], usize)> =
        const { std::cell::Cell::new(([std::time::Duration::ZERO; 3], 0)) };
}

fn build_workspace(app: &mut App, state: &EditorState, width: f32, height: f32, live: bool, publish_composite: bool) -> UiTree {
    let _profile = crate::profiler_cpu::scope(crate::profiler_cpu::Scope::Workspace);
    #[cfg(test)]
    let start = std::time::Instant::now();
    if let Some(tree) = crate::external_project_ui::workspace(app, state, width, height) { return tree; }
    state.nav.link.diagnosis.borrow_mut().take();
    state.mixer.focus_order.borrow_mut().clear();
    crate::inspector_canvas_group_actions::AlphaDragSession::cancel_if_stale(state, app);
    crate::inspector_image_fill_actions::cancel_if_stale(state, app);
    crate::inspector_2d::inspector_ui_mask_actions::UiMaskCutoffDragSession::cancel_if_stale(state, app);
    crate::inspector_sprite_mask::CutoffDrag::cancel_if_stale(state, app);
    if app.world.resource::<me_ui_bridge::CanvasRuntime>().frame().view().is_none()
        && app.world.query::<&me_scene::UiCanvas>().iter(&app.world).next().is_some()
    {
        let slot = UiRect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 };
        let view = crate::game_input::sync_game_view(app, state, slot).1;
        app.world.resource_scope(|world, mut runtime: me_ecs::Mut<me_ui_bridge::CanvasRuntime>| crate::game_input::layout_game_canvas(world, &mut runtime, view));
    }
    let control_frame = state.active_inspected_entity().filter(|&e| app.world.get::<me_scene::RectMask2D>(e).is_some() || app.world.get::<me_scene::ScrollRect>(e).is_some())
        .map(|_| crate::inspector_canvas_control_actions::frame(app));
    *state.canvas_controls.frame.borrow_mut() = control_frame;
    crate::sprite_authoring_ui::begin_frame(state);
    crate::inspector_panel::prefab::clear_frame(state);
    if publish_composite { crate::composite_scene::refresh_edit_snapshot(app, state); }
    let mut tree = if live { UiTree::new_reusing_layout() } else { UiTree::new() };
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

    let title = build_title_bar(&mut tree, app, state, width);
    tree.add_child(root, title);

    let body_h = (height - TITLE_H - STATUS_H).max(200.0);
    let body = tree.spawn(
        "DockBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(width), height: Some(body_h), gap: 0.0, corner_radius: 0.0, ..Default::default() },
    );

    let act_offset = if state.show_activity_bar {
        let act = build_activity_bar(&mut tree, state, body_h);
        tree.add_child(body, act);
        ACT_W
    } else {
        0.0
    };

    let work_w = (width - act_offset).max(320.0);
    tree.add_child(root, body);

    state.sorting_scene.status.borrow_mut().take();
    state.rect_tool_status.borrow_mut().take();
    state.rect_layout_status.borrow_mut().take();
    crate::sorting_group_gizmos::clear_view(state);
    state.lighting_game_tooltip.set(None);
    build_dock_area(&mut tree, body, app, state, [act_offset, TITLE_H], work_w, body_h);

    if !state.dock.floating.is_empty() {
        attach_floating_windows(&mut tree, root, app, state, width, height);
    }
    let status = build_status_bar(&mut tree, app, state, width);
    tree.add_child(root, status);
    if state.dock_drag.is_some() {
        attach_dock_drag_overlay(&mut tree, root, state);
    }
    if state.active_modal != ActiveModal::None && !crate::modal_windows::blocks_workspace(state) {
        attach_active_modal(&mut tree, root, app, state, width, height);
    }

    crate::tile_palette::sync(state, app);
    crate::tile_palette::attach_create_dialog(&mut tree, root, state, width, height);
    crate::rule_tile_ui::attach_create(&mut tree, root, state, width, height);
    crate::inspector_particle_2d::attach(&mut tree, root, state, [width, height]);
    crate::inspector_particle_3d::attach(&mut tree, root, state, [width, height]);
    tree.set_root(root);
    #[cfg(test)]
    let layout = std::time::Instant::now();
    compute_workspace_layout(&mut tree, width, height);
    #[cfg(test)]
    let finalize = std::time::Instant::now();
    if crate::inspector_2d::finalize_rect_clamp(&mut tree, app, state) { compute_workspace_layout(&mut tree, width, height); }

    crate::inspector_panel::script_input::register_tab_order(&mut tree, state);
    if crate::inspector_panel::script_console::place_inspector_reveal(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::sprite_authoring_ui::clamp_scroll(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::lighting_panel::clamp_scroll(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::inspector_camera_stack_2d::reveal(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::inspector_lod_group::reveal(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::inspector_camera_follow_2d::input::reveal(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::inspector_2d::adaptive::reveal(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::rule_tile_variant::ui::reveal(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::inspector_2d::inspector_ui_mask::reveal_image(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::particle_preview::reveal_inspector(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    let prefab_reveal = if find_rect(&tree, crate::inspector_panel::nested_asset::ANCHOR).is_some() {
        crate::inspector_panel::nested_asset::place_focus(&mut tree, state)
    } else { crate::inspector_panel::prefab::place_focus(&mut tree, app, state) };
    if prefab_reveal { compute_workspace_layout(&mut tree, width, height); }
    if crate::inspector_anim2d::blend::layout(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::physics_2d::reveal_focus(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if crate::inspector_particle_3d::reveal(&mut tree, state) { compute_workspace_layout(&mut tree, width, height); }
    if let Some(rect) = find_rect(&tree, "scene_view") {
        state.lighting_view_origin.set([rect.x, rect.y]);
        if rect.width > 0.0 && rect.height > 0.0 { state.scene_view_aspect.set(rect.width / rect.height); }
    }
    let focus = crate::profiler_cpu::scope(crate::profiler_cpu::Scope::InspectorFocus);
    crate::inspector_components::physics_3d::register_focus(&mut tree, state);
    crate::physics_2d::register_focus(&mut tree, app, state);
    crate::inspector_skin2d::register_focus(&tree, state);
    crate::inspector_font_ui::register_focus(&tree, state);
    let mut tab_order = state.canvas_tab_order.borrow_mut();
    let (viewport, fields) = &mut *tab_order;
    fields.clear();
    let settings = state.active_modal == ActiveModal::ProjectSettings;
    let bounds = if settings { find_rect(&tree, "SettingsPane") } else { find_rect(&tree, "InspectorBody") };
    if let Some(body) = bounds {
        *viewport = body;
        fields.extend(tree.iter().filter_map(|(_, node)| {
            use crate::inspector_canvas_control_actions as canvas;
            if !settings && crate::gpu_profiler_ui::is_timeline(&node.name) { return None; }
            if !settings && !node.style.hit_test_transparent && matches!(node.kind, WidgetKind::Button { .. }) && node.name != "CanvasEdit_OrderInLayer" && crate::insp_widgets::shared_tab_control(&node.name) {
                return Some((node.name.clone(), node.computed_rect));
            }
            if !settings && !state.is_playing && !node.style.hit_test_transparent && crate::inspector_raw_image::tab_control(&node.name) { return Some((node.name.clone(), node.computed_rect)); }
            if !settings && !state.is_playing && !node.style.hit_test_transparent && crate::inspector_image_fill::gradient::tab_control(&node.name) { return Some((node.name.clone(), node.computed_rect)); }
            if !settings && matches!(node.kind, WidgetKind::Button { .. }) && crate::inspector_event_trigger::tab_control(&node.name) { return Some((node.name.clone(), node.computed_rect)); }
            if !settings && !node.style.hit_test_transparent && crate::inspector_virtual_list::input::is_field(&node.name) { return Some((node.name.clone(), node.computed_rect)); }
            if !settings && (node.name == crate::canvas_layout_actions::aspect::PICK || crate::inspector_tilemap::tab_control(&node.name) && !node.style.hit_test_transparent) && matches!(node.kind, WidgetKind::Button { .. }) { return Some((node.name.clone(), node.computed_rect)); }
            if !settings && matches!(node.kind, WidgetKind::Button { .. }) && crate::inspector_2d::adaptive::control(&node.name) { return Some((node.name.clone(), node.computed_rect)); }
            if !settings && matches!(node.kind, WidgetKind::Button { .. }) && (crate::canvas_binding_ui::tab_control(&node.name) || canvas::is_field(&node.name) || canvas::is_check(&node.name) || crate::inspector_2d::text_overflow::tab_control(&node.name) || crate::inspector_image_fill_actions::is_control(&node.name) || crate::inspector_graphic_effects::tab_control(state, &node.name) || crate::inspector_panel::trail::tab_control(state, &node.name) || crate::inspector_standard_control_actions::is_scrollbar_control(&node.name) || crate::inspector_canvas_sprite_swap::tab_control(&node.name)) {
                return Some((node.name.clone(), node.computed_rect));
            }
            if !settings && matches!(node.kind, WidgetKind::Button { .. }) && crate::inspector_skin2d::swap::tab_control(&node.name) {
                return Some((node.name.clone(), node.computed_rect));
            }
            let field = node.name.strip_prefix("CanvasEdit_").or_else(|| crate::lighting_2d_actions::input_id(&node.name)).filter(|name| !name.contains("::"))?;
            use crate::inspector_image_fill_actions::{alpha, slicing};
            if matches!(field, alpha::FIELD | slicing::FIELD) && !matches!(node.kind, WidgetKind::Button { .. }) { return None; }
            if node.style.hit_test_transparent && (state.inspected_entities().len() > 1 || field == "UiText" || field.starts_with("InlineSprite")) { return None; }
            if field.starts_with("Lighting2dIntensity@") { return None; }
            if matches!(node.kind, WidgetKind::Panel) && (field.starts_with("Layout") || field.starts_with("Rect") || field.starts_with("Anchor") || field == crate::canvas_layout_actions::aspect::RATIO) { return None; }
            if settings != field.starts_with("P2_Gravity_") { return None; }
            Some((field.to_owned(), node.computed_rect))
        }));
        crate::insp_widgets::sort_tab_rows(fields);
        crate::inspector_standard_control_actions::order_scrollbar_header(fields, |(id, _)| id);
        use crate::inspector_image_fill_actions::{AMOUNT, SLIDER};
        if let (Some(amount), Some(slider)) = (fields.iter().position(|(id, _)| id == AMOUNT), fields.iter().position(|(id, _)| id == SLIDER))
            && amount < slider {
            fields[amount..=slider].rotate_right(1);
        }
    }
    drop(tab_order);
    if state.focus_panel == crate::state::FocusPanel::Inspector
        && let Some(id) = state.canvas_controls.focus.as_deref()
        && (crate::insp_widgets::shared_tab_control(id) || crate::inspector_2d::adaptive::control(id) || crate::canvas_binding_ui::tab_control(id) || matches!(id, "Fold_UiScrollbar" | "Menu_UiScrollbar") || crate::inspector_2d::text_overflow::tab_control(id) || crate::inspector_event_trigger::tab_control(id) || crate::inspector_raw_image::tab_control(id)) {
        crate::inspector_canvas_controls::highlight_check(&mut tree, state, id);
    }
    if let (Some(c), Some(b)) = (find_rect(&tree, "InspectorContent"), find_rect(&tree, "InspectorBody")) {
        crate::panels::set_scroll_max(state, 3, c.height - b.height + 16.0);
    }
    drop(focus);
    crate::timeline_2d_panel::attach_banner(&mut tree, root, state);
    crate::timeline_2d_panel::attach_picker(&mut tree, root, state, width, height);
    if state.anim2d.slice_picker_anchor.is_some() && state.open_menu != OpenMenu::None { compute_workspace_layout(&mut tree, width, height); }
    if state.open_menu != OpenMenu::None {
        attach_active_popover(&mut tree, root, app, state, width, height);
    }
    let lighting_tooltip = state.open_menu == OpenMenu::None && crate::lighting_2d_panel::attach_tooltip(&mut tree, root, app, state, width, height);
    let animator_tooltip = crate::inspector_anim2d::blend::tooltip(&mut tree, root, state, [width, height]);
    let tile_tooltip = crate::inspector_panel::tile_inspector_ui::attach_tooltip(&mut tree, root, state, [width, height]);
    let audio_tooltip = state.open_menu == OpenMenu::None && crate::state::audio::importer_ui::tooltip(&mut tree, root, app, state, [width, height]);
    let rule_tooltip = crate::rule_tile_ui::attach_tooltip(&mut tree, root, state, [width, height]);
    let atlas_tooltip = crate::sprite_atlas_ui::attach_tooltip(&mut tree, root, state, [width, height]);
    let palette_tooltip = crate::tile_palette::attach_tooltip(&mut tree, root, state, [width, height]);
    let canvas_tooltip = crate::inspector_canvas_controls::attach_tooltip(&mut tree, root, app, state, [width, height]);
    let locale_tooltip = crate::localization_preview::tooltip(&mut tree, root, state, [width, height]);
    let camera_stack_feedback = crate::inspector_camera_stack_2d::decorate(&mut tree, root, app, state, [width, height]);
    let hierarchy_overlay = crate::hierarchy_reparent::overlay(&mut tree, root, state, app, [width, height]);
    let hierarchy_tooltip = !hierarchy_overlay && !lighting_tooltip && state.open_menu == OpenMenu::None && crate::hierarchy_reparent::attach_tooltip(&mut tree, root, app, state, [width, height]);
    if hierarchy_overlay || hierarchy_tooltip || crate::tool_state::frame_debugger_panel::attach_tooltip(&mut tree, root, state, [width, height]) || camera_stack_feedback || palette_tooltip || rule_tooltip || tile_tooltip || atlas_tooltip || canvas_tooltip || lighting_tooltip || audio_tooltip
        || locale_tooltip || animator_tooltip || state.open_menu != OpenMenu::None || state.anim2d.slice_picker_anchor.is_some() || state.anim2d.preview.is_some()
    {
        compute_workspace_layout(&mut tree, width, height);
    }
    let canvas_mask = crate::viewport_tabs::canvas_image_mask_gizmos::attach(&mut tree, app, state);
    let sprite_mask = live && crate::scene_sprite_mask_overlay::attach(&mut tree, app, state);
    if canvas_mask || sprite_mask { compute_workspace_layout(&mut tree, width, height); }
    crate::state::audio::input::remember_geometry(state, &tree);
    let controls = final_controls::FinalControls::collect_and_finalize_strokes(&mut tree);
    crate::inspector_particle_2d::register_published_focus(&mut tree, state, &controls);
    crate::inspector_particle_3d::register_focus(&mut tree, state, &controls);
    crate::nav_panel::register_focus(&tree, state, &controls);
    crate::nav_actions::link::input::register_focus(&tree, state, &controls);
    crate::sprite_authoring_ui::register(&mut tree, state);
    if crate::sprite_authoring_ui::attach_hint(&mut tree, root, state, [width, height]) { compute_workspace_layout(&mut tree, width, height); }
    if crate::external_project_ui::attach(&mut tree, root, state, width, height) { compute_workspace_layout(&mut tree, width, height); }
    if crate::modal_windows::blocks_workspace(state) {
        attach_active_modal(&mut tree, root, app, state, width, height);
        compute_workspace_layout(&mut tree, width, height);
    }
    crate::gpu_profiler_ui::finalize_timeline_hover(&mut tree, state);
    #[cfg(test)]
    WORKSPACE_TIMES.with(|timing| {
        let ([create, solve, finish], count) = timing.get();
        timing.set(([create + (layout - start), solve + (finalize - layout), finish + finalize.elapsed()], count + 1));
    });
    tree
}

fn compute_workspace_layout(tree: &mut UiTree, width: f32, height: f32) {
    crate::profiler_cpu::measure(crate::profiler_cpu::Scope::WorkspaceLayout, || tree.compute_layout(width, height));
}

pub fn find_rect(tree: &UiTree, name: &str) -> Option<UiRect> {
    tree.iter().find(|(_, n)| n.name == name).map(|(_, n)| n.computed_rect)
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

/// The presented runtime scene is independent of the document restored on Stop.
pub(crate) fn runtime_scene_name<'a>(app: &'a App, state: &EditorState) -> Option<&'a str> {
    if !state.is_playing { return None; }
    app.world.get_resource::<me_script::SceneSwitchQueue>()
        .map(|queue| queue.current.name.as_str()).filter(|name| !name.is_empty())
}

fn toolbar_btn(
    tree: &mut UiTree,
    state: &EditorState,
    id: &str,
    glyph: char,
    w: f32,
    h: f32,
    active: bool,
    enabled: bool,
    radius: f32,
    bordered: bool,
    active_fill: [f32; 4],
    icon_color: [f32; 4],
) -> UiNodeId {
    let hov = enabled && state.hovered == id;
    let fill = if active {
        active_fill
    } else if hov {
        pk::TOOLBAR_BTN_HOVER
    } else {
        pk::TOOLBAR_BTN
    };
    let b = tree.spawn(
        id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            width: Some(w),
            height: Some(h),
            corner_radius: radius,
            border_width: if bordered { 1.0 } else { 0.0 },
            border_color: pk::BTN_BORDER,
            fill_color: fill,
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let fg = if !enabled { pk::DIM } else if active { pk::WHITE } else { icon_color };
    let ic = kit::icon(tree, format!("{id}::ic"), glyph, 13.0, fg);
    tree.add_child(b, ic);
    b
}

fn build_title_bar(tree: &mut UiTree, app: &App, state: &EditorState, w: f32) -> UiNodeId {
    let root_bg = if state.is_playing { pk::TITLE_PLAY } else { pk::TITLE };
    let menu_bg = if state.is_playing { pk::TITLE_PLAY } else { pk::MENU_BAR };
    let toolbar_bg = if state.is_playing { pk::TITLE_PLAY } else { pk::TAB_BAR };
    let root = tree.spawn(
        "TitleBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(TITLE_H),
            gap: 0.0,
            corner_radius: 0.0,
            fill_color: root_bg,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    // Row 1: Unity native-style Menu & Title Bar (26px)
    let menu_bar = tree.spawn(
        "MenuBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(MENU_BAR_H),
            gap: 1.0,
            pad: Some([8.0, 0.0, 0.0, 0.0]),
            corner_radius: 0.0,
            fill_color: menu_bg,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let logo = tree.spawn(
        "BrandLogo",
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            width: Some(18.0),
            height: Some(18.0),
            corner_radius: 3.0,
            fill_color: pk::SIDE,
            border_width: 1.0,
            border_color: pk::LINE,
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let logo_ic = kit::icon(tree, "BrandLogo::ic", ic::BOX, 12.0, pk::HI);
    tree.add_child(logo, logo_ic);
    tree.add_child(menu_bar, logo);
    let brand_gap = kit::fixed(tree, "BrandGap", 5.0, 1.0);
    tree.add_child(menu_bar, brand_gap);

    let menus = [
        ("Menu_File", "File", OpenMenu::File),
        ("Menu_Edit", "Edit", OpenMenu::Edit),
        ("Menu_Assets", "Assets", OpenMenu::Assets),
        ("Menu_GameObject", "GameObject", OpenMenu::GameObject),
        ("Menu_Component", "Component", OpenMenu::Component),
        ("Menu_Window", "Window", OpenMenu::Window),
        ("Menu_Help", "Help", OpenMenu::Help),
    ];
    for (id, label, menu) in menus {
        let b = kit::text_btn(tree, state, id, None, label, false, 22.0, false, state.open_menu == menu, pk::TEXT);
        tree.add_child(menu_bar, b);
    }

    let scene = state.active_scene_name.trim_end_matches(".ron").trim_end_matches(".mscene");
    let dirty = if state.scene_dirty { "*" } else { "" };
    let title_text = if w < 820.0 {
        String::new()
    } else {
        runtime_scene_name(app, state).map_or_else(
            || format!("{scene}{dirty} — MEngine"),
            |runtime| format!("{runtime} · Play — MEngine"),
        )
    };
    let drag = tree.spawn(
        "TitleDragArea",
        WidgetKind::Label { text: title_text, font_size: 11.5 },
        UiStyle {
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(MENU_BAR_H),
            pad: Some([12.0, 0.0, 12.0, 0.0]),
            text_color: pk::MUTED,
            text_align: TextAlign::Center,
            ellipsis: true,
            ..Default::default()
        },
    );
    tree.add_child(menu_bar, drag);

    let window_button_width = if w < 720.0 { 34.0 } else { 44.0 };
    for (id, glyph) in [("WinMinBtn", ic::MINUS), ("WinMaxBtn", ic::SQUARE), ("WinCloseBtn", ic::X)] {
        let hov = state.hovered == id;
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                width: Some(window_button_width),
                height: Some(MENU_BAR_H),
                corner_radius: 0.0,
                fill_color: if hov { if id == "WinCloseBtn" { pk::CLOSE_HOVER } else { pk::HOVER } } else { pk::CLEAR },
                align_items: Some(Align::Center),
                justify: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let i = kit::icon(tree, format!("{id}::ic"), glyph, if glyph == ic::SQUARE { 10.5 } else { 13.5 }, pk::TEXT);
        tree.add_child(b, i);
        tree.add_child(menu_bar, b);
    }
    let menu_line = tree.spawn(
        "MenuBar::line",
        WidgetKind::Panel,
        UiStyle {
            width: Some(w),
            height: Some(1.0),
            fill_color: pk::TITLE,
            corner_radius: 0.0,
            absolute_pos: Some([0.0, MENU_BAR_H - 1.0]),
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(menu_bar, menu_line);
    tree.add_child(root, menu_bar);

    // Row 2: Dedicated Unity Main Toolbar (32px) — Left Quick Actions | Center Play/Pause/Step | Right History/Settings/Layout
    let toolbar = tree.spawn(
        "MainToolbar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(TOOLBAR_H),
            gap: 6.0,
            pad: Some([8.0, 0.0, 8.0, 0.0]),
            corner_radius: 0.0,
            fill_color: toolbar_bg,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    if w >= 520.0 {
        let save = toolbar_btn(
            tree,
            state,
            "Toolbar_SaveBtn",
            ic::SAVE,
            26.0,
            22.0,
            false,
            true,
            3.0,
            true,
            pk::ACCENT_FILL,
            if state.scene_dirty { pk::ACCENT } else { pk::TEXT },
        );
        tree.get_mut(save).unwrap().accessible_label = Some("Save Scene".into());
        tree.add_child(toolbar, save);

        let tx_log = app.world.get_resource::<me_scene::TransactionLog>();
        let can_undo = !state.is_playing && tx_log.is_some_and(|l| l.undo_len() > 0);
        let can_redo = !state.is_playing && tx_log.is_some_and(|l| l.redo_len() > 0);
        let undo_group = tree.spawn(
            "ToolbarUndoGroup",
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Row,
                width: Some(55.0),
                height: Some(22.0),
                gap: 0.0,
                pad: Some([1.0, 0.0, 1.0, 0.0]),
                corner_radius: 3.0,
                border_width: 1.0,
                border_color: pk::BTN_BORDER,
                fill_color: pk::TOOLBAR_BTN,
                clip_children: true,
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let undo_b = toolbar_btn(tree, state, "Toolbar_UndoBtn", ic::UNDO_2, 26.0, 20.0, false, can_undo, 0.0, false, pk::ACCENT_FILL, pk::TEXT);
        tree.get_mut(undo_b).unwrap().accessible_label = Some("Undo".into());
        let sep = kit::vsep(tree, "ToolbarUndoGroup::sep", 20.0);
        let redo_b = toolbar_btn(tree, state, "Toolbar_RedoBtn", ic::REDO_2, 26.0, 20.0, false, can_redo, 0.0, false, pk::ACCENT_FILL, pk::TEXT);
        tree.get_mut(redo_b).unwrap().accessible_label = Some("Redo".into());
        tree.add_child(undo_group, undo_b);
        tree.add_child(undo_group, sep);
        tree.add_child(undo_group, redo_b);
        tree.add_child(toolbar, undo_group);
    }

    let toolbar_sp = kit::spacer(tree, "MainToolbar::sp");
    tree.add_child(toolbar, toolbar_sp);

    // Centered Unity Play | Pause | Step segmented control
    let transport_w = 100.0;
    let transport_x = ((w - transport_w) * 0.5).max(8.0);
    let pill = tree.spawn(
        "PlayTransportPill",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(transport_w),
            height: Some(24.0),
            gap: 0.0,
            pad: Some([1.0, 0.0, 1.0, 0.0]),
            corner_radius: 3.0,
            border_width: 1.0,
            fill_color: pk::TOOLBAR_BTN,
            border_color: pk::BTN_BORDER,
            clip_children: true,
            absolute_pos: Some([transport_x, 4.0]),
            align_items: Some(Align::Center),
            ..Default::default()
        },
    );
    let play = toolbar_btn(
        tree,
        state,
        "PlayButton",
        if state.is_playing { ic::SQUARE } else { ic::PLAY },
        32.0,
        22.0,
        state.is_playing,
        true,
        0.0,
        false,
        pk::ACCENT_FILL,
        pk::TEXT,
    );
    if state.canvas_controls.focus.as_deref() == Some("PlayButton") {
        tree.set_style(play, UiStyle { border_width: 1.0, border_color: pk::HI, ..tree.get(play).unwrap().style });
    }
    let sep1 = kit::vsep(tree, "PlayTransportPill::s1", 22.0);
    let pause_active = state.is_paused || state.script_debug.paused.is_some();
    let pause = toolbar_btn(
        tree,
        state,
        "PauseButton",
        ic::PAUSE,
        32.0,
        22.0,
        pause_active,
        true,
        0.0,
        false,
        if state.script_debug.paused.is_some() { pk::WARN } else { pk::ACCENT_FILL },
        pk::TEXT,
    );
    let sep2 = kit::vsep(tree, "PlayTransportPill::s2", 22.0);
    let step = toolbar_btn(
        tree,
        state,
        "StepButton",
        ic::ARROW_RIGHT,
        32.0,
        22.0,
        false,
        true,
        0.0,
        false,
        pk::ACCENT_FILL,
        if state.is_playing { pk::HI } else { pk::TEXT },
    );
    for ch in [play, sep1, pause, sep2, step] {
        tree.add_child(pill, ch);
    }
    tree.add_child(toolbar, pill);

    // Right Unity toolbar actions: Undo History, Settings, Layout dropdown
    if w >= 720.0 {
        let hist = toolbar_btn(
            tree,
            state,
            "Toolbar_UndoHistoryBtn",
            ic::HISTORY,
            26.0,
            22.0,
            state.active_modal == ActiveModal::UndoHistory,
            true,
            3.0,
            true,
            pk::ACCENT_FILL,
            pk::TEXT,
        );
        tree.get_mut(hist).unwrap().accessible_label = Some("Undo History".into());
        tree.add_child(toolbar, hist);

        let settings = toolbar_btn(
            tree,
            state,
            "Toolbar_SettingsBtn",
            ic::SETTINGS,
            26.0,
            22.0,
            state.active_modal == ActiveModal::ProjectSettings,
            true,
            3.0,
            true,
            pk::ACCENT_FILL,
            pk::TEXT,
        );
        tree.get_mut(settings).unwrap().accessible_label = Some("Project Settings".into());
        tree.add_child(toolbar, settings);
    }

    let layout_active = state.open_menu == OpenMenu::Layout;
    let layout_btn = if w < 560.0 {
        let b = toolbar_btn(tree, state, "LayoutMenuBtn", ic::COLUMNS_2, 26.0, 22.0, layout_active, true, 3.0, true, pk::SEL, pk::TEXT);
        tree.get_mut(b).unwrap().accessible_label = Some(format!("Layout: {}", state.layout.label()));
        b
    } else {
        let b = kit::text_btn(tree, state, "LayoutMenuBtn", Some(ic::COLUMNS_2), state.layout.label(), true, 22.0, true, layout_active, pk::TEXT);
        if !layout_active {
            let fill = if state.hovered == "LayoutMenuBtn" { pk::TOOLBAR_BTN_HOVER } else { pk::TOOLBAR_BTN };
            tree.set_style(b, UiStyle { fill_color: fill, ..tree.get(b).unwrap().style });
        }
        b
    };
    tree.add_child(toolbar, layout_btn);

    let line = tree.spawn(
        "TitleBar::line",
        WidgetKind::Panel,
        UiStyle {
            width: Some(w),
            height: Some(1.0),
            fill_color: if state.is_playing { pk::ACCENT } else { pk::TITLE },
            corner_radius: 0.0,
            absolute_pos: Some([0.0, TOOLBAR_H - 1.0]),
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(toolbar, line);
    tree.add_child(root, toolbar);
    root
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
    for (id, glyph, tab_id) in [
        ("Win_Hierarchy", ic::LIST, "hierarchy"),
        ("Win_Project", ic::FILES, "project"),
        ("Win_Console", ic::TERMINAL, "console"),
        ("Win_Profiler", ic::ACTIVITY, "profiler"),
        ("Win_Lighting", ic::SUN, "lighting"),
        ("Win_Chat", ic::SPARKLES, "copilot"),
    ] {
        let active = state.dock.is_tab_active(tab_id);
        let hov = state.hovered == id;
        let b = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle { width: Some(ACT_W), height: Some(40.0), corner_radius: 0.0, align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default() },
        );
        let color = if active { pk::PINK } else if hov { pk::HI } else { pk::ACTIVITY_ICON };
        let i = kit::icon(tree, format!("{id}::ic"), glyph, 18.0, color);
        tree.add_child(b, i);
        tree.add_child(bar, b);
    }
    bar
}

fn build_status_bar(tree: &mut UiTree, app: &App, state: &EditorState, w: f32) -> UiNodeId {
    let bg = if state.is_playing { pk::TITLE_PLAY } else { pk::CANVAS };
    let bar = tree.spawn(
        "StatusBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(STATUS_H),
            gap: 8.0,
            pad: Some([10.0, 0.0, 12.0, 0.0]),
            corner_radius: 0.0,
            fill_color: bg,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let top_l = tree.spawn(
        "StatusBar::line",
        WidgetKind::Panel,
        UiStyle { width: Some(w), height: Some(1.0), fill_color: pk::TITLE, absolute_pos: Some([0.0, 0.0]), hit_test_transparent: true, ..Default::default() },
    );
    tree.add_child(bar, top_l);

    let mut errs = 0usize;
    let mut warns = 0usize;
    for e in &state.console_logs {
        match e.level {
            "ERR" => errs += 1,
            "WARN" => warns += 1,
            _ => {}
        }
    }
    let prob = tree.spawn(
        "StatusProblemsBtn",
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            width: Some(74.0),
            height: Some(20.0),
            gap: 4.0,
            corner_radius: 3.0,
            fill_color: if state.hovered == "StatusProblemsBtn" { pk::HOVER } else { pk::CLEAR },
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let ei = kit::icon(tree, "StatusProblemsBtn::ei", ic::CIRCLE_X, 12.0, if errs > 0 { pk::ERR } else { pk::MUTED });
    let et = kit::text(tree, "StatusProblemsBtn::en", &errs.to_string(), 11.0, pk::TEXT, FontKind::Mono, None);
    let wi = kit::icon(tree, "StatusProblemsBtn::wi", ic::TRIANGLE_ALERT, 12.0, if warns > 0 { pk::WARN } else { pk::MUTED });
    let wt = kit::text(tree, "StatusProblemsBtn::wn", &warns.to_string(), 11.0, pk::TEXT, FontKind::Mono, None);
    for n in [ei, et, wi, wt] {
        tree.add_child(prob, n);
    }
    tree.add_child(bar, prob);

    let brush_status = crate::skinning_3d::hover_status(state, app).or_else(|| crate::script_debug_ui::status_hover(state, w)).or_else(|| state.sorting_scene.status.borrow().clone()).or_else(|| state.tile_brush.status(app, state));
    let bone_path = crate::timeline_2d_bones::hover_status(state, &app.world);
    let prefab = crate::inspector_panel::prefab::hover_status(app, state);
    let material = crate::asset_db::creation::physics_material_2d::hover_status(state);
    let rect_tool_status = state.rect_tool_status.borrow();
    let layout_status = state.rect_layout_status.borrow();
    let message = rect_tool_status.as_deref().or(layout_status.as_deref()).or(brush_status.as_deref()).or(bone_path.as_deref())
        .or(prefab.as_deref()).or(material.as_deref()).unwrap_or(&state.status_message);
    let warning = rect_tool_status.is_some() || layout_status.is_some() || material.is_some() || state.status_message == crate::inspector_panel::prefab::TOP_LOCK;
    let msg = kit::text_grow(tree, "StatusMsg", message, 11.5, if warning { pk::WARN } else { pk::TEXT }, FontKind::Sans);
    tree.add_child(bar, msg);

    if rect_tool_status.is_none() && layout_status.is_none()
        && let Some((message, rest)) = brush_status.as_deref().and_then(|status| status.split_once(" · Fallback → ")) {
        if let Some(node) = tree.get_mut(msg) && let WidgetKind::Label { text, .. } = &mut node.kind { message.clone_into(text); }
        let (base, tail) = rest.split_once(" · ").map_or((rest, None), |(base, tail)| (base, Some(tail)));
        let label = kit::text(tree, "StatusMsg::tile_fallback", &format!("Fallback → {base}"), 11.5, pk::WARN, FontKind::Sans, None);
        tree.add_child(bar, label);
        if let Some(tail) = tail {
            let label = kit::text(tree, "StatusMsg::tile_stroke", tail, 11.5, pk::TEXT, FontKind::Sans, None);
            tree.add_child(bar, label);
        }
    }

    if w >= 800.0 && let Some(name) = runtime_scene_name(app, state) {
        let scene = kit::text(tree, "PlayRuntimeSceneBar", name, 11.0, pk::HI, FontKind::Sans, Some(128.0));
        tree.add_child(bar, scene);
    }
    let debug = crate::script_debug_ui::build_status_pill(tree, state, w);
    tree.add_child(bar, debug);
    if let Some(badge) = crate::script_debug_ui::play_badge(tree, state, w) { tree.add_child(bar, badge); }
    let gpu = (w >= 1100.0 && !state.gpu_label.is_empty()).then(|| kit::text(tree, "StatusGpu", &state.gpu_label, 11.0, pk::MUTED, FontKind::Sans, None));
    let row = tree.get(bar).unwrap();
    let [left, _, right, _] = row.style.padding_sides();
    let occupied: f32 = row.children.iter().copied().chain(gpu).filter_map(|id| tree.get(id))
        .filter(|node| node.style.absolute_pos.is_none()).map(|node| node.style.width.unwrap_or_default() + row.style.gap).sum();
    let available = w - left - right - occupied;
    // A missing sample and a live reading must reserve exactly the same space.
    let full_w = kit::measure("0000 FPS  0000.00 ms CPU", 11.0, FontKind::Mono) + 2.0;
    let compact = available < full_w;
    let perf_w = if compact { kit::measure("0000 FPS", 11.0, FontKind::Mono) + 2.0 } else { full_w };
    if available < perf_w {
        for id in tree.get(bar).unwrap().children.clone().into_iter().chain(gpu) {
            let style = &mut tree.get_mut(id).unwrap().style;
            if id == debug || id == msg || style.absolute_pos.is_some() { continue; }
            style.flex_shrink = 2.0;
            style.clip_children = true;
        }
    }
    let draw = |label: Option<&str>| {
        let color = if label.is_some() { pk::HI } else { pk::MUTED };
        let p = kit::text(tree, "StatusPerf", label.unwrap_or("— FPS"), 11.0, color, FontKind::Mono, Some(perf_w));
        tree.get_mut(p).unwrap().style.flex_shrink = 0.0;
        tree.add_child(bar, p);
    };
    let now = std::time::Instant::now();
    if compact { state.with_editor_fps_label(now, draw); } else { state.with_frame_status_label(now, draw); }
    if let Some(gpu) = gpu { tree.add_child(bar, gpu); }
    bar
}
