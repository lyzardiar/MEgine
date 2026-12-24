//! Authoring rules shared by the Inspector, Hierarchy and Scene 2D.
use crate::canvas_ops::{edit_components, order_key};
pub(crate) use crate::canvas_ops::canvas_ancestor;
use crate::menu_engine::{MenuEntry, item};
use crate::state::{EditorState, OpenMenu};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use me_platform::NavDirection;
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{CanvasEntityBinding, NavigationMode as Mode, RectTransform, RuntimeCanvasEntityBinding as Binding, SceneName, UiButton, UiCanvas, UiDropdown, UiInputField, UiNavigation, UiSlider, UiToggle};
use me_ui_bridge::CanvasRuntime;

pub(crate) const FOLD: &str = "Fold_UiNavigation";
pub(crate) const FIRST: &str = "CanvasFirstSelectedPickBtn";
pub(crate) const MODE: &str = "UiNavModePickBtn";
pub(crate) const FLOW: &str = "SceneNavFlowBtn";
pub(crate) const MODES: [Mode; 5] = [Mode::Automatic, Mode::Horizontal, Mode::Vertical, Mode::Explicit, Mode::None];

pub(crate) const DIRECTIONS: [Direction; 4] = [
    Direction { axis: NavDirection::Up, name: "Up", picker: "UiNavUpPickBtn", scene: "UiNavUpScenePickBtn", ping: "UiNavUpPingBtn", clear: "UiNavUpClearBtn", actions: "UiNavUpActions" },
    Direction { axis: NavDirection::Down, name: "Down", picker: "UiNavDownPickBtn", scene: "UiNavDownScenePickBtn", ping: "UiNavDownPingBtn", clear: "UiNavDownClearBtn", actions: "UiNavDownActions" },
    Direction { axis: NavDirection::Left, name: "Left", picker: "UiNavLeftPickBtn", scene: "UiNavLeftScenePickBtn", ping: "UiNavLeftPingBtn", clear: "UiNavLeftClearBtn", actions: "UiNavLeftActions" },
    Direction { axis: NavDirection::Right, name: "Right", picker: "UiNavRightPickBtn", scene: "UiNavRightScenePickBtn", ping: "UiNavRightPingBtn", clear: "UiNavRightClearBtn", actions: "UiNavRightActions" },
];

#[derive(Clone, Copy)]
pub(crate) struct Direction {
    pub axis: NavDirection,
    pub name: &'static str,
    pub picker: &'static str,
    pub scene: &'static str,
    pub ping: &'static str,
    pub clear: &'static str,
    pub actions: &'static str,
}

impl Direction {
    pub(crate) fn binding(self, navigation: UiNavigation) -> Binding {
        match self.axis {
            NavDirection::Up => navigation.select_on_up,
            NavDirection::Down => navigation.select_on_down,
            NavDirection::Left => navigation.select_on_left,
            NavDirection::Right => navigation.select_on_right,
        }
    }

