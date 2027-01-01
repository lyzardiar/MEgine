use super::{Confirm, Manager, package::{ExtensionPermission, Manifest}};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use unicode_segmentation::UnicodeSegmentation;

pub(crate) fn height(state: &EditorState) -> f32 {
    match state.tools.extensions.as_deref() {
        Some(m) if m.details.is_some() => 282.0,
        Some(m) if m.confirm == Some(Confirm::Enable) => {
            let perms = m.current().map_or(0, |p| p.manifest.permissions.len());
            (200.0 + perms as f32 * 22.0).clamp(282.0, 440.0)
        }
        Some(m) if m.confirm.is_some() => 282.0,
        Some(m) if let Some(pkg) = m.current() => {
            let perms = pkg.manifest.permissions.len() as f32;
            let panels = pkg.manifest.panels.len() as f32;
            (270.0 + perms * 18.0 + panels * 24.0).clamp(314.0, 500.0)
        }
        Some(m) if !m.ready() => 170.0,
        _ => 194.0,
    }
}

pub(super) struct Details {
    pages: Vec<String>,
    page: usize,
}

impl Details {
    pub(super) fn new(manager: &Manager) -> Option<Self> {
        let mut text = manager.message.clone();
        if let Some(package) = manager.current() {
            let m = &package.manifest;
            if !text.is_empty() { text.push_str("\n\n"); }
            text.push_str(&format!("{}\nID  {}\nVersion  {}\nCommand  {}", m.name, m.id, m.version, m.command));
        }
        if text.is_empty() { return None; }
        // Size once for the smallest dialog so resizing never loses the current page.
        let mut pages = Vec::new();
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let ends: Vec<_> = rest.grapheme_indices(true).take(384).map(|(i, ch)| i + ch.len()).collect();
            let fit = ends.partition_point(|&end| kit::wrapped_text_height(&rest[..end], 12.0, FontKind::Sans, 276.0) <= 136.0);
            let (page, tail) = rest.split_at(ends[fit.saturating_sub(1)]);
            pages.push(page.to_owned());
            rest = tail;
        }
        Some(Self { pages, page: 0 })
    }

    pub(super) fn navigate(&mut self, id: &str) {
        match id {
            "ExtensionPrev" => self.page = self.page.saturating_sub(1),
            "ExtensionNext" if self.page + 1 < self.pages.len() => self.page += 1,
            _ => {}
        }
    }
}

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
            let desc = ExtensionPermission::parse(permission).map(ExtensionPermission::description);
            let formatted;
            let label = match (explain, desc) {
                (true, Some(d)) => {
                    formatted = format!("{permission} · {d}");
                    formatted.as_str()
                }
                _ => permission.as_str(),
            };
            line(tree, &format!("ExtensionsPermission::{permission}"), label, 18.0, 12.0, pk::TEXT, FontKind::Sans);
        }
    };

    if let Some(details) = &manager.details {
        line(tree, "ExtensionsDetailsTitle", "Extension details", 34.0, 14.0, pk::HI, FontKind::SansSemibold);
        let page = row(tree, "ExtensionsDetailsPage", 144.0);
        let text = tree.spawn("ExtensionsDetailsText", WidgetKind::Label { text: details.pages[details.page].clone(), font_size: 12.0 },
            UiStyle { width: Some(width - 28.0), height: Some(144.0), text_color: pk::TEXT, font: FontKind::Sans, ..Default::default() });
        tree.add_child(page, text);
        let space = kit::spacer(tree, "ExtensionsDetailsSpace");
        tree.add_child(body, space);
        let nav = row(tree, "ExtensionsDetailsNav", 36.0);
        button(tree, nav, "ExtensionBack", "Back", true);
        let count = format!("{} / {}", details.page + 1, details.pages.len());
        let position = kit::text_grow(tree, "ExtensionsDetailsPosition", &count, 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(nav, position);
        if details.page > 0 { button(tree, nav, "ExtensionPrev", "Prev", false); }
        if details.page + 1 < details.pages.len() { button(tree, nav, "ExtensionNext", "Next", false); }
        return;
    }

    if !manager.ready() {
        line(tree, "ExtensionsStorageTitle", "Extension storage unavailable", 40.0, 14.0, pk::HI, FontKind::SansSemibold);
        line(tree, "ExtensionsStorageError", &manager.message, 22.0, 12.0, pk::ERR, FontKind::Sans);
        let recovery = row(tree, "ExtensionsRecovery", 36.0);
        button(tree, recovery, "ExtensionReload", "Reload", true);
        button(tree, recovery, "ExtensionDetails", "Details", false);
        return;
    }

    let current = manager.current();
    if let (Some(action), Some(package)) = (&manager.confirm, current) {
        let (question, confirm) = match action {
            Confirm::Enable => ("Enable this extension?", "Enable for This Session"),
            Confirm::Remove => ("Remove this extension?", "Remove Extension"),
            Confirm::Rollback => ("Restore the previous version?", "Roll Back"),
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
            Confirm::Rollback => {
                if let Some(previous) = manager.previous() {
                    line(tree, "ExtensionsRollbackVersion", &format!("Restore version {}", previous.manifest.version), 20.0, 12.0, pk::TEXT, FontKind::Sans);
                }
                line(tree, "ExtensionsRollbackDetails", "Review permissions again after restoring.", 24.0, 12.0, pk::MUTED, FontKind::Sans);
            }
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

    if let Some(package) = current {
        // Keep both 24 px button rows and the result visible with two permissions.
        let (nav_h, action_h) = if body_h < 252.0 { (26.0, 26.0) } else { (36.0, 32.0) };
        let nav = row(tree, "ExtensionsNavigation", nav_h);
        button(tree, nav, "ExtensionInstall", "Install Folder", false);
        if manager.len() > 1 {
            let count = format!("{} / {}", manager.index + 1, manager.len());
            let position = kit::text_grow(tree, "ExtensionsPosition", &count, 12.0, pk::MUTED, FontKind::Sans);
            tree.add_child(nav, position);
            if manager.index > 0 { button(tree, nav, "ExtensionPrev", "Prev", false); }
            if manager.index + 1 < manager.len() { button(tree, nav, "ExtensionNext", "Next", false); }
        }
        let separator = kit::hline(tree, "ExtensionsNavigationLine");
        tree.add_child(body, separator);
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
        let actions = row(tree, "ExtensionsActions", action_h);
        if enabled {
            button(tree, actions, "ExtensionRun", "Run", true);
            button(tree, actions, "ExtensionDisable", "Disable", false);
        } else {
            button(tree, actions, "ExtensionEnable", "Enable", true);
        }
        button(tree, actions, "ExtensionRemove", "Remove", false);
        button(tree, actions, "ExtensionDetails", "Details", false);
        if enabled && manifest.api >= 2 && manifest.allows(ExtensionPermission::PanelRender) {
            for panel in &manifest.panels {
                let panel_row = row(tree, &format!("ExtensionsPanelRow::{}", panel.id), 24.0);
                let open_id = format!("ExtOpenPanel::{}::{}", manifest.id, panel.id);
                button(tree, panel_row, &open_id, &format!("Open: {}", panel.title), false);
            }
        }
        let versions = row(tree, "ExtensionsVersionActions", action_h);
        button(tree, versions, "ExtensionUpgrade", "Upgrade Folder", false);
        if manager.previous().is_some() { button(tree, versions, "ExtensionRollback", "Roll Back", false); }
    } else {
        line(tree, "ExtensionsEmptyTitle", "No extensions installed", 36.0, 14.0, pk::HI, FontKind::SansSemibold);
        line(tree, "ExtensionsEmptyFiles", "Choose a folder with extension.json and main.js.", 22.0, 12.0, pk::TEXT, FontKind::Sans);
        line(tree, "ExtensionsEmptyHint", "Review permissions before enabling a command.", 18.0, 12.0, pk::MUTED, FontKind::Sans);
        let actions = row(tree, "ExtensionsActions", 42.0);
        button(tree, actions, "ExtensionInstall", "Install Folder", true);
        if !manager.message.is_empty() { button(tree, actions, "ExtensionDetails", "Details", false); }
    }

    if !manager.message.is_empty() {
        let space = kit::spacer(tree, "ExtensionsResultSpace");
        let separator = kit::hline(tree, "ExtensionsResultLine");
        tree.add_child(body, space);
        tree.add_child(body, separator);
        line(tree, "ExtensionsResult", &manager.message, 28.0, 12.0, if manager.error { pk::ERR } else { pk::TEXT }, FontKind::Sans);
    }
}
