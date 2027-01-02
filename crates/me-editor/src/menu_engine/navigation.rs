//! Pointer and keyboard navigation share the branch that is actually drawn.
use super::MenuEntry;
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_render::SceneRenderer;
use std::cell::RefCell;
use winit::keyboard::KeyCode;

#[derive(Default)]
pub(crate) struct Navigation {
    descendants: Vec<String>,
    pub(super) scroll: RefCell<Vec<super::native::Scroll>>,
    rendered: RefCell<Option<(OpenMenu, Vec<MenuEntry>)>>,
    component_owner: std::cell::Cell<Option<me_ecs::Entity>>,
    pub(super) last_menu: std::cell::Cell<OpenMenu>,
    pub(super) main_scroll_stale: std::cell::Cell<bool>,
    pub(crate) main_scroll_max: std::cell::Cell<f32>,
    pub(crate) focus: Option<String>,
}

impl Navigation {
    pub(crate) fn reset(&mut self) {
        self.descendants.clear();
        self.scroll.get_mut().clear();
        self.focus = None;
        self.rendered.get_mut().take();
        self.component_owner.set(None);
        self.last_menu.set(OpenMenu::None);
        self.main_scroll_stale.set(true);
        self.main_scroll_max.set(0.0);
    }

    pub(super) fn publish(&self, menu: OpenMenu, entries: Vec<MenuEntry>, target: Option<me_ecs::Entity>) {
        self.component_owner.set(target);
        // Flat component menus have no separate keyboard handler. Use the same
        // snapshot as cascades without taking keys from independent text pickers.
        let navigable = matches!(
            menu,
            OpenMenu::GameCanvasWarnings
                | OpenMenu::Help
                | OpenMenu::Layout
                | OpenMenu::MeshPick
                | OpenMenu::Skin3dPicker
                | OpenMenu::BodyKindPick
                | OpenMenu::ColliderShapePick
                | OpenMenu::TagPick
                | OpenMenu::LayerPick
                | OpenMenu::StaticFlagsPick
                | OpenMenu::FieldContext
                | OpenMenu::InspectorPanelMenu
                | OpenMenu::ShaderPick
                | OpenMenu::SurfaceShaderPick
                | OpenMenu::ShadowModePick
                | OpenMenu::LightTypePick
        )
            || entries.iter().any(|entry| match entry {
                MenuEntry::Submenu { .. } => true,
                MenuEntry::Item { id, .. } => crate::inspector_actions::folds::is_command(id)
                    || crate::inspector_canvas_control_actions::menu::anchor_for_action(id).is_some()
                    || menu == OpenMenu::CanvasPicker && keyboard_canvas_entry(id),
                _ => false,
            });
        *self.rendered.borrow_mut() = navigable.then_some((menu, entries));
    }
}

fn lighting_layer_entry(id: &str) -> bool {
    id.starts_with("Chk_Light2dLayer_") || id.starts_with("Chk_Shadow2dLayer_")
}

fn keyboard_canvas_entry(id: &str) -> bool {
    crate::physics_2d::component_picker::anchor_for_action(id).is_some() || lighting_layer_entry(id) || ["IkChoice_", "SkinRigPick_", "RigSourcePick_", "RigParentPick_", "RigWeightPick_"]
        .iter().any(|prefix| id.starts_with(prefix))
}

pub(crate) fn card_depth(name: &str) -> Option<usize> {
    match name {
        "ActivePopoverMenu" | "Popover_Tl2dEventMethodPicker" | "Popover_Tl2dSameTickList" => Some(0),
        "ActiveSubPopoverMenu" => Some(1),
        "ActiveNestedPopoverMenu" => Some(2),
        _ => name.strip_prefix("ActiveNestedPopoverMenu_")?.parse().ok(),
    }
}

pub(super) fn row_id(depth: usize, id: &str) -> String {
    match depth {
        0 => format!("MenuSub_{id}"),
        1 => format!("MenuNestedSub_{id}"),
        _ => format!("MenuBranch_{depth}_{id}"),
    }
}

pub(crate) fn row_branch(name: &str) -> Option<(usize, &str)> {
    if let Some(id) = name.strip_prefix("MenuSub_") { return Some((0, id)); }
    if let Some(id) = name.strip_prefix("MenuNestedSub_") { return Some((1, id)); }
    let (depth, id) = name.strip_prefix("MenuBranch_")?.split_once('_')?;
    Some((depth.parse().ok()?, id))
}

pub(super) fn branch(state: &EditorState, depth: usize) -> Option<&str> {
    let root = state.submenu_id.as_deref()?;
    if depth == 0 { Some(root) } else { state.menu_navigation.descendants.get(depth - 1).map(String::as_str) }
}

pub(crate) fn truncate(state: &mut EditorState, depth: usize) {
    if depth == 0 { state.submenu_id = None; }
    state.menu_navigation.scroll.get_mut().truncate(depth + 1);
    state.menu_navigation.descendants.truncate(depth.saturating_sub(1));
}

pub(crate) fn open(state: &mut EditorState, depth: usize, id: &str) {
    if branch(state, depth) != Some(id) {
        truncate(state, depth);
        if depth == 0 { state.submenu_id = Some(id.into()); }
        else if branch(state, depth - 1).is_some() { state.menu_navigation.descendants.push(id.into()); }
    }
    state.menu_navigation.focus = None;
}

