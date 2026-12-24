use super::{App, Control, EditorState, Entity, MenuEntry, OpenMenu, apply, item_ex};
use crate::inspector_actions::components;
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};

const PREFIX: &str = "CanvasControl_";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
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

fn decode(name: &str) -> Option<(Control, Action, Option<u64>)> {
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
    Some((
        kind,
        action,
        parts.next().and_then(|part| part.parse().ok()),
    ))
}

pub(crate) fn anchor_for_action(name: &str) -> Option<&'static str> {
    decode(name).map(|(kind, _, _)| kind.menu_id())
}

pub(super) fn action_id(state: &EditorState, kind: Control, action: Action) -> String {
    format!(
        "{PREFIX}{}_{}_{}",
        action.key(),
        kind.key(),
        state.canvas_control_menu_revision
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

fn header_marker(owner: Entity) -> String {
    format!("CanvasControlHeaderOwner::{}", owner.to_bits())
}

pub(crate) fn mark_header(tree: &mut UiTree, parent: UiNodeId, owner: Entity) {
    let marker = tree.spawn(
        header_marker(owner),
        WidgetKind::Panel,
        UiStyle {
            absolute_pos: Some([0.0; 2]),
            width: Some(0.0),
            height: Some(0.0),
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(parent, marker);
}

pub(crate) fn header_current(tree: &UiTree, state: &EditorState) -> bool {
    state.inspected_entity().is_some_and(|owner| {
        let marker = header_marker(owner);
        tree.iter().any(|(_, node)| node.name == marker)
    })
}

fn current_owner(state: &EditorState, app: &App, kind: Control) -> Option<Entity> {
    (state.canvas_picker.as_deref() == Some(kind.menu_id()))
        .then(|| components::current_owner(state, app))
        .flatten()
}

pub(super) fn entries(state: &EditorState, app: &App, kind: Control) -> Vec<MenuEntry> {
    let Some(owner) = current_owner(state, app, kind) else {
        return Vec::new();
    };
    let present: Vec<_> = state
        .canvas_controls
        .order(owner)
        .into_iter()
        .filter(|kind| kind.present(&app.world, owner))
        .collect();
    let Some(index) = present.iter().position(|item| *item == kind) else {
        return Vec::new();
    };
    let reason = components::blocked(state, app, owner);
    [
        (Action::Reset, "Reset", true),
        (Action::MoveUp, "Move Up", index > 0),
        (Action::MoveDown, "Move Down", index + 1 < present.len()),
        (Action::Remove, "Remove Component", true),
    ]
    .into_iter()
    .map(|(action, label, available)| {
        item_ex(
            action_id(state, kind, action),
            None,
            label,
            reason,
            available && reason.is_empty(),
            false,
        )
    })
    .collect()
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some((kind, action, revision)) = decode(name) else {
        return false;
    };
    let Some(owner) = current_owner(state, app, kind)
        .filter(|_| revision == Some(state.canvas_control_menu_revision))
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
            apply(
                state,
                app,
                owner,
                &format!("{} {}", action.key(), kind.title()),
                edit,
                jump,
            );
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
