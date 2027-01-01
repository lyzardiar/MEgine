//! Validation, feedback and PropertyDrawer interaction handlers for declared field metadata.

use super::{App, EditorState, Entity, FieldTarget, Instant, ScriptFieldSchema, ScriptFieldType, Value, field, list_editable, require_scene_owner, set_field};

pub(in crate::inspector_panel) fn dropdown_key(target: &FieldTarget) -> (Entity, u32, String) {
    let key = match target.element {
        None => target.name.clone(),
        Some(el) => format!("{}~{}~{}", target.name, el.revision, el.index),
    };
    (target.entity, target.slot, key)
}

pub(in crate::inspector_panel) fn range_hint(declared: &ScriptFieldSchema) -> Option<String> {
    let format = |bound: f64| if declared.field_type == ScriptFieldType::F32 { (bound as f32).to_string() } else { bound.to_string() };
    match (declared.inspector.min.map(format), declared.inspector.max.map(format)) {
        (Some(min), Some(max)) => Some(format!("Range: {min} to {max}")),
        (Some(min), None) => Some(format!("Minimum: {min}")),
        (None, Some(max)) => Some(format!("Maximum: {max}")),
        (None, None) => None,
    }
}

pub(in crate::inspector_panel) fn accepts_range(state: &mut EditorState, declared: &ScriptFieldSchema, value: &Value) -> bool {
    if declared.inspector.accepts(value) { return true; }
    if !declared.inspector.options.is_empty() && !declared.inspector.options.iter().any(|opt| &opt.value == value) {
        state.status_message = format!("{} · Must be one of the declared options", declared.inspector_label());
    } else if let Some(hint) = range_hint(declared) {
        state.status_message = format!("{} · {hint}", declared.inspector_label());
    }
    false
}

pub(super) fn can_write(state: &mut EditorState, target: &FieldTarget, declared: &ScriptFieldSchema, value: Option<&Value>) -> bool {
    if declared.inspector.read_only { return false; }
    if let Some(value) = value && !accepts_range(state, declared, value) {
        state.script_ui.flash = Some((target.id(), Instant::now()));
        return false;
    }
    true
}

fn slider_bounds(declared: &ScriptFieldSchema) -> Option<(f64, f64)> {
    let (min, max) = (declared.inspector.min?, declared.inspector.max?);
    (min.is_finite() && max.is_finite() && min < max).then_some((min, max))
}

fn quantize_to_value(declared: &ScriptFieldSchema, current: &Value, raw: f64, min: f64, max: f64) -> Option<Value> {
    let step = declared.inspector.step.filter(|s| s.is_finite() && *s > 0.0);
    let snapped = match step {
        Some(step) => min + ((raw - min) / step).round() * step,
        None if matches!(current, Value::I32(_)) => raw.round(),
        None => raw,
    };
    let clamped = snapped.clamp(min, max);
    match current {
        Value::I32(_) => Some(Value::I32(clamped.round().clamp(i32::MIN as f64, i32::MAX as f64) as i32)),
        Value::F32(_) => {
            let mut val = clamped as f32;
            // Guard against f32 rounding pushing an endpoint barely outside f64 bounds.
            if f64::from(val) > max {
                val = if val > 0.0 { f32::from_bits(val.to_bits() - 1) }
                    else if val == 0.0 { f32::from_bits((-0.0_f32).to_bits() | 1) }
                    else { f32::from_bits(val.to_bits() + 1) };
            }
            if f64::from(val) < min {
                val = if val < 0.0 { f32::from_bits(val.to_bits() - 1) }
                    else if val == 0.0 { f32::from_bits(1) }
                    else { f32::from_bits(val.to_bits() + 1) };
            }
            val.is_finite().then_some(Value::F32(val))
        }
        _ => None,
    }
}

pub(in crate::inspector_panel) fn step_slider_value(declared: &ScriptFieldSchema, current: &Value, dir: f64) -> Option<Value> {
    let (min, max) = slider_bounds(declared)?;
    let cur = match current { Value::I32(v) => f64::from(*v), Value::F32(v) => f64::from(*v), _ => return None };
    let step = declared.inspector.step.filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or_else(|| if matches!(current, Value::I32(_)) { 1.0 } else { (max - min) / 100.0 });
    quantize_to_value(declared, current, cur + dir * step, min, max)
}

pub(in crate::inspector_panel) fn set_slider_ratio(state: &mut EditorState, app: &mut App, target: &FieldTarget, ratio: f64) -> bool {
    if !ratio.is_finite() || !require_scene_owner(state, app, target.entity) { return false; }
    if target.element.is_some() && !list_editable(state, app, target.entity) { return false; }
    let Some((declared, current)) = field(state, app, target) else { return false };
    if declared.inspector.read_only || !declared.inspector.slider { return false; }
    let Some((min, max)) = slider_bounds(&declared) else { return false };
    let raw = min + ratio.clamp(0.0, 1.0) * (max - min);
    let Some(next) = quantize_to_value(&declared, &current, raw, min, max) else { return false };
    if state.script_ui.preview.as_ref().is_some_and(|preview| preview.target == *target) {
        super::preview_value(state, app, next);
    } else {
        set_field(state, app, target, Some(next), "set_script_field");
    }
    true
}

