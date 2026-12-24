use super::*;
use me_scene::{BoolValueBinding as Bool, FloatValueBinding as Float, IntValueBinding as Int};

const SLIDER_NUMBERS: [&str; 4] = ["Input_SliderMin", "Input_SliderMax", "Input_SliderValue", "Input_SliderStep"];
const TEXT_FIELDS: [&str; 11] = ["Input_SliderTarget", "Input_SliderPrefix", "Input_SliderScript", "Input_ToggleTarget", "Input_ToggleOnText",
    "Input_ToggleOffText", "Input_ToggleScript", "Input_DropdownTarget", "Input_DropdownPrefix", "Input_DropdownScript", "Input_DropdownPlaceholder"];

pub(crate) fn is_field(id: &str) -> bool {
    SLIDER_NUMBERS.contains(&id) || TEXT_FIELDS.contains(&id) || scrollbar::is_field(id)
        || matches!(id, "Input_SliderDecimals" | "Input_DropdownMaxVisible" | "Input_DropdownItemHeight")
        || options::option_index(id, "Input_DropdownOptText_").is_some()
}

pub(crate) fn valid_draft(id: &str, draft: &str) -> bool {
    if matches!(id, "Input_SliderDecimals" | "Input_DropdownMaxVisible") { return draft.trim().parse::<i64>().is_ok(); }
    if SLIDER_NUMBERS.contains(&id) || id == "Input_DropdownItemHeight" || scrollbar::is_field(id) { return float(draft).is_some(); }
    true
}

pub(crate) fn copy_on_input(id: &str) -> bool {
    SLIDER_NUMBERS.contains(&id) || scrollbar::is_field(id) || matches!(id, "Input_SliderDecimals" | "Input_DropdownMaxVisible" | "Input_DropdownItemHeight")
}

fn float(draft: &str) -> Option<f32> { draft.trim().parse::<f32>().ok().filter(|v| v.is_finite()) }

pub(crate) fn value(world: &World, owner: Entity, id: &str) -> Option<String> {
    if id.starts_with("Input_Dropdown") {
        let value = world.get::<UiDropdown>(owner)?;
        return Some(match (id, &value.on_value_changed) {
            ("Input_DropdownPlaceholder", _) => value.placeholder_text.clone(),
            ("Input_DropdownMaxVisible", _) => value.effective_max_visible_items().to_string(),
            ("Input_DropdownItemHeight", _) => value.effective_item_height().to_string(),
            ("Input_DropdownTarget", Int::SyncText { target_name, .. }) => target_name.clone(),
            ("Input_DropdownPrefix", Int::SyncText { prefix, .. }) => prefix.clone(),
            ("Input_DropdownScript", Int::ScriptCallback { fn_name }) => fn_name.clone(),
            _ => value.options.get(options::option_index(id, "Input_DropdownOptText_")?)?.text.clone(),
        });
    }
    let (stored, _) = field_edit(world, owner, id, None)?;
    Some(stored)
}

pub(crate) fn field_ops(world: &World, owner: Entity, id: &str, draft: &str) -> Option<(&'static str, Vec<SceneOp>)> {
    if !valid_draft(id, draft) { return None; }
    let (_, edit) = field_edit(world, owner, id, Some(draft))?;
    let result = match edit {
        Edit::Slider(Some(value)) => {
            let unmodified = world.get::<UiSlider>(owner) == Some(&value);
            (if SLIDER_NUMBERS.contains(&id) { "Edit Slider Values" } else { "Edit Slider Callback" },
                if unmodified { Vec::new() } else if SLIDER_NUMBERS.contains(&id) { slider::value_ops(world, owner, value) } else { vec![edit_op(owner, Edit::Slider(Some(value)))] })
        }
        Edit::Scrollbar(Some(value)) => ("Edit Scrollbar Values", if world.get::<UiScrollbar>(owner) == Some(&value) { Vec::new() } else { vec![edit_op(owner, Edit::Scrollbar(Some(value)))] }),
        Edit::Dropdown(Some(value)) if matches!(id, "Input_DropdownPlaceholder" | "Input_DropdownMaxVisible" | "Input_DropdownItemHeight")
            || options::option_index(id, "Input_DropdownOptText_").is_some() => ("Edit Dropdown Values", options::edit_ops(world, owner, value)),
        Edit::Toggle(Some(ref value)) if world.get::<UiToggle>(owner) == Some(value) => ("Edit Toggle Callback", Vec::new()),
        Edit::Dropdown(Some(ref value)) if world.get::<UiDropdown>(owner) == Some(value) => ("Edit Dropdown Callback", Vec::new()),
        edit => ("Edit Value Callback", vec![edit_op(owner, edit)]),
    };
    Some(result)
}

pub(crate) fn edit_field(state: &mut EditorState, app: &mut App, owner: Entity, id: &str, draft: &str) -> bool {
    if !is_field(id) { return false; }
    if scrollbar::is_field(id) && !scrollbar::editable(state, owner) { return true; }
    if !valid_draft(id, draft) {
        state.canvas_controls.flash = Some((owner, id.into(), std::time::Instant::now()));
        return true;
    }
    if let Some((label, ops)) = field_ops(&app.world, owner, id, draft) { commit(state, app, label, ops); }
    true
}

