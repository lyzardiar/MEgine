//! Platform Effector 2D Inspector and its uncommitted Scene preview.

use super::{Draft, Field, form::Form};
use crate::canvas_ops::edit_components;
use crate::insp_widgets::{SLIDER_FRACTIONS, component_header_checkable, field_box};
use crate::kit;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::{Entity, LocalTransform, World};
use me_physics::OneWayPlatform2D;
use me_scene::CanvasComponentEdit as Edit;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

#[cfg(test)]
#[path = "platform_effector_tests.rs"]
mod tests;

pub(crate) const ADD: &str = "P2AddPlatformEffector";
pub(super) const FOLD: &str = "P2FoldPlatformEffector";
pub(super) const MENU: &str = "P2PlatformEffectorMenu";
pub(super) const REMOVE: &str = "P2RemovePlatformEffector";
pub(crate) const ENABLE: &str = "P2PlatformEffectorEnabled";
pub(super) const SLIDER: &str = "P2PlatformArcSlider";
const DEPTH: &str = "CanvasEdit_P2_PlatformDepth_0";
const TITLE: &str = "Platform Effector 2D";
pub(crate) const ALIAS: &str = "one-way platform 2d";
const DIRECTION_ERROR: &str = "Enter a finite, non-zero direction.";
const PRESETS: [(&str, &str, [f32; 2]); 4] = [
    ("P2PlatformUp", "Up", [0.0, 1.0]), ("P2PlatformDown", "Down", [0.0, -1.0]),
    ("P2PlatformLeft", "Left", [-1.0, 0.0]), ("P2PlatformRight", "Right", [1.0, 0.0]),
];

pub(super) fn is_control(name: &str) -> bool {
    matches!(name, FOLD | ENABLE | MENU | SLIDER) || name.starts_with("CanvasEdit_P2_Platform") || PRESETS.iter().any(|(id, ..)| name == *id)
}

pub(super) fn get(world: &World, entity: Entity) -> Option<OneWayPlatform2D> { world.get::<OneWayPlatform2D>(entity).copied() }

pub(super) fn editable(state: &EditorState, app: &App, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && !state.locked_entities.contains(&entity.to_bits()) && app.world.get::<LocalTransform>(entity).is_some()
}

pub(super) fn menu_entry(state: &EditorState, app: &App, target: Option<Entity>) -> Option<MenuEntry> {
    if target.is_some_and(|entity| get(&app.world, entity).is_some()) { return None; }
    let allowed = target.is_some_and(|entity| editable(state, app, entity));
    let hint = if state.is_playing || state.is_paused { "Read-only while playing" }
        else if !allowed { "Select an editable object with Transform" } else { "" };
    Some(item_ex(ADD, Some(ic::PACKAGE), TITLE, hint, allowed, false))
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let preset = PRESETS.iter().find(|(id, ..)| name == *id);
    if !matches!(name, ADD | FOLD | ENABLE | SLIDER) && preset.is_none() { return false; }
    if name == FOLD {
        if !state.canvas_fields_folded.remove(FOLD) { state.canvas_fields_folded.insert(FOLD); }
        return true;
    }
    let target = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    if name == ADD { state.close_menus(); }
    let Some(entity) = target.filter(|&entity| editable(state, app, entity)) else { return true };
    match (name, get(&app.world, entity)) {
        (ADD, None) => {
            edit_components(state, app, entity, "Add Platform Effector 2D", [Edit::OneWayPlatform2D(Some(OneWayPlatform2D::default()))]);
            state.canvas_fields_folded.remove(FOLD);
            if state.inspected_entity() == Some(entity) { super::area_force::focus(state, FOLD); }
        }
        (ENABLE, Some(value)) => write(state, app, entity, value, OneWayPlatform2D { enabled: !value.enabled, ..value }, "Toggle Platform Effector 2D"),
        (SLIDER, Some(_)) => { super::begin_field("CanvasEdit_P2_PlatformArc_0", state, app); }
        (_, Some(value)) if let Some(&(_, _, local_up)) = preset => {
            state.physics_ui.platform_errors[0] = None;
            write(state, app, entity, value, OneWayPlatform2D { local_up, ..value }, "Edit Platform Effector Direction");
        }
        _ => {}
    }
    true
}

