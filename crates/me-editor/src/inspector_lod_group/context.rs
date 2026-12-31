//! Component actions retain the owner and authoring data that opened the popup.
use super::{EditorState, Entity, LodGroup, editable, ic, input};
use crate::{menu_engine::{MenuEntry, item_ex}, state::OpenMenu};
use me_app::App;
use me_scene::TransactionBatch;

pub(crate) const MENU: &str = "CompMenu_LodGroup";
pub(crate) const RESET: &str = "LodContext_Reset";
pub(crate) const REMOVE: &str = "LodContext_Remove";

pub(crate) fn target(state: &EditorState, app: &App) -> Option<Entity> {
    if state.open_menu != OpenMenu::CanvasPicker || state.canvas_picker.as_deref() != Some(MENU) { return None; }
    let (owner, before, in_2d) = state.lod_inspector.menu.as_ref()?;
    let current = app.world.get::<LodGroup>(*owner)?;
    (*in_2d == state.scene_is_2d && editable(state, *owner) && input::same_group(before, current)
        && crate::inspector_actions::components::blocked(state, app, *owner).is_empty()).then_some(*owner)
}

pub(crate) fn entries(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    let owner = target(state, app);
    let reset = owner.is_some_and(|entity| app.world.get::<LodGroup>(entity) != Some(&LodGroup::default()));
    let mut entries = vec![
        item_ex(RESET, Some(ic::ROTATE_CCW), "Reset", "", reset, false),
        item_ex(REMOVE, Some(ic::TRASH_2), "Remove Component", "", owner.is_some(), false),
        MenuEntry::Separator,
    ];
    entries.extend(crate::inspector_actions::folds::entries(state, app));
    entries
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == MENU {
        input::blur_number(state, app);
        if state.inspected_entities().len() > 1 { return true; }
        let Some(owner) = state.inspected_entity() else { return true; };
        let Some(group) = app.world.get::<LodGroup>(owner).cloned() else { return true; };
        if state.lod_inspector.header_owner.get().is_some_and(|header| header != owner) {
            state.lod_inspector.cancel();
            return true;
        }
        state.lod_inspector.cancel();
        state.lod_inspector.menu = Some((owner, group, state.scene_is_2d));
        crate::inspector_actions::folds::begin_menu(state);
        state.canvas_picker = Some(MENU.into());
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if !matches!(name, RESET | REMOVE) { return false; }
    let owner = target(state, app);
    state.close_menus();
    state.lod_inspector.cancel();
    let Some(owner) = owner else {
        state.log("WARN", "LOD Group changed or is read-only. Reopen its menu.");
        return true;
    };
    let batch = if name == REMOVE {
        TransactionBatch::remove_lod_group(owner)
    } else {
        let mut batch = TransactionBatch::set_lod_group(owner, LodGroup::default());
        batch.label = "Reset LOD Group".into();
        batch
    };
    if state.commit_tx(app, batch).is_some() && state.selected == Some(owner) {
        state.clear_lod_scene_preview();
    }
    true
}
