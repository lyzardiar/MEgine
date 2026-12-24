//! On Click uses the action type as the common value. Parameters remain local until edited.
use super::*;
use std::mem::discriminant;

pub(crate) const PICK: &str = "UiBtnActionPickBtn";
pub(crate) const INTERACTABLE: &str = "UiBtnActionInteractableToggle";
pub(crate) const NAMES: [&str; 7] = ["None", "Set Text", "Toggle Entity Active", "Swap Sprite Order & Counter", "Script Callback", "Set Button Interactable", groups::BINDING_NAME];

pub(crate) fn name(binding: &Binding) -> &'static str {
    NAMES[match binding {
        Binding::None => 0,
        Binding::SetText { .. } => 1,
        Binding::ToggleEntityActive { .. } => 2,
        Binding::DemoCounterAndSwapSpriteOrder { .. } => 3,
        Binding::ScriptCallback { .. } => 4,
        Binding::SetButtonInteractable { .. } => 5,
        Binding::SetCanvasGroupState { .. } => 6,
    }]
}

pub(crate) fn shared<'a>(state: &EditorState, app: &'a App) -> Option<&'a Binding> {
    let read = |e| app.world.get::<UiButton>(e).map(|v| &v.on_click);
    let first = read(state.active_inspected_entity()?)?;
    state.inspected_entities().iter().all(|&e| read(e).is_some_and(|v| discriminant(v) == discriminant(first))).then_some(first)
}

pub(super) fn select(state: &mut EditorState, app: &mut App, entity: Entity, index: Option<usize>) {
    let next = match index {
        Some(0) => Binding::None,
        Some(1) => Binding::SetText { target_name: String::new(), template: "{clicks}".into() },
        Some(2) => Binding::ToggleEntityActive { target_name: String::new() },
        Some(3) => Binding::DemoCounterAndSwapSpriteOrder { counter_text_name: String::new(), sprite_entity_name: String::new(), alt_order: 10 },
        Some(4) => Binding::ScriptCallback { fn_name: String::new() },
        Some(5) => Binding::SetButtonInteractable { target_name: String::new(), interactable: false },
        Some(6) => groups::new_binding(),
        _ => return,
    };
    let same = |v: &UiButton| discriminant(&v.on_click) == discriminant(&next);
    if state.inspected_entities().len() > 1 {
        return edit_selection(state, app, Kind::UiButton, |v| if let Value::Button(b) = v && !same(b) { b.on_click = next.clone(); });
    }
    let Some(mut button) = app.world.get::<UiButton>(entity).cloned() else { return; };
    if state.locked_entities.contains(&entity.to_bits()) || same(&button) { return; }
    let group = matches!(button.on_click, Binding::SetCanvasGroupState { .. }) || index == Some(6);
    button.on_click = next;
    if group { groups::write_binding(state, app, entity, button); }
    else { edit_components(state, app, entity, "Edit Button Action", [Edit::Button(Some(button))]); }
}

pub(crate) fn field(id: &str) -> bool {
    matches!(id, "ActionTarget" | "ActionTemplate" | "ActionCounter" | "ActionSprite" | "ActionOrder" | "ActionScript" | groups::ACTION_ALPHA)
}

pub(crate) fn checked(binding: &Binding, id: &str) -> Option<bool> {
    if let Binding::SetButtonInteractable { interactable, .. } = binding && id == INTERACTABLE { return Some(*interactable); }
    let Binding::SetCanvasGroupState { alpha, interactable, blocks_raycasts, ignore_parent_groups, .. } = binding else { return None; };
    if id == groups::OVERRIDE_ALPHA { return Some(alpha.is_some()); }
    for ((enable, value, _), option) in groups::BOOLS.into_iter().zip([interactable, blocks_raycasts, ignore_parent_groups]) {
        if id == enable { return Some(option.is_some()); }
        if id == value { return *option; }
    }
    None
}

pub(crate) fn toggle(state: &mut EditorState, app: &mut App, entity: Entity, id: &str) {
    let mut on = false;
    for &e in state.inspected_entities() {
        let Some(value) = app.world.get::<UiButton>(e).and_then(|b| checked(&b.on_click, id)) else { return; };
        if state.locked_entities.contains(&e.to_bits()) { return; }
        on |= !value;
    }
    let apply = |button: &mut UiButton| {
        match &mut button.on_click {
            Binding::SetButtonInteractable { interactable, .. } => *interactable = on,
            Binding::SetCanvasGroupState { alpha, interactable, blocks_raycasts, ignore_parent_groups, .. } => {
                if id == groups::OVERRIDE_ALPHA { *alpha = on.then_some(alpha.unwrap_or(1.0)); }
                for ((enable, value, _), option) in groups::BOOLS.into_iter().zip([interactable, blocks_raycasts, ignore_parent_groups]) {
                    if id == enable { *option = on.then_some(option.unwrap_or(false)); }
                    if id == value { *option = Some(on); }
                }
            }
            _ => {}
        }
    };
    if state.inspected_entities().len() > 1 {
        return edit_selection(state, app, Kind::UiButton, |v| if let Value::Button(b) = v { apply(b); });
    }
    let Some(mut button) = app.world.get::<UiButton>(entity).cloned() else { return; };
    apply(&mut button);
    if id == INTERACTABLE { edit_components(state, app, entity, "Edit Button Action", [Edit::Button(Some(button))]); }
    else { groups::write_binding(state, app, entity, button); }
}
