use super::{App, Control, ControlEdits, EditorState, Entity, MenuEntry, OpenMenu, commit, item_ex};
use crate::inspector_actions::{components, multi_components};
use crate::state::CompKind;

const PREFIX: &str = "CanvasControl_";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Reset,
    MoveUp,
    MoveDown,
    Remove,
}

impl Action {
    fn key(self) -> &'static str {
        match self {
            Self::Reset => "Reset",
            Self::MoveUp => "MoveUp",
            Self::MoveDown => "MoveDown",
            Self::Remove => "Remove",
        }
    }
}

fn decode(name: &str) -> Option<(Control, Action, Option<&str>)> {
    let mut parts = name.strip_prefix(PREFIX)?.splitn(3, '_');
    let action = match parts.next()? {
        "Reset" => Action::Reset,
        "MoveUp" => Action::MoveUp,
        "MoveDown" => Action::MoveDown,
        "Remove" => Action::Remove,
        _ => return None,
    };
    let key = parts.next()?;
    let kind = Control::ALL.into_iter().find(|kind| kind.key() == key)?;
    Some((kind, action, parts.next()))
}

pub(crate) fn anchor_for_action(name: &str) -> Option<&'static str> {
    decode(name).map(|(kind, _, _)| kind.menu_id())
}

fn revision(state: &EditorState) -> String {
    if state.open_menu == OpenMenu::CompContext {
        format!("ctx-{}", components::MenuOwner::context_revision(state))
    } else { state.canvas_control_menu_revision.to_string() }
}

pub(crate) fn action_id(state: &EditorState, kind: Control, action: Action) -> String {
    format!(
        "{PREFIX}{}_{}_{}",
        action.key(),
        kind.key(),
        revision(state)
    )
}

pub(super) fn open(state: &mut EditorState, app: &App, kind: Control, owner: Entity) {
    if state.inspected_entity() != Some(owner) || !kind.present(&app.world, owner) {
        return;
    }
    state.canvas_control_menu_revision = state.canvas_control_menu_revision.wrapping_add(1);
    state.canvas_picker_page = 0;
    components::bind_named_menu(state, OpenMenu::CanvasPicker, kind.menu_id());
}

fn current_owner(state: &EditorState, app: &App, kind: Control) -> Option<Entity> {
    (state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(kind.menu_id()))
        .then(|| components::current_owner(state, app))
        .flatten()
}

fn position(state: &EditorState, app: &App, owner: Entity, kind: Control) -> Option<(usize, usize)> {
    let present: Vec<_> = state
        .canvas_controls
        .order(owner)
        .into_iter()
        .filter(|kind| kind.present(&app.world, owner))
        .collect();
    present.iter().position(|item| *item == kind).map(|index| (index, present.len()))
}

fn move_entries(state: &EditorState, kind: Control, index: usize, count: usize, reason: &str) -> [MenuEntry; 2] {
    [
        (Action::MoveUp, "Move Up", index > 0),
        (Action::MoveDown, "Move Down", index + 1 < count),
    ].map(|(action, label, available)| item_ex(action_id(state, kind, action), None, label, reason, available && reason.is_empty(), false))
}

pub(crate) fn context_move_entries(state: &EditorState, app: &App, owner: Entity, kind: Control) -> Option<[MenuEntry; 2]> {
    let (index, count) = position(state, app, owner, kind)?;
    Some(move_entries(state, kind, index, count, components::menu_blocked(state, app)))
}

pub(super) fn entries(state: &EditorState, app: &App, kind: Control) -> Vec<MenuEntry> {
    let Some(owner) = current_owner(state, app, kind) else { return Vec::new(); };
    let Some((index, count)) = position(state, app, owner, kind) else { return Vec::new(); };
    let reason = components::blocked(state, app, owner);
    let mut entries = Vec::from([item_ex(action_id(state, kind, Action::Reset), None, "Reset", reason, reason.is_empty(), false)]);
    entries.extend(move_entries(state, kind, index, count, reason));
    entries.push(item_ex(action_id(state, kind, Action::Remove), None, "Remove Component", reason, reason.is_empty(), false));
    let kind = CompKind::CanvasControl(kind);
    let can_paste = reason.is_empty() && state.copied_multi_component.as_ref().is_some_and(|(copied, _)| *copied == kind);
    entries.extend([MenuEntry::Separator, item_ex("CompCtx_Copy", None, "Copy Component", "", true, false),
        item_ex("CompCtx_Paste", None, "Paste Component Values", reason, can_paste, false)]);
    entries
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if matches!(name, "CompCtx_Copy" | "CompCtx_Paste")
        && let Some(kind) = state.canvas_picker.as_deref().and_then(Control::from_menu)
        && let Some(owner) = current_owner(state, app, kind) {
        state.context_comp = Some(CompKind::CanvasControl(kind));
        let handled = multi_components::context(name, state, app, owner);
        state.context_comp = None;
        return handled;
    }
    let Some((kind, action, version)) = decode(name) else {
        return false;
    };
    let owner = if state.open_menu == OpenMenu::CompContext
        && state.context_comp == Some(CompKind::CanvasControl(kind))
        && let &[entity] = state.inspected_entities() {
        components::current_owner(state, app).filter(|&owner| owner == entity)
    } else { current_owner(state, app, kind) };
    let Some(owner) = owner.filter(|_| version == Some(revision(state).as_str()))
    else {
        state.status_message = "Inspector menu changed. Reopen the component menu.".into();
        return true;
    };
    let reason = components::blocked(state, app, owner);
    if !reason.is_empty() {
        state.status_message = reason.into();
        return true;
    }
    match action {
        Action::Reset | Action::Remove => {
            let remove = action == Action::Remove;
            let edit = kind.edit(&app.world, owner, remove);
            let jump = (!remove && kind == Control::Scroll).then_some(super::ScrollMove::Jump);
            let mut edits = ControlEdits::default();
            if edits.push(state, app, owner, edit, jump).is_some() {
                commit(state, app, &format!("{} {}", action.key(), kind.title()), edits.ops);
            }
        }
        Action::MoveUp | Action::MoveDown => {
            let world = &app.world;
            let mut order = state.canvas_controls.order(owner);
            if let Some(index) = order.iter().position(|item| *item == kind) {
                let other = if action == Action::MoveUp {
                    (0..index).rev().find(|&i| order[i].present(world, owner))
                } else {
                    (index + 1..order.len()).find(|&i| order[i].present(world, owner))
                };
                if let Some(other) = other {
                    order.swap(index, other);
                    state.canvas_controls.orders.insert(owner, order);
                }
            }
        }
    }
    true
}
