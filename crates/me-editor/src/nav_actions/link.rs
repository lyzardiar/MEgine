//! Authoring state and the shared Inspector/Scene commit boundary.
pub(crate) mod input;
pub(crate) mod overlay;

use crate::{inspector_panel::prefab::prefab_ops, state::EditorState};
use me_app::App;
use me_base::{Mat4, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, WorldTransform};
use me_scene::{NavMeshLink3D, transaction::{SceneOp, TransactionBatch}};
use me_ui::UiRect;
use std::cell::{Cell, RefCell};

pub(crate) const FOLD: &str = "Fold_NavLink3D";
pub(crate) const MENU: &str = "CompMenu_NavLink3D";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End { Start, End }

impl End {
    pub(crate) const BOTH: [Self; 2] = [Self::Start, Self::End];
    pub(crate) fn name(self) -> &'static str { match self { Self::Start => "Start", Self::End => "End" } }
    pub(crate) fn point(self, link: &NavMeshLink3D) -> [f32; 3] { match self { Self::Start => link.start, Self::End => link.end } }
    pub(crate) fn set(self, link: &mut NavMeshLink3D, value: [f32; 3]) {
        match self { Self::Start => link.start = value, Self::End => link.end = value }
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub mode: Option<(Entity, End)>,
    pub drag: Option<input::Drag>,
    pub focus: Option<String>,
    pub order: RefCell<Vec<(String, UiRect)>>,
    pub viewport: Cell<Option<UiRect>>,
    pub direction: Option<bool>,
    pub draft: Option<input::Draft>,
    pub error: Option<(Entity, String, &'static str)>,
    pub diagnosis: RefCell<Option<(Entity, overlay::Diagnosis)>>,
}

pub(crate) fn editable(state: &EditorState, app: &App, owner: Entity) -> bool {
    !state.is_playing && app.world.get_entity(owner).is_ok() && !state.locked_entities.contains(&owner.to_bits())
}

pub(crate) fn add_reason(state: &EditorState, app: &App, owner: Option<Entity>) -> &'static str {
    if state.is_playing { return "Read-only while playing"; }
    let Some(owner) = owner else { return "Select an object"; };
    if !editable(state, app, owner) || prefab_ops::child_locked(app, owner) { return "Object is locked"; }
    if app.world.get::<NavMeshLink3D>(owner).is_some() { return "Already added"; }
    ""
}

pub(crate) fn edit(state: &mut EditorState, app: &mut App, owner: Entity, next: Option<NavMeshLink3D>, label: &str) {
    if !editable(state, app, owner) { return; }
    let current = app.world.get::<NavMeshLink3D>(owner);
    if current.is_some() != next.is_some() && prefab_ops::child_locked(app, owner) { return; }
    if match (current, next.as_ref()) { (Some(a), Some(b)) => same(a, b), (None, None) => true, _ => false } { return; }
    super::commit(state, app, label, SceneOp::SetNavMeshLink3D { entity_bits: owner.to_bits(), link: next });
}

pub(crate) fn same(a: &NavMeshLink3D, b: &NavMeshLink3D) -> bool {
    let equal = |a: f32, b: f32| a == b || a.to_bits() == b.to_bits();
    a.enabled == b.enabled && a.bidirectional == b.bidirectional && equal(a.cost_multiplier, b.cost_multiplier)
        && a.start.into_iter().zip(b.start).all(|(a, b)| equal(a, b)) && a.end.into_iter().zip(b.end).all(|(a, b)| equal(a, b))
}

pub(crate) fn world_matrix(app: &App, owner: Entity) -> Option<Mat4> {
    let mut matrix = Mat4::IDENTITY;
    let mut entity = owner;
    let mut seen = Vec::new();
    loop {
        if seen.contains(&entity) { return None; }
        seen.push(entity);
        if let Some(local) = app.world.get::<LocalTransform>(entity) {
            matrix = Mat4::from(local.to_affine()) * matrix;
        } else if let Some(world) = app.world.get::<WorldTransform>(entity) {
            return Some(world.to_mat4() * matrix);
        }
        let Some(parent) = app.world.get::<ParentEntity>(entity) else { return Some(matrix); };
        entity = parent.0;
    }
}

pub(crate) fn scene3d(state: &EditorState) -> bool {
    !state.scene_is_2d && state.dock.is_tab_active("scene_view") && !state.particle_preview.is_3d() && !state.tools.frame_dbg.frozen(0)
}

pub(crate) fn mode_reason(state: &EditorState, app: &App, owner: Entity, end: End, link: &NavMeshLink3D) -> &'static str {
    if !editable(state, app, owner) { return "Endpoint is read-only"; }
    if !scene3d(state) { return "Switch to Scene 3D"; }
    if !state.show_gizmos { return "Turn on Gizmos"; }
    if state.selected != Some(owner) { return "Select this object in Scene"; }
    if !Vec3::from_array(end.point(link)).is_finite() { return "Fix endpoint coordinates in Inspector"; }
    let Some(matrix) = world_matrix(app, owner) else { return "Fix object scale to drag"; };
    if !matrix.is_finite() || !matrix.inverse().is_finite() { return "Fix object scale to drag"; }
    if !matrix.transform_point3(end.point(link).into()).is_finite() { return "Fix endpoint coordinates in Inspector"; }
    ""
}

