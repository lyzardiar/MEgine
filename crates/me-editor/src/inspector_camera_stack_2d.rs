//! Camera Inspector authoring for the shared 2D screen stack.

mod panel;
mod popup;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod row_tests;

pub(crate) use panel::{build, decorate, reveal};
pub(crate) use panel::shift_scroll as shift_inspector_scroll;
pub(crate) use popup::{SEARCH, attach, mask_changed, text, wheel};

use crate::{controls_ctx::hover_name, game_input::GameScreenPlan, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, workspace::find_rect};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use me_render::{Camera3D, CameraProjection, CameraStack2D, CameraStackIssue2D as Issue, CameraStackOverlay2D, RuntimeEntityBinding, ScreenCameraTarget2D};
use me_scene::{SceneActive, SceneName, TransactionBatch, camera_stack_overlay_binding, scene_record_id};
use me_ui::UiTree;
use std::{cell::{Cell, RefCell}, collections::HashSet, time::Instant};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

pub(crate) const ADD: &str = "CameraStack2D_Add";
const REMOVE_STACK: &str = "CameraStack2D_RemoveStack_";
const ENABLED: &str = "CameraStack2D_Enabled";
const ADD_OVERLAY: &str = "CameraStack2D_AddOverlay";
const MASK_BASE: &str = "CameraStack2D_Mask_Base";
const WINNER: &str = "CameraStack2D_LocateWinner";
const ROWS: &str = "CameraStack2D_Rows";
const ROW: &str = "CameraStack2D_Row_";
const REF: &str = "CameraStack2D_Ref_";
const MASK: &str = "CameraStack2D_Mask_";
const DRAG: &str = "CameraStack2D_Drag_";
const UP: &str = "CameraStack2D_Up_";
const DOWN: &str = "CameraStack2D_Down_";
const LOCATE: &str = "CameraStack2D_Locate_";
const REPLACE: &str = "CameraStack2D_Replace_";
const REMOVE: &str = "CameraStack2D_Remove_";

#[derive(Default)]
pub(crate) struct State {
    focus: Option<String>,
    order: RefCell<Vec<String>>,
    layout_stack: RefCell<Option<(Entity, Option<CameraStack2D>)>>,
    reveal: Cell<Option<String>>,
    drag: RefCell<Option<Drag>>,
    swallow_release: bool,
    popup: Option<popup::Draft>,
}

struct Drag {
    base: Entity,
    before: CameraStack2D,
    from: usize,
    start: [f32; 2],
    cursor: [f32; 2],
    moved: bool,
    scrolled_at: Instant,
}

fn edit_allowed(state: &EditorState, base: Entity) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && state.inspected_entity() == Some(base) && !state.locked_entities.contains(&base.to_bits())
}

fn add_allowed(state: &EditorState, app: &App, base: Entity) -> bool {
    edit_allowed(state, base) && app.world.get::<Camera3D>(base).is_some_and(|camera| camera.projection == CameraProjection::Orthographic)
}

fn stable_id(world: &World, entity: Entity) -> u64 { scene_record_id(world, entity).unwrap_or_else(|| entity.to_bits()) }

fn id_of(binding: RuntimeEntityBinding) -> Option<u64> {
    match binding {
        RuntimeEntityBinding::Entity { stable_id, .. } | RuntimeEntityBinding::Missing(stable_id) => Some(stable_id),
        RuntimeEntityBinding::Unassigned => None,
    }
}

fn live(world: &World, binding: RuntimeEntityBinding) -> Option<Entity> {
    let RuntimeEntityBinding::Entity { entity, stable_id: expected } = binding else { return None; };
    (world.get_entity(entity).is_ok() && stable_id(world, entity) == expected).then_some(entity)
}

fn name(world: &World, entity: Entity) -> &str { world.get::<SceneName>(entity).map_or("Camera", |name| name.0.as_str()) }

