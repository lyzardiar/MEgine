//! Optional CanvasGroup overrides on a button click binding.

use super::*;

pub(crate) const ACTION_ALPHA: &str = "ActionCgAlpha";
pub(crate) const OVERRIDE_ALPHA: &str = "UiBtnCgOverrideAlphaToggle";
pub(crate) const BOOLS: [(&str, &str, &str); 3] = [
    ("UiBtnCgOverrideInteractableToggle", "UiBtnCgInteractableToggle", "Set Interactable"),
    ("UiBtnCgOverrideBlocksToggle", "UiBtnCgBlocksToggle", "Set Blocks Raycasts"),
    ("UiBtnCgOverrideIgnoreToggle", "UiBtnCgIgnoreToggle", "Set Ignore Parent"),
];
pub(crate) const BINDING_NAME: &str = "Set Canvas Group State";

pub(super) fn is_check(name: &str) -> bool {
    name == OVERRIDE_ALPHA || BOOLS.iter().any(|&(enable, value, _)| name == enable || name == value)
}

pub(crate) fn new_binding() -> Binding {
    Binding::SetCanvasGroupState { target_name: String::new(), alpha: None, interactable: None, blocks_raycasts: None, ignore_parent_groups: None }
}

pub(crate) fn action_field(world: &World, entity: Entity, field: &str) -> Option<String> {
    let Binding::SetCanvasGroupState { alpha, .. } = &world.get::<UiButton>(entity)?.on_click else { return None; };
    if field == ACTION_ALPHA { alpha.map(|alpha| alpha.to_string()) } else { None }
}

pub(crate) fn edit_action_field(state: &mut EditorState, app: &mut App, entity: Entity, field: &str, draft: &str) -> bool {
    if !matches!(field, "ActionTarget" | ACTION_ALPHA) { return false; }
    let Some(mut button) = app.world.get::<UiButton>(entity).cloned() else { return false; };
    let Binding::SetCanvasGroupState { target_name, alpha, .. } = &mut button.on_click else { return false; };
    if state.locked_entities.contains(&entity.to_bits()) { return true; }
    if field == "ActionTarget" {
        if target_name == draft { return true; }
        *target_name = draft.to_owned();
    } else {
        let Some(new) = alpha_draft(draft) else { return true; };
        let Some(current) = alpha.as_mut() else { return true; };
        if current.to_bits() == new.to_bits() { return true; }
        *current = new;
    }
    write_binding(state, app, entity, button);
    true
}

pub(crate) fn edit_override(state: &mut EditorState, app: &mut App, entity: Entity, name: &str) {
    let Some(mut button) = app.world.get::<UiButton>(entity).cloned() else { return; };
    let Binding::SetCanvasGroupState { alpha, interactable, blocks_raycasts, ignore_parent_groups, .. } = &mut button.on_click else { return; };
    if name == OVERRIDE_ALPHA {
        *alpha = alpha.is_none().then_some(1.0);
    } else {
        let mut changed = false;
        for ((enable, value, _), field) in BOOLS.into_iter().zip([interactable, blocks_raycasts, ignore_parent_groups]) {
            if name == enable {
                *field = field.is_none().then_some(false);
                changed = true;
            } else if name == value && let Some(value) = field {
                *value = !*value;
                changed = true;
            }
        }
        if !changed { return; }
    }
    write_binding(state, app, entity, button);
}
