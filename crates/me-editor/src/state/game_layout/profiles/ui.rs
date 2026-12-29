use super::{Confirm, EditorState, PAGE, command};
use crate::{keyboard::EditorKeyInput, kit, theme_ext::pk};
use me_app::App;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, text_edit::TextMove};
use winit::keyboard::{KeyCode, ModifiersState};

const NAME: &str = "LayoutProfileName";

pub(crate) fn insert(state: &mut EditorState, text: &str) {
    let Some(draft) = &mut state.tools.layout_profiles else { return; };
    draft.confirm = None;
    if text.len() > 160 || text.chars().any(char::is_control) || draft.name.chars().count() - draft.edit.selection().len() + text.chars().count() > 40 {
        draft.error = Some("Enter a single line of up to 40 characters.");
        return;
    }
    if draft.edit.insert(&mut draft.name, text, Default::default()) { draft.error = None; }
}

pub(crate) fn place_cursor(state: &mut EditorState, tree: &UiTree, x: f32) {
    if state.ime_preedit.is_empty() && let Some(draft) = &mut state.tools.layout_profiles
        && let Some(rect) = crate::workspace::find_rect(tree, "LayoutProfileName::input")
    {
        let offset = kit::text_offset(&draft.name, x - rect.x + draft.scroll.get());
        draft.edit.move_to(&draft.name, offset, false);
        draft.confirm = None;
    }
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState, app: &mut App) {
    if !input.pressed { return; }
    if !state.ime_preedit.is_empty() {
        if input.code == Some(KeyCode::Escape) { state.ime_preedit.clear(); }
        return;
    }
    let Some(draft) = &mut state.tools.layout_profiles else { return; };
    let ctrl = mods.control_key() || mods.super_key();
    match input.code {
        Some(KeyCode::Escape) if draft.confirm.is_some() => draft.confirm = None,
        Some(KeyCode::Escape) => command("LayoutClose", state, app),
        Some(KeyCode::PageUp) => command("LayoutPrev", state, app),
        Some(KeyCode::PageDown) => command("LayoutNext", state, app),
        Some(KeyCode::Enter | KeyCode::NumpadEnter) if !input.repeat && !ctrl => {
            let id = if draft.confirm.is_some() { "LayoutConfirm" }
                else if draft.selection.is_some_and(|i| draft.library.profiles[i].name == draft.name) { "LayoutUse" }
                else { "LayoutAdd" };
            command(id, state, app);
        }
        Some(KeyCode::KeyA) if ctrl => draft.edit.select_all(&draft.name),
        Some(KeyCode::KeyV) if ctrl && !input.repeat => {
            if let Some(text) = crate::inspector_panel::script_console::paste_text() { insert(state, &text); }
        }
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            draft.confirm = None;
            if draft.edit.delete(&mut draft.name, input.code == Some(KeyCode::Backspace), Default::default()) { draft.error = None; }
        }
        Some(code @ (KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End)) => {
            let direction = match code {
                KeyCode::ArrowLeft => TextMove::Left,
                KeyCode::ArrowRight => TextMove::Right,
                KeyCode::Home => TextMove::Home,
                _ => TextMove::End,
            };
            draft.edit.move_caret(&draft.name, direction, mods.shift_key());
        }
        _ if !ctrl && !mods.alt_key() => {
            if let Some(text) = input.text.filter(|s| !s.chars().any(char::is_control)) { insert(state, text); }
        }
        _ => {}
    }
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let Some(draft) = &state.tools.layout_profiles else { return; };
    let row = |tree: &mut UiTree, name: &str, h| {
        let row = kit::row(tree, name, h, 6.0, [12.0, 12.0]);
        tree.add_child(parent, row);
        row
    };
    let button = |tree: &mut UiTree, row, id: &str, label: &str, active| {
        let button = kit::text_btn(tree, state, id, None, label, false, 24.0, true, active, pk::HI);
        tree.add_child(row, button);
    };
    let nav = row(tree, "LayoutProfileNav", 32.0);
    let profiles = &draft.library.profiles;
    let title = format!("Project layouts ({}/{})", profiles.len(), super::LIMIT);
    let label = kit::text_grow(tree, "LayoutProfileCount", &title, 12.0, pk::TEXT, FontKind::Sans);
    tree.add_child(nav, label);
    if draft.page > 0 { button(tree, nav, "LayoutPrev", "Prev", false); }
    if draft.page + PAGE < profiles.len() { button(tree, nav, "LayoutNext", "Next", false); }
    for index in 0..PAGE {
        let entry = row(tree, &format!("LayoutProfileRow{index}"), 27.0);
        let i = draft.page + index;
        if let Some(profile) = profiles.get(i) {
            let name = kit::text_btn(tree, state, &format!("LayoutPick_{index}"), None, &profile.name, false, 24.0, false, draft.selection == Some(i), pk::HI);
            let style = &mut tree.get_mut(name).unwrap().style;
            style.width = Some(width - 26.0);
            style.clip_children = true;
            tree.add_child(entry, name);
        } else if index == 0 {
            let empty = kit::text_grow(tree, "LayoutProfileEmpty", "Save the current layout under a name.", 12.0, pk::MUTED, FontKind::Sans);
            tree.add_child(entry, empty);
        }
    }
    let field = row(tree, "LayoutNameRow", 34.0);
    let name = tree.spawn(NAME, WidgetKind::Panel, UiStyle {
        direction: me_ui::FlexDir::Row, width: Some(0.0), flex_grow: 1.0, height: Some(26.0), pad: Some([6.0, 2.0, 6.0, 2.0]),
        border_width: 1.0, border_color: pk::PINK, fill_color: pk::INPUT, corner_radius: 4.0, ..Default::default()
    });
    let mut edit = draft.edit.clone();
    edit.set_preedit(&state.ime_preedit, draft.preedit_cursor, Default::default());
    let display = edit.display(&draft.name, Default::default(), true);
    let line = kit::editable_line(tree, NAME, "Layout name", &display, width - 54.0 - kit::text_btn_width("Save As", false, false), &draft.scroll, true);
    tree.add_child(name, line);
    tree.add_child(field, name);
    button(tree, field, "LayoutAdd", "Save As", draft.selection.is_none());
    let actions = row(tree, "LayoutActions", 34.0);
    let hint = match draft.confirm {
        Some(action) => {
            button(tree, actions, "LayoutCancelAction", "Cancel", false);
            button(tree, actions, "LayoutConfirm", if action == Confirm::Delete { "Confirm Delete" } else { "Confirm Replace" }, true);
            if action == Confirm::Delete { "Delete the selected layout?" } else { "Replace it with the current workspace?" }
        }
        None if draft.selection.is_some() => {
            button(tree, actions, "LayoutUse", "Load", true);
            button(tree, actions, "LayoutRename", "Rename", false);
            button(tree, actions, "LayoutReplace", "Replace", false);
            button(tree, actions, "LayoutDelete", "Delete", false);
            "Load changes this session only."
        }
        None => "Use Save Layout for the startup layout.",
    };
    let info = row(tree, "LayoutProfileInfo", 24.0);
    let color = if draft.error.is_some() { pk::ERR } else { pk::TEXT };
    let message = kit::text_grow(tree, "LayoutProfileMessage", draft.error.unwrap_or(hint), 12.0, color, FontKind::Sans);
    tree.add_child(info, message);
}