pub(crate) fn overlay_in_use(world: &World, entity: Entity) -> bool {
    world.try_query::<&CameraStack2D>().is_some_and(|mut stacks| stacks.iter(world).any(|s| s.overlays.iter().any(|row| live(world, row.camera) == Some(entity))))
}

pub(crate) fn rig_dependency(world: &World, base: Entity) -> Option<&'static str> {
    world.get::<me_render::VirtualCameraRig2D>(base).map(|_| "Remove Virtual Camera Rig 2D first")
}

pub(crate) fn removal_blocked(world: &World, entity: Entity) -> bool {
    world.get::<CameraStack2D>(entity).is_some_and(|s| !s.overlays.is_empty()) || overlay_in_use(world, entity)
}

pub(crate) fn replacement_allowed(world: &World, entity: Entity, next: &Camera3D) -> bool {
    let overlay = overlay_in_use(world, entity);
    (!overlay && world.get::<CameraStack2D>(entity).is_none()) ||
        (next.active && next.projection == CameraProjection::Orthographic && (!overlay || next.pixel_perfect_2d.is_none()))
}

fn auxiliary(world: &World, entity: Entity) -> bool {
    world.get_resource::<me_ui_bridge::ScreenCameraTargets2D>().is_some_and(|targets| targets.target(entity) != ScreenCameraTarget2D::Screen)
}

fn issue(world: &World, base: Entity, target: Entity) -> Option<Issue> {
    if target == base { return Some(Issue::SelfReference); }
    if world.get::<CameraStack2D>(target).is_some() { return Some(Issue::DeclaresBase); }
    if let Some(issue) = camera_issue(world, target) { return Some(issue); }
    if world.get::<Camera3D>(target).is_some_and(|camera| camera.pixel_perfect_2d.is_some()) { return Some(Issue::PixelPerfect); }
    camera_stack_overlay_binding(world, base, target).is_none().then_some(Issue::InvalidProjection)
}

fn camera_issue(world: &World, target: Entity) -> Option<Issue> {
    let Some(camera) = world.get::<Camera3D>(target) else { return Some(Issue::MissingCamera); };
    if auxiliary(world, target) { return Some(Issue::AuxiliaryTarget); }
    let mut ancestors = HashSet::new();
    let inactive = std::iter::successors(Some(target), |&entity| world.get::<ParentEntity>(entity).map(|parent| parent.0))
        .take_while(|&entity| ancestors.insert(entity)).any(|entity| world.get::<SceneActive>(entity).is_some_and(|active| !active.0));
    if !camera.active || inactive { return Some(Issue::Inactive); }
    if camera.projection != CameraProjection::Orthographic { return Some(Issue::NonOrthographic); }
    (!valid_orthographic_clip(camera)).then_some(Issue::InvalidProjection)
}

pub(crate) fn valid_orthographic_clip(camera: &Camera3D) -> bool {
    let depth = camera.far - camera.near;
    camera.orthographic_size.is_finite() && camera.orthographic_size > 0.0
        && camera.orthographic_size.recip().is_finite()
        && depth.is_finite() && depth > 0.0 && depth.recip().is_finite()
}

fn reason(issue: Issue) -> &'static str {
    match issue {
        Issue::BaseConflict(_) => "Base conflict",
        Issue::MissingReference => "Target deleted",
        Issue::DuplicateReference => "Duplicate reference",
        Issue::SelfReference => "Self reference",
        Issue::DeclaresBase => "Is a Base",
        Issue::MissingCamera => "Missing Camera",
        Issue::Inactive => "Inactive",
        Issue::NonOrthographic => "Perspective",
        Issue::InvalidProjection => "Invalid projection",
        Issue::AuxiliaryTarget => "RenderTexture target",
        Issue::PixelPerfect => "Pixel Perfect",
        Issue::ThreeDimensionalContent => "3D content",
    }
}

fn plan(app: &App) -> Option<&me_render::CameraStackPlan2D> {
    Some(&app.world.get_resource::<GameScreenPlan>()?.0.as_deref()?.plan)
}