    fn binding_mut(self, navigation: &mut UiNavigation) -> &mut Binding {
        match self.axis {
            NavDirection::Up => &mut navigation.select_on_up,
            NavDirection::Down => &mut navigation.select_on_down,
            NavDirection::Left => &mut navigation.select_on_left,
            NavDirection::Right => &mut navigation.select_on_right,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct NavTargetPickState { pub owner: Entity, pub direction: Direction }

#[derive(Default)]
pub(crate) struct CanvasNavView {
    pub visualize: bool,
    pub pick: Option<NavTargetPickState>,
    pub cursor: Option<[f32; 2]>,
    pub alt: bool,
    pub drop_slot: Option<&'static str>,
    pub focus_color: Option<(Entity, [f32; 4])>,
}

pub(crate) fn direction(picker: &str) -> Option<Direction> { DIRECTIONS.into_iter().find(|dir| dir.picker == picker) }
pub(crate) fn is_slot(picker: &str) -> bool { picker == FIRST || direction(picker).is_some() }

pub(crate) fn name(world: &World, entity: Entity) -> &str {
    world.get::<SceneName>(entity).map_or("Entity", |name| name.0.as_str())
}

pub(crate) fn target_label(world: &World, entity: Entity) -> String {
    let id = me_scene::scene_record_id(world, entity).unwrap_or_else(|| entity.to_bits());
    format!("{} (#{id})", name(world, entity))
}

pub(crate) fn kind(world: &World, entity: Entity) -> Option<&'static str> {
    if world.get::<UiInputField>(entity).is_some() { Some("Input") }
    else if world.get::<UiSlider>(entity).is_some() { Some("Slider") }
    else if world.get::<UiToggle>(entity).is_some() { Some("Toggle") }
    else if world.get::<UiDropdown>(entity).is_some() { Some("Dropdown") }
    else if world.get::<UiButton>(entity).is_some() { Some("Button") }
    else { None }
}

pub(crate) fn activity(app: &App, entity: Entity) -> Option<(&'static str, &'static str)> {
    let world = &app.world;
    if !EditorState::is_entity_active(app, entity) { return Some(("Inactive", "is inactive")); }
    let interactable = world.get::<UiInputField>(entity).map(|v| v.interactable)
        .or_else(|| world.get::<UiSlider>(entity).map(|v| v.interactable)).or_else(|| world.get::<UiToggle>(entity).map(|v| v.interactable))
        .or_else(|| world.get::<UiDropdown>(entity).map(|v| v.interactable)).or_else(|| world.get::<UiButton>(entity).map(|v| v.interactable));
    if interactable == Some(false) { return Some(("Disabled", "is not interactable")); }
    if world.get::<UiNavigation>(entity).is_some_and(|v| v.mode == Mode::None) { return Some(("Nav:None", "has Navigation Mode = None")); }
    None
}

pub(crate) fn validate(app: &App, owner: Entity, picker: &str, target: Entity) -> Result<(), &'static str> {
    let world = &app.world;
    if target == owner { return Err("Choose a different entity."); }
    if kind(world, target).is_none() { return Err("Choose a selectable Canvas control."); }
    let root = canvas_ancestor(world, target).ok_or("The target has no Canvas.")?;
    if picker == FIRST && root != owner { return Err("Choose a control on this Canvas."); }
    if picker != FIRST && crate::canvas_binding_ui::issue(world, root).is_some() { return Err("The target Canvas has a projection issue."); }
    Ok(())
}

pub(crate) fn unavailable(app: &App, target: Entity) -> Option<&'static str> {
    let world = &app.world;
    let root = canvas_ancestor(world, target)?;
    if !world.get::<UiCanvas>(root)?.send_navigation_events { return Some("has navigation muted on its Canvas"); }
    if crate::canvas_binding_ui::issue(world, root).is_some() { return Some("has an invalid Canvas projection"); }
    if let Some(frame) = world.get_resource::<CanvasRuntime>().map(CanvasRuntime::frame)
        && frame.view().is_some() && frame.clipped_screen_rect(target).is_none()
    {
        return Some("has no visible Canvas rectangle");
    }
    None
}

pub(crate) fn first_issue(app: &App, owner: Entity, binding: Binding) -> Option<(&'static str, bool)> {
    match binding.status(&app.world) {
        CanvasEntityBinding::Unassigned => None,
        CanvasEntityBinding::Missing(_) => Some(("was deleted", true)),
        CanvasEntityBinding::Entity(_) => {
            let entity = binding.resolve(&app.world)?;
            if kind(&app.world, entity).is_none() { Some(("has no selectable Canvas control", false)) }
            else if canvas_ancestor(&app.world, entity) != Some(owner) || entity == owner { Some(("is outside this Canvas's selectable children", false)) }
            else if let Some((_, reason)) = activity(app, entity) { Some((reason, false)) }
            else { unavailable(app, entity).map(|reason| (reason, false)) }
        }
    }
}

fn hierarchy_key(world: &World, entity: Entity) -> Vec<(u32, usize, u32)> {
    let mut path = vec![order_key(world, entity)];
    let mut current = entity;
    while path.len() < world.entities().len() as usize {
        let Some(parent) = world.get::<ParentEntity>(current) else { break };
        current = parent.0;
        path.push(order_key(world, current));
    }
    path.reverse();
    path
}

fn candidates(app: &App, owner: Entity, picker: &str) -> Vec<Entity> {
    let world = &app.world;
    let mut entities: Vec<_> = world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id())
        .filter(|&e| validate(app, owner, picker, e).is_ok()).collect();
    entities.sort_by_cached_key(|&e| hierarchy_key(world, e));
    entities
}