pub(super) fn write(state: &mut EditorState, app: &mut App, entity: Entity, old: OneWayPlatform2D, next: OneWayPlatform2D, label: &str) {
    let bits = |value: OneWayPlatform2D| [value.local_up[0], value.local_up[1], value.surface_arc_deg, value.max_penetration].map(f32::to_bits);
    if old.enabled != next.enabled || bits(old) != bits(next) {
        edit_components(state, app, entity, label, [Edit::OneWayPlatform2D(Some(next))]);
    }
}

pub(super) fn field_index(field: Field) -> Option<usize> {
    match field { Field::PlatformUp => Some(0), Field::PlatformArc => Some(1), Field::PlatformDepth => Some(2), _ => None }
}

pub(super) fn values(field: Field, value: OneWayPlatform2D) -> [f32; 2] {
    match field {
        Field::PlatformUp => value.local_up,
        Field::PlatformArc => [value.surface_arc_deg, 0.0],
        Field::PlatformDepth => [value.max_penetration, 0.0],
        _ => unreachable!("platform numeric field"),
    }
}

pub(super) fn parse_draft(draft: &Draft, value: OneWayPlatform2D) -> Result<OneWayPlatform2D, (usize, &'static str)> {
    let mut next = values(draft.field, value.sanitized());
    for (axis, component) in next.iter_mut().enumerate().take(draft.field.count()) {
        if !draft.changed[axis] { continue; }
        *component = draft.text[axis].trim().parse::<f32>().ok().filter(|value| value.is_finite())
            .ok_or((axis, if draft.field == Field::PlatformUp { DIRECTION_ERROR } else { "Enter a finite number." }))?;
    }
    match draft.field {
        Field::PlatformUp => {
            let candidate = OneWayPlatform2D { local_up: next, ..value };
            if !candidate.has_valid_local_up() { return Err((0, DIRECTION_ERROR)); }
            Ok(OneWayPlatform2D { local_up: candidate.sanitized().local_up, ..value })
        }
        Field::PlatformArc => Ok(OneWayPlatform2D { surface_arc_deg: next[0].clamp(1.0, 180.0), ..value }),
        Field::PlatformDepth => Ok(OneWayPlatform2D { max_penetration: next[0].clamp(0.0, 4.0), ..value }),
        _ => unreachable!("platform numeric field"),
    }
}

fn live_draft(state: &EditorState, entity: Entity) -> Option<Draft> {
    let draft = state.physics_ui.draft.as_ref().filter(|draft| draft.entity == Some(entity) && field_index(draft.field).is_some())?;
    let mut draft = Draft { entity: draft.entity, field: draft.field, text: draft.text.clone(), changed: draft.changed, error: draft.error };
    if state.focused_input == FocusedInput::InspectorCanvas
        && let Some((field, axis)) = state.numeric_field.as_deref().and_then(Field::parse_key)
        && field == draft.field && state.numeric_draft != draft.text[axis] {
        draft.text[axis].clone_from(&state.numeric_draft);
        draft.changed[axis] = true;
        draft.error = None;
    }
    Some(draft)
}

pub(super) fn preview_value(state: &EditorState, app: &App, entity: Entity) -> Option<OneWayPlatform2D> {
    let value = get(&app.world, entity)?;
    if state.is_playing || state.inspected_entity() != Some(entity) { return Some(value); }
    if let Some(drag) = state.physics_ui.platform_drag.as_ref().filter(|drag| drag.entity == entity && drag.moved) { return Some(drag.next); }
    Some(live_draft(state, entity).filter(|draft| draft.changed.contains(&true)).and_then(|draft| parse_draft(&draft, value).ok()).unwrap_or(value))
}

pub(super) struct Drag {
    entity: Entity,
    rect: Option<UiRect>,
    start: f32,
    old: OneWayPlatform2D,
    next: OneWayPlatform2D,
    moved: bool,
}