fn winner(app: &App, base: Entity) -> Option<me_render::ScreenCameraIdentity2D> {
    plan(app)?.diagnostics().iter().filter(|diag| diag.base.entity == base && diag.slot.is_none())
        .find_map(|diag| if let Issue::BaseConflict(winner) = diag.issue { Some(winner) } else { None })
}

fn index(id: &str, prefix: &str) -> Option<usize> { id.strip_prefix(prefix)?.parse().ok() }

fn write(state: &mut EditorState, app: &mut App, base: Entity, stack: CameraStack2D) -> bool {
    if !edit_allowed(state, base) || app.world.get::<CameraStack2D>(base) == Some(&stack) { return false; }
    state.commit_tx(app, TransactionBatch::set_camera_stack_2d(base, Some(stack))).is_some()
}

fn focus(state: &mut EditorState, id: impl Into<String>, reveal: bool) {
    let id = id.into();
    state.focus_panel = FocusPanel::Inspector;
    if reveal { state.camera_stack.reveal.set(Some(id.clone())); }
    state.camera_stack.focus = Some(id);
    state.camera_follow.focus = None;
}

fn locate(state: &mut EditorState, world: &World, target: Entity) {
    state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
    state.hierarchy_search.clear();
    state.fold_hierarchy = false;
    state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
    let mut visited = HashSet::new();
    for parent in std::iter::successors(Some(target), |&entity| world.get::<ParentEntity>(entity).map(|parent| parent.0)).skip(1).take_while(|&entity| visited.insert(entity)) {
        state.collapsed_nodes.remove(&parent.to_bits());
    }
    state.script_ui.reveal_hierarchy.set(Some(target));
    state.script_ui.hierarchy_flash = Some((target, Instant::now()));
}

fn reorder(state: &mut EditorState, app: &mut App, base: Entity, mut stack: CameraStack2D, from: usize, to: usize, action: &str) {
    if from == to || from >= stack.overlays.len() || to >= stack.overlays.len() { return; }
    let row = stack.overlays.remove(from);
    stack.overlays.insert(to, row);
    let action = match action {
        UP if to == 0 => REF,
        DOWN if to + 1 == stack.overlays.len() => REF,
        action => action,
    };
    if write(state, app, base, stack) { focus(state, format!("{action}{to}"), true); }
}

fn command(id: &str, state: &mut EditorState, app: &mut App) {
    let Some(base) = state.inspected_entity() else { return; };
    if id == ADD {
        if add_allowed(state, app, base) && app.world.get::<CameraStack2D>(base).is_none() && write(state, app, base, CameraStack2D::default()) { focus(state, ENABLED, true); }
        return;
    }
    if let Some(owner) = id.strip_prefix(REMOVE_STACK) {
        if owner.parse::<u64>() == Ok(base.to_bits()) && edit_allowed(state, base)
            && app.world.get::<CameraStack2D>(base).is_some() && rig_dependency(&app.world, base).is_none()
            && state.commit_tx(app, TransactionBatch::set_camera_stack_2d(base, None)).is_some()
        {
            cancel(state);
            if add_allowed(state, app, base) { focus(state, ADD, true); }
        }
        return;
    }
    let Some(mut stack) = app.world.get::<CameraStack2D>(base).cloned() else { return; };
    if id == WINNER {
        if let Some(target) = winner(app, base).filter(|winner| app.world.get_entity(winner.entity).is_ok()) { locate(state, &app.world, target.entity); }
        return;
    }
    if let Some(row) = index(id, LOCATE).and_then(|row| stack.overlays.get(row)) {
        if let Some(target) = live(&app.world, row.camera) { locate(state, &app.world, target); }
        return;
    }
    if !edit_allowed(state, base) { return; }
    if id == ENABLED {
        stack.enabled = !stack.enabled;
        write(state, app, base, stack);
    } else if id == MASK_BASE {
        popup::open_mask(state, base, None, stack);
    } else if id == ADD_OVERLAY {
        popup::open_picker(state, base, None, stack);
    } else if let Some(row) = index(id, MASK).filter(|&row| row < stack.overlays.len()) {
        popup::open_mask(state, base, Some(row), stack);
    } else if let Some(row) = index(id, REPLACE).filter(|&row| row < stack.overlays.len()) {
        popup::open_picker(state, base, Some(row), stack);
    } else if let Some(row) = index(id, UP).filter(|&row| row > 0) {
        reorder(state, app, base, stack, row, row - 1, UP);
    } else if let Some(row) = index(id, DOWN).filter(|&row| row + 1 < stack.overlays.len()) {
        reorder(state, app, base, stack, row, row + 1, DOWN);
    } else if let Some(row) = index(id, REMOVE).filter(|&row| row < stack.overlays.len()) {
        stack.overlays.remove(row);
        let next = if stack.overlays.is_empty() { ADD_OVERLAY.to_owned() } else { format!("{REF}{}", row.min(stack.overlays.len() - 1)) };
        if write(state, app, base, stack) { focus(state, next, true); }
    }
}

