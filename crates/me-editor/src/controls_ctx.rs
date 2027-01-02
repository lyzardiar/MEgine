//! Hit-testing, cascading menu hover routing, 5-way Dock drop-zone math, and zero-blind-spot right-click dispatch.

use crate::control_actions::{parse_dock_tab_id, zoom_camera};
use crate::dock_host::DOCK_TAB_H;
use crate::inspector_actions::comp_from_trigger;
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
#[cfg(test)]
use me_render::MeshRenderer;
use me_ui::{DockDropZone, UiNodeId, UiRect, UiTree};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};

pub(crate) fn inspector_pointer(tree: &UiTree, point: [f32; 2], button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    crate::inspector_virtual_camera_2d::pointer(tree, point, button, event, state, app)
        || crate::inspector_camera_stack_2d::pointer(tree, point, button, event, state, app)
        || crate::inspector_lod_group::pointer(tree, point, button, event, state, app)
}

pub(crate) fn pointer_hit(tree: &UiTree, [x, y]: [f32; 2], button: MouseButton, state: &mut EditorState, app: &mut App) -> Option<(String, UiRect, Option<f32>)> {
    if let Some(panel) = crate::physics_2d::popup::area_popup_panel(state)
        && (button != MouseButton::Left || region_at(tree, x, y, &[panel]).is_none()) {
        state.close_menus();
        return None;
    }
    if (button != MouseButton::Left || region_at(tree, x, y, &["ConnectedBodyPopup"]).is_none()) && crate::physics_2d::dismiss_relative(state) { return None; }
    let target = tree.hit_test(x, y);
    let hit = target.and_then(|id| resolve_hit(tree, id));
    if !hit.as_ref().is_some_and(|(name, _)| name.starts_with("Agent") && name != "AgentPromptInput") {
        crate::agent_panel::dismiss(state);
    }
    if let (Some(id), Some((name, _))) = (target, &hit)
        && name.starts_with("Console") && !crate::console_panel::current_pointer_target(tree, id, name, state)
    {
        return None;
    }
    // The Game route has already had the press. Its passive surface (including
    // letterbox bars) has no editor command or context-menu target of its own.
    if state.game_live() && state.open_menu == OpenMenu::None
        && hit.as_ref().is_some_and(|(name, _)| matches!(name.as_str(), "game_view" | "GameViewportStage"))
    {
        return None;
    }
    if button == MouseButton::Left && hit.as_ref().is_some_and(|(name, _)| name == "InspLockBtn")
        && let Some(reason) = crate::inspector_panel::asset_lock::disabled_reason(state)
    {
        state.status_message = reason.into();
        return None;
    }
    if state.inspector_locked && state.locked_asset.is_some()
        && region_at(tree, x, y, &["InspectorBody", "LockedAssetInspector"]).as_deref() == Some("InspectorBody")
        && region_at(tree, x, y, &["LockedAssetInspector"]).is_none()
    {
        return None;
    }
    if hit.as_ref().is_some_and(|(name, _)| !crate::project_panel::hit::current(tree, [x, y], name, state)) {
        return None;
    }
    if hit.is_none() {
        if crate::physics_2d::area_draft_active(state) { crate::keyboard::finish_text_focus(state, app); }
        crate::inspector_panel::script_input::blur(state, app);
        state.close_menus();
    }
    let (name, rect) = hit?;
    Some((name, rect, crate::inspector_style::slider_grab(tree, target?, [x, y])))
}

pub fn resolve_hit(tree: &UiTree, mut id: UiNodeId) -> Option<(String, UiRect)> {
    loop {
        let n = tree.get(id)?;
        if n.name.starts_with("TlKey_") && let Some((key, suffix)) = n.name.split_once("::") {
            return Some((if matches!(suffix, "y" | "z") { n.name.clone() } else { key.to_owned() }, n.computed_rect));
        }
        if n.name.ends_with("::readonly") && n.accessible_label.is_some() {
            return Some((n.name.clone(), n.computed_rect));
        }
        if n.name.starts_with("Scrub_") && n.name.ends_with("::ax") {
            return Some((n.name.clone(), n.computed_rect));
        }
        if !n.name.contains("::") && !n.name.starts_with("SortingGroupBounds_") || crate::scene_skin2d_overlay::handle_id(&n.name).is_some() || crate::scene_ik2d_overlay::is_handle(&n.name) || crate::lighting_panel::probe::is_action(&n.name) {
            return Some((n.name.clone(), n.computed_rect));
        }
        id = n.parent?;
    }
}

pub fn hover_name(tree: &UiTree, x: f32, y: f32) -> String {
    tree.hit_test(x, y)
        .and_then(|id| resolve_hit(tree, id))
        .map(|(n, _)| n)
        .unwrap_or_default()
}

