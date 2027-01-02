//! Inspector controls and author transactions for a world-space liquid surface.

use super::{Field, area_force, form::Form};
use crate::canvas_ops::{edit_components, edit_op};
use crate::insp_widgets::checkbox_box;
use crate::kit;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, World};
use me_physics::{BuoyancyEffector2D, BuoyancyStatus2D, buoyancy_surface_2d};
use me_scene::{CanvasComponentEdit as Edit, TransactionBatch};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(crate) const ADD: &str = "P2AddBuoyancyEffector";
pub(crate) const FOLD: &str = "P2FoldBuoyancyEffector";
pub(crate) const ENABLE: &str = "P2BuoyancyEnabled";
pub(crate) const MASK: &str = "P2BuoyancyMask";
pub(crate) const MENU: &str = "P2BuoyancyMenu";
pub(crate) const REMOVE: &str = "P2RemoveBuoyancyEffector";
pub(crate) const ADD_LABEL: &str = "Add Buoyancy Effector 2D";
pub(crate) const REMOVE_LABEL: &str = "Remove Buoyancy Effector 2D";
const TITLE: &str = "Buoyancy Effector 2D";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Number { Offset, Density, LinearDrag, AngularDrag }

impl Number {
    pub(super) const ALL: [Self; 4] = [Self::Offset, Self::Density, Self::LinearDrag, Self::AngularDrag];

    pub(super) fn name(self) -> &'static str {
        match self { Self::Offset => "BuoyancyOffset", Self::Density => "BuoyancyDensity", Self::LinearDrag => "BuoyancyLinearDrag", Self::AngularDrag => "BuoyancyAngularDrag" }
    }

    fn title(self) -> &'static str {
        match self { Self::Offset => "Surface Offset (m)", Self::Density => "Density (kg/m²)", Self::LinearDrag => "Linear Drag (s⁻¹)", Self::AngularDrag => "Angular Drag (s⁻¹)" }
    }

    pub(super) fn read(self, value: BuoyancyEffector2D) -> f32 {
        match self { Self::Offset => value.surface_offset, Self::Density => value.density, Self::LinearDrag => value.linear_drag, Self::AngularDrag => value.angular_drag }
    }

    pub(super) fn write(self, value: &mut BuoyancyEffector2D, number: f32) {
        match self { Self::Offset => value.surface_offset = number, Self::Density => value.density = number, Self::LinearDrag => value.linear_drag = number, Self::AngularDrag => value.angular_drag = number }
    }
}

pub(super) fn is_control(name: &str) -> bool {
    matches!(name, FOLD | ENABLE | MASK | MENU) || name.starts_with("CanvasEdit_P2_Buoyancy")
}

pub(crate) fn get(world: &World, entity: Entity) -> Option<BuoyancyEffector2D> {
    world.get::<BuoyancyEffector2D>(entity).map(|value| value.normalized())
}

pub(super) fn editable(state: &EditorState, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && !state.locked_entities.contains(&entity.to_bits())
}

pub(super) fn menu_entry(state: &EditorState, app: &App, target: Option<Entity>) -> MenuEntry {
    let hint = if state.is_playing || state.is_paused { "Read-only while playing" }
        else if let Some(entity) = target {
            if get(&app.world, entity).is_some() { "Already added" }
            else if !editable(state, entity) { "GameObject is locked" }
            else { "" }
        } else { "Select an object" };
    item_ex(ADD, Some(ic::PACKAGE), TITLE, hint, hint.is_empty(), false)
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(name, ADD | FOLD | ENABLE) { return false; }
    if name == FOLD { return super::toggle_fold(state, FOLD); }
    let target = if name == ADD && state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    if name == ADD { state.close_menus(); }
    let Some(entity) = target.filter(|&entity| editable(state, entity)) else { return true; };
    match (name, get(&app.world, entity)) {
        (ADD, None) => {
            let edit = edit_op(entity, Edit::BuoyancyEffector2D(Some(BuoyancyEffector2D::default())));
            if state.commit_tx(app, TransactionBatch { label: ADD_LABEL.into(), ops: vec![edit] }).is_some() && state.inspected_entity() == Some(entity) { reveal(state); }
        }
        (ENABLE, Some(mut value)) => {
            value.enabled = !value.enabled;
            edit_components(state, app, entity, "Toggle Buoyancy Effector 2D", [Edit::BuoyancyEffector2D(Some(value))]);
        }
        _ => {}
    }
    true
}

fn reveal(state: &mut EditorState) {
    state.canvas_fields_folded.remove(FOLD);
    area_force::focus(state, FOLD);
}

pub(crate) fn on_history(state: &mut EditorState, app: &App, before: bool, label: &str) {
    if !matches!(label, ADD_LABEL | REMOVE_LABEL) { return; }
    let after = state.inspected_entity().is_some_and(|entity| get(&app.world, entity).is_some());
    if before == after { return; }
    if after { reveal(state); } else { area_force::focus(state, area_force::ADD_COMPONENT); }
}

pub(super) fn number_text(value: f32) -> String {
    let text = value.to_string();
    if text.len() > 14 { format!("{value:e}") } else { text }
}