pub(crate) fn clear_layout(state: &EditorState) {
    state.camera_stack.order.borrow_mut().clear();
    state.camera_stack.layout_stack.borrow_mut().take();
}

fn layout_current(state: &EditorState, app: &App) -> bool {
    state.camera_stack.layout_stack.borrow().as_ref().is_some_and(|(base, stack)| {
        state.inspected_entity() == Some(*base) && app.world.get::<CameraStack2D>(*base) == stack.as_ref()
    })
}

pub(crate) fn dismiss_popup(state: &mut EditorState) {
    if let Some(popup) = state.camera_stack.popup.take() { state.camera_stack.focus = Some(popup.anchor); }
    if state.open_menu == OpenMenu::CameraStack2D { state.open_menu = OpenMenu::None; }
    if state.focused_input == FocusedInput::CameraStackSearch { state.focused_input = FocusedInput::None; state.ime_preedit.clear(); }
}

pub(crate) fn cancel(state: &mut EditorState) {
    dismiss_popup(state);
    state.camera_stack.swallow_release |= state.camera_stack.drag.get_mut().take().is_some();
    state.camera_stack.focus = None;
    state.camera_stack.reveal.set(None);
}

pub(crate) fn motion(state: &EditorState, point: [f32; 2]) -> bool {
    let mut active = state.camera_stack.drag.borrow_mut();
    let Some(drag) = active.as_mut() else { return false; };
    drag.cursor = point;
    drag.moved |= (point[0] - drag.start[0]).hypot(point[1] - drag.start[1]) >= 4.0;
    true
}