pub fn region_at(tree: &UiTree, x: f32, y: f32, regions: &[&str]) -> Option<String> {
    let mut id = tree.hit_test(x, y)?;
    loop {
        let n = tree.get(id)?;
        if regions.contains(&n.name.as_str()) || regions.contains(&"ActiveNestedPopoverMenu")
            && crate::menu_engine::navigation::card_depth(&n.name).is_some_and(|depth| depth > 2) {
            return Some(n.name.clone());
        }
        id = n.parent?;
    }
}

pub(crate) fn compute_dock_drop(
    state: &EditorState,
    x: f32,
    y: f32,
) -> (Option<(String, UiRect, DockDropZone)>, bool) {
    for (path, rect) in state.dock_leaf_rects.borrow().iter() {
        if rect.contains(x, y) {
            if y - rect.y <= DOCK_TAB_H + 4.0 {
                return (Some((path.clone(), *rect, DockDropZone::Center)), false);
            }
            let rx = (x - rect.x) / rect.width.max(1.0);
            let ry = (y - rect.y - DOCK_TAB_H) / (rect.height - DOCK_TAB_H).max(1.0);
            let zone = if rx < 0.22 {
                DockDropZone::Left
            } else if rx > 0.78 {
                DockDropZone::Right
            } else if ry < 0.25 {
                DockDropZone::Top
            } else if ry > 0.75 {
                DockDropZone::Bottom
            } else {
                DockDropZone::Center
            };
            return (Some((path.clone(), *rect, zone)), false);
        }
    }
    (None, true)
}

pub(crate) fn press_submenu(name: &str, state: &mut EditorState) -> bool {
    use crate::menu_engine::navigation;
    if let Some((depth, id)) = navigation::row_branch(name) {
        navigation::open(state, depth, id);
        return true;
    }
    navigation::card_depth(name).is_some() || matches!(name, "ColorPickerPopover" | "RectAnchorPresetPopover")
}

pub(crate) fn update_menu_hover(tree: &UiTree, x: f32, y: f32, state: &mut EditorState) {
    let over = hover_name(tree, x, y);
    if matches!(
        state.open_menu,
        OpenMenu::File
            | OpenMenu::Edit
            | OpenMenu::Assets
            | OpenMenu::GameObject
            | OpenMenu::Component
            | OpenMenu::Window
            | OpenMenu::Help
    ) {
        let next = match over.as_str() {
            "Menu_File" => Some(OpenMenu::File),
            "Menu_Edit" => Some(OpenMenu::Edit),
            "Menu_Assets" => Some(OpenMenu::Assets),
            "Menu_GameObject" => Some(OpenMenu::GameObject),
            "Menu_Component" => Some(OpenMenu::Component),
            "Menu_Window" => Some(OpenMenu::Window),
            "Menu_Help" => Some(OpenMenu::Help),
            _ => None,
        };
        if let Some(m) = next
            && m != state.open_menu
        {
            state.open_menu = m;
            state.submenu_id = None;
            state.menu_navigation.reset();
        }
    }
    if state.open_menu != OpenMenu::None {
        use crate::menu_engine::navigation;
        if let Some((depth, id)) = navigation::row_branch(&over) {
            state.inspector_pro.submenu_grace = None;
            navigation::open(state, depth, id);
        } else if navigation::card_depth(&over).is_some_and(|d| d > 0) {
            state.inspector_pro.submenu_grace = None;
        } else if navigation::card_depth(&over).is_none() {
            let mut hit = tree.hit_test(x, y);
            while let Some(node) = hit.and_then(|id| tree.get(id)) {
                if let Some(depth) = navigation::card_depth(&node.name) {
                    if depth == 0 && let Some(open_id) = state.submenu_id.clone() {
                        let still_grace = match state.inspector_pro.submenu_grace.as_ref() {
                            Some((g_id, started)) if g_id == &open_id => {
                                started.elapsed() < std::time::Duration::from_millis(220)
                            }
                            _ => {
                                state.inspector_pro.submenu_grace = Some((open_id, std::time::Instant::now()));
                                true
                            }
                        };
                        if still_grace {
                            state.menu_navigation.focus = Some(over);
                            break;
                        }
                    }
                    state.inspector_pro.submenu_grace = None;
                    navigation::truncate(state, depth);
                    state.menu_navigation.focus = Some(over);
                    break;
                }
                hit = node.parent;
            }
        }
    }
}

fn select_hierarchy_from_context(state: &mut EditorState, app: &mut App, target: Option<Entity>) {
    if state.selected != target && !state.inspector_locked && state.focused_input == FocusedInput::InspectorNumber {
        crate::keyboard::finish_text_focus(state, app);
    }
    crate::state::audio::actions::select(state, app, target, FocusPanel::Hierarchy);
}

