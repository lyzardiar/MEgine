use super::{DEFAULT_EXE, active};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(super) const EXE_NAME: &str = "BuildWindowsExeName";
pub(super) const EXE_APPLY: &str = "BuildWindowsExeApply";
pub(super) const EXE_CANCEL: &str = "BuildWindowsExeCancel";
pub(super) const PLAYER_PICK: &str = "BuildWindowsPlayerPick";
pub(super) const PLAYER_RESET: &str = "BuildWindowsPlayerReset";
pub(super) const RUNTIMES_PICK: &str = "BuildWindowsRuntimePick";
pub(super) const RUNTIMES_CLEAR: &str = "BuildWindowsRuntimeClear";

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    if !active(state) { return; }
    let enabled = !state.player_build.running();
    let windows = &state.player_build.windows;
    let settings = &windows.settings;
    let width = tree.get(parent).and_then(|node| node.style.width).unwrap_or(620.0);
    let row = |tree: &mut UiTree, id: &str, title: &str| {
        let row = kit::row(tree, id, 24.0, 6.0, [0.0, 0.0]);
        let label = kit::text(tree, format!("{id}::label"), title, 12.0, pk::TEXT, FontKind::Sans, Some(78.0));
        tree.add_child(row, label);
        tree.add_child(parent, row);
        row
    };
    let button = |tree: &mut UiTree, row, id: &str, title: &str| {
        let node = kit::text_btn(tree, state, id, None, title, false, 24.0, true, false, pk::TEXT);
        tree.add_child(row, node);
    };
    let value = |tree: &mut UiTree, row, id: &str, text: &str| {
        let node = kit::text_grow(tree, id, text, 11.5, if enabled { pk::HI } else { pk::MUTED }, FontKind::Sans);
        tree.get_mut(node).unwrap().style.ellipsis = true;
        tree.add_child(row, node);
    };

    let exe = row(tree, "BuildWindowsExeRow", "EXE Name");
    if let Some(draft) = &windows.name {
        let field = tree.spawn(EXE_NAME, WidgetKind::Panel, UiStyle {
            width: Some(0.0), height: Some(24.0), flex_grow: 1.0, border_width: 1.0, border_color: pk::PINK,
            fill_color: pk::INPUT, corner_radius: 4.0, pad: Some([4.0, 1.0, 4.0, 1.0]), ..Default::default()
        });
        let mut edit = draft.edit.clone();
        edit.set_preedit(&state.ime_preedit, draft.preedit_cursor, Default::default());
        let display = edit.display(&draft.value, Default::default(), true);
        let input = kit::editable_line(tree, EXE_NAME, DEFAULT_EXE, &display, (width - 250.0).max(40.0), &draft.scroll, true);
        tree.add_child(field, input);
        tree.add_child(exe, field);
        button(tree, exe, EXE_APPLY, "Apply");
        button(tree, exe, EXE_CANCEL, "Cancel");
    } else {
        let name = settings.output_name().unwrap_or_else(|_| settings.exe_name.clone());
        value(tree, exe, "BuildWindowsExeValue", &name);
        if enabled { button(tree, exe, EXE_NAME, "Edit Name"); }
    }

    let player = row(tree, "BuildWindowsPlayerRow", "LAN Player");
    let path = settings.player.as_deref().map_or_else(|| "Installed Player".into(), me_project::cache_paths::display);
    value(tree, player, "BuildWindowsPlayerValue", &path);
    if enabled {
        button(tree, player, PLAYER_PICK, "Choose EXE");
        if settings.player.is_some() { button(tree, player, PLAYER_RESET, "Use Installed"); }
    }

    let runtimes = row(tree, "BuildWindowsRuntimeRow", "Runtime DLLs");
    let names = settings.runtimes.iter().filter_map(|path| path.file_name().and_then(|name| name.to_str())).collect::<Vec<_>>();
    let summary = if names.is_empty() { "None selected".into() } else { names.join(", ") };
    value(tree, runtimes, "BuildWindowsRuntimeValue", &summary);
    if enabled {
        button(tree, runtimes, RUNTIMES_PICK, "Add DLLs");
        if !settings.runtimes.is_empty() { button(tree, runtimes, RUNTIMES_CLEAR, "Clear"); }
    }
}