fn drop_target(tree: &UiTree, drag: &Drag) -> Option<(usize, me_ui::UiRect, f32)> {
    let body = find_rect(tree, "InspectorBody")?;
    let list = find_rect(tree, ROWS)?;
    let [x, y] = drag.cursor;
    if !body.contains(x, y) || !list.contains(x, y) { return None; }
    for row in 0..drag.before.overlays.len() {
        let rect = find_rect(tree, &format!("{ROW}{row}"))?;
        if y < rect.y + rect.height * 0.5 {
            let to = row - usize::from(row > drag.from);
            return (to != drag.from).then_some((to, list, rect.y));
        }
    }
    let to = drag.before.overlays.len() - 1;
    (to != drag.from).then_some((to, list, list.y + list.height))
}

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    if state.camera_stack.drag.get_mut().is_some() {
        if button == MouseButton::Right && event.is_pressed() { cancel(state); }
        if button == MouseButton::Left && !event.is_pressed() {
            motion(state, point);
            let drag = state.camera_stack.drag.get_mut().take().unwrap();
            if drag.moved && edit_allowed(state, drag.base) && app.world.get::<CameraStack2D>(drag.base) == Some(&drag.before)
                && let Some((to, _, _)) = drop_target(tree, &drag)
            {
                reorder(state, app, drag.base, drag.before, drag.from, to, REF);
            }
        }
        return true;
    }
    if button == MouseButton::Left && !event.is_pressed() && std::mem::take(&mut state.camera_stack.swallow_release) { return true; }
    if !event.is_pressed() { return false; }
    if button == MouseButton::Left { state.camera_stack.swallow_release = false; }
    let id = hover_name(tree, point[0], point[1]);
    if state.open_menu == OpenMenu::CameraStack2D {
        if button == MouseButton::Left && popup::press(&id, state, app) { return true; }
        dismiss_popup(state);
        if button != MouseButton::Left || id.starts_with("CameraStack2D_") { return true; }
    }
    if button != MouseButton::Left || !id.starts_with("CameraStack2D_") {
        state.camera_stack.focus = None;
        return false;
    }
    if !state.camera_stack.order.borrow().contains(&id) || !layout_current(state, app) { return true; }
    crate::keyboard::finish_text_focus(state, app);
    if layout_current(state, app) {
        focus(state, id.clone(), false);
        if let Some(from) = index(&id, DRAG) {
            if let Some(base) = state.inspected_entity().filter(|&base| edit_allowed(state, base))
                && let Some(before) = app.world.get::<CameraStack2D>(base).filter(|stack| from < stack.overlays.len()).cloned()
            {
                *state.camera_stack.drag.get_mut() = Some(Drag { base, before, from, cursor: point, start: point, moved: false, scrolled_at: Instant::now() });
            }
        } else { command(&id, state, app); }
    }
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, text: Option<&str>, ctrl: bool, shift: bool, alt: bool, repeat: bool) -> bool {
    if state.camera_stack.drag.get_mut().is_some() {
        if code == Some(KeyCode::Escape) { cancel(state); return true; }
        if ctrl || alt { cancel(state); return false; }
        return true;
    }
    if state.active_modal != crate::state::ActiveModal::None { return false; }
    if state.open_menu == OpenMenu::CameraStack2D && ctrl && matches!(code, Some(KeyCode::KeyP | KeyCode::KeyS | KeyCode::KeyZ | KeyCode::KeyY)) {
        if code != Some(KeyCode::KeyS) || !mask_changed(state) { cancel(state); }
        return false;
    }
    if state.open_menu == OpenMenu::CameraStack2D { return popup::key(state, app, code, text, ctrl, shift, alt, repeat); }
    if state.open_menu != OpenMenu::None || state.focus_panel != FocusPanel::Inspector || state.focused_input != FocusedInput::None || ctrl || alt { return false; }
    let current = state.camera_stack.focus.clone();
    let action = current.as_deref().or_else(|| (state.sprite_ui.target.as_deref() == Some(ADD)).then_some(ADD));
    if matches!(code, Some(KeyCode::Space | KeyCode::Enter)) && let Some(id) = action {
        if !state.camera_stack.order.borrow().iter().any(|entry| entry == id) { return false; }
        if !repeat && layout_current(state, app) {
            if id == ADD { state.sprite_ui.target = None; }
            command(id, state, app);
        }
        return true;
    }
    if code != Some(KeyCode::Tab) || current.is_none() && state.camera_follow.focus.is_some() { return false; }
    let id = {
        let order = state.camera_stack.order.borrow();
        if order.is_empty() || current.is_none() && order.as_slice() == [ADD] && state.sprite_ui.has_camera_stops() { return false; }
        let at = current.as_ref().and_then(|current| order.iter().position(|id| id == current));
        order[match at {
            Some(i) if shift => (i + order.len() - 1) % order.len(),
            Some(i) => (i + 1) % order.len(),
            None if shift => order.len() - 1,
            None => 0,
        }].clone()
    };
    focus(state, id, true);
    true
}