fn enabled_id(entry: &MenuEntry, depth: usize) -> Option<String> {
    match entry {
        MenuEntry::Item { id, enabled: true, .. } => Some(id.clone()),
        MenuEntry::Submenu { id, enabled: true, children, .. } if !children.is_empty() => Some(row_id(depth, id)),
        _ => None,
    }
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: KeyCode, pressed: bool, repeat: bool, renderer: Option<&mut SceneRenderer>) -> bool {
    use KeyCode::*;
    if !matches!(code, ArrowLeft | ArrowRight | ArrowUp | ArrowDown | Home | End | Enter | NumpadEnter | Escape) { return false; }
    let menu = state.open_menu;
    if menu == OpenMenu::None || menu == OpenMenu::AddComponent && state.submenu_id.is_none() && (code != ArrowRight || crate::component_search::has_query(state)) { return false; }
    let snapshot = state.menu_navigation.rendered.borrow();
    let Some((owner, entries)) = snapshot.as_ref() else { return false; };
    if *owner != menu { return false; }
    if matches!(menu, OpenMenu::Component | OpenMenu::AddComponent) && code != Escape
        && state.menu_navigation.component_owner.get() != state.component_menu_target() { return true; }
    if !pressed || repeat && matches!(code, Enter | NumpadEnter | Escape) { return true; }
    let mut entries = entries.as_slice();
    let mut depth = 0;
    while let Some(id) = branch(state, depth) {
        let Some(children) = entries.iter().find_map(|entry| match entry {
            MenuEntry::Submenu { id: candidate, enabled: true, children, .. } if candidate == id => Some(children),
            _ => None,
        }) else { break; };
        entries = children;
        depth += 1;
    }
    let rows: Vec<_> = entries.iter().filter_map(|entry| {
        let id = enabled_id(entry, depth)?;
        let child = match entry {
            MenuEntry::Submenu { children, .. } => children.iter().find_map(|row| enabled_id(row, depth + 1)),
            _ => None,
        };
        Some((id, child))
    }).collect();
    drop(snapshot);
    let focus = state.menu_navigation.focus.as_deref();
    let current = rows.iter().position(|(name, _)| Some(name.as_str()) == focus);
    // A new search or page must not silently choose the first row (often Unassigned).
    if menu == OpenMenu::CanvasPicker && matches!(code, Enter | NumpadEnter)
        && (focus == Some("Input_IkTargetSearch") || current.is_none() && rows.iter().any(|(id, _)| id.starts_with("IkChoice_") || id.starts_with("SkinRigPick_"))) {
        return true;
    }
    // Losing a neighbor can disable the focused move command between frames.
    // Never fall through to the first enabled row (usually Reset Component).
    if current.is_none() && matches!(code, Enter | NumpadEnter)
        && (focus.is_some_and(crate::inspector_actions::components::order::is_command)
            || menu == OpenMenu::MeshPick && focus.is_some())
    {
        state.close_menus();
        return true;
    }
    match code {
        ArrowLeft | Escape => {
            if let Some(parent) = depth.checked_sub(1) {
                let name = branch(state, parent).map(|id| row_id(parent, id));
                truncate(state, parent);
                state.menu_navigation.focus = name;
            } else if code == Escape { state.close_menus(); }
        }
        _ if rows.is_empty() => {}
        Enter | NumpadEnter if current.is_none() && focus.is_some_and(|id|
            crate::inspector_canvas_control_actions::menu::anchor_for_action(id).is_some()) => {
            // A removed neighbor can disable Move Up/Down while the menu is
            // open. Never substitute the first command (Reset) in its place.
            state.close_menus();
        }
        ArrowUp | ArrowDown | Home | End => {
            let last = rows.len() - 1;
            let index = match code {
                Home => 0, End => last,
                ArrowUp => current.and_then(|i| i.checked_sub(1)).unwrap_or(last),
                _ => current.map_or(0, |i| (i + 1) % rows.len()),
            };
            state.menu_navigation.focus = Some(rows[index].0.clone());
        }
        _ => {
            let (name, first_child) = &rows[current.unwrap_or(0)];
            if let Some((level, id)) = row_branch(name) {
                open(state, level, id);
                state.menu_navigation.focus = first_child.clone();
            } else if code != ArrowRight {
                if menu == OpenMenu::AddComponent {
                    crate::component_search::activate(name, state, app, renderer);
                    return true;
                }
                if menu == OpenMenu::SceneContext { state.focus_panel = FocusPanel::Scene; }
                let canvas_before = (menu == OpenMenu::CanvasPicker)
                    .then(|| (state.canvas_picker.clone(), state.canvas_picker_page));
                let mesh_page = state.skin_ui.mesh_page;
                let skin_before = (menu == OpenMenu::Skin3dPicker)
                    .then(|| state.skin_ui.picker.clone()).flatten();
                crate::control_actions::handle_unity_command(name, state, app, renderer);
                if state.open_menu == menu {
                    let changed_canvas = canvas_before.is_some_and(|(picker, page)| {
                        picker != state.canvas_picker || page != state.canvas_picker_page
                    });
                    let changed_skin = menu == OpenMenu::Skin3dPicker
                        && state.skin_ui.picker.is_some() && state.skin_ui.picker != skin_before;
                    let changed_mesh = menu == OpenMenu::MeshPick && mesh_page != state.skin_ui.mesh_page;
                    if changed_canvas || changed_skin || changed_mesh {
                        state.submenu_id = None;
                        state.menu_navigation.reset();
                    } else {
                        let keep_open = menu == OpenMenu::CanvasPicker && lighting_layer_entry(name)
                            || menu == OpenMenu::GameCanvasWarnings && crate::viewport_tabs::canvas_warnings::page_command(name);
                        if !keep_open { state.close_menus(); }
                    }
                } else if menu == OpenMenu::SceneContext { state.clear_scene_context(); }
            }
        }
    }
    true
}