pub(crate) fn dispatch_right_click(
    cursor_px: [f32; 2],
    name: &str,
    tree: &UiTree,
    state: &mut EditorState,
    app: &mut App,
) {
    use crate::project_panel::hit::{Context, current};
    if !current(tree, cursor_px, name, state) { return; }
    if state.open_menu == OpenMenu::ColorPicker
        && crate::color_picker::wheel::contains_point(tree, cursor_px)
    {
        return;
    }
    state.submenu_id = None;
    state.context_pos = cursor_px;

    if matches!(name, crate::inspector_lod_group::HEADER | crate::inspector_lod_group::MENU) {
        state.focus_panel = FocusPanel::Inspector;
        crate::inspector_lod_group::command(crate::inspector_lod_group::MENU, state, app);
        return;
    }
    if crate::inspector_panel::prefab::prefab_ops::right_click(name, state, app, cursor_px) { return; }
    if crate::rule_tile_actions::right_click(name, state) { return; }
    if let Some((path, idx)) = parse_dock_tab_id(name, "DockTab_") {
        if state.dock.maximized.is_none() { state.dock.activate_tab(&path, idx); }
        state.context_dock_target = Some((path, idx));
        state.context_anchor_id.clear();
        state.open_menu = OpenMenu::DockTabContext;
        return;
    }
    if let Some(comp) = comp_from_trigger(name) {
        state.focus_panel = FocusPanel::Inspector;
        crate::inspector_actions::components::set_context(state, comp);
        state.context_anchor_id.clear();
        state.open_menu = OpenMenu::CompContext;
        return;
    }
    if crate::inspector_actions::folds::right_click(state, app, name) { return; }
    if crate::inspector_pro::actions::open_field_context_with_prefab(state, app, name, cursor_px, Vec::new()) { return; }
    if name.starts_with("ProjSlice_") {
        if let Some((path, key)) = state.project_slice_at(name) {
            Context::slice(path.to_owned(), key, cursor_px).open(state, app);
        }
        return;
    }
    if let Some(i) = name.strip_prefix("ProjItem_").and_then(|s| s.parse::<usize>().ok()) {
        if let Some(entry) = state.project_item(i) {
            Context::asset(entry.path, false, cursor_px).open(state, app);
        }
        return;
    }
    if let Some(i) = name
        .strip_prefix("ProjDir_")
        .or_else(|| name.strip_prefix("AssetRow_"))
        .and_then(|s| s.parse::<usize>().ok())
    {
        if let Some(entry) = state.asset_index.get(i) {
            Context::asset(entry.path.clone(), entry.is_dir, cursor_px).open(state, app);
        }
        return;
    }
    if let Some(bits) = name.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) {
        let entity = Entity::from_bits(bits);
        if state.multi_selected() && state.entity_selected(entity) {
            state.focus_panel = FocusPanel::Hierarchy;
        } else {
            select_hierarchy_from_context(state, app, Some(entity));
        }
        if state.audio.deferred.is_some() { return; }
        state.open_menu = OpenMenu::HierContext;
        return;
    }
    if name.starts_with("ConsoleRow_") {
        crate::console_panel::context_menu(state, name, cursor_px);
        return;
    }

    match region_at(
        tree,
        cursor_px[0],
        cursor_px[1],
        &["ProjectBody", "AssetsSection", "HierarchySection", "ConsoleBody", "AnimatorCanvas"],
    )
    .as_deref()
    {
        Some("ProjectBody" | "AssetsSection") => Context::empty(cursor_px).open(state, app),
        Some("HierarchySection") => {
            select_hierarchy_from_context(state, app, None);
            if state.audio.deferred.is_some() { return; }
            state.open_menu = OpenMenu::HierContext;
        }
        Some("ConsoleBody") => crate::console_panel::context_menu(state, name, cursor_px),
        Some("AnimatorCanvas") => {
            state.focus_panel = FocusPanel::Animator;
            state.open_menu = OpenMenu::AnimatorContext;
        }
        _ => state.close_menus(),
    }
}

pub(crate) fn commit_transform_drag(
    state: &mut EditorState,
    app: &mut App,
    initial: LocalTransform,
    label: &str,
) {
    if let Some(e) = state.selected
        && let Some(final_tr) = app.world.get::<LocalTransform>(e).copied()
        && final_tr != initial
    {
        if let Some(mut cur) = app.world.get_mut::<LocalTransform>(e) {
            *cur = initial;
        }
        state.edit_selected_transform(app, |t| *t = final_tr, label);
    }
}


