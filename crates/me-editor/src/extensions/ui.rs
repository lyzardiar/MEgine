use super::{Confirm, package::Manifest};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_ui::{FontKind, UiNodeId, UiTree};

pub(crate) fn build(tree: &mut UiTree, dlg: UiNodeId, state: &EditorState, width: f32, body_h: f32) {
    let Some(manager) = state.tools.extensions.as_deref() else { return; };
    let body = kit::grow_col(tree, "ExtensionsBody", pk::CLEAR);
    let style = &mut tree.get_mut(body).unwrap().style;
    style.height = Some(body_h);
    style.flex_grow = 0.0;
    style.flex_shrink = 0.0;
    tree.add_child(dlg, body);

    let row = |tree: &mut UiTree, id: &str, height| {
        let node = kit::row(tree, id, height, 6.0, [12.0, 12.0]);
        tree.add_child(body, node);
        node
    };
    let line = |tree: &mut UiTree, id: &str, text: &str, height, size, color, font| {
        let parent = row(tree, id, height);
        let label = kit::text_grow(tree, format!("{id}::text"), text, size, color, font);
        tree.add_child(parent, label);
    };
    let button = |tree: &mut UiTree, parent, id: &str, label: &str, primary| {
        let node = kit::text_btn(tree, state, id, None, label, false, 24.0, true, primary, pk::HI);
        tree.add_child(parent, node);
    };
    let metadata = |tree: &mut UiTree, manifest: &Manifest| {
        let parent = row(tree, "ExtensionsMetadata", 20.0);
        let id = kit::text_grow(tree, "ExtensionsId", &format!("ID  {}", manifest.id), 12.0, pk::MUTED, FontKind::Sans);
        let version = kit::text(tree, "ExtensionsVersion", &format!("Version  {}", manifest.version), 12.0, pk::MUTED, FontKind::Sans, Some((width - 30.0) * 0.35));
        tree.add_child(parent, id);
        tree.add_child(parent, version);
    };
    let permissions = |tree: &mut UiTree, manifest: &Manifest, explain| {
        if manifest.permissions.is_empty() {
            line(tree, "ExtensionsNoPermissions", "No permissions requested.", 18.0, 12.0, pk::TEXT, FontKind::Sans);
        }
        for permission in &manifest.permissions {
            let label = match (explain, permission.as_str()) {
                (true, "selection.read") => "selection.read · Read scene selection",
                (true, "console.write") => "console.write · Write to editor Console",
                _ => permission.as_str(),
            };
            line(tree, &format!("ExtensionsPermission::{permission}"), label, 18.0, 12.0, pk::TEXT, FontKind::Sans);
        }
    };

    if !manager.ready() {
        line(tree, "ExtensionsStorageTitle", "Extension storage unavailable", 40.0, 14.0, pk::HI, FontKind::SansSemibold);
        line(tree, "ExtensionsStorageError", &manager.message, 22.0, 12.0, pk::ERR, FontKind::Sans);
        let recovery = row(tree, "ExtensionsRecovery", 36.0);
        button(tree, recovery, "ExtensionReload", "Reload", true);
        return;
    }

    let current = manager.current();
    if let (Some(action), Some(package)) = (&manager.confirm, current) {
        let (question, confirm) = match action {
            Confirm::Enable => ("Enable this extension?", "Enable for This Session"),
            Confirm::Remove => ("Remove this extension?", "Remove Extension"),
        };
        let manifest = &package.manifest;
        line(tree, "ExtensionsConfirmTitle", question, 36.0, 14.0, pk::HI, FontKind::SansSemibold);
        line(tree, "ExtensionsConfirmName", &manifest.name, 22.0, 13.0, pk::TEXT, FontKind::SansSemibold);
        metadata(tree, manifest);
        match action {
            Confirm::Enable => {
                line(tree, "ExtensionsGrantDetails", "Allow access for this session.", 24.0, 12.0, pk::MUTED, FontKind::Sans);
                permissions(tree, manifest, true);
            }
            Confirm::Remove => line(tree, "ExtensionsRemoveDetails", "Removes the editor's installed copy.", 24.0, 12.0, pk::MUTED, FontKind::Sans),
        }
        let space = kit::spacer(tree, "ExtensionsConfirmSpace");
        tree.add_child(body, space);
        let confirm_row = row(tree, "ExtensionsConfirmActions", 34.0);
        let align_right = kit::spacer(tree, "ExtensionsConfirmAlign");
        tree.add_child(confirm_row, align_right);
        button(tree, confirm_row, "ExtensionCancel", "Cancel", false);
        button(tree, confirm_row, "ExtensionConfirm", confirm, matches!(action, Confirm::Enable));
        return;
    }

    let nav = row(tree, "ExtensionsNavigation", 36.0);
    button(tree, nav, "ExtensionInstall", "Install Folder", current.is_none());
    let count = current.map(|_| format!("{} / {}", manager.index + 1, manager.len())).unwrap_or_default();
    let position = kit::text_grow(tree, "ExtensionsPosition", &count, 12.0, pk::MUTED, FontKind::Sans);
    tree.add_child(nav, position);
    if manager.index > 0 { button(tree, nav, "ExtensionPrev", "Prev", false); }
    if manager.index + 1 < manager.len() { button(tree, nav, "ExtensionNext", "Next", false); }

    if let Some(package) = current {
        let manifest = &package.manifest;
        let enabled = manager.enabled();
        let identity = row(tree, "ExtensionsIdentity", 28.0);
        let name = kit::text_grow(tree, "ExtensionsName", &manifest.name, 14.0, pk::HI, FontKind::SansSemibold);
        let status = kit::text(tree, "ExtensionsStatus", if enabled { "Enabled this session" } else { "Disabled" }, 12.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(identity, name);
        tree.add_child(identity, status);
        metadata(tree, manifest);
        line(tree, "ExtensionsCommand", &format!("Command  {}", manifest.command), 20.0, 12.0, pk::TEXT, FontKind::Sans);
        line(tree, "ExtensionsPermissionTitle", "Requested permissions", 18.0, 12.0, pk::HI, FontKind::SansSemibold);
        permissions(tree, manifest, false);
        let actions = row(tree, "ExtensionsActions", 32.0);
        if enabled {
            button(tree, actions, "ExtensionRun", "Run", true);
            button(tree, actions, "ExtensionDisable", "Disable", false);
        } else {
            button(tree, actions, "ExtensionEnable", "Enable", true);
        }
        button(tree, actions, "ExtensionRemove", "Remove", false);
    } else {
        line(tree, "ExtensionsEmptyTitle", "No extensions installed", 36.0, 14.0, pk::HI, FontKind::SansSemibold);
        line(tree, "ExtensionsEmptyHint", "Choose a folder containing these files.", 22.0, 12.0, pk::MUTED, FontKind::Sans);
        line(tree, "ExtensionsEmptyFiles", "extension.json and main.js", 18.0, 12.0, pk::TEXT, FontKind::Sans);
    }

    if !manager.message.is_empty() {
        let space = kit::spacer(tree, "ExtensionsResultSpace");
        let separator = kit::hline(tree, "ExtensionsResultLine");
        tree.add_child(body, space);
        tree.add_child(body, separator);
        line(tree, "ExtensionsResult", &manager.message, 28.0, 12.0, if manager.error { pk::ERR } else { pk::TEXT }, FontKind::Sans);
    }
}
