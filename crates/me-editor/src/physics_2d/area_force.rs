//! Inspector authoring for a same-entity Sensor's directional force.

use super::{Field, form::Form};
use crate::canvas_ops::edit_components;
use crate::insp_widgets::component_header_checkable;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use crate::{kit, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, LocalTransform, World, WorldTransform};
use me_physics::{AreaDirectionalForce2D, Collider2D, effective_collider_2d, live_physics_transform_2d};
use me_scene::CanvasComponentEdit as Edit;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(crate) const ADD: &str = "P2AddAreaForce";
pub(super) const FOLD: &str = "P2FoldAreaForce";
pub(super) const ENABLE: &str = "P2AreaForceEnabled";
pub(super) const MASK: &str = "P2AreaForceMask";
pub(super) const MENU: &str = "P2AreaForceMenu";
pub(super) const REMOVE: &str = "P2RemoveAreaForce";
pub(super) const ADD_COMPONENT: &str = "OpenAddCompBtn";
const TITLE: &str = "Area Directional Force 2D";

pub(super) fn is_control(name: &str) -> bool {
    matches!(name, FOLD | ENABLE | MASK | MENU | "CanvasEdit_P2_AreaDirection_0" | "CanvasEdit_P2_AreaForce_0")
}

pub(super) fn menu_entry(state: &EditorState, app: &App, target: Option<Entity>) -> MenuEntry {
    let hint = if state.is_playing { "Read-only while playing" }
        else if target.is_none() { "Select an object" }
        else if target.is_some_and(|entity| app.world.get::<AreaDirectionalForce2D>(entity).is_some()) { "Already added" }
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
    let current = app.world.get::<AreaDirectionalForce2D>(entity).copied();
    match (name, current) {
        (ADD, None) => {
            edit_components(state, app, entity, "Add Area Directional Force 2D", [Edit::AreaDirectionalForce2D(Some(Default::default()))]);
            state.canvas_fields_folded.remove(FOLD);
            if state.inspected_entity() == Some(entity) { focus(state, FOLD); }
        }
        (ENABLE, Some(mut value)) => {
            value.enabled = !value.enabled;
            edit_components(state, app, entity, "Edit Area Directional Force 2D", [Edit::AreaDirectionalForce2D(Some(value))]);
        }
        _ => {}
    }
    true
}

pub(super) fn focus(state: &mut EditorState, id: &str) {
    state.focus_panel = FocusPanel::Inspector;
    state.physics_ui.keyboard_target = Some(id.into());
    *state.physics_ui.reveal.get_mut() = Some(id.into());
}

struct Status(&'static str, Option<&'static str>);

fn status(world: &World, entity: Entity, force: AreaDirectionalForce2D) -> Status {
    let (matrix, active) = live_physics_transform_2d(world, entity);
    if !active { return Status("Object or parent is inactive", None); }
    let Some(collider) = world.get::<Collider2D>(entity) else {
        return Status("No Collider 2D on this object", Some("Enable Is Trigger on a Collider 2D to use it as the Sensor."));
    };
    if !collider.enabled { return Status("Collider 2D is disabled", Some("Enable Collider 2D to use it as the Sensor.")); }
    if !collider.is_sensor { return Status("Collider 2D is not a Sensor", Some("Enable Is Trigger on Collider 2D.")); }
    let effective = world.get::<LocalTransform>(entity).and_then(|local| effective_collider_2d(collider, local, &WorldTransform { matrix: matrix.to_cols_array() }));
    if effective.is_none() { return Status("Sensor geometry is invalid", Some("Check Shape and Transform.")); }
    Status(if !force.enabled { "Area force is disabled" }
        else if force.force_newtons == 0.0 { "Force is 0 N" }
        else if force.affected_layers == 0 { "No affected layers selected" }
        else { "Ready to apply force" }, None)
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity) {
    let Some(force) = form.app.world.get::<AreaDirectionalForce2D>(entity).map(|value| value.normalized()) else { return; };
    let state = form.state;
    let open = !state.canvas_fields_folded.contains(FOLD);
    let (enabled, menu) = if state.is_playing { ("P2AreaForceEnabled::readonly", "") } else { (ENABLE, MENU) };
    let check = component_header_checkable(tree, state, parent, FOLD, enabled, force.enabled, None, TITLE, open, menu);
    if state.is_playing {
        let style = tree.get(check).unwrap().style;
        tree.set_style(check, UiStyle { border_color: pk::INPUT_BORDER, fill_color: if force.enabled { pk::MUTED } else { pk::INPUT }, ..style });
    }
    let available_title = form.width - 86.0;
    if kit::measure(TITLE, 12.0, FontKind::SansSemibold) > available_title {
        let header = tree.get(check).unwrap().parent.unwrap();
        let title = tree.get(header).unwrap().children.iter().copied()
            .find(|&id| tree.get(id).unwrap().name == "P2FoldAreaForce::lbl").unwrap();
        let style = tree.get(header).unwrap().style;
        tree.set_style(header, UiStyle { height: Some(40.0), ..style });
        tree.get_mut(title).unwrap().kind = WidgetKind::Panel;
        tree.set_style(title, UiStyle { direction: FlexDir::Column, flex_grow: 1.0, ..Default::default() });
        let color = if force.enabled { pk::HI } else { pk::MUTED };
        for (id, line) in [("P2FoldAreaForce::line1", "Area Directional"), ("P2FoldAreaForce::line2", "Force 2D")] {
            let text = kit::text(tree, id, line, 12.0, color, FontKind::SansSemibold, None);
            tree.add_child(title, text);
        }
    }
    if !open { return; }
    let section = form.section(tree, parent, "P2AreaForceSection");
    form.number(tree, section, Field::AreaDirection, "Direction (°)");
    form.number(tree, section, Field::AreaForce, "Force (N)");
    form.picker(tree, section, MASK, "Affected Layers", &super::popup::mask_label(force.affected_layers), true);
    let Status(message, hint) = status(&form.app.world, entity, force);
    form.message(tree, section, "P2AreaForceStatus", message, if hint.is_some() { pk::WARN } else { pk::MUTED });
    if let Some(hint) = hint { form.message(tree, section, "P2AreaForceHint", hint, pk::MUTED); }
}

#[cfg(test)]
mod tests;