pub(crate) fn sync_focus_panel_from_tab(state: &mut EditorState, tab_id: &str) {
    if tab_id != "scene_view" { crate::inspector_panel::line_renderer_2d::scene::blur(state); }
    state.focus_panel = match tab_id {
        "scene_view" => { state.viewport_tab = crate::state::ViewportTab::Scene; FocusPanel::Scene }
        "game_view" => { state.viewport_tab = crate::state::ViewportTab::Game; FocusPanel::Game }
        "code_editor" => { crate::code_editor::focus(state); FocusPanel::CodeEditor }
        "hierarchy" => FocusPanel::Hierarchy,
        "project" => FocusPanel::Project,
        "console" => FocusPanel::Console,
        "git_vcs" => FocusPanel::GitVcs,
        "inspector" if state.selected_asset.as_ref().is_some_and(|path| crate::sprite_atlas_ui::is_atlas(path) || crate::canvas_ops::image_asset(path)) => FocusPanel::SpriteAssetInspector,
        "inspector" => FocusPanel::Inspector,
        "sprite_editor" => FocusPanel::SpriteEditor,
        "timeline" => FocusPanel::Timeline,
        "animator" => FocusPanel::Animator,
        "audio_mixer" => FocusPanel::AudioMixer,
        "frame_debugger" => FocusPanel::FrameDebugger,
        "profiler" => FocusPanel::Profiler,
        crate::tile_palette::ID => FocusPanel::TilePalette,
        crate::state::input_actions_editor::ID => FocusPanel::InputActions,
        _ => state.focus_panel,
    };
    if tab_id != "console" && matches!(state.focused_input, crate::state::FocusedInput::ConsoleSearch | crate::state::FocusedInput::ConsolePath)
        || tab_id != "code_editor" && state.focused_input == crate::state::FocusedInput::CodeEditor {
        state.focused_input = crate::state::FocusedInput::None;
        state.ime_preedit.clear();
    }
}

pub(crate) fn apply_timeline_key_drag(key: crate::tool_state::SelectedKeyframe, [dx, dy]: [f32; 2], lane_w: f32, channel: Option<(u8, f64)>, group: bool, state: &mut EditorState, app: &mut App) {
    if !dx.is_finite() || !dy.is_finite() { return; }
    let Some(timeline) = app.world.get::<me_anim::TimelinePlayer>(key.owner) else { return };
    let duration = crate::timeline_panel::view_duration(state, app, timeline);
    if group {
        let time = f64::from(key.time);
        let delta = if dx.abs() < 2.0 { 0.0 } else { ((time + f64::from(dx) * f64::from(duration) / f64::from(lane_w.max(1.0))) * 60.0).round() / 60.0 - time };
        crate::legacy_animation::edit_group_drag(state, app, delta);
        return;
    }
    let time = if dx.abs() < 2.0 { key.time } else { ((key.time + dx * duration / lane_w.max(1.0)) * 60.0).round() / 60.0 };
    let channel = channel.filter(|_| dy.abs() >= 2.0).and_then(|(axis, units_per_pixel)| {
        let start = crate::timeline_curves::channel(timeline, key, axis)?;
        Some((axis, (f64::from(start) - f64::from(dy) * units_per_pixel) as f32))
    });
    crate::legacy_animation::edit_key_drag(state, app, key, time, channel);
}

pub(crate) fn apply_anim_node_drag(
    state_idx: usize,
    cursor_px: [f32; 2],
    start_cursor: [f32; 2],
    start_pos: [f32; 2],
    state: &mut EditorState,
    app: &mut App,
) {
    crate::inspector_anim2d::edit_graph(state, app, |_, ctrl| if let Some(st) = ctrl.states.get_mut(state_idx) {
        st.position = [
            (start_pos[0] + cursor_px[0] - start_cursor[0]).clamp(-200.0, 1800.0),
            (start_pos[1] + cursor_px[1] - start_cursor[1]).clamp(-200.0, 1200.0),
        ];
    });
}

pub(crate) fn find_named_rect(tree: &UiTree, target: &str) -> Option<UiRect> {
    let root = tree.root()?;
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let n = tree.get(id)?;
        if n.name == target {
            return Some(n.computed_rect);
        }
        stack.extend_from_slice(&n.children);
    }
    None
}

pub(crate) fn edit_scale_axis<const N: usize>(initial: [f32; N], axis: usize, value: f32, locked: bool) -> Option<[f32; N]> {
    if !value.is_finite() { return None; }
    let mut scale = initial;
    if locked {
        if initial[axis] == 0.0 || value == 0.0 { return None; }
        // Widen the multiplier so tiny axes can be edited without overflowing the ratio itself.
        let factor = f64::from(value) / f64::from(initial[axis]);
        for (next, previous) in scale.iter_mut().zip(initial) {
            *next = (f64::from(previous) * factor) as f32;
            if !next.is_finite() || (previous != 0.0 && *next == 0.0) { return None; }
        }
    }
    scale[axis] = value;
    Some(scale)
}

