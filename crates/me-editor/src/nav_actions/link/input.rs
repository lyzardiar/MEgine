use super::{End, FOLD, MENU, editable, mode_reason, same, world_matrix};
use crate::{gizmo_drag, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, workspace::find_rect};
use me_app::App;
use me_base::{Mat4, Quat, Vec3};
use me_ecs::Entity;
use me_render::{SceneRenderer, gizmo::{GizmoAxis, GizmoMode, pick_gizmo_axis, ray_line_closest}};
use me_scene::NavMeshLink3D;
use me_ui::{UiRect, UiTree};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group { Endpoint(End), Cost }

pub(crate) fn numeric(name: &str) -> Option<(Group, usize)> {
    if name == "NavLinkCost" { return Some((Group::Cost, 0)); }
    let (group, axis) = name.rsplit_once('_')?;
    let end = match group { "NavLinkStart" => End::Start, "NavLinkEnd" => End::End, _ => return None };
    let axis = match axis { "X" => 0, "Y" => 1, "Z" => 2, _ => return None };
    Some((Group::Endpoint(end), axis))
}

fn identified(id: &str) -> Option<(Entity, &str)> {
    let (name, bits) = id.rsplit_once('@')?;
    Some((Entity::try_from_bits(bits.parse().ok()?)?, name))
}

pub(crate) struct Draft {
    pub owner: Entity,
    pub group: Group,
    pub text: [String; 3],
    pub axis: usize,
    pub caret: usize,
    replace: bool,
    before: NavMeshLink3D,
}

pub(crate) fn register_focus(tree: &UiTree, state: &EditorState, controls: &crate::workspace::final_controls::FinalControls) {
    let mut order = state.nav.link.order.borrow_mut();
    order.clear();
    state.nav.link.viewport.set(controls.inspector);
    if controls.navigation.is_empty() { return; }
    let Some(owner) = state.inspected_entity() else { return; };
    for name in [FOLD, "NavLinkEnabledToggle", "NavLinkStart_X", "NavLinkStart_Y", "NavLinkStart_Z", "NavLinkEditStart",
        "NavLinkEnd_X", "NavLinkEnd_Y", "NavLinkEnd_Z", "NavLinkEditEnd", "NavLinkDirection", "NavLinkCost", MENU] {
        let id = if matches!(name, FOLD | MENU) { name.to_owned() } else { format!("{name}@{}", owner.to_bits()) };
        if let Some(node) = controls.navigation.iter(tree).find_map(|(_, node)| (node.name == id).then_some(node)).filter(|node| !node.style.hit_test_transparent) {
            order.push((id, node.computed_rect));
        }
    }
}

pub(crate) fn focus(id: &str, state: &mut EditorState, app: &mut App) {
    let target = identified(id).and_then(|(owner, name)| numeric(name).map(|(group, axis)| (owner, group, axis)));
    let same_group = target.is_some_and(|(owner, group, _)| state.nav.link.draft.as_ref().is_some_and(|draft| draft.owner == owner && draft.group == group));
    if !same_group { finish_draft(state, app, false, false); }
    state.nav.link.focus = Some(id.into());
    state.focus_panel = FocusPanel::Inspector;
    state.focused_input = FocusedInput::None;
    let Some((owner, group, axis)) = target.filter(|(owner, _, _)| editable(state, app, *owner)) else { return; };
    let Some(&before) = app.world.get::<NavMeshLink3D>(owner) else { return; };
    let draft = state.nav.link.draft.get_or_insert_with(|| {
        let values = match group { Group::Endpoint(end) => end.point(&before), Group::Cost => [before.cost_multiplier, 0.0, 0.0] };
        Draft { owner, group, text: values.map(|value| value.to_string()), axis, caret: 0, replace: true, before }
    });
    draft.axis = axis;
    draft.caret = draft.text[axis].len();
    draft.replace = true;
}

pub(crate) fn finish_draft(state: &mut EditorState, app: &mut App, enter: bool, cancel: bool) {
    let Some(mut draft) = state.nav.link.draft.take() else { return; };
    if cancel {
        state.nav.link.error = None;
        return;
    }
    let Some(&current) = app.world.get::<NavMeshLink3D>(draft.owner).filter(|link| same(link, &draft.before)) else { return; };
    let mut values = [0.0; 3];
    let count = if draft.group == Group::Cost { 1 } else { 3 };
    for (axis, value) in values.iter_mut().enumerate().take(count) {
        let parsed = draft.text[axis].trim().parse::<f32>().ok().filter(|value| value.is_finite());
        let error = match (draft.group, parsed) {
            (Group::Cost, Some(value)) if !(0.01..=100.0).contains(&value) => Some("Enter a value from 0.01 to 100"),
            (_, None) => Some("Enter a finite number"),
            _ => None,
        };
        if let Some(error) = error {
            let name = match draft.group {
                Group::Cost => "NavLinkCost".into(),
                Group::Endpoint(end) => format!("NavLink{}_{}", end.name(), ["X", "Y", "Z"][axis]),
            };
            state.nav.link.error = Some((draft.owner, name.clone(), error));
            if enter {
                reveal(state, &format!("{name}@{}", draft.owner.to_bits()));
                draft.axis = axis;
                draft.caret = draft.text[axis].len();
                state.nav.link.draft = Some(draft);
            }
            return;
        }
        *value = parsed.unwrap();
    }
    let mut next = current;
    let label = match draft.group {
        Group::Endpoint(end) => { end.set(&mut next, values); "Edit NavMesh Link 3D endpoint" }
        Group::Cost => { next.cost_multiplier = values[0]; "Edit NavMesh Link 3D cost" }
    };
    super::edit(state, app, draft.owner, Some(next), label);
    state.nav.link.error = None;
}