pub(crate) fn first_focusable(app: &App, owners: &[Entity]) -> std::collections::HashMap<Entity, Entity> {
    let world = &app.world;
    let mut first = std::collections::HashMap::new();
    let roots: std::collections::HashSet<_> = owners.iter().copied().collect();
    for target in world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id()) {
        if kind(world, target).is_none() { continue; }
        let Some(root) = canvas_ancestor(world, target) else { continue };
        if !roots.contains(&root) || root == target || activity(app, target).is_some() || unavailable(app, target).is_some() { continue; }
        let key = hierarchy_key(world, target);
        let best = first.entry(root).or_insert_with(|| (key.clone(), target));
        if key < best.0 { *best = (key, target); }
    }
    first.into_iter().map(|(root, (_, target))| (root, target)).collect()
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    if picker == "CompMenu_UiNavigation" {
        return Some(vec![item("UiNavResetBtn", None, "Reset", ""), item("UiNavRemoveBtn", None, "Remove Component", "")]);
    }
    if picker == MODE {
        return Some(MODES.iter().enumerate().map(|(i, mode)| item(format!("CanvasPick_{MODE}_{i}"), None, &format!("{mode:?}"), "")).collect());
    }
    if !is_slot(picker) { return None; }
    let owner = state.inspected_entity()?;
    let entities = candidates(app, owner, picker);
    let page = state.canvas_picker_page.min(entities.len().saturating_sub(1) / 16);
    let none = if picker == FIRST { "None (Lazy Wake)" } else { "None (Unassigned — Lock Direction)" };
    let mut entries = vec![item(format!("CanvasPick_{picker}_none"), None, none, "")];
    for &entity in entities.iter().skip(page * 16).take(16) {
        let status = activity(app, entity).map_or("Ready", |(status, _)| status);
        let label = format!("{} · {} · {status}", target_label(&app.world, entity), kind(&app.world, entity).unwrap());
        entries.push(item(format!("CanvasPick_{picker}_{}", entity.to_bits()), None, &label, ""));
    }
    if (page + 1) * 16 < entities.len() { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    Some(entries)
}

fn edit_navigation(state: &mut EditorState, app: &mut App, owner: Entity, after: Option<UiNavigation>, label: &str) {
    if app.world.get::<UiNavigation>(owner).copied() != after { edit_components(state, app, owner, label, [Edit::Navigation(after)]); }
}

pub(crate) fn add(state: &mut EditorState, app: &mut App, owner: Entity) {
    if app.world.get::<UiNavigation>(owner).is_some() { return; }
    let rect = app.world.get::<RectTransform>(owner).is_none().then(|| Edit::Rect(Some(RectTransform::default())));
    edit_components(state, app, owner, "Add UI Navigation", rect.into_iter().chain([Edit::Navigation(Some(UiNavigation::default()))]));
    state.canvas_fields_folded.remove(FOLD);
}

fn bind(state: &mut EditorState, app: &mut App, owner: Entity, picker: &str, target: Option<Entity>) {
    if crate::inspector_2d_actions::object_locked(state, &app.world, owner) || target.is_some_and(|target| validate(app, owner, picker, target).is_err()) { return; }
    let binding = target.map_or(Binding::Unassigned, |entity| Binding::bind_in_world(&app.world, entity));
    if picker == FIRST {
        if let Some(mut canvas) = app.world.get::<UiCanvas>(owner).copied() && canvas.first_selected != binding {
            canvas.first_selected = binding;
            edit_components(state, app, owner, "Edit Canvas Navigation", [Edit::Canvas(Some(canvas))]);
        }
    } else if let Some(dir) = direction(picker)
        && let Some(mut nav) = app.world.get::<UiNavigation>(owner).copied().filter(|nav| nav.mode == Mode::Explicit)
    {
        *dir.binding_mut(&mut nav) = binding;
        edit_navigation(state, app, owner, Some(nav), "Bind Explicit Navigation");
    }
}

pub(crate) fn drop_entity(state: &mut EditorState, app: &mut App, picker: &str, target: Entity) -> bool {
    if !is_slot(picker) { return false; }
    if state.inspected_entities().len() > 1 { return true; }
    if let Some(owner) = state.inspected_entity() { bind(state, app, owner, picker, Some(target)); }
    true
}

pub(crate) fn active_pick(state: &EditorState, world: &World) -> Option<NavTargetPickState> {
    let pick = state.canvas_nav.pick?;
    (state.scene_is_2d && state.inspected_entity() == Some(pick.owner)
        && world.get::<UiNavigation>(pick.owner).is_some_and(|nav| nav.mode == Mode::Explicit)).then_some(pick)
}

pub(crate) fn complete_pick(state: &mut EditorState, app: &mut App, pick: NavTargetPickState, target: Entity) {
    bind(state, app, pick.owner, pick.direction.picker, Some(target));
    state.canvas_nav.pick = None;
}

fn ping(state: &mut EditorState, app: &mut App, binding: Binding) {
    if let Some(target) = binding.resolve(&app.world) {
        state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
        state.hierarchy_search.clear();
        state.fold_hierarchy = false;
        crate::canvas_binding_ui::select_in_hierarchy(state, app, target);
        state.script_ui.reveal_hierarchy.set(Some(target));
    }
}

