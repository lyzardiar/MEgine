//! UiButton transition scalars (Color Multiplier, Fade Duration) and multi-listener `extra_clicks` list.

use crate::canvas_ops::edit_components;
use crate::insp_widgets::{fmt_num, property_rows};
use crate::inspector_2d::{field_in_row, number};
use crate::inspector_2d_actions::{button as btn_act, object_locked};
use crate::kit;
use crate::state::{EditorState, FocusPanel, FocusedInput};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_scene::{ButtonClickBinding as Binding, CanvasComponentEdit as Edit, UiButton};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const COLOR_MULT: &str = "UiBtnColorMult";
const FADE_DUR: &str = "UiBtnFadeDur";
const ADD_LISTENER: &str = "UiBtnAddListener";
const REMOVE_PREFIX: &str = "UiBtnRemoveListener_";
const CYCLE_PREFIX: &str = "UiBtnCycleListener_";
const ARG_PREFIX: &str = "UiBtnExtraArg_";

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, body: UiNodeId, button: &UiButton, editable: bool) {
    number(tree, state, body, COLOR_MULT, "Color Multiplier", button.color_multiplier);
    number(tree, state, body, FADE_DUR, "Fade Duration", button.fade_duration);

    let header = property_rows(tree, body, "UiBtnExtraListenersRow", "Extra Listeners", 96.0, 4.0).1;
    let add_btn = kit::text_btn(tree, state, ADD_LISTENER, None, "+ Add Listener", false, 20.0, false, false, if editable { pk::TEXT } else { pk::MUTED });
    tree.set_style(add_btn, UiStyle { hit_test_transparent: !editable, ..tree.get(add_btn).unwrap().style });
    tree.add_child(header, add_btn);

    for (i, binding) in button.extra_clicks.iter().enumerate() {
        let row = tree.spawn(format!("UiBtnExtraItem_{i}"), WidgetKind::Panel, UiStyle {
            direction: FlexDir::Row,
            align_items: Some(Align::Center),
            gap: 3.0,
            height: Some(22.0),
            flex_shrink: 0.0,
            ..Default::default()
        });
        let kind_btn = kit::text_btn(tree, state, &format!("{CYCLE_PREFIX}{i}"), None, btn_act::name(binding), false, 20.0, false, false, if editable { pk::TEXT } else { pk::MUTED });
        tree.set_style(kind_btn, UiStyle { padding: 3.0, flex_shrink: 0.0, hit_test_transparent: !editable, ..tree.get(kind_btn).unwrap().style });
        tree.add_child(row, kind_btn);

        if let Some((arg_val, _)) = binding_arg(binding) {
            field_in_row(tree, state, row, &format!("{ARG_PREFIX}{i}"), arg_val, 20.0);
        } else {
            let spacer = kit::text_grow(tree, format!("UiBtnExtraSpacer_{i}"), &fmt_num(i as f32 + 1.0), 10.0, pk::MUTED, FontKind::Mono);
            tree.add_child(row, spacer);
        }
        let rm = kit::text_btn(tree, state, &format!("{REMOVE_PREFIX}{i}"), None, "×", false, 20.0, false, false, if editable { pk::ERR } else { pk::MUTED });
        tree.set_style(rm, UiStyle { width: Some(20.0), flex_shrink: 0.0, padding: 1.0, hit_test_transparent: !editable, ..tree.get(rm).unwrap().style });
        tree.add_child(row, rm);
        tree.add_child(body, row);
    }
}

fn binding_arg(binding: &Binding) -> Option<(&str, &'static str)> {
    match binding {
        Binding::SetText { target_name, .. }
        | Binding::ToggleEntityActive { target_name }
        | Binding::SetButtonInteractable { target_name, .. }
        | Binding::SetCanvasGroupState { target_name, .. } => Some((target_name.as_str(), "Target")),
        Binding::ScriptCallback { fn_name } => Some((fn_name.as_str(), "JS Function")),
        Binding::DemoCounterAndSwapSpriteOrder { counter_text_name, .. } => Some((counter_text_name.as_str(), "Counter")),
        Binding::None => None,
    }
}