pub(crate) fn route_wheel_scroll(cursor_px: [f32; 2], delta: MouseScrollDelta, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) {
    let lines = match delta {
        MouseScrollDelta::LineDelta(_, y) => y,
        MouseScrollDelta::PixelDelta(p) => (p.y as f32) / 40.0,
    };
    if tree.is_some_and(|tree| region_at(tree, cursor_px[0], cursor_px[1], &[crate::sorting_group_gizmos::SCROLL]).is_some()) {
        crate::sorting_group_gizmos::scroll(state, lines);
        return;
    }
    if tree.is_some_and(|tree| crate::state::input_actions_editor::wheel(tree, state, app, cursor_px, lines)) { return; }
    if tree.is_some_and(|tree| crate::inspector_anim2d::blend::picker_wheel(tree, state, app, cursor_px, lines)) { return; }
    if tree.is_some_and(|tree| crate::inspector_camera_stack_2d::wheel(tree, state, app, cursor_px, lines)) { return; }
    if tree.is_some_and(|tree| crate::inspector_font_ui::wheel(tree, state, app, cursor_px, lines)) { return; }
    if tree.is_some_and(|tree| crate::render_texture_actions::scroll(tree, state, cursor_px, lines) || crate::render_texture_ui::preview_wheel(tree, state, cursor_px, lines)) { return; }
    if tree.is_some_and(|tree| crate::rule_tile_variant::wheel(tree, state, cursor_px, lines)) { return; }
    if tree.is_some_and(|tree| crate::inspector_camera_follow_2d::picker::wheel(tree, state, app, cursor_px, lines)) { return; }
    if tree.is_some_and(|tree| crate::inspector_panel::prefab::prefab_ops::wheel(tree, state, cursor_px, lines)) { return; }
    if tree.is_some_and(|tree| crate::inspector_panel::script_input::route_wheel(tree, state, app, cursor_px, lines)) { return; }
    let region = tree.and_then(|t| {
        region_at(
            t,
            cursor_px[0],
            cursor_px[1],
            &["MaterialPreviewViewport", "scene_view", "scene_view::weight_brush_details", "HierarchySection", "AssetsSection", "ProjectFolders", "ProjectMain", "ConsoleBody", "GitVcsScroll", "List_Shadow2dPolyVerts", "InspectorBody", "LightingScroll", "NavPanelScroll", "AnimatorSidebar", "Tl2dTracks", "FdTreeScroll", "FdStateScroll", "FdPixelHistoryScroll"],
        )
    });
    let max = state.scroll_max.get();
    let step = lines * 3.0 * 22.0;
    match region.as_deref() {
        Some("NavPanelScroll") => state.nav.scroll = (state.nav.scroll - step).clamp(0.0, state.nav.scroll_max.get()),
        Some("MaterialPreviewViewport") => state.preview_zoom = (state.preview_zoom * (1.0 - lines * 0.10)).clamp(0.45, 3.0),
        Some("HierarchySection") => state.hier_scroll = (state.hier_scroll - step).clamp(0.0, max[0]),
        Some("ProjectFolders") => {
            let folders = &state.project_folders;
            folders.cancel_reveal();
            folders.scroll.set((folders.scroll.get() - step).clamp(0.0, folders.scroll_max.get()));
        }
        Some("AssetsSection") => state.assets_scroll = (state.assets_scroll - step).clamp(0.0, max[1]),
        Some("ProjectMain") => crate::project_panel::rows::scroll(state, step),
        Some("InspectorBody") => {
            let scroll = state.rule_tile.variant.reveal_scroll.take().or(state.prefab_ui.reveal_scroll.take()).or(state.script_ui.reveal_scroll.take()).unwrap_or(state.insp_scroll);
            state.insp_scroll = (scroll - step).clamp(0.0, max[3]);
        }
        Some("AnimatorSidebar") => {
            let blend = &state.animator2d.blend;
            blend.scroll.set((blend.scroll.get() - step).clamp(0.0, blend.scroll_max.get()));
        }
        Some("Tl2dTracks") => state.anim2d.scroll = state.anim2d.scroll.min(crate::timeline_2d_actions::clip(state).map_or(0, |clip| clip.tracks.len() * 2)).saturating_add_signed((-lines).signum() as isize),
        Some("List_Shadow2dPolyVerts") => crate::lighting_2d_actions::scroll_vertices(state, app, step),
        Some("LightingScroll") => state.tools.light_scroll.set((state.tools.light_scroll.get() - step).clamp(0.0, state.tools.light_scroll_max.get())),
        Some("ConsoleBody") => crate::console_panel::scroll_list(state, lines),
        Some("GitVcsScroll") => {
            let vcs = &state.git_vcs;
            vcs.scroll.set((vcs.scroll.get() - step).clamp(0.0, vcs.scroll_max.get()));
        }
        Some("FdTreeScroll") => { let fd = &state.tools.frame_dbg; fd.tree_scroll.set((fd.tree_scroll.get() - step).clamp(0.0, fd.tree_max.get())); }
        Some("FdStateScroll") => { let fd = &state.tools.frame_dbg; fd.details_scroll.set((fd.details_scroll.get() - step).clamp(0.0, fd.details_max.get())); }
        Some("FdPixelHistoryScroll") => { let history = &state.tools.frame_dbg.pixel_history; history.scroll.set((history.scroll.get() - step).clamp(0.0, history.scroll_max.get())); }
        Some("scene_view::weight_brush_details") => state.skin2d.brush.scroll_details(lines),
        Some("scene_view") if !state.tools.frame_dbg.frozen(0) => zoom_camera(state, app, lines),
        None if tree.is_none() => zoom_camera(state, app, lines),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ui::{DockWorkspace, UiStyle, WidgetKind};

    #[test]
    fn dock_workspace_ron_roundtrip_and_project_empty_right_click() {
        let mut ws = DockWorkspace::unity_two_by_three_layout();
        ws.float_existing_tab("r011", 1, [120.0, 90.0], [520.0, 320.0]);
        let encoded = ron::to_string(&ws).expect("serialize DockWorkspace");
        let decoded: DockWorkspace = ron::from_str(&encoded).expect("deserialize DockWorkspace");
        assert_eq!(decoded.floating.len(), 1);
        assert!(decoded.is_tab_present("scene_view"));
        assert!(decoded.is_tab_present("game_view"));

        // Verify decorative `ProjectGrid::row_0` passes right-click up to `ProjectBody`
        let mut tree = UiTree::new();
        let root = tree.spawn("ProjectBody", WidgetKind::Panel, UiStyle { width: Some(600.0), height: Some(300.0), ..Default::default() });
        let row = tree.spawn("ProjectGrid::row_0", WidgetKind::Panel, UiStyle { width: Some(600.0), height: Some(90.0), ..Default::default() });
        tree.add_child(root, row);
        tree.set_root(root);
        tree.compute_layout(600.0, 300.0);

        let hit = tree.hit_test(320.0, 40.0).and_then(|id| resolve_hit(&tree, id)).map(|(n, _)| n).unwrap_or_default();
        assert_eq!(hit, "ProjectBody");

        let mut app = App::new();
        let mut state = EditorState::default();
        state.selected_asset = Some(state.assets_root.join("dummy.mat"));
        dispatch_right_click([320.0, 40.0], &hit, &tree, &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::ProjectContext);
        assert!(state.selected_asset.is_none());
    }

    #[test]
    fn asset_rename_preserves_paired_meta_sidecar() {
        let artifacts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/rename-checks");
        std::fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let assets = stage.path().join("assets");
        std::fs::create_dir(&assets).unwrap();
        let mat = assets.join("Hero.mat.ron");
        let meta = assets.join("Hero.mat.ron.meta");
        std::fs::write(&mat, "()").unwrap();
        std::fs::write(&meta, "guid: \"abc-123\"").unwrap();

        let mut state = EditorState::for_project(stage.path().to_owned(), assets.clone());
        state.selected_asset = Some(mat.clone());
        state.begin_rename_selected_asset();
        state.asset_rename_draft = "Villain.mat.ron".into();
        assert!(state.commit_asset_rename());

        assert!(!mat.exists());
        assert!(!meta.exists());
        assert!(assets.join("Villain.mat.ron").exists());
        assert_eq!(std::fs::read_to_string(assets.join("Villain.mat.ron.meta")).unwrap(), "guid: \"abc-123\"");
    }

    #[test]
    fn profiler_frame_freeze_and_timeline_auto_key_record_work() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.select_by_name(&mut app, "HeroSphere");

        // 1. Auto-Keying Record Mode records Transform edits directly into TimelinePlayer
        state.tools.tl_auto_key = true;
        state.edit_selected_transform(&mut app, |tr| tr.translation[1] = 2.25, "lift_hero");
        let e = state.selected.expect("HeroSphere selected");
        let tl = app.world.get::<me_anim::TimelinePlayer>(e).expect("auto-attached TimelinePlayer");
        assert_eq!(tl.translation_keys.len(), 1);
        assert!((tl.translation_keys[0].1.y - 2.25).abs() < 1e-4);

        // 2. Clicking a Profiler frame bar freezes recording and locks `prof_selected_frame_no`
        use crate::tool_state::{CpuStageTimes, ProfilerFrameSample};
        for f in 0..8 {
            state.tools.push_profiler_frame(ProfilerFrameSample::new(
                f + 1, CpuStageTimes::first_stage(1.5 + f as f32 * 0.4), Default::default(),
            ));
        }
        assert!(crate::tool_actions::handle_tool_command("ProfBar_5", &mut state, &mut app));
        assert!(!state.frame_timing.profiler_recording);
        assert_eq!(state.tools.prof_selected_frame_no, state.tools.prof_frames.get(5).map(|frame| frame.frame_no));
    }

    #[test]
    fn play_stop_preserves_runtime_components_and_selection() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.select_by_name(&mut app, "HeroSphere");
        state.add_component_selected(&mut app, "rigidbody");
        state.add_component_selected(&mut app, "collider_sphere");
        state.add_component_selected(&mut app, "audio_source");
        state.add_component_selected(&mut app, "timeline");
        state.add_component_selected(&mut app, "animator");
        let sel0 = state.selected.unwrap();
        if let Some(mut mr) = app.world.get_mut::<me_render::MeshRenderer>(sel0) {
            mr.albedo_tex = 17;
            mr.normal_tex = 23;
            mr.orm_tex = 9;
            mr.emissive_tex = 4;
            mr.alpha_cutoff = 0.45;
            mr.double_sided = true;
            mr.transparent = true;
            mr.dynamic_occlusion = false;
        }
        let pre_pos = app.world.get::<LocalTransform>(sel0).unwrap().translation;

        state.enter_play_mode(&mut app);
        for _ in 0..8 {
            app.tick(1.0 / 60.0);
        }
        state.exit_play_mode(&mut app);

        let restored = state.selected.expect("selection restored after Stop");
        let post_pos = app.world.get::<LocalTransform>(restored).unwrap().translation;
        assert!((post_pos[1] - pre_pos[1]).abs() < 1e-4, "transform restored on Stop");
        let mr = app.world.get::<me_render::MeshRenderer>(restored).unwrap();
        assert_eq!((mr.albedo_tex, mr.normal_tex, mr.orm_tex, mr.emissive_tex), (17, 23, 9, 4));
        assert!((mr.alpha_cutoff - 0.45).abs() < 1e-5 && mr.double_sided && mr.transparent && !mr.dynamic_occlusion);
        assert!(app.world.get::<me_physics::RigidBody3D>(restored).is_some());
        assert!(app.world.get::<me_physics::Collider3D>(restored).is_some());
        assert!(app.world.get::<me_audio::AudioSource>(restored).is_some());
        assert!(app.world.get::<me_anim::TimelinePlayer>(restored).is_some());
        assert!(app.world.get::<me_anim::AnimatorController>(restored).is_some());
    }

    #[test]
    fn modal_buttons_and_open_asset_ron_roundtrip() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.select_by_name(&mut app, "HeroSphere");

        assert_eq!(state.settings_category, crate::state::SettingsCategory::QualityUrp);
        assert_eq!(
            app.world.resource::<me_render::RenderPipelineAsset>().quality_tier,
            me_render::UrpQualityTier::Ultra
        );
        assert!(crate::tool_actions::handle_tool_command("UrpTier_Low", &mut state, &mut app));
        assert_eq!(
            app.world.resource::<me_render::RenderPipelineAsset>().main_light_shadow_resolution,
            me_render::ShadowResolution::Res1024
        );
        assert!(crate::tool_actions::handle_tool_command("UrpTier_Ultra", &mut state, &mut app));
        assert!(crate::tool_actions::apply_tool_slider("Slider_UrpCasSharp", 0.75, &mut state, &mut app));
        assert!((app.world.resource::<me_render::RenderPipelineAsset>().cas_sharpness - 0.75).abs() < 1e-4);

        assert!(crate::tool_actions::handle_tool_command("SettingsCat_Time", &mut state, &mut app));
        assert_eq!(state.settings_category, crate::state::SettingsCategory::Time);
        assert!(crate::tool_actions::handle_tool_command("MoonGravityBtn", &mut state, &mut app));
        let gy = app.world.resource::<me_physics::PhysicsWorld3D>().gravity.y;
        assert!((gy - (-1.62)).abs() < 1e-4);
        assert!(crate::tool_actions::handle_tool_command("FixedHz_30", &mut state, &mut app));
        assert!((app.world.resource::<me_app::Time>().fixed_dt - 1.0 / 30.0).abs() < 1e-5);
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/asset-open");
        std::fs::create_dir_all(&scratch).unwrap();
        let project = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
        state.project_root = project.path().to_owned();
        assert!(crate::tool_actions::handle_tool_command("SnapPreset_025", &mut state, &mut app));
        assert!((state.snap_increment - 0.25).abs() < 1e-4 && state.snap_enabled);
        assert!(crate::tool_actions::handle_tool_command("BuildTarget_Wasm", &mut state, &mut app));
        assert_eq!(state.build_target, crate::state::BuildTarget::WebWasm);

        state.assets_root = state.project_root.join("assets");
        std::fs::create_dir(&state.assets_root).unwrap();
        state.current_dir = state.assets_root.clone();

        state.create_asset_file("material");
        let mat_path = state.selected_asset.clone().unwrap();
        state.open_asset(&mat_path, &mut app, None);
        let mr = app.world.get::<MeshRenderer>(state.selected.unwrap()).unwrap();
        assert!((mr.base_color[0] - 0.85).abs() < 1e-3);

        state.create_asset_file("timeline");
        let tl_path = state.selected_asset.clone().unwrap();
        state.open_asset(&tl_path, &mut app, None);
        assert!(app.world.get::<me_anim::TimelinePlayer>(state.selected.unwrap()).is_some());
        assert!(state.dock.is_tab_active("timeline"));

        state.save_selected_as_prefab(&mut app);
        let prefab_path = state.selected_asset.clone().unwrap();
        assert!(prefab_path.ends_with("Prefabs/HeroSphere.prefab.ron"));
        assert!(me_asset::AssetMeta::sidecar_path(&prefab_path).is_file());
        let before = app.world.query::<&me_scene::SceneName>().iter(&app.world).count();
        state.open_asset(&prefab_path, &mut app, None);
        let after = app.world.query::<&me_scene::SceneName>().iter(&app.world).count();
        assert_eq!(after, before + 1);
        let spawned = state.selected.unwrap();
        assert!(app.world.get::<me_anim::TimelinePlayer>(spawned).is_some());
        assert!((app.world.get::<MeshRenderer>(spawned).unwrap().base_color[0] - 0.85).abs() < 1e-3);
    }

    #[test]
    fn inspector_scroll_overflow_and_selection_reset() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(crate::state::EditorLayout::Default);
        state.select_by_name(&mut app, "HeroSphere");
        let theme = crate::theme_ext::build_ide_theme();
        let tree = crate::workspace::build_editor_ui_tree(&theme, &mut app, &state, 1280.0, 620.0);
        assert!(state.scroll_max.get()[3] > 60.0, "3-part Mesh Inspector must report overflow scroll_max");
        let insp_rect = crate::workspace::find_rect(&tree, "InspectorBody").expect("InspectorBody");
        route_wheel_scroll(
            [insp_rect.x + 40.0, insp_rect.y + 40.0],
            MouseScrollDelta::LineDelta(0.0, -2.0),
            Some(&tree),
            &mut state,
            &mut app,
        );
        assert!(state.insp_scroll > 50.0);
        state.select_by_name(&mut app, "Sun");
        assert_eq!(state.insp_scroll, 0.0, "switching selection resets Inspector scroll");
    }
}