pub(crate) fn pointer(tree: &UiTree, cursor: [f32; 2], button: MouseButton, input: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    if state.physics_ui.platform_drag.is_some() {
        if button == MouseButton::Left && input == ElementState::Released {
            motion(state, cursor[0]);
            let drag = state.physics_ui.platform_drag.take().unwrap();
            if state.inspected_entity() == Some(drag.entity) && editable(state, app, drag.entity) {
                if drag.moved {
                    state.physics_ui.platform_errors[if drag.rect.is_some() { 1 } else { 2 }] = None;
                    write(state, app, drag.entity, drag.old, drag.next, "Edit Platform Effector 2D");
                }
                else { super::begin_field(DEPTH, state, app); }
            }
        }
        return true;
    }
    if button != MouseButton::Left || !input.is_pressed() || state.open_menu != OpenMenu::None { return false; }
    let name = crate::controls_ctx::hover_name(tree, cursor[0], cursor[1]);
    if !matches!(name.as_str(), SLIDER | DEPTH) { return false; }
    let Some(entity) = state.inspected_entity().filter(|&entity| editable(state, app, entity)) else { return false };
    crate::keyboard::finish_text_focus(state, app);
    let Some(old) = get(&app.world, entity) else { return false };
    let rect = if name == SLIDER { crate::workspace::find_rect(tree, SLIDER) } else { None };
    state.physics_ui.platform_drag = Some(Drag { entity, rect, start: cursor[0], old, next: old, moved: false });
    super::area_force::focus(state, &name);
    motion(state, cursor[0]);
    true
}

pub(crate) fn motion(state: &mut EditorState, x: f32) -> bool {
    let Some(drag) = state.physics_ui.platform_drag.as_mut() else { return false };
    if let Some(rect) = drag.rect {
        drag.next.surface_arc_deg = (1.0 + (x - rect.x) / rect.width.max(1.0) * 179.0).round().clamp(1.0, 180.0);
        drag.moved = true;
    } else if drag.moved || (x - drag.start).abs() >= 3.0 {
        let steps = ((x - drag.start) / 3.0).round();
        drag.next.max_penetration = (drag.old.sanitized().max_penetration + steps * 0.01).clamp(0.0, 4.0);
        drag.moved = true;
    }
    true
}

pub(crate) fn cancel_drag(state: &mut EditorState) -> bool { state.physics_ui.platform_drag.take().is_some() }

pub(crate) fn before_history(state: &mut EditorState) {
    cancel_drag(state);
    state.physics_ui.platform_errors = Default::default();
    if state.physics_ui.draft.as_ref().is_some_and(|draft| field_index(draft.field).is_some()) { super::cancel_draft(state); }
}