fn cycle_binding(binding: &Binding) -> Binding {
    match binding {
        Binding::None => Binding::ToggleEntityActive { target_name: String::new() },
        Binding::ToggleEntityActive { target_name } => Binding::SetText { target_name: target_name.clone(), template: "{clickCount}".into() },
        Binding::SetText { .. } => Binding::ScriptCallback { fn_name: String::new() },
        Binding::ScriptCallback { .. } => Binding::SetButtonInteractable { target_name: String::new(), interactable: false },
        Binding::SetButtonInteractable { .. } => Binding::DemoCounterAndSwapSpriteOrder { counter_text_name: String::new(), sprite_entity_name: String::new(), alt_order: 10 },
        Binding::DemoCounterAndSwapSpriteOrder { .. } => Binding::None,
        Binding::SetCanvasGroupState { .. } => Binding::None,
    }
}

pub(crate) fn is_field(field: &str) -> bool {
    matches!(field, COLOR_MULT | FADE_DUR) || field.starts_with(ARG_PREFIX)
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if let Some(field) = name.strip_prefix("CanvasEdit_") && is_field(field) {
        if state.is_playing || state.is_paused || object_locked(state, &app.world, entity) { return true; }
        let Some(button) = app.world.get::<UiButton>(entity) else { return true; };
        let draft = match field {
            COLOR_MULT => Some(button.color_multiplier.to_string()),
            FADE_DUR => Some(button.fade_duration.to_string()),
            _ => field.strip_prefix(ARG_PREFIX)
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|i| button.extra_clicks.get(i))
                .and_then(binding_arg)
                .map(|(v, _)| v.to_owned()),
        };
        if let Some(draft) = draft {
            state.numeric_draft = draft;
            state.numeric_field = Some(field.into());
            state.focused_input = FocusedInput::InspectorCanvas;
            state.focus_panel = FocusPanel::Inspector;
            state.canvas_replace_draft = !field.starts_with(ARG_PREFIX);
        }
        return true;
    }
    if name != ADD_LISTENER && !name.starts_with(REMOVE_PREFIX) && !name.starts_with(CYCLE_PREFIX) {
        return false;
    }
    if state.is_playing || state.is_paused || object_locked(state, &app.world, entity) { return true; }
    let Some(mut button) = app.world.get::<UiButton>(entity).cloned() else { return true; };
    if name == ADD_LISTENER {
        button.extra_clicks.push(Binding::ScriptCallback { fn_name: String::new() });
        edit_components(state, app, entity, "Add Button Listener", [Edit::Button(Some(button))]);
    } else if let Some(idx) = name.strip_prefix(REMOVE_PREFIX).and_then(|s| s.parse::<usize>().ok()) && idx < button.extra_clicks.len() {
        button.extra_clicks.remove(idx);
        edit_components(state, app, entity, "Remove Button Listener", [Edit::Button(Some(button))]);
    } else if let Some(idx) = name.strip_prefix(CYCLE_PREFIX).and_then(|s| s.parse::<usize>().ok()) && let Some(slot) = button.extra_clicks.get_mut(idx) {
        *slot = cycle_binding(slot);
        edit_components(state, app, entity, "Change Button Listener", [Edit::Button(Some(button))]);
    }
    true
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if !is_field(field) { return false; }
    let Some(entity) = state.inspected_entity() else { return true; };
    if state.is_playing || state.is_paused || object_locked(state, &app.world, entity) { return true; }
    let Some(mut button) = app.world.get::<UiButton>(entity).cloned() else { return true; };
    let before = button.clone();
    match field {
        COLOR_MULT => if let Ok(v) = state.numeric_draft.trim().parse::<f32>() && v.is_finite() {
            button.color_multiplier = v.clamp(0.0, 5.0);
        },
        FADE_DUR => if let Ok(v) = state.numeric_draft.trim().parse::<f32>() && v.is_finite() {
            button.fade_duration = v.clamp(0.0, 10.0);
        },
        _ => if let Some(idx) = field.strip_prefix(ARG_PREFIX).and_then(|s| s.parse::<usize>().ok())
            && let Some(slot) = button.extra_clicks.get_mut(idx)
        {
            let value = state.numeric_draft.clone();
            match slot {
                Binding::SetText { target_name, .. }
                | Binding::ToggleEntityActive { target_name }
                | Binding::SetButtonInteractable { target_name, .. }
                | Binding::SetCanvasGroupState { target_name, .. } => *target_name = value,
                Binding::ScriptCallback { fn_name } => *fn_name = value,
                Binding::DemoCounterAndSwapSpriteOrder { counter_text_name, .. } => *counter_text_name = value,
                Binding::None => {}
            }
        },
    }
    if button != before {
        edit_components(state, app, entity, "Edit Button Settings", [Edit::Button(Some(button))]);
    }
    true
}