fn field_edit(world: &World, e: Entity, id: &str, draft: Option<&str>) -> Option<(String, Edit)> {
    if scrollbar::is_field(id) {
        let mut value = *world.get::<UiScrollbar>(e)?;
        if value.scroll_rect != Binding::Unassigned { return None; }
        let (progress, size) = value.effective_values();
        let (stored, field) = if id == "Input_ScrollbarValue" { (progress, &mut value.value) } else { (size, &mut value.size) };
        if let Some(next) = draft.and_then(float) { *field = next.clamp(0.0, 1.0); }
        return Some((stored.to_string(), Edit::Scrollbar(Some(value))));
    }
    let text = |value: &mut String| {
        let original = value.clone();
        if let Some(draft) = draft { *value = draft.into(); }
        original
    };
    let number = |value: &mut f32| {
        let original = value.to_string();
        if let Some(draft) = draft.and_then(float) { *value = draft; }
        original
    };
    let integer = |value: u32, max| draft.and_then(|s| s.trim().parse::<i64>().ok()).map_or(value, |v| v.clamp(0, max) as u32);
    if id.starts_with("Input_Slider") {
        let mut slider = world.get::<UiSlider>(e)?.clone();
        let stored = match id {
            "Input_SliderMin" => number(&mut slider.min_value),
            "Input_SliderMax" => number(&mut slider.max_value),
            "Input_SliderValue" => { let mut value = slider.effective_values().effective_value; let old = number(&mut value); if draft.is_some() { slider.value = value; } old }
            "Input_SliderStep" => number(&mut slider.step_size),
            _ => match (&mut slider.on_value_changed, id) {
                (Float::SyncText { target_name, .. } | Float::SetSpriteAlpha { target_name } | Float::SetCanvasGroupAlpha { target_name }, "Input_SliderTarget") => text(target_name),
                (Float::SyncText { prefix, .. }, "Input_SliderPrefix") => text(prefix),
                (Float::SyncText { decimals, .. }, "Input_SliderDecimals") => { let old = decimals.to_string(); *decimals = integer(u32::from(*decimals), 255) as u8; old }
                (Float::ScriptCallback { fn_name }, "Input_SliderScript") => text(fn_name),
                _ => return None,
            }
        };
        return Some((stored, Edit::Slider(Some(slider))));
    }
    if id.starts_with("Input_Toggle") {
        let mut toggle = world.get::<UiToggle>(e)?.clone();
        let stored = match (&mut toggle.on_value_changed, id) {
            (Bool::SyncText { target_name, .. } | Bool::SetEntityActive { target_name, .. } | Bool::SetCanvasGroupInteractable { target_name, .. } | Bool::SetCanvasGroupBlocksRaycasts { target_name, .. }, "Input_ToggleTarget") => text(target_name),
            (Bool::SyncText { on_text, .. }, "Input_ToggleOnText") => text(on_text),
            (Bool::SyncText { off_text, .. }, "Input_ToggleOffText") => text(off_text),
            (Bool::ScriptCallback { fn_name }, "Input_ToggleScript") => text(fn_name),
            _ => return None,
        };
        return Some((stored, Edit::Toggle(Some(toggle))));
    }
    if !id.starts_with("Input_Dropdown") { return None; }
    let mut dropdown = world.get::<UiDropdown>(e)?.clone();
    let stored = match id {
        "Input_DropdownPlaceholder" => text(&mut dropdown.placeholder_text),
        "Input_DropdownMaxVisible" => { let old = dropdown.effective_max_visible_items().to_string(); dropdown.max_visible_items = integer(dropdown.max_visible_items, 32); old }
        "Input_DropdownItemHeight" => { let old = dropdown.effective_item_height().to_string(); number(&mut dropdown.item_height); old }
        _ => if let Some(i) = options::option_index(id, "Input_DropdownOptText_") { text(&mut dropdown.options.get_mut(i)?.text) } else {
            match (&mut dropdown.on_value_changed, id) {
                (Int::SyncText { target_name, .. }, "Input_DropdownTarget") => text(target_name),
                (Int::SyncText { prefix, .. }, "Input_DropdownPrefix") => text(prefix),
                (Int::ScriptCallback { fn_name }, "Input_DropdownScript") => text(fn_name),
                _ => return None,
            }
        },
    };
    Some((stored, Edit::Dropdown(Some(dropdown))))
}