pub(super) fn slider_key(key: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
    if state.physics_ui.keyboard_target.as_deref() != Some(SLIDER) || state.focused_input != FocusedInput::None { return false; }
    let Some(entity) = state.inspected_entity().filter(|&entity| editable(state, app, entity)) else { return false };
    let Some(old) = get(&app.world, entity) else { return false };
    let current = old.sanitized().surface_arc_deg;
    let surface_arc_deg = match key {
        KeyCode::ArrowLeft | KeyCode::ArrowDown => (current - 1.0).max(1.0),
        KeyCode::ArrowRight | KeyCode::ArrowUp => (current + 1.0).min(180.0),
        KeyCode::Home => 1.0,
        KeyCode::End => 180.0,
        _ => return false,
    };
    state.physics_ui.platform_errors[1] = None;
    write(state, app, entity, old, OneWayPlatform2D { surface_arc_deg, ..old }, "Edit Platform Effector Surface Arc");
    true
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity) {
    let state = form.state;
    let authored = if state.is_playing && let Some((snapshot, ids)) = &state.edit_snapshot
        && let Some(stable_id) = ids.get(&entity.to_bits()) {
        snapshot.entities.iter().find(|record| record.stable_id == *stable_id).and_then(|record| record.one_way_platform_2d)
    } else { get(&form.app.world, entity) };
    let Some(raw) = authored else { return };
    let editable = editable(state, form.app, entity);
    let narrow = form.width < 260.0;
    let open = !state.canvas_fields_folded.contains(FOLD);
    let check = component_header_checkable(tree, state, parent, FOLD, if editable { ENABLE } else { "P2PlatformEffectorEnabled::readonly" }, raw.enabled,
        (!narrow).then_some((ic::PACKAGE, super::SOLID)), TITLE, open, if editable { MENU } else { "" });
    let node = tree.get_mut(check).unwrap();
    node.accessible_label = Some("Enabled".into());
    node.style.hit_test_transparent = !editable;
    if !open { return; }
    let section = form.section(tree, parent, "P2PlatformEffectorSection");
    let status = match super::wireframe::one_way_mount(form.app, state, entity) {
        Err(reason) => Some((reason, pk::WARN)),
        Ok(_) if !raw.enabled => Some(("Disabled. Solid colliders block from both sides.", pk::MUTED)),
        _ => None,
    };
    if let Some((message, color)) = status { form.message(tree, section, "P2PlatformEffectorStatus", message, color); }

    let effective = raw.sanitized();
    let preview = if state.is_playing { effective } else { preview_value(state, form.app, entity).unwrap_or(raw).sanitized() };
    let direction = form.row(tree, section, "P2PlatformUpRow", "Local Up");
    let row = |tree: &mut UiTree, name: &str| {
        let row = kit::row(tree, name, 24.0, 5.0, [0.0; 2]);
        tree.add_child(section, row);
        row
    };
    let indent = |tree: &mut UiTree, row: UiNodeId| {
        if !narrow {
            let spacer = kit::text(tree, "P2PlatformPresetSpace", "", 11.5, pk::TEXT, FontKind::Sans, Some(if form.width < 300.0 { 100.0 } else { 126.0 }));
            tree.add_child(row, spacer);
        }
    };
    for (axis, caption) in ["X", "Y"].into_iter().enumerate() {
        let row = if narrow && axis == 1 { row(tree, "P2PlatformUpRowY") } else { direction };
        let pair = kit::row(tree, format!("P2PlatformDirection::{caption}"), 24.0, 4.0, [0.0; 2]);
        let pair_style = tree.get(pair).unwrap().style;
        tree.set_style(pair, UiStyle { width: Some(0.0), flex_grow: 1.0, ..pair_style });
        let axis_label = kit::text(tree, format!("P2PlatformDirectionLabel::{caption}"), caption, 11.0, pk::MUTED, FontKind::Sans, Some(12.0));
        tree.add_child(pair, axis_label);
        number(tree, form, pair, Field::PlatformUp, axis, effective.local_up[axis], editable, &format!("Local Up {caption}"));
        tree.add_child(row, pair);
    }
    for (i, items) in PRESETS.chunks(if narrow { 2 } else { 4 }).enumerate() {
        let preset_row = row(tree, if i == 0 { "P2PlatformPresetRow" } else { "P2PlatformPresetRow2" });
        indent(tree, preset_row);
        for &(id, label, vector) in items {
            let button = kit::text_btn(tree, state, id, None, label, false, 24.0, true, effective.local_up == vector, if editable { pk::TEXT } else { pk::MUTED });
            let node = tree.get_mut(button).unwrap();
            node.accessible_label = Some(label.into());
            node.style = UiStyle { width: Some(0.0), flex_grow: 1.0, hit_test_transparent: !editable, pad: Some([5.0, 0.0, 3.0, 0.0]), ..node.style };
            tree.add_child(preset_row, button);
        }
    }
    feedback(tree, form, section, Field::PlatformUp, (!raw.has_valid_local_up()).then(|| format!("Using local up [{}, {}].", effective.local_up[0], effective.local_up[1])));

    let arc = form.row(tree, section, "P2PlatformArcRow", "Surface Arc (°)");
    let slider = tree.spawn(SLIDER, WidgetKind::Panel, UiStyle { direction: FlexDir::Row, flex_grow: 2.0, width: Some(0.0), height: Some(24.0),
        hit_test_transparent: !editable, align_items: Some(Align::Center), ..Default::default() });
    tree.get_mut(slider).unwrap().accessible_label = Some("Surface Arc slider".into());
    let track = tree.spawn("P2PlatformArcSlider::track", WidgetKind::Panel, UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(3.0), corner_radius: 1.5, fill_color: pk::INPUT_BORDER,
        hit_test_transparent: true, ..Default::default() });
    tree.add_child(slider, track);
    tree.add_child(arc, slider);
    SLIDER_FRACTIONS.with(|sliders| sliders.borrow_mut().push((SLIDER.into(), (preview.surface_arc_deg - 1.0) / 179.0)));
    let arc_number = if narrow { row(tree, "P2PlatformArcNumberRow") } else { arc };
    number(tree, form, arc_number, Field::PlatformArc, 0, preview.surface_arc_deg, editable, "Surface Arc");
    feedback(tree, form, section, Field::PlatformArc, (effective.surface_arc_deg != raw.surface_arc_deg).then(|| format!("Using {}°.", effective.surface_arc_deg)));

    let depth = form.row(tree, section, "P2PlatformDepthRow", "Max Penetration");
    number(tree, form, depth, Field::PlatformDepth, 0, preview.max_penetration, editable, "Max Penetration");
    let units = kit::text(tree, "P2PlatformDepthUnits", "units", 11.0, pk::MUTED, FontKind::Sans, Some(32.0));
    tree.add_child(depth, units);
    feedback(tree, form, section, Field::PlatformDepth, (effective.max_penetration != raw.max_penetration).then(|| format!("Using {} units.", effective.max_penetration)));
}

