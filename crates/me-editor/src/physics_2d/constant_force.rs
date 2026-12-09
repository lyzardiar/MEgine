//! Inspector and transaction entry points for Constant Force 2D.

use super::{Field, area_force, form::Form};
use crate::insp_widgets::component_header_checkable;
use crate::kit;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, World};
use me_physics::{BodyKind, ConstantForce2D, PhysicsWorld2D, RigidBody2D, live_physics_transform_2d};
use me_scene::{CanvasComponentEdit as Edit, TransactionBatch};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(crate) const ADD: &str = "P2AddConstantForce";
pub(crate) const FOLD: &str = "P2FoldConstantForce";
pub(crate) const ENABLE: &str = "P2ConstantForceEnabled";
pub(crate) const MENU: &str = "P2ConstantForceMenu";
pub(crate) const REMOVE: &str = "P2RemoveConstantForce";
pub(crate) const ADD_LABEL: &str = "Add Constant Force 2D";
pub(crate) const ADD_WITH_BODY_LABEL: &str = "Add Constant Force 2D and Rigidbody 2D";
pub(crate) const MISSING_BODY: &str = "Missing Rigidbody 2D. Constant Force 2D is inactive.";
const TITLE: &str = "Constant Force 2D";

pub(super) fn is_control(name: &str) -> bool {
    matches!(name, FOLD | ENABLE | MENU) || name.starts_with("CanvasEdit_P2_Constant")
}

pub(crate) fn get(world: &World, entity: Entity) -> Option<ConstantForce2D> {
    world.get::<ConstantForce2D>(entity).copied()
}

