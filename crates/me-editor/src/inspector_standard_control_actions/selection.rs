//! Shared controls retain the destination's hierarchy bindings on reset and paste.
use super::*;
use crate::inspector_actions::{multi_components::{self as components, Value}, fields::edit_selection};
use crate::state::{CompKind, FocusedInput};
use crate::inspector_actions::{header::common, transforms::MIXED};

pub(crate) fn local_bindings(mut value: Value, world: &World, e: Entity) -> Value {
    macro_rules! retain {
        ($target:ident, $ty:ty, $($field:ident),+) => {{
            let live = world.get::<$ty>(e);
            $($target.$field = live.map_or(Binding::Unassigned, |v| v.$field);)+
        }};
    }
    match &mut value {
        Value::Slider(v) => retain!(v, UiSlider, fill_rect, handle_rect, target_graphic),
        Value::Scrollbar(v) => retain!(v, UiScrollbar, handle_rect, scroll_rect),
        Value::Toggle(v) => retain!(v, UiToggle, group, graphic, target_graphic),
        Value::Dropdown(v) => retain!(v, UiDropdown, caption_text, caption_image, target_graphic),
        Value::Scroll(v) => retain!(v, me_scene::ScrollRect, viewport, content),
        Value::Input(v) => retain!(v, me_scene::UiInputField, text_entity, placeholder_entity),
        _ => {}
    }
    value
}

pub(crate) fn replace(state: &mut EditorState, app: &mut App, kind: Kind, values: Vec<(Entity, Value)>, verb: &str) -> bool {
    let world = &app.world;
    let mut ops = Vec::new();
    let mut toggles = Vec::new();
    for (e, value) in values {
        if !components::editable(state, e, CompKind::Standard(kind)) || !kind.present(world, e) { return false; }
        match value {
            Value::Slider(v) => ops.extend(slider::direction_ops(world, e, *v)),
            Value::Scrollbar(v) => ops.extend(scrollbar::axis_ops(world, e, v)),
            Value::Toggle(v) => toggles.push((e, Some(*v))),
            Value::ToggleGroup(v) => {
                if world.get::<UiToggleGroup>(e) != Some(&v) { ops.extend(groups::group_ops(app, e, v)); }
            }
            Value::Dropdown(v) => {
                let Some(old) = world.get::<UiDropdown>(e) else { return false; };
                if v.value != old.value || v.options != old.options || v.placeholder_text != old.placeholder_text {
                    ops.extend(options::edit_ops(world, e, *v));
                } else if *v != *old { ops.push(edit_op(e, Edit::Dropdown(Some(*v)))); }
            }
            _ => return false,
        }
    }
    if !toggles.is_empty() { ops.extend(groups::edit_ops(app, toggles)); }
    commit(state, app, &format!("{verb} {}", kind.title()), ops)
}

pub(crate) fn remove_toggles(state: &mut EditorState, app: &mut App) {
    let edits = state.inspected_entities().iter().map(|&e| (e, None)).collect();
    let ops = groups::edit_ops(app, edits);
    commit(state, app, "Remove Toggle", ops);
}

pub(crate) fn independent(state: &EditorState, app: &App) -> bool {
    state.inspected_entities().iter().all(|&e| app.world.get::<UiScrollbar>(e).is_some_and(|v| v.scroll_rect == Binding::Unassigned))
}

pub(crate) fn stored(state: &EditorState, app: &App, id: &str) -> String {
    common(state, app, |a, e| fields::value(&a.world, e, id)).flatten().unwrap_or_else(|| MIXED.into())
}

pub(super) fn editable(state: &EditorState, app: &App, kind: Kind) -> bool {
    !state.inspected_entities().is_empty() && state.inspected_entities().iter().all(|&e|
        components::editable(state, e, CompKind::Standard(kind)) && kind.present(&app.world, e))
}

fn writable(state: &EditorState, app: &App, id: &str) -> bool {
    if id.starts_with("Input_Dropdown") {
        return editable(state, app, Kind::Dropdown)
            && state.inspected_entities().iter().all(|&e| fields::value(&app.world, e, id).is_some());
    }
    let kind = match id {
        "Input_SliderTarget" | "Input_SliderPrefix" | "Input_SliderScript" | "Input_SliderDecimals" => Kind::Slider,
        "Input_ToggleTarget" | "Input_ToggleOnText" | "Input_ToggleOffText" | "Input_ToggleScript" => Kind::Toggle,
        _ => return false,
    };
    let picker = kind.callback().unwrap().0;
    editable(state, app, kind) && common(state, app, |a, e| fields::callback_choice(&a.world, e, picker)).flatten().is_some()
        && state.inspected_entities().iter().all(|&e| fields::value(&app.world, e, id).is_some())
}