fn saved_draft<'a>(form: &'a Form<'_>, field: Field) -> Option<&'a Draft> {
    form.state.physics_ui.draft.as_ref().filter(|draft| draft.field == field && draft.entity == form.entity)
        .or_else(|| form.state.physics_ui.platform_errors[field_index(field)?].as_ref().filter(|draft| draft.entity == form.entity))
}

fn number(tree: &mut UiTree, form: &Form<'_>, row: UiNodeId, field: Field, axis: usize, value: f32, editable: bool, label: &str) {
    let state = form.state;
    let key = field.key(axis);
    let id = if editable { format!("CanvasEdit_{key}") } else { format!("P2Readonly::{key}") };
    let input = field_box(tree, &id, editable && state.hovered == id);
    let focused = editable && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(&key);
    let draft = editable.then(|| saved_draft(form, field)).flatten();
    let invalid = field_error(form, field).is_some_and(|(i, _)| i == axis);
    let node = tree.get_mut(input).unwrap();
    node.accessible_label = Some(label.into());
    node.style = UiStyle { hit_test_transparent: !editable, clip_children: true, border_color: if invalid { pk::ERR } else if focused { pk::PINK } else { node.style.border_color }, ..node.style };
    let text = if focused {
        tree.spawn(format!("{id}::draft"), WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: String::new(), focused: true, ime_preedit: state.ime_preedit.clone() },
            UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(24.0), text_color: pk::HI, font_size: 12.0, ..Default::default() })
    } else {
        let text = draft.map_or_else(|| value.to_string(), |draft| draft.text[axis].clone());
        kit::text_grow(tree, format!("{id}::value"), &text, 12.0, if editable { pk::HI } else { pk::MUTED }, FontKind::Sans)
    };
    tree.add_child(input, text);
    tree.add_child(row, input);
}

fn feedback(tree: &mut UiTree, form: &Form<'_>, section: UiNodeId, field: Field, effective: Option<String>) {
    if let Some((_, message)) = field_error(form, field) {
        form.message(tree, section, &format!("P2{}Error", field.name()), message, pk::ERR);
    } else if let Some(message) = effective {
        form.message(tree, section, &format!("P2{}Effective", field.name()), &message, pk::WARN);
    }
}

fn field_error(form: &Form<'_>, field: Field) -> Option<(usize, &'static str)> {
    let entity = form.entity?;
    if !editable(form.state, form.app, entity) { return None; }
    if let Some(draft) = live_draft(form.state, entity).filter(|draft| draft.field == field && draft.changed.contains(&true)) {
        return parse_draft(&draft, get(&form.app.world, entity)?).err();
    }
    saved_draft(form, field).and_then(|draft| draft.error)
}
