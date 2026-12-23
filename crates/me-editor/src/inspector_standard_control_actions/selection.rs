//! Shared controls retain the destination's hierarchy bindings on reset and paste.
use super::*;
use crate::inspector_actions::{components::{self, Value}, fields::edit_selection};
use crate::state::CompKind;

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