pub(in crate::inspector_panel) fn begin_slider(state: &mut EditorState, app: &mut App, id: &str, rect: me_ui::UiRect, x: f32) -> bool {
    let Some(entity) = state.inspected_entity().filter(|&entity| super::scene_owner(app, entity)) else { return false };
    let Some(target) = FieldTarget::parse(entity, id, "ScriptSlider_") else { return false };
    if !rect.width.is_finite() || rect.width <= 0.0 || !x.is_finite() { return false; }
    let Some(slot) = super::slot(app, entity, target.slot) else { return false };
    let Some((declared, initial)) = field(state, app, &target) else { return false };
    if declared.inspector.read_only || !declared.inspector.slider || super::has_play_type_drift(state, &target, slot, &declared)
        || target.element.is_some() && !list_editable(state, app, entity) { return false; }
    if slider_bounds(&declared).is_none() || !matches!(initial, Value::I32(_) | Value::F32(_)) { return false; }
    super::focus(state, id);
    state.script_ui.preview = Some(super::Preview {
        target: target.clone(),
        before: super::slots(app, entity),
        initial,
        start_x: Some(x),
        slider_rect: Some([rect.x, rect.width]),
        pending: None,
    });
    let ratio = f64::from(((x - rect.x) / rect.width).clamp(0.0, 1.0));
    set_slider_ratio(state, app, &target, ratio);
    true
}

pub(super) fn move_slider(state: &mut EditorState, app: &mut App, x: f32) -> bool {
    let Some((target, [rx, rw])) = state.script_ui.preview.as_ref().and_then(|p| Some((p.target.clone(), p.slider_rect?))) else {
        return false;
    };
    if !x.is_finite() || rw <= 0.0 { return true; }
    let ratio = f64::from(((x - rx) / rw).clamp(0.0, 1.0));
    set_slider_ratio(state, app, &target, ratio);
    true
}

pub(super) fn trigger_drawer(state: &mut EditorState, app: &mut App, entity: Entity, id: &str) -> bool {
    if let Some(rest) = id.strip_prefix("ScriptGrpFold_")
        && let Some((slot_str, path)) = rest.split_once('_')
        && let Ok(slot_id) = slot_str.parse::<u32>()
        && !path.is_empty()
    {
        let key = (entity, slot_id, path.to_owned());
        if !state.script_ui.folded_groups.remove(&key) {
            state.script_ui.folded_groups.insert(key);
        }
        state.inspector_pro.bump_fold();
        return true;
    }
    if let Some(target) = FieldTarget::parse(entity, id, "ScriptOptBtn_") {
        let Some((declared, _)) = field(state, app, &target) else { return true };
        if declared.inspector.read_only || declared.inspector.options.is_empty() || !require_scene_owner(state, app, entity) { return true; }
        if target.element.is_some() && !list_editable(state, app, entity) { return true; }
        let key = dropdown_key(&target);
        if state.script_ui.open_dropdown.as_ref() == Some(&key) {
            state.script_ui.open_dropdown = None;
        } else {
            state.script_ui.open_dropdown = Some(key);
        }
        return true;
    }
    if let Some(rest) = id.strip_prefix("ScriptOptPick_")
        && let Some((target_part, idx_str)) = rest.rsplit_once('_')
        && let Ok(idx) = idx_str.parse::<usize>()
        && let Some(target) = FieldTarget::parse(entity, target_part, "")
    {
        let Some((declared, current)) = field(state, app, &target) else {
            state.script_ui.open_dropdown = None;
            return true;
        };
        if declared.inspector.read_only || !require_scene_owner(state, app, entity) { return true; }
        if target.element.is_some() && !list_editable(state, app, entity) { return true; }
        if let Some(opt) = declared.inspector.options.get(idx)
            && ScriptFieldType::of(&opt.value) == ScriptFieldType::of(&current)
        {
            set_field(state, app, &target, Some(opt.value.clone()), "set_script_field");
        }
        state.script_ui.open_dropdown = None;
        return true;
    }
    for (prefix, dir) in [("ScriptSliderInc_", 1.0), ("ScriptSliderDec_", -1.0)] {
        if let Some(target) = FieldTarget::parse(entity, id, prefix) {
            let Some((declared, current)) = field(state, app, &target) else { return true };
            if declared.inspector.read_only || !declared.inspector.slider || !require_scene_owner(state, app, entity) { return true; }
            if target.element.is_some() && !list_editable(state, app, entity) { return true; }
            if let Some(next) = step_slider_value(&declared, &current, dir) {
                set_field(state, app, &target, Some(next), "set_script_field");
            }
            return true;
        }
    }
    if FieldTarget::parse(entity, id, "ScriptSlider_").is_some() {
        return true;
    }
    false
}