pub(super) fn menu_entry(state: &EditorState, app: &App, target: Option<Entity>) -> MenuEntry {
    let hint = if state.is_playing { "Read-only while playing" }
        else if target.is_none() { "Select an object" }
        else if target.is_some_and(|entity| get(&app.world, entity).is_some()) { "Already added" }
        else { "" };
    item_ex(ADD, Some(ic::PACKAGE), TITLE, hint, hint.is_empty(), false)
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(name, ADD | FOLD | ENABLE) { return false; }
    if name == FOLD {
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    let target = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    if name == ADD { state.close_menus(); }
    if state.is_playing { return true; }
    let Some(entity) = target else { return true; };
    match (name, get(&app.world, entity)) {
        (ADD, None) => {
            let needs_body = app.world.get::<RigidBody2D>(entity).is_none();
            let edit = |edit| crate::canvas_ops::edit_op(entity, edit);
            let mut ops = Vec::with_capacity(2);
            if needs_body { ops.push(edit(Edit::RigidBody2D(Some(RigidBody2D::default())))); }
            ops.push(edit(Edit::ConstantForce2D(Some(ConstantForce2D::default()))));
            let label = if needs_body { ADD_WITH_BODY_LABEL } else { ADD_LABEL };
            if state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some() {
                state.status_message = if needs_body { "Added Constant Force 2D and Rigidbody 2D. Undo removes both.".into() } else { "Added Constant Force 2D.".into() };
                state.scene_is_2d = true;
                if state.inspected_entity() == Some(entity) { reveal(state); }
            }
        }
        (ENABLE, Some(mut value)) => {
            value.enabled = !value.enabled;
            crate::canvas_ops::edit_components(state, app, entity, "Toggle Constant Force 2D", [Edit::ConstantForce2D(Some(value))]);
        }
        _ => {}
    }
    true
}

pub(crate) fn reveal(state: &mut EditorState) {
    state.canvas_fields_folded.remove(FOLD);
    area_force::focus(state, FOLD);
}

pub(crate) fn on_add_history(state: &mut EditorState, app: &App, before: bool, label: &str, redo: bool) {
    if !matches!(label, ADD_LABEL | ADD_WITH_BODY_LABEL) { return; }
    let after = state.inspected_entity().is_some_and(|entity| get(&app.world, entity).is_some());
    if before == after { return; }
    let action = if redo { "Redo" } else { "Undo" };
    state.status_message = format!("{action}: {label}");
    if after { reveal(state); } else { area_force::focus(state, area_force::ADD_COMPONENT); }
}

pub(crate) fn host_issue(app: &App, state: &EditorState, entity: Entity) -> Result<bool, &'static str> {
    let body = app.world.get::<RigidBody2D>(entity).ok_or(MISSING_BODY)?;
    if !live_physics_transform_2d(&app.world, entity).1 { return Err("Object is inactive. Force and torque are not applied."); }
    if !body.enabled { return Err("Rigidbody 2D is disabled. Force and torque are not applied."); }
    if body.kind != BodyKind::Dynamic { return Err("Requires a Dynamic Rigidbody 2D. Force and torque are not applied."); }
    let physics = app.world.get_resource::<PhysicsWorld2D>();
    if physics.is_some_and(|world| world.body_is_frozen(entity)) { return Err("Rigidbody 2D is frozen. Force and torque are not applied."); }
    if state.is_playing && physics.and_then(|world| world.body_handle(entity)).is_none() { return Err("Rigidbody 2D is not registered. Force and torque are not applied."); }
    Ok(body.lock_rotation)
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity) {
    let Some(value) = get(&form.app.world, entity) else { return; };
    let state = form.state;
    let open = !state.canvas_fields_folded.contains(FOLD);
    let readonly_check = "P2ConstantForceEnabled::readonly";
    let enable = if state.is_playing { readonly_check } else { ENABLE };
    let menu = if state.is_playing { "" } else { MENU };
    let check = component_header_checkable(tree, state, parent, FOLD, enable, value.enabled, None, TITLE, open, menu);
    let header = tree.get(check).unwrap().parent.unwrap();
    tree.get_mut(header).unwrap().accessible_label = Some(TITLE.into());
    tree.get_mut(check).unwrap().accessible_label = Some("Enabled".into());
    if state.is_playing {
        let style = tree.get(check).unwrap().style;
        tree.set_style(check, UiStyle { hit_test_transparent: true, ..style });
    }
    let title_width = form.width - if menu.is_empty() { 62.0 } else { 90.0 };
    if kit::measure(TITLE, 12.0, FontKind::SansSemibold) > title_width {
        let title = tree.iter().find_map(|(id, node)| (node.name == "P2FoldConstantForce::lbl").then_some(id));
        if let Some(title) = title {
            let node = tree.get_mut(title).unwrap();
            node.kind = WidgetKind::Panel;
            let style = node.style;
            tree.set_style(title, UiStyle { direction: FlexDir::Column, height: Some(36.0), ..style });
            let style = tree.get(header).unwrap().style;
            tree.set_style(header, UiStyle { height: Some(40.0), ..style });
            for (id, text) in [("P2FoldConstantForce::line1", "Constant Force"), ("P2FoldConstantForce::line2", "2D")] {
                let label = kit::text(tree, id, text, 12.0, if value.enabled { pk::HI } else { pk::MUTED }, FontKind::SansSemibold, None);
                tree.add_child(title, label);
            }
        }
    }
    if !open { return; }
    let section = form.section(tree, parent, "P2ConstantForceSection");
    let style = tree.get(section).unwrap().style;
    tree.set_style(section, UiStyle { pad: Some([8.0, 2.0, 8.0, 8.0]), ..style });
    let host = host_issue(form.app, state, entity);
    if let Err(message) = host { form.message(tree, section, "P2ConstantForceStatus", message, pk::ERR); }
    if !value.enabled { form.message(tree, section, "P2ConstantForceDisabled", "Constant Force 2D is disabled.", pk::MUTED); }
    form.number(tree, section, Field::ConstantWorld, "World Force (N)");
    form.number(tree, section, Field::ConstantLocal, "Local Force (N)");
    form.number(tree, section, Field::ConstantTorque, "Torque (N·m)");
    if host == Ok(true) { form.message(tree, section, "P2ConstantForceRotationLock", "Rotation is locked. Torque is not applied.", pk::MUTED); }
}