pub(crate) fn handle(name: &str, state: &mut EditorState, app: &mut App, owner: Entity) -> bool {
    if matches!(name, "Add2D_Navigation" | "UiNavCustomizeBtn") { add(state, app, owner); return true; }
    if name == "UiNavVisualizeToggle" { state.canvas_nav.visualize = !state.canvas_nav.visualize; return true; }
    if is_slot(name) || matches!(name, MODE | "CompMenu_UiNavigation") {
        state.canvas_picker = Some(name.into());
        state.canvas_picker_page = 0;
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if let Some((picker, value)) = name.strip_prefix("CanvasPick_").and_then(|name| name.rsplit_once('_')) {
        if is_slot(picker) {
            if value == "none" { bind(state, app, owner, picker, None); }
            else if let Some(entity) = value.parse().ok().and_then(Entity::try_from_bits) { bind(state, app, owner, picker, Some(entity)); }
            return true;
        }
        if picker == MODE {
            if let Some(mode) = value.parse::<usize>().ok().and_then(|i| MODES.get(i))
                && let Some(mut nav) = app.world.get::<UiNavigation>(owner).copied()
            {
                nav.mode = *mode;
                state.canvas_nav.pick = None;
                edit_navigation(state, app, owner, Some(nav), "Change Navigation Mode");
            }
            return true;
        }
    }
    if let Some(mut canvas) = app.world.get::<UiCanvas>(owner).copied() {
        match name {
            "CanvasSendNavToggle" => {
                canvas.send_navigation_events = !canvas.send_navigation_events;
                edit_components(state, app, owner, "Edit Canvas Navigation", [Edit::Canvas(Some(canvas))]);
            }
            "CanvasPingFirstSelectedBtn" => ping(state, app, canvas.first_selected),
            "CanvasClearFirstSelectedBtn" => bind(state, app, owner, FIRST, None),
            "CanvasBindFirstFocusableBtn" => {
                if let Some(&entity) = first_focusable(app, &[owner]).get(&owner) {
                    bind(state, app, owner, FIRST, Some(entity));
                }
            }
            _ => return handle_navigation(name, state, app, owner),
        }
        return true;
    }
    handle_navigation(name, state, app, owner)
}

fn handle_navigation(name: &str, state: &mut EditorState, app: &mut App, owner: Entity) -> bool {
    if name == crate::inspector_2d_actions::button::INTERACTABLE {
        if crate::inspector_2d_actions::object_locked(state, &app.world, owner) { return true; }
        crate::inspector_2d_actions::button::toggle(state, app, owner, name);
        return true;
    }
    let Some(mut nav) = app.world.get::<UiNavigation>(owner).copied() else { return false };
    if let Some(dir) = DIRECTIONS.into_iter().find(|dir| [dir.scene, dir.ping, dir.clear].contains(&name)) {
        if nav.mode != Mode::Explicit { return true; }
        if name == dir.scene {
            let already = active_pick(state, &app.world).is_some_and(|pick| pick.direction.axis == dir.axis);
            state.scene_is_2d = true;
            if !already { state.open_dock_panel("scene_view", "Scene", &["game_view"]); }
            state.canvas_nav.pick = (!already).then_some(NavTargetPickState { owner, direction: dir });
            state.canvas_nav.cursor = None;
        } else if name == dir.ping {
            ping(state, app, dir.binding(nav));
        } else {
            bind(state, app, owner, dir.picker, None);
        }
        return true;
    }
    let (after, label) = match name {
        "UiNavWrapToggle" if matches!(nav.mode, Mode::Horizontal | Mode::Vertical) => {
            nav.wrap_around = !nav.wrap_around;
            (Some(nav), "Edit Navigation Wrap")
        }
        "UiNavResetBtn" => (Some(UiNavigation::default()), "Reset UI Navigation"),
        "UiNavRemoveBtn" => (None, "Remove UI Navigation"),
        "UiNavClearMissingBtn" if nav.mode == Mode::Explicit => {
            for dir in DIRECTIONS {
                if matches!(dir.binding(nav).status(&app.world), CanvasEntityBinding::Missing(_)) { *dir.binding_mut(&mut nav) = Binding::Unassigned; }
            }
            (Some(nav), "Clear Missing Navigation")
        }
        _ => return false,
    };
    state.canvas_nav.pick = None;
    edit_navigation(state, app, owner, after, label);
    true
}

pub(crate) fn slot_id(name: &str) -> Option<&'static str> {
    if name == FIRST { Some(FIRST) } else { direction(name).map(|d| d.picker) }
}

pub(crate) fn has_slots(state: &EditorState, world: &World) -> bool {
    let Some(owner) = state.inspected_entity() else { return false };
    (world.get::<UiCanvas>(owner).is_some() && !state.canvas_fields_folded.contains("Fold_Canvas"))
        || (world.get::<UiNavigation>(owner).is_some_and(|nav| nav.mode == Mode::Explicit) && !state.canvas_fields_folded.contains(FOLD))
}

#[cfg(test)]
#[path = "canvas_nav_actions/tests.rs"]
mod tests;