fn reveal(state: &mut EditorState, id: &str) {
    state.nav.link.focus = Some(id.into());
    let Some(view) = state.nav.link.viewport.get() else { return; };
    let Some(rect) = state.nav.link.order.borrow().iter().find_map(|(name, rect)| (name == id).then_some(*rect)) else { return; };
    let delta = if rect.y < view.y + 3.0 { rect.y - view.y - 3.0 } else { (rect.y + rect.height - view.y - view.height + 3.0).max(0.0) };
    state.insp_scroll = (state.insp_scroll + delta).clamp(0.0, state.scroll_max.get()[3]);
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, text: Option<&str>, ctrl: bool, shift: bool, alt: bool) -> bool {
    if state.nav.link.drag.is_some() {
        if code == Some(KeyCode::Escape) { state.nav.link.drag = None; }
        return true;
    }
    if state.open_menu != OpenMenu::None { return false; }
    let inspector = state.focus_panel == FocusPanel::Inspector && state.focused_input == FocusedInput::None;
    if inspector && !ctrl && !alt && code == Some(KeyCode::Tab) {
        let next = {
            let order = state.nav.link.order.borrow();
            if order.is_empty() { return false; }
            let current = order.iter().position(|(id, _)| Some(id) == state.nav.link.focus.as_ref());
            let index = if shift { current.map_or(order.len() - 1, |i| (i + order.len() - 1) % order.len()) }
                else { current.map_or(0, |i| (i + 1) % order.len()) };
            order[index].0.clone()
        };
        state.nav.link.direction = None;
        focus(&next, state, app);
        reveal(state, &next);
        return true;
    }
    if inspector && let Some(direction) = state.nav.link.direction.as_mut() {
        match code {
            Some(KeyCode::Escape) => state.nav.link.direction = None,
            Some(KeyCode::ArrowUp) => *direction = false,
            Some(KeyCode::ArrowDown) => *direction = true,
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                let name = if *direction { "NavLinkBothWays" } else { "NavLinkOneWay" };
                if let Some(owner) = state.inspected_entity() { super::command(name, name, Some(owner), state, app); }
            }
            _ => {}
        }
        return true;
    }
    if inspector && state.nav.link.draft.is_some() {
        match code {
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => finish_draft(state, app, true, false),
            Some(KeyCode::Escape) => finish_draft(state, app, false, true),
            _ => change_text(state.nav.link.draft.as_mut().unwrap(), code, text, ctrl, alt),
        }
        return true;
    }
    if inspector && !ctrl && !alt && let Some(id) = state.nav.link.focus.clone()
        && matches!(code, Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space)) {
        if id == MENU {
            crate::inspector_actions::handle_inspector_command(MENU, state, app, None);
        } else {
            let (name, owner) = identified(&id).map_or((id.as_str(), state.inspected_entity()), |(owner, name)| (name, Some(owner)));
            super::command(&id, name, owner, state, app);
        }
        return true;
    }
    if code == Some(KeyCode::Escape) && state.nav.link.mode.take().is_some() { return true; }
    false
}

fn change_text(draft: &mut Draft, code: Option<KeyCode>, text: Option<&str>, ctrl: bool, alt: bool) {
    let value = &mut draft.text[draft.axis];
    let caret = &mut draft.caret;
    match code {
        Some(KeyCode::KeyA) if ctrl => draft.replace = true,
        Some(KeyCode::ArrowLeft) => { *caret = caret.saturating_sub(1); draft.replace = false; }
        Some(KeyCode::ArrowRight) => { *caret = (*caret + 1).min(value.len()); draft.replace = false; }
        Some(KeyCode::Home) => { *caret = 0; draft.replace = false; }
        Some(KeyCode::End) => { *caret = value.len(); draft.replace = false; }
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            if std::mem::take(&mut draft.replace) { value.clear(); *caret = 0; }
            else if code == Some(KeyCode::Backspace) && *caret > 0 { *caret -= 1; value.remove(*caret); }
            else if code == Some(KeyCode::Delete) && *caret < value.len() { value.remove(*caret); }
        }
        _ if !ctrl && !alt && let Some(text) = text => {
            let text: String = text.chars().filter(|ch| ch.is_ascii() && !ch.is_ascii_control()).collect();
            if text.is_empty() { return; }
            if std::mem::take(&mut draft.replace) { value.clear(); *caret = 0; }
            value.insert_str(*caret, &text);
            *caret += text.len();
        }
        _ => {}
    }
}

