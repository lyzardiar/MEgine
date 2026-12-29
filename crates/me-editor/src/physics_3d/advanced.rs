use super::inspector::{Form, make_readonly};
use crate::{insp_widgets, inspector_actions::multi_components, kit, state::{CompKind, EditorState, FocusPanel, FocusedInput}, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::{SceneOp, TransactionBatch, physics_3d_inspector::{CHARACTER_CONTROLLER_3D, FieldDescriptor, FieldKind, FieldValue}};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

#[path = "advanced/geometry.rs"]
pub(crate) mod geometry;
#[cfg(test)]
#[path = "advanced/tests.rs"]
mod tests;

pub(crate) const ADD: &str = "AddComp_CharacterController3D";
pub(crate) const FOLD: &str = "Fold_CharacterController3D";
pub(crate) const MENU: &str = "CompMenu_CharacterController3D";
pub(crate) const BODY: &str = "CharacterController3DBody";
const INPUT: &str = "Input_P3Controller_";
const TOGGLE: &str = "Toggle_P3Controller_";

pub(super) struct Draft {
    id: String,
    targets: Vec<Entity>,
    initial: String,
    error: bool,
}

fn field_key(field: &FieldDescriptor) -> &str { field.key.rsplit('.').next().unwrap_or(field.key) }

fn field_and_axis(id: &str) -> Option<(&'static FieldDescriptor, usize)> {
    let suffix = id.strip_prefix(INPUT)?;
    let (key, axis) = suffix.rsplit_once('_')?;
    let axis = match axis { "X" => 0, "Y" => 1, "Z" => 2, _ => return None };
    let field = CHARACTER_CONTROLLER_3D.fields.iter().find(|field| field_key(field) == key)?;
    match field.kind {
        FieldKind::Vec3 => Some((field, axis)),
        FieldKind::Float { .. } if axis == 0 => Some((field, 0)),
        _ => None,
    }
}

fn toggle_field(id: &str) -> Option<&'static FieldDescriptor> {
    let key = id.strip_prefix(TOGGLE)?;
    CHARACTER_CONTROLLER_3D.fields.iter().find(|field| field_key(field) == key && matches!(field.kind, FieldKind::Bool))
}

pub(crate) fn prefab_controls(key: &str) -> Option<Vec<String>> {
    let key = key.strip_prefix("character_controller_3d.")?;
    let field = CHARACTER_CONTROLLER_3D.fields.iter().find(|field| field_key(field) == key)?;
    Some(match field.kind {
        FieldKind::Bool => vec![format!("{TOGGLE}{key}")],
        FieldKind::Float { .. } => vec![format!("{INPUT}{key}_X")],
        FieldKind::Vec3 => ["X", "Y", "Z"].map(|axis| format!("{INPUT}{key}_{axis}")).into(),
        FieldKind::Geometry => return None,
    })
}

pub(super) fn writable(state: &EditorState, targets: &[Entity], kind: CompKind) -> bool {
    !targets.is_empty() && targets.iter().all(|&e| multi_components::editable(state, e, kind) && crate::inspector_actions::components::edit_lock(state, e).is_empty())
}

fn common<T: PartialEq>(targets: &[Entity], read: impl Fn(Entity) -> Option<T>) -> Option<T> {
    let (&first, rest) = targets.split_first()?;
    let value = read(first)?;
    rest.iter().all(|&e| read(e).as_ref() == Some(&value)).then_some(value)
}

fn scalar(field: &FieldDescriptor, app: &App, entity: Entity, axis: usize) -> Option<f32> {
    match field.read(&app.world, entity)? {
        FieldValue::Float(value) => Some(value),
        FieldValue::Vec3(value) => Some(value[axis]),
        _ => None,
    }
}

pub(crate) fn build_controller(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    let targets = state.inspected_entities();
    if targets.is_empty() || !targets.iter().all(|&e| CHARACTER_CONTROLLER_3D.contains(&app.world, e)) { return; }
    let open = !state.canvas_fields_folded.contains(FOLD);
    let name = if width < 260.0 { "Character Controller" } else { CHARACTER_CONTROLLER_3D.label };
    let editable = writable(state, targets, CompKind::CharacterController3D);
    let Some(enabled_field) = toggle_field("Toggle_P3Controller_enabled") else { return; };
    let enabled = common(targets, |e| match enabled_field.read(&app.world, e)? { FieldValue::Bool(value) => Some(value), _ => None });
    let check = insp_widgets::component_header_checkable(tree, state, parent, FOLD, "Toggle_P3Controller_enabled", enabled, None, name, open, MENU);
    if !editable { insp_widgets::disable_checkbox(tree, check); }
    if !open { return; }
    let form = Form { app, state, entity: state.inspected_entity(), width };
    let panel = form.section(tree, parent, BODY);
    if let Some(reason) = targets.iter().find_map(|&entity| CHARACTER_CONTROLLER_3D.available(&app.world, entity).err()) {
        form.message(tree, panel, "P3ControllerDependency", reason, pk::ERR);
    }
    for field in CHARACTER_CONTROLLER_3D.fields.iter().filter(|field| field_key(field) != "enabled") {
        let allowed = editable && targets.iter().all(|&e| field.is_editable(&app.world, e));
        let key = field_key(field);
        match field.kind {
            FieldKind::Bool => {
                let id = format!("{TOGGLE}{key}");
                let value = common(targets, |e| match field.read(&app.world, e)? { FieldValue::Bool(value) => Some(value), _ => None });
                let row = form.row(tree, panel, &id, field.label, false);
                let control = insp_widgets::checkbox_value(tree, &id, value, allowed);
                tree.get_mut(control).unwrap().accessible_label = Some(field.label.into());
                tree.add_child(row, control);
            }
            FieldKind::Float { .. } | FieldKind::Vec3 => {
                let prefix = format!("{INPUT}{key}");
                let axes = if matches!(field.kind, FieldKind::Vec3) { 3 } else { 1 };
                numbers(tree, &form, panel, &prefix, field.label, axes, allowed, |axis| common(targets, |e| scalar(field, app, e, axis)).map(|value| value.to_string()));
            }
            FieldKind::Geometry => {}
        }
    }
}