fn feedback(status: BuoyancyStatus2D) -> (&'static str, Option<&'static str>) {
    use BuoyancyStatus2D::*;
    match status {
        MissingTransform => ("Liquid transform is unavailable", Some("Check this object's Transform and parent references.")),
        Inactive => ("Object or parent is inactive", Some("Enable the inactive object or parent.")),
        InvalidHeight => ("Liquid height is invalid", Some("Correct the Transform or Surface Offset.")),
        InvalidBody => ("Liquid requires an enabled Fixed body or no body", Some("Set the Rigidbody 2D to Fixed and enable it, or remove it.")),
        Disabled => ("Buoyancy effector is disabled", None),
        NoAffectedLayers => ("No affected layers selected", Some("Select at least one layer in Affected Layers.")),
        NoEffect => ("Density and both drag rates are 0", Some("Set at least one of these values above 0.")),
        Configured => ("Liquid configured", None),
    }
}

fn header(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, open: bool, checked: bool, editable: bool) {
    let line = kit::hline(tree, "P2FoldBuoyancyEffector::top");
    tree.get_mut(line).unwrap().style.fill_color = crate::inspector_style::EDGE;
    tree.add_child(parent, line);
    let title_color = if checked { pk::HI } else { pk::MUTED };
    let wrap = kit::measure(TITLE, 12.0, FontKind::SansSemibold) > form.width - if editable { 94.0 } else { 64.0 };
    let row = kit::row(tree, "P2BuoyancyHeader", if wrap { 40.0 } else { crate::inspector_style::HEADER_H }, 4.0, [4.0, 4.0]);
    tree.get_mut(row).unwrap().style.fill_color = crate::inspector_style::HEADER;
    let fold = kit::icon_btn(tree, form.state, FOLD, if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 20.0, 12.0, false, pk::MUTED);
    tree.get_mut(fold).unwrap().accessible_label = Some(TITLE.into());
    tree.add_child(row, fold);
    let check_id = if editable { ENABLE } else { "P2BuoyancyEnabled::readonly" };
    let hit = tree.spawn(check_id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        width: Some(20.0), height: Some(20.0), align_items: Some(Align::Center), justify: Some(Align::Center),
        corner_radius: 3.0, fill_color: if form.state.hovered == check_id { pk::HOVER } else { pk::CLEAR }, hit_test_transparent: !editable, flex_shrink: 0.0, ..Default::default()
    });
    tree.get_mut(hit).unwrap().accessible_label = Some("Enabled".into());
    let check = checkbox_box(tree, "P2BuoyancyEnabled::check", checked);
    let style = tree.get(check).unwrap().style;
    tree.set_style(check, UiStyle { hit_test_transparent: true, fill_color: if !editable && checked { pk::MUTED } else { style.fill_color }, ..style });
    tree.add_child(hit, check);
    tree.add_child(row, hit);
    if wrap {
        let title = tree.spawn("P2FoldBuoyancyEffector::lbl", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, flex_grow: 1.0, ..Default::default() });
        for (id, line) in [("P2FoldBuoyancyEffector::line1", "Buoyancy"), ("P2FoldBuoyancyEffector::line2", "Effector 2D")] {
            let text = kit::text(tree, id, line, 12.0, title_color, FontKind::SansSemibold, None);
            tree.add_child(title, text);
        }
        tree.add_child(row, title);
    } else {
        let title = kit::text_grow(tree, "P2FoldBuoyancyEffector::lbl", TITLE, 12.0, title_color, FontKind::SansSemibold);
        tree.add_child(row, title);
    }
    if editable {
        let menu = kit::icon_btn(tree, form.state, MENU, ic::MORE_VERTICAL, 22.0, 13.0, false, pk::TEXT);
        tree.get_mut(menu).unwrap().accessible_label = Some("Component actions".into());
        tree.add_child(row, menu);
    }
    tree.add_child(parent, row);
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity) {
    let Some(value) = get(&form.app.world, entity) else { return; };
    let open = !form.state.canvas_fields_folded.contains(FOLD);
    let editable = editable(form.state, entity);
    header(tree, form, parent, open, value.enabled, editable);
    if !open { return; }
    let section = form.section(tree, parent, "P2BuoyancySection");
    for number in Number::ALL { form.number(tree, section, Field::Buoyancy(number), number.title()); }
    form.picker(tree, section, MASK, "Affected Layers", &super::popup::mask_label(value.affected_layers), editable);
    let source = buoyancy_surface_2d(&form.app.world, entity, value);
    let height = source.height.map_or("—".into(), |height| format!("{} m", number_text(height)));
    form.message(tree, section, "P2BuoyancyHeight", &format!("Surface Y: {height}"), pk::TEXT);
    let (message, hint) = feedback(source.status);
    let warning = matches!(source.status, BuoyancyStatus2D::MissingTransform | BuoyancyStatus2D::Inactive | BuoyancyStatus2D::InvalidHeight | BuoyancyStatus2D::InvalidBody);
    let color = if warning { pk::WARN } else { pk::MUTED };
    let row = tree.spawn("P2BuoyancyFeedback", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, gap: 5.0, align_items: Some(Align::Start), ..Default::default() });
    let icon = kit::icon(tree, "P2BuoyancyFeedback::icon", if warning { ic::TRIANGLE_ALERT } else if source.status == BuoyancyStatus2D::Configured { ic::CHECK } else { ic::INFO }, 12.0, color);
    let text = tree.spawn("P2BuoyancyFeedback::text", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, flex_grow: 1.0, ..Default::default() });
    let narrow = Form { width: form.width - 35.0, ..*form };
    narrow.message(tree, text, "P2BuoyancyStatus", message, color);
    if let Some(hint) = hint { narrow.message(tree, text, "P2BuoyancyHint", hint, pk::MUTED); }
    tree.add_child(row, icon);
    tree.add_child(row, text);
    tree.add_child(section, row);
}

#[cfg(any(test, feature = "qa-harness"))]
mod verification;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use verification::verify_authoring;