pub(crate) struct Drag {
    pub owner: Entity,
    pub end: End,
    pub draft: NavMeshLink3D,
    before: NavMeshLink3D,
    matrix: Mat4,
    inverse: Mat4,
    origin: Vec3,
    axis: Vec3,
    param: f32,
    viewport: UiRect,
}

impl Drag {
    pub fn valid(&self, state: &EditorState, app: &App) -> bool {
        state.nav.link.mode == Some((self.owner, self.end)) && !state.canvas_fields_folded.contains(FOLD)
            && app.world.get::<NavMeshLink3D>(self.owner).is_some_and(|link| same(link, &self.before) && mode_reason(state, app, self.owner, self.end, link).is_empty())
            && world_matrix(app, self.owner) == Some(self.matrix)
    }
}

fn stable_param(ray: me_ecs::spatial_bvh::Ray3, origin: Vec3, axis: Vec3) -> Option<f32> {
    if ray.direction.cross(axis).length_squared() < 1e-5 { return None; }
    let (param, _) = ray_line_closest(ray, origin, axis);
    param.is_finite().then_some(param)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn pointer(state: &mut EditorState, app: &mut App, tree: &UiTree, cursor: [f32; 2], button: MouseButton, edge: ElementState, can_begin: bool, renderer: Option<&SceneRenderer>) -> bool {
    if state.nav.link.drag.is_some() {
        if button == MouseButton::Left && !edge.is_pressed() { finish_drag(state, app, true); }
        return true;
    }
    if !edge.is_pressed() { return false; }
    let hit = crate::controls_ctx::hover_name(tree, cursor[0], cursor[1]);
    let link_control = matches!(hit.as_str(), FOLD | MENU) || hit.starts_with("NavLink");
    if !link_control {
        finish_draft(state, app, false, false);
        state.nav.link.focus = None;
        state.nav.link.direction = None;
    } else if button == MouseButton::Left && !hit.starts_with("NavLinkOneWay") && !hit.starts_with("NavLinkBothWays") {
        focus(&hit, state, app);
    }
    if !can_begin || hit != "scene_view" || button != MouseButton::Left { return false; }
    let Some((owner, end)) = state.nav.link.mode else { return false; };
    let Some(&before) = app.world.get::<NavMeshLink3D>(owner) else { return false; };
    if !mode_reason(state, app, owner, end, &before).is_empty() { return false; }
    let (Some(matrix), Some(viewport)) = (world_matrix(app, owner), find_rect(tree, "scene_view")) else { return false; };
    let origin = matrix.transform_point3(end.point(&before).into());
    let ray = gizmo_drag::scene_ray(state, cursor, viewport);
    let scale = gizmo_drag::gizmo_scale_at(state, origin);
    let Some(axis @ (GizmoAxis::X | GizmoAxis::Y | GizmoAxis::Z)) = pick_gizmo_axis(ray, GizmoMode::Translate, origin, Quat::IDENTITY, scale) else { return false; };
    let dir = axis.unit();
    let Some(param) = stable_param(ray, origin, dir) else { return false; };
    if super::overlay::occluded(state, app, renderer, origin + dir * param, cursor, viewport)
        || !super::overlay::handle_visible(state, app, renderer, origin + dir * scale * 0.90, viewport) { return false; }
    state.focus_panel = FocusPanel::Scene;
    state.nav.link.drag = Some(Drag { owner, end, draft: before, before, matrix, inverse: matrix.inverse(), origin, axis: dir, param, viewport });
    true
}

pub(crate) fn motion(state: &mut EditorState, app: &App, cursor: [f32; 2], force_snap: bool) -> bool {
    let Some(drag) = state.nav.link.drag.as_ref() else { return false; };
    if !drag.valid(state, app) { state.nav.link.drag = None; return true; }
    let ray = gizmo_drag::scene_ray(state, cursor, drag.viewport);
    let Some(param) = stable_param(ray, drag.origin, drag.axis) else { return true; };
    let delta = state.snap_val(param - drag.param, force_snap);
    let local = if delta == 0.0 { Vec3::from_array(drag.end.point(&drag.before)) }
        else { drag.inverse.transform_point3(drag.origin + drag.axis * delta) };
    if local.is_finite() {
        let drag = state.nav.link.drag.as_mut().unwrap();
        drag.end.set(&mut drag.draft, local.to_array());
    }
    true
}

pub(crate) fn finish_drag(state: &mut EditorState, app: &mut App, commit: bool) {
    if let Some(drag) = state.nav.link.drag.take() && commit && drag.valid(state, app) {
        super::edit(state, app, drag.owner, Some(drag.draft), "Move NavMesh Link 3D endpoint");
    }
}