pub(crate) fn reconcile(state: &mut EditorState, app: &App) {
    if let Some((owner, end)) = state.nav.link.mode {
        if state.canvas_fields_folded.contains(FOLD)
            || app.world.get::<NavMeshLink3D>(owner).is_none_or(|link| !mode_reason(state, app, owner, end, link).is_empty()) {
            state.nav.link.mode = None;
            state.nav.link.drag = None;
        } else if state.nav.link.drag.as_ref().is_some_and(|drag| !drag.valid(state, app)) {
            state.nav.link.drag = None;
        }
    }
    if state.is_playing {
        state.nav.link.draft = None;
        state.nav.link.direction = None;
    }
}

pub(super) fn command(id: &str, name: &str, owner: Option<Entity>, state: &mut EditorState, app: &mut App) -> bool {
    if name == "NavAddLinkBtn" {
        if add_reason(state, app, owner).is_empty() {
            edit(state, app, owner.unwrap(), Some(Default::default()), "Add NavMesh Link 3D");
            state.canvas_fields_folded.remove(FOLD);
        }
        state.close_menus();
        return true;
    }
    if name == FOLD {
        input::finish_draft(state, app, false, false);
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        reconcile(state, app);
        return true;
    }
    if !name.starts_with("NavLink") { return false; }
    let Some(owner) = owner.filter(|&owner| editable(state, app, owner)) else { return true; };
    if input::numeric(name).is_some() { input::focus(id, state, app); return true; }
    input::finish_draft(state, app, false, false);
    let Some(mut link) = app.world.get::<NavMeshLink3D>(owner).copied() else { return true; };
    match name {
        "NavLinkEnabledToggle" => { link.enabled = !link.enabled; edit(state, app, owner, Some(link), "Toggle NavMesh Link 3D"); }
        "NavLinkEditStart" | "NavLinkEditEnd" => {
            let end = if name == "NavLinkEditStart" { End::Start } else { End::End };
            if mode_reason(state, app, owner, end, &link).is_empty() {
                state.nav.link.drag = None;
                state.nav.link.mode = (state.nav.link.mode != Some((owner, end))).then_some((owner, end));
            }
        }
        "NavLinkDirection" => {
            input::focus(id, state, app);
            state.nav.link.direction = if state.nav.link.direction.is_some() { None } else { Some(link.bidirectional) };
        }
        "NavLinkOneWay" | "NavLinkBothWays" => {
            state.nav.link.direction = None;
            link.bidirectional = name == "NavLinkBothWays";
            edit(state, app, owner, Some(link), "Change NavMesh Link 3D direction");
        }
        _ => return false,
    }
    true
}