pub(super) fn callback_edit(world: &World, e: Entity, id: &str, index: usize) -> Option<Edit> {
    Some(match id {
        "Drop_SliderOnChanged" => {
            let mut value = world.get::<UiSlider>(e)?.clone();
            if float_choice(&value.on_value_changed) == index { return None; }
            value.on_value_changed = match index {
                0 => Float::None,
                1 => Float::SyncText { target_name: String::new(), prefix: String::new(), decimals: 2 },
                2 => Float::SetSpriteAlpha { target_name: String::new() },
                3 => Float::ScriptCallback { fn_name: String::new() },
                4 => Float::SetCanvasGroupAlpha { target_name: String::new() },
                _ => return None,
            };
            Edit::Slider(Some(value))
        }
        "Drop_ToggleOnChanged" => {
            let mut value = world.get::<UiToggle>(e)?.clone();
            if bool_choice(&value.on_value_changed) == index { return None; }
            value.on_value_changed = match index {
                0 => Bool::None,
                1 => Bool::SyncText { target_name: String::new(), on_text: "On".into(), off_text: "Off".into() },
                2 => Bool::SetEntityActive { target_name: String::new(), invert: false },
                3 => Bool::ScriptCallback { fn_name: String::new() },
                4 => Bool::SetCanvasGroupInteractable { target_name: String::new(), invert: false },
                5 => Bool::SetCanvasGroupBlocksRaycasts { target_name: String::new(), invert: false },
                _ => return None,
            };
            Edit::Toggle(Some(value))
        }
        "Drop_DropdownOnChanged" => {
            let mut value = world.get::<UiDropdown>(e)?.clone();
            if int_choice(&value.on_value_changed) == index { return None; }
            value.on_value_changed = match index {
                0 => Int::None,
                1 => Int::SyncText { target_name: String::new(), prefix: String::new(), use_option_text: false },
                2 => Int::ScriptCallback { fn_name: String::new() },
                _ => return None,
            };
            Edit::Dropdown(Some(value))
        }
        _ => return None,
    })
}

pub(crate) fn float_choice(value: &Float) -> usize {
    match value { Float::None => 0, Float::SyncText { .. } => 1, Float::SetSpriteAlpha { .. } => 2, Float::ScriptCallback { .. } => 3, Float::SetCanvasGroupAlpha { .. } => 4 }
}
pub(crate) fn bool_choice(value: &Bool) -> usize {
    match value { Bool::None => 0, Bool::SyncText { .. } => 1, Bool::SetEntityActive { .. } => 2, Bool::ScriptCallback { .. } => 3, Bool::SetCanvasGroupInteractable { .. } => 4, Bool::SetCanvasGroupBlocksRaycasts { .. } => 5 }
}
pub(crate) fn int_choice(value: &Int) -> usize {
    match value { Int::None => 0, Int::SyncText { .. } => 1, Int::ScriptCallback { .. } => 2 }
}

pub(crate) fn callback_choice(world: &World, e: Entity, id: &str) -> Option<usize> {
    Some(match id {
        "Drop_SliderOnChanged" => float_choice(&world.get::<UiSlider>(e)?.on_value_changed),
        "Drop_ToggleOnChanged" => bool_choice(&world.get::<UiToggle>(e)?.on_value_changed),
        "Drop_DropdownOnChanged" => int_choice(&world.get::<UiDropdown>(e)?.on_value_changed),
        _ => return None,
    })
}

pub(crate) fn parameter(world: &World, e: Entity, id: &str) -> Option<bool> {
    match id {
        "Chk_ToggleInvert" => match world.get::<UiToggle>(e)?.on_value_changed {
            Bool::SetEntityActive { invert, .. } | Bool::SetCanvasGroupInteractable { invert, .. } | Bool::SetCanvasGroupBlocksRaycasts { invert, .. } => Some(invert),
            _ => None,
        },
        "Chk_DropdownSyncUseText" => match world.get::<UiDropdown>(e)?.on_value_changed {
            Int::SyncText { use_option_text, .. } => Some(use_option_text),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn toggle_parameter(state: &mut EditorState, app: &mut App, name: &str) {
    use crate::inspector_actions::header::common;
    let kind = if name == "Chk_ToggleInvert" { Kind::Toggle } else { Kind::Dropdown };
    let id = kind.callback().unwrap().0;
    if !selection::editable(state, app, kind) || common(state, app, |a, e| callback_choice(&a.world, e, id)).flatten().is_none() { return; }
    let checked = common(state, app, |a, e| parameter(&a.world, e, name)).flatten() != Some(true);
    let mut ops = Vec::new();
    for &e in state.inspected_entities() {
        let Some(value) = parameter(&app.world, e, name) else { return; };
        if value == checked { continue; }
        let edit = if kind == Kind::Toggle {
            let mut v = app.world.get::<UiToggle>(e).unwrap().clone();
            let (Bool::SetEntityActive { invert, .. } | Bool::SetCanvasGroupInteractable { invert, .. } | Bool::SetCanvasGroupBlocksRaycasts { invert, .. }) = &mut v.on_value_changed else { return; };
            *invert = checked;
            Edit::Toggle(Some(v))
        } else {
            let mut v = app.world.get::<UiDropdown>(e).unwrap().clone();
            let Int::SyncText { use_option_text, .. } = &mut v.on_value_changed else { return; };
            *use_option_text = checked;
            Edit::Dropdown(Some(v))
        };
        ops.push(edit_op(e, edit));
    }
    commit(state, app, "Edit Value Callback", ops);
}