pub(crate) fn begin(state: &mut EditorState, app: &App, id: &str) -> bool {
    if state.inspected_entities().len() < 2 || !fields::is_field(id) { return false; }
    if !writable(state, app, id) || state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(id) { return true; }
    state.numeric_draft = stored(state, app, id);
    state.numeric_field = Some(id.into());
    state.canvas_replace_draft = true;
    state.focused_input = FocusedInput::InspectorCanvas;
    state.focus_panel = FocusPanel::Inspector;
    true
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, id: &str, replace: bool) -> bool {
    if state.inspected_entities().len() < 2 || !fields::is_field(id) { return false; }
    let draft = &state.numeric_draft;
    if !writable(state, app, id) || replace && (*draft == MIXED || stored(state, app, id) == *draft) { return true; }
    if !fields::valid_draft(id, draft) {
        state.numeric_field = Some(id.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        return true;
    }
    let mut ops = Vec::new();
    let mut label = "Edit Value Callback";
    for &e in state.inspected_entities() {
        if fields::value(&app.world, e, id).as_ref() == Some(draft) { continue; }
        let Some((name, edits)) = fields::field_ops(&app.world, e, id, draft) else { return true; };
        label = name;
        ops.extend(edits);
    }
    commit(state, app, label, ops);
    true
}

pub(super) fn pick(state: &mut EditorState, app: &mut App, id: &str, index: usize) {
    match id {
        "Drop_SliderDirection" => if let Some(&direction) = DIRECTIONS.get(index) {
            edit_selection(state, app, CompKind::Standard(Kind::Slider), |v| if let Value::Slider(slider) = v { slider.direction = direction; });
        },
        scrollbar::AXIS => if let Some(&axis) = scrollbar::AXES.get(index) {
            edit_selection(state, app, CompKind::Standard(Kind::Scrollbar), |v| if let Value::Scrollbar(bar) = v { bar.axis = axis; });
        },
        _ => {}
    }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if id == "Chk_ToggleIsOn" {
        let checked = !state.inspected_entities().iter().all(|&e| app.world.get::<UiToggle>(e).is_some_and(|t| t.is_on));
        if let Some(reason) = groups::switch_reason(app, state.inspected_entities(), checked) { state.status_message = reason.into(); }
        else { edit_selection(state, app, CompKind::Standard(Kind::Toggle), |v| if let Value::Toggle(t) = v { t.is_on = checked; }); }
        return true;
    }
    if id == "Chk_ToggleGroupAllowOff" {
        let checked = !state.inspected_entities().iter().all(|&e| app.world.get::<UiToggleGroup>(e).is_some_and(|g| g.allow_switch_off));
        edit_selection(state, app, CompKind::Standard(Kind::ToggleGroup), |v| if let Value::ToggleGroup(g) = v { g.allow_switch_off = checked; });
        return true;
    }
    if id == "Chk_SliderWholeNumbers" {
        let checked = !state.inspected_entities().iter().all(|&e| app.world.get::<UiSlider>(e).is_some_and(|v| v.whole_numbers));
        edit_selection(state, app, CompKind::Standard(Kind::Slider), |v| if let Value::Slider(slider) = v {
            slider.whole_numbers = checked;
            slider.normalize_values();
        });
        return true;
    }
    let Some(kind) = Kind::ALL.into_iter().find(|k| k.header().1 == id) else { return false; };
    let checked = !state.inspected_entities().iter().all(|&e| kind.enabled(&app.world, e) == Some(true));
    edit_selection(state, app, CompKind::Standard(kind), |value| match value {
        Value::Slider(v) => v.interactable = checked,
        Value::Scrollbar(v) => v.interactable = checked,
        Value::Toggle(v) => v.interactable = checked,
        Value::ToggleGroup(v) => v.enabled = checked,
        Value::Dropdown(v) => v.interactable = checked,
        _ => {}
    });
    true
}