pub(super) fn numbers(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, prefix: &str, label: &str, axes: usize, allowed: bool, values: impl Fn(usize) -> Option<String>) {
    let stack = axes > 1 && form.width < 240.0;
    let mut row = form.row(tree, parent, prefix, label, axes > 1);
    let state = form.state;
    for (axis, suffix) in ["X", "Y", "Z", "W"].into_iter().enumerate().take(axes) {
        let id = format!("{prefix}_{suffix}");
        if stack && axis != 0 {
            row = kit::row(tree, format!("{id}::row"), 24.0, 4.0, [0.0; 2]);
            tree.add_child(parent, row);
        }
        let focused = allowed && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(id.as_str());
        let invalid = focused && state.physics_3d_ui.advanced_draft.as_ref().is_some_and(|d| d.error);
        let control = insp_widgets::field_box(tree, &id, allowed && state.hovered == id);
        tree.get_mut(control).unwrap().accessible_label = Some(if axes == 1 { label.into() } else { format!("{label} {suffix}") });
        let style = tree.get(control).unwrap().style;
        tree.set_style(control, UiStyle { gap: 2.0, pad: Some([3.0, 0.0, 3.0, 0.0]), border_color: if invalid { pk::ERR } else if focused { pk::PINK } else { style.border_color }, ..style });
        if !allowed { make_readonly(tree, control); }
        if axes > 1 {
            let color = if allowed { [pk::AXIS_X, pk::AXIS_Y, pk::AXIS_Z, pk::MUTED][axis] } else { pk::MUTED };
            let axis_label = kit::text(tree, format!("{id}::axis"), suffix, 10.5, color, FontKind::SansSemibold, Some(10.0));
            tree.add_child(control, axis_label);
        }
        let value = if focused {
            tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: state.ime_preedit.clone() },
                UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), text_color: pk::HI, font_size: 11.0, ..Default::default() })
        } else {
            let value = values(axis);
            kit::text_grow(tree, format!("{id}::value"), value.as_deref().unwrap_or(crate::inspector_actions::transforms::MIXED), 11.0, if allowed && value.is_some() { pk::HI } else { pk::MUTED }, FontKind::Sans)
        };
        tree.add_child(control, value);
        tree.add_child(row, control);
    }
}

pub(crate) fn build_multi_geometry(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    geometry::build(tree, &Form { app, state, entity: None, width }, parent);
}

pub(super) fn focusable(name: &str) -> bool {
    matches!(name, FOLD | MENU | "Fold_P3Geometry") || field_and_axis(name).is_some() || toggle_field(name).is_some() || geometry::focusable(name)
}

pub(super) fn begin(name: &str, state: &mut EditorState, app: &App) -> bool {
    let targets = state.inspected_entities();
    let initial = if let Some((field, axis)) = field_and_axis(name) {
        if !writable(state, targets, CompKind::CharacterController3D) || !targets.iter().all(|&e| field.is_editable(&app.world, e)) { return true; }
        common(targets, |e| scalar(field, app, e, axis)).map(|v| v.to_string())
    } else if let Some(cell) = geometry::Cell::parse(name) {
        if !geometry::editable(state, app) || !geometry::same_structure(app, targets) { return true; }
        common(targets, |e| cell.read(app, e)).map(|v| v.to_string())
    } else { return false; };
    if state.numeric_field.as_deref() == Some(name) { return true; }
    let initial = initial.unwrap_or_default();
    state.physics_3d_ui.advanced_draft = Some(Draft { id: name.into(), targets: targets.to_vec(), initial: initial.clone(), error: false });
    state.numeric_draft = initial;
    state.numeric_field = Some(name.into());
    state.focused_input = FocusedInput::InspectorCanvas;
    state.focus_panel = FocusPanel::Inspector;
    state.canvas_replace_draft = true;
    true
}