pub(crate) fn finish_text_focus_on_press(name: &str, state: &mut EditorState, app: &mut App) {
    // Search inputs bypass the generic blur below and replace focused_input directly.
    crate::timeline_2d_actions::events::finish_input(state);
    if matches!(name, "PlayButton" | "InspLockBtn") || !state.inspector_locked && (name == "HierSceneRoot" || name.starts_with("Hier_")) {
        crate::physics_2d::cancel_joint_and_buoyancy_drafts(state);
    }
    if !(name == "scene_view" && (crate::physics_2d::relative_draft_active(state) || crate::physics_2d::buoyancy_draft_active(state))) && !name.starts_with("InspSearchBox_") && !matches!(
        name,
        "AgentPromptInput" | "HierarchySearchInput" | "HierRenameInput" | "ProjRenameInput" | "InspEntityName" | "InspSearchBox" | "AssetSearchInput" | "ProjectSearchInput" | "ConsoleSearchInput" | "ConsolePathInput" | crate::git_vcs_ui::COMMIT_INPUT_ID | "QuickSearchInput" | "ScriptMenuSearchInput" | "P2ConnectedBodySearch" | "ConnectedBodyPopup" | "P2ConnectedBodyList" | crate::rule_tile_actions::GROUP | crate::rule_tile_actions::COND_GROUP
    ) && !(state.focused_input == FocusedInput::InspectorNumber && crate::insp_widgets::number_control(name).is_some_and(|field| state.numeric_field.as_deref() == Some(field)))
        && !crate::inspector_components::physics_3d::same_group(state, name) && !crate::physics_2d::same_draft_group(state, name) && !crate::inspector_raw_image::same_group(state, name) && !crate::inspector_anim2d::blend::same_direction_group(state, name) && !crate::inspector_particle_2d::keep_text_focus(state, name)
        && !crate::inspector_particle_3d::keep_text_focus(state, name)
        && !crate::inspector_2d::adaptive::same_field(state, name) && !crate::inspector_camera_follow_2d::input::same_field(state, name) && !crate::inspector_sprite_mask::keep_number_focus(state, name) && !crate::inspector_2d::inspector_sprite_shape_2d::fields::keep_focus(state, name)
        && !((crate::inspector_canvas_control_actions::is_field(name) || crate::inspector_virtual_list::input::is_field(name)) && state.numeric_field.as_deref() == Some(name)) && !crate::inspector_virtual_list::input::keeps_draft(state, name)
        && !(name.strip_prefix("CanvasEdit_").or_else(|| crate::lighting_2d_actions::input_id(name)).is_some_and(|field| state.numeric_field.as_deref() == Some(field)))
        && !crate::animator_override_layers::keep_draft_on_click(state, name)
    {
        crate::keyboard::finish_text_focus(state, app);
    }
}