pub(super) fn cancel(state: &mut EditorState) -> bool {
    let Some(draft) = state.physics_3d_ui.advanced_draft.take() else { return false; };
    if state.numeric_field.as_deref() == Some(draft.id.as_str()) { super::actions::clear_focus(state); }
    true
}

fn controller_edit(field: &FieldDescriptor, e: Entity, value: FieldValue, app: &App) -> Result<Option<SceneOp>, &'static str> {
    if !field.is_editable(&app.world, e) { return Err("Field is read-only"); }
    if field.read(&app.world, e).as_ref() == Some(&value) { return Ok(None); }
    if matches!(value, FieldValue::Bool(true)) && field_key(field) == "enabled" { CHARACTER_CONTROLLER_3D.available(&app.world, e)?; }
    field.edit(&app.world, e, value).map(Some).ok_or("Invalid Character Controller value")
}

fn numeric_controller(field: &FieldDescriptor, axis: usize, app: &App, e: Entity, text: &str) -> Result<Option<SceneOp>, &'static str> {
    let old = scalar(field, app, e, axis).ok_or("Field no longer exists")?;
    let value = crate::inspector_actions::resolve_number(text, old).filter(|value| value.is_finite()).ok_or("Enter a finite number")?;
    let next = match field.kind {
        FieldKind::Float { min, max, .. } if (min..=max).contains(&value) => FieldValue::Float(value),
        FieldKind::Float { .. } => return Err("Value is outside the supported range"),
        FieldKind::Vec3 => {
            let Some(FieldValue::Vec3(mut vector)) = field.read(&app.world, e) else { return Err("Field no longer exists"); };
            vector[axis] = value;
            if me_base::Vec3::from_array(vector).try_normalize().is_none() { return Err("Up must be a finite, non-zero vector"); }
            FieldValue::Vec3(vector)
        }
        _ => return Err("Field no longer exists"),
    };
    controller_edit(field, e, next, app)
}

pub(super) fn commit(state: &mut EditorState, app: &mut App, keep_invalid: bool) -> bool {
    let Some(mut draft) = state.physics_3d_ui.advanced_draft.take() else { return false; };
    if state.numeric_field.as_deref() != Some(draft.id.as_str()) { return false; }
    if state.inspected_entities() != draft.targets || state.numeric_draft == draft.initial {
        super::actions::clear_focus(state);
        return true;
    }
    let text = state.numeric_draft.as_str();
    let result = if let Some((field, axis)) = field_and_axis(&draft.id) {
        if !writable(state, &draft.targets, CompKind::CharacterController3D) { Err("Selection is read-only") }
        else { collect(&draft.targets, |e| numeric_controller(field, axis, app, e, text)) }
    } else if let Some(cell) = geometry::Cell::parse(&draft.id) {
        if !geometry::editable(state, app) || !geometry::same_structure(app, &draft.targets) { Err("Selection no longer shares the same geometry structure") }
        else { collect(&draft.targets, |e| cell.edit(app, e, text)) }
    } else { Err("Field no longer exists") };
    let label = if field_and_axis(&draft.id).is_some() { "Edit Character Controller 3D" } else { "Edit Collider Geometry 3D" };
    match result {
        Ok(ops) => {
            super::actions::clear_focus(state);
            apply(state, app, label, ops);
        }
        Err(error) => {
            state.status_message = error.into();
            if keep_invalid { draft.error = true; state.physics_3d_ui.advanced_draft = Some(draft); }
            else { super::actions::clear_focus(state); }
        }
    }
    true
}

pub(super) fn collect(targets: &[Entity], create: impl Fn(Entity) -> Result<Option<SceneOp>, &'static str>) -> Result<Vec<SceneOp>, &'static str> {
    targets.iter().copied().map(create).filter_map(Result::transpose).collect()
}

pub(super) fn apply(state: &mut EditorState, app: &mut App, label: &str, ops: Vec<SceneOp>) {
    if !ops.is_empty() { state.commit_tx(app, TransactionBatch { label: label.into(), ops }); }
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == MENU {
        if !writable(state, state.inspected_entities(), CompKind::CharacterController3D) { return true; }
        crate::inspector_actions::components::set_context(state, CompKind::CharacterController3D);
        if let Some((_, rect)) = state.physics_3d_ui.tab_order.borrow().1.iter().find(|(id, _)| id == MENU) { state.context_pos = [rect.x, rect.y + rect.height]; }
        state.context_anchor_id = MENU.into();
        state.open_menu = crate::state::OpenMenu::CompContext;
        return true;
    }
    if name == FOLD {
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    if let Some(field) = toggle_field(name) {
        let targets = state.inspected_entities();
        if writable(state, targets, CompKind::CharacterController3D) {
            let next = !common(targets, |e| match field.read(&app.world, e)? { FieldValue::Bool(value) => Some(value), _ => None }).unwrap_or(false);
            match collect(targets, |e| controller_edit(field, e, FieldValue::Bool(next), app)) {
                Ok(ops) => apply(state, app, "Edit Character Controller 3D", ops),
                Err(reason) => state.status_message = reason.into(),
            }
        }
        return true;
    }
    geometry::command(name, state, app)
}
